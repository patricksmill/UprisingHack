//! The contract over HTTP, and the relay's calls beside it.

use std::future::Future;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::{ConnectInfo, DefaultBodyLimit, RawQuery, Request, State};
use axum::http::header::{
    AUTHORIZATION, CACHE_CONTROL, CONTENT_TYPE, LOCATION, REFERRER_POLICY, RETRY_AFTER,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::serve::ListenerExt;
use axum::Router;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use uprising_contract::{ErrorBody, ErrorCode, ErrorResponse, ProviderName};
use uprising_relay::authority;

use crate::accounts::{callback_path, Returned};
use crate::front::{asking, Front, Gate};
use crate::relay_key::RelayKeys;
use crate::service::{told, Fail, Service};
use crate::store::Store;

/// longer than a provider may take
const PATIENCE: Duration = Duration::from_secs(30);

/// What comes in, in numbers.
pub struct FrontState {
    pub gate: Arc<Gate>,
    working: Semaphore,
    /// answers with 2xx, 3xx, 4xx and 5xx
    pub answered: [AtomicU64; 4],
}

impl FrontState {
    pub fn new(gate: Gate, working_on: usize) -> FrontState {
        FrontState {
            gate: Arc::new(gate),
            working: Semaphore::new(working_on),
            answered: Default::default(),
        }
    }
}

/// Why a request failed, for whoever counts them.
#[derive(Clone)]
struct Reason(String);

struct App<S> {
    service: Arc<Service<S>>,
    relay_keys: Arc<RelayKeys>,
    front: Arc<FrontState>,
}

impl<S: Store> App<S> {
    fn is_relay(&self, key: &str) -> bool {
        self.relay_keys.accepts(key, self.service.now())
    }
}

impl<S> Clone for App<S> {
    fn clone(&self) -> App<S> {
        App {
            service: self.service.clone(),
            relay_keys: self.relay_keys.clone(),
            front: self.front.clone(),
        }
    }
}

/// The body of a request with nothing to say.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

fn json(status: u16, body: &impl Serialize) -> Response {
    let status = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let headers = [
        (CONTENT_TYPE, "application/json"),
        // most of it is secret, all of it is out of date soon
        (CACHE_CONTROL, "no-store"),
    ];
    match serde_json::to_vec(body) {
        Ok(body) => (status, headers, body).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

fn failed(fail: Fail) -> Response {
    let error = match fail {
        Fail::Told(error) => error,
        Fail::Broken(why) => {
            log::error!("{why}");
            ErrorBody {
                code: ErrorCode::Unavailable,
                reason: "internal".into(),
                message: "something is wrong with the service".into(),
                expected: None,
                retry_after_ms: Some(5000),
            }
        }
    };
    let (reason, wait) = (error.reason.clone(), error.retry_after_ms);
    let mut response = json(error.code.status(), &ErrorResponse { error });
    response.extensions_mut().insert(Reason(reason));
    if let Some(wait) = wait {
        let seconds = HeaderValue::from(wait.div_ceil(1000));
        response.headers_mut().insert(RETRY_AFTER, seconds);
    }
    response
}

fn bearer(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(AUTHORIZATION)?.to_str().ok()?;
    // something else than a token is a wrong token, not none
    Some(value.strip_prefix("Bearer ").unwrap_or_default().to_owned())
}

fn parse<T: DeserializeOwned>(body: &[u8]) -> Result<T, Fail> {
    // the error's own text can quote the body
    serde_json::from_slice(body).or_else(|error| {
        let message = format!(
            "the body isn't valid at line {} column {}",
            error.line(),
            error.column()
        );
        told(ErrorCode::InvalidRequest, "body", &message)
    })
}

/// Runs what waits for the database or a provider where waiting is fine.
async fn run<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Fail> + Send + 'static,
) -> Result<T, Fail> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| Err(Fail::broken("a request", error)))
}

async fn answer<T: Serialize + Send + 'static>(
    work: impl FnOnce() -> Result<T, Fail> + Send + 'static,
) -> Response {
    match run(work).await {
        Ok(body) => json(200, &body),
        Err(fail) => failed(fail),
    }
}

macro_rules! posts {
    ($router:expr, $($path:literal => |$service:ident, $token:ident, $request:ident: $type:ty| $call:expr;)*) => {
        $router$(.route($path, post(|State(app): State<App<S>>, headers: HeaderMap, body: Bytes| async move {
            answer(move || {
                let ($service, token) = (&app.service, bearer(&headers));
                let $token = token.as_deref();
                let $request: $type = parse(&body)?;
                $call
            })
            .await
        })))*
    };
}

macro_rules! gets {
    ($router:expr, $($path:literal => $call:ident;)*) => {
        $router$(.route($path, get(|State(app): State<App<S>>, headers: HeaderMap| async move {
            answer(move || app.service.$call(bearer(&headers).as_deref())).await
        })))*
    };
}

/// `relay_keys` are what the relay has to show one of.
pub fn router<S: Store>(
    service: Arc<Service<S>>,
    relay_keys: RelayKeys,
    front: Arc<FrontState>,
) -> Router {
    use uprising_contract::*;
    let router: Router<App<S>> = Router::new();
    let router = posts!(router,
        "/v1/rooms" => |service, token, request: CreateRequest| service.create(token, &request);
        "/v1/invites/resolve" => |service, token, request: ResolveInviteRequest| service.resolve_invite(token, &request);
        "/v1/reservations" => |service, token, request: ReserveRequest| service.reserve(token, &request);
        "/v1/seat/join" => |service, token, request: JoinRequest| service.admission(token, &request);
        "/v1/seat/reconnect" => |service, token, _nothing: Nothing| service.admission(token, &JoinRequest::default());
        "/v1/seat/leave" => |service, token, _nothing: Nothing| service.leave(token);
        "/v1/seat/invites" => |service, token, request: CreateInviteRequest| service.create_invite(token, &request);
        "/v1/seat/invites/revoke" => |service, token, request: RevokeInviteRequest| service.revoke_invite(token, &request);
        "/v1/seat/host" => |service, token, request: PlayerRequest| service.transfer_host(token, &request);
        "/v1/seat/remove" => |service, token, request: PlayerRequest| service.remove_member(token, &request);
        "/v1/auth/start" => |service, token, request: StartSignInRequest| service.start_sign_in(token, &request);
        "/v1/auth/finish" => |service, token, request: FinishSignInRequest| service.finish_sign_in(token, &request);
        "/v1/account/unlink" => |service, token, request: UnlinkRequest| service.unlink(token, &request);
        "/v1/session/end" => |service, token, _nothing: Nothing| service.sign_out(token);
        "/v1/directory" => |service, token, request: DirectoryRequest| service.directory(token, &request);
        "/v1/quick-join" => |service, token, request: QuickJoinRequest| service.quick_join(token, &request);
        "/v1/reservations/group" => |service, token, request: ReserveGroupRequest| service.reserve_group(token, &request);
        "/v1/seat/settings" => |service, token, request: RoomSettingsRequest| service.room_settings(token, &request);
        "/v1/seat/invites/rotate" => |service, token, request: RevokeInviteRequest| service.rotate_invite(token, &request);
        "/v1/seat/party" => |service, token, request: PartyRequest| service.party(token, &request);
        "/v1/parties/resolve" => |service, token, request: ResolvePartyRequest| service.resolve_party(token, &request);
        "/v1/seat/invite-friend" => |service, token, request: FriendRequest| service.invite_friend(token, &request);
        "/v1/seat/rounds/start" => |service, token, _nothing: Nothing| service.start_round(token);
        "/v1/seat/rounds/result" => |service, token, request: ReportRoundRequest| service.report_round(token, &request);
        "/v1/friends/request" => |service, token, request: RequestFriendRequest| service.request_friend(token, &request);
        "/v1/friends/answer" => |service, token, request: AnswerFriendRequest| service.answer_friend(token, &request);
        "/v1/friends/remove" => |service, token, request: FriendRequest| service.remove_friend(token, &request);
        "/v1/friends/discover" => |service, token, request: DiscoverFriendsRequest| service.discover_friends(token, &request);
        "/v1/presence" => |service, token, _nothing: Nothing| service.presence(token);
        "/v1/invitations/decline" => |service, token, request: DeclineInvitationRequest| service.decline_invitation(token, &request);
        "/v1/blocks" => |service, token, request: BlockRequest| service.block(token, &request);
        "/v1/blocks/remove" => |service, token, request: UnblockRequest| service.unblock(token, &request);
        "/v1/account/settings" => |service, token, request: SettingsRequest| service.settings(token, &request);
        "/v1/account/delete" => |service, token, request: DeleteAccountRequest| service.delete_account(token, &request);
        "/v1/account/appeal" => |service, token, request: AppealRequest| service.appeal(token, &request);
        "/v1/account/statistics" => |service, token, request: StatisticsConsentRequest| service.statistics_consent(token, &request);
        "/v1/reports" => |service, token, request: ReportRequest| service.report(token, &request);
        "/v1/moderation/reports/close" => |service, token, request: CloseReportRequest| service.close_report(token, &request);
        "/v1/moderation/suspend" => |service, token, request: SuspendRequest| service.suspend(token, &request);
        "/v1/moderation/lift" => |service, token, request: LiftRequest| service.lift(token, &request);
        "/v1/moderation/appeals/decide" => |service, token, request: DecideAppealRequest| service.decide_appeal(token, &request);
        "/v1/moderation/roles" => |service, token, request: SetRoleRequest| service.set_role(token, &request);
    );
    let router = gets!(router,
        "/v1/rooms" => list;
        "/v1/seat/room" => seat_room;
        "/v1/account" => account;
        "/v1/seat/invites" => list_invites;
        "/v1/friends" => friends;
        "/v1/invitations" => invitations;
        "/v1/blocks" => blocks;
        "/v1/account/standing" => standing;
        "/v1/account/statistics" => statistics;
        "/v1/moderation/reports" => mod_reports;
        "/v1/moderation/appeals" => mod_appeals;
        "/v1/moderation/flags" => mod_flags;
        "/v1/moderation/audit" => audit;
    );
    let app = App {
        service,
        relay_keys: Arc::new(relay_keys),
        front,
    };
    router
        .route("/v1/service", get(about))
        .route("/v1/communities", get(communities))
        .route(
            &callback_path(ProviderName::Steam),
            get(|state, query| callback(ProviderName::Steam, state, query)),
        )
        .route(
            &callback_path(ProviderName::Discord),
            get(|state, query| callback(ProviderName::Discord, state, query)),
        )
        .route(authority::ADMIT, post(admit))
        .route(authority::LEFT, post(left))
        .route(authority::SYNC, post(sync))
        .fallback(|| async { failed_as(ErrorCode::NotFound, "path", "there is nothing here") })
        .method_not_allowed_fallback(|| async {
            failed_as(ErrorCode::InvalidRequest, "method", "not with this method")
        })
        .layer(DefaultBodyLimit::max(64 * 1024))
        .layer(axum::middleware::from_fn_with_state(app.clone(), guard))
        .with_state(app)
}

fn failed_as(code: ErrorCode, reason: &str, message: &str) -> Response {
    match told::<()>(code, reason, message) {
        Err(fail) => failed(fail),
        Ok(()) => StatusCode::OK.into_response(),
    }
}

async fn about<S: Store>(State(app): State<App<S>>) -> Response {
    answer(move || app.service.about()).await
}

async fn communities<S: Store>(State(app): State<App<S>>) -> Response {
    json(200, &app.service.communities())
}

async fn callback<S: Store>(
    provider: ProviderName,
    State(app): State<App<S>>,
    RawQuery(query): RawQuery,
) -> Response {
    let query: Vec<(String, String)> = form_urlencoded::parse(query.unwrap_or_default().as_bytes())
        .into_owned()
        .collect();
    let returned = match run(move || app.service.callback(provider, &query)).await {
        Ok(returned) => returned,
        Err(fail) => return failed(fail),
    };
    let Returned::ToClient { port, code } = returned else {
        return failed_as(
            ErrorCode::Denied,
            "sign_in_invalid",
            "This sign-in is not valid any more. Start again in the game.",
        );
    };
    let (name, value) = match &code {
        Ok(code) => ("code", code.as_str()),
        Err(error) => ("error", *error),
    };
    let to = format!("http://127.0.0.1:{port}/signed-in?{name}={value}");
    let headers = [
        (LOCATION, to.as_str()),
        (CACHE_CONTROL, "no-store"),
        (REFERRER_POLICY, "no-referrer"),
    ];
    (StatusCode::SEE_OTHER, headers).into_response()
}

/// A call from the relay, after checking that it is the relay.
async fn relay<S: Store, T: DeserializeOwned + Send + 'static>(
    app: App<S>,
    headers: HeaderMap,
    body: Bytes,
    work: impl FnOnce(&Service<S>, T) -> Result<Response, Fail> + Send + 'static,
) -> Response {
    if !app.is_relay(&bearer(&headers).unwrap_or_default()) {
        log::warn!("refused a relay with the wrong key");
        return failed_as(ErrorCode::Unauthenticated, "relay_key", "not the relay");
    }
    run(move || work(&app.service, parse(&body)?))
        .await
        .unwrap_or_else(failed)
}

async fn admit<S: Store>(State(app): State<App<S>>, headers: HeaderMap, body: Bytes) -> Response {
    relay(app, headers, body, |service, request| {
        Ok(match service.admit(&request)? {
            Some(admitted) => json(200, &admitted),
            None => failed_as(ErrorCode::Denied, "grant", "the grant is not valid"),
        })
    })
    .await
}

async fn left<S: Store>(State(app): State<App<S>>, headers: HeaderMap, body: Bytes) -> Response {
    relay(
        app,
        headers,
        body,
        |service, request: authority::LeftRequest| {
            service.connection_left(&request.connection)?;
            Ok(json(200, &uprising_contract::Done {}))
        },
    )
    .await
}

async fn sync<S: Store>(State(app): State<App<S>>, headers: HeaderMap, body: Bytes) -> Response {
    relay(app, headers, body, |service, request| {
        Ok(json(200, &service.sync(&request)?))
    })
    .await
}

/// Counts a request, has it answered, and counts how that went.
async fn guard<S: Store>(
    State(app): State<App<S>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    request: Request,
    next: Next,
) -> Response {
    let headers = request.headers();
    let is_the_relay = request.uri().path().starts_with("/relay/")
        && app.is_relay(&bearer(headers).unwrap_or_default());
    let mut response = if is_the_relay {
        next.run(request).await
    } else {
        limited(&app, peer, request, next).await
    };
    let class = usize::from(response.status().as_u16() / 100).clamp(2, 5) - 2;
    app.front.answered[class].fetch_add(1, Ordering::Relaxed);
    let headers = response.headers_mut();
    headers.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    response
}

async fn limited<S: Store>(
    app: &App<S>,
    peer: SocketAddr,
    request: Request,
    next: Next,
) -> Response {
    let Ok(_working) = app.front.working.try_acquire() else {
        return failed_as(ErrorCode::Unavailable, "busy", "too busy, try again");
    };
    let headers = request.headers();
    let forwarded: Vec<&str> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|line| line.to_str().ok())
        .collect();
    let address = asking(peer.ip(), &forwarded, &app.front.gate.trusted_proxies);
    let (method, path) = (request.method().clone(), request.uri().path().to_owned());
    let (service, token) = (app.service.clone(), bearer(headers));
    let count = move || service.count(method.as_str(), &path, address, token.as_deref());
    let counted = match run(count).await {
        Ok(counted) => counted,
        Err(fail) => return failed(fail),
    };
    // a body that trickles in included
    let response = match tokio::time::timeout(PATIENCE, next.run(request)).await {
        Ok(response) => response,
        Err(_) => failed_as(ErrorCode::Unavailable, "too_slow", "that took too long"),
    };
    let reason = response.extensions().get::<Reason>();
    app.service
        .counted(counted, reason.map(|reason| reason.0.as_str()));
    response
}

/// Answers until `stop`, over TLS if there is a configuration for it.
pub async fn serve(
    listener: TcpListener,
    tls: Option<Arc<rustls::ServerConfig>>,
    front: Arc<FrontState>,
    router: Router,
    stop: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let listener = Front::start(listener, tls, front.gate.clone())?;
    let router = router.into_make_service_with_connect_info::<SocketAddr>();
    // `tap_io` is what lets the addresses of a listener of our own thru
    axum::serve(listener.tap_io(|_| {}), router)
        .with_graceful_shutdown(stop)
        .await
}
