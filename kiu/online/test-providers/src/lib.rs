//! Stand-ins for Steam and Discord sign-in. They speak the same protocols and
//! check what the real ones check, but know only synthetic accounts and let
//! anyone be any of them. For tests on this computer, never for players.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::header::{AUTHORIZATION, LOCATION};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use base64::prelude::{Engine, BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};

pub const DISCORD_CLIENT_ID: &str = "100000000000000001";
pub const DISCORD_CLIENT_SECRET: &str = "synthetic-discord-client-secret";
/// for both providers, picked with `&account=<index>`
pub const ACCOUNTS: [(&str, &str); 4] = [
    ("70000000000000001", "Synthetic Pit"),
    ("70000000000000002", "Synthetic Palutena"),
    ("70000000000000003", "Synthetic Viridi"),
    ("70000000000000004", "Synthetic Magnus"),
];

/// for the Web API, of which there is only the friends list
pub const STEAM_API_KEY: &str = "synthetic-steam-api-key";
/// whom each account has as friends on Steam, the last keeps it private
const FRIENDS: [Option<&[usize]>; 4] = [Some(&[1, 2, 3]), Some(&[0, 3]), Some(&[0]), None];

type Fields = HashMap<String, String>;

#[derive(Default)]
struct Issued {
    /// signed Steam answers that weren't checked yet, by signature
    assertions: HashMap<String, Fields>,
    /// Discord codes: account, redirect address, PKCE challenge
    codes: HashMap<String, (usize, String, String)>,
    tokens: HashMap<String, usize>,
    revoked: HashSet<String>,
    /// requests for a friends list, answered or not
    friends_asked: usize,
}

#[derive(Clone)]
struct Fake {
    url: String,
    issued: Arc<Mutex<Issued>>,
}

impl Fake {
    fn issued(&self) -> MutexGuard<'_, Issued> {
        self.issued.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn random() -> String {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).expect("the system has randomness");
    BASE64_URL_SAFE_NO_PAD.encode(bytes)
}

fn redirect(to: &str, query: &[(&str, &str)]) -> Response {
    let query = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(query)
        .finish();
    let joint = if to.contains('?') { '&' } else { '?' };
    (
        StatusCode::FOUND,
        [(LOCATION, format!("{to}{joint}{query}"))],
    )
        .into_response()
}

fn refuse(why: &'static str) -> Response {
    (StatusCode::BAD_REQUEST, why).into_response()
}

fn field<'a>(fields: &'a Fields, name: &str) -> &'a str {
    fields.get(name).map_or("", String::as_str)
}

/// The picked account, or a page to pick one.
fn pick(fields: &Fields, own_url: String) -> Result<Option<usize>, Response> {
    match fields.get("account").map(String::as_str) {
        Some("cancel") => return Ok(None),
        Some(account) => {
            let account = account.parse().ok().filter(|at| *at < ACCOUNTS.len());
            return account.map(Some).ok_or_else(|| refuse("no such account"));
        }
        None => {}
    }
    let query = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(fields)
        .finish();
    let link = |account: &str, text: &str| {
        format!("<p><a href=\"{own_url}?{query}&amp;account={account}\">{text}</a></p>")
    };
    let mut page = "<!DOCTYPE html><title>Test sign-in</title><h1>Test sign-in</h1>\
                    <p>Made-up accounts for testing on this computer. This is not Steam or Discord.</p>"
        .to_owned();
    for (at, (_, name)) in ACCOUNTS.iter().enumerate() {
        page += &link(&at.to_string(), name);
    }
    page += &link("cancel", "Cancel");
    Err(Html(page).into_response())
}

const OPENID: &str = "http://specs.openid.net/auth/2.0";

/// The time now as an OpenID nonce starts.
fn stamp() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |now| now.as_secs() as i64);
    let (days, seconds) = (now.div_euclid(86_400), now.rem_euclid(86_400));
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

async fn steam_login(State(fake): State<Fake>, Query(fields): Query<Fields>) -> Response {
    let (return_to, realm) = (
        field(&fields, "openid.return_to"),
        field(&fields, "openid.realm"),
    );
    if field(&fields, "openid.ns") != OPENID
        || field(&fields, "openid.mode") != "checkid_setup"
        || realm.is_empty()
        || !return_to.starts_with(realm)
    {
        return refuse("not a valid OpenID request");
    }
    let endpoint = format!("{}/steam/openid/login", fake.url);
    let account = match pick(&fields, endpoint.clone()) {
        Ok(Some(account)) => account,
        Ok(None) => {
            return redirect(
                return_to,
                &[("openid.ns", OPENID), ("openid.mode", "cancel")],
            )
        }
        Err(page) => return page,
    };
    let identity = format!("{}/steam/openid/id/{}", fake.url, ACCOUNTS[account].0);
    let (nonce, signature) = (stamp() + &random(), random());
    let answer = [
        ("openid.ns", OPENID),
        ("openid.mode", "id_res"),
        ("openid.op_endpoint", &endpoint),
        ("openid.claimed_id", &identity),
        ("openid.identity", &identity),
        ("openid.return_to", return_to),
        ("openid.response_nonce", &nonce),
        ("openid.assoc_handle", "synthetic"),
        (
            "openid.signed",
            "signed,op_endpoint,claimed_id,identity,return_to,response_nonce,assoc_handle",
        ),
        ("openid.sig", &signature),
    ];
    let kept = answer.map(|(name, value)| (name.to_owned(), value.to_owned()));
    fake.issued()
        .assertions
        .insert(signature.clone(), kept.into());
    redirect(return_to, &answer)
}

async fn steam_check(State(fake): State<Fake>, body: Bytes) -> Response {
    let mut fields: Fields = form_urlencoded::parse(&body).into_owned().collect();
    let mode = fields.insert("openid.mode".into(), "id_res".into());
    // like the real one it says so once per answer
    let issued = fake
        .issued()
        .assertions
        .remove(field(&fields, "openid.sig"));
    let valid = mode.as_deref() == Some("check_authentication") && issued == Some(fields);
    format!("ns:{OPENID}\nis_valid:{valid}\n").into_response()
}

async fn steam_friends(State(fake): State<Fake>, Query(fields): Query<Fields>) -> Response {
    fake.issued().friends_asked += 1;
    if field(&fields, "key") != STEAM_API_KEY {
        return StatusCode::FORBIDDEN.into_response();
    }
    let account = ACCOUNTS
        .iter()
        .position(|(id, _)| *id == field(&fields, "steamid"));
    let Some(friends) = account.and_then(|account| FRIENDS[account]) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let friends = friends.iter().map(|at| {
        let id = ACCOUNTS[*at].0;
        format!(r#"{{"steamid":"{id}","relationship":"friend","friend_since":0}}"#)
    });
    let friends = friends.collect::<Vec<_>>().join(",");
    format!(r#"{{"friendslist":{{"friends":[{friends}]}}}}"#).into_response()
}

async fn discord_login(State(fake): State<Fake>, Query(fields): Query<Fields>) -> Response {
    if field(&fields, "response_type") != "code"
        || field(&fields, "client_id") != DISCORD_CLIENT_ID
        || field(&fields, "scope") != "identify"
        || field(&fields, "code_challenge_method") != "S256"
        || field(&fields, "redirect_uri").is_empty()
    {
        return refuse("not a valid OAuth request");
    }
    let (to, state) = (field(&fields, "redirect_uri"), field(&fields, "state"));
    let own_url = format!("{}/discord/oauth2/authorize", fake.url);
    let answer = match pick(&fields, own_url) {
        Ok(Some(account)) => {
            let code = random();
            let challenge = field(&fields, "code_challenge").to_owned();
            fake.issued()
                .codes
                .insert(code.clone(), (account, to.to_owned(), challenge));
            ("code", code)
        }
        Ok(None) => ("error", "access_denied".to_owned()),
        Err(page) => return page,
    };
    redirect(
        to,
        &[(answer.0, &answer.1), ("state", state), ("iss", &fake.url)],
    )
}

fn is_the_client(headers: &HeaderMap) -> bool {
    let credentials = format!("{DISCORD_CLIENT_ID}:{DISCORD_CLIENT_SECRET}");
    let wanted = format!("Basic {}", BASE64_STANDARD.encode(credentials));
    headers
        .get(AUTHORIZATION)
        .is_some_and(|got| got.as_bytes() == wanted.as_bytes())
}

async fn discord_token(State(fake): State<Fake>, headers: HeaderMap, body: Bytes) -> Response {
    if !is_the_client(&headers) {
        return (StatusCode::UNAUTHORIZED, "{\"error\":\"invalid_client\"}").into_response();
    }
    let fields: Fields = form_urlencoded::parse(&body).into_owned().collect();
    let mut issued = fake.issued();
    // a code is gone after one try, right or wrong
    let known = issued.codes.remove(field(&fields, "code"));
    let challenge = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(field(&fields, "code_verifier")));
    let Some((account, _, _)) = known.filter(|(_, to, wanted)| {
        field(&fields, "grant_type") == "authorization_code"
            && field(&fields, "redirect_uri") == to
            && challenge == *wanted
    }) else {
        return (StatusCode::BAD_REQUEST, "{\"error\":\"invalid_grant\"}").into_response();
    };
    let token = random();
    issued.tokens.insert(token.clone(), account);
    serde_json::json!({
        "access_token": token, "token_type": "Bearer", "expires_in": 604800,
        "refresh_token": random(), "scope": "identify",
    })
    .to_string()
    .into_response()
}

async fn discord_revoke(State(fake): State<Fake>, headers: HeaderMap, body: Bytes) -> Response {
    if !is_the_client(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let fields: Fields = form_urlencoded::parse(&body).into_owned().collect();
    let token = field(&fields, "token").to_owned();
    let mut issued = fake.issued();
    issued.tokens.remove(&token);
    issued.revoked.insert(token);
    "{}".into_response()
}

async fn discord_user(State(fake): State<Fake>, headers: HeaderMap) -> Response {
    let token = headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .unwrap_or_default();
    let Some(account) = fake.issued().tokens.get(token).copied() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let (id, name) = ACCOUNTS[account];
    serde_json::json!({
        "id": id, "username": format!("synthetic{account}"), "global_name": name,
        "avatar": format!("synthetic{account}"),
    })
    .to_string()
    .into_response()
}

/// Both providers, reached at `url`.
fn router(url: String, issued: Arc<Mutex<Issued>>) -> Router {
    Router::new()
        .route(
            "/steam/api/ISteamUser/GetFriendList/v1/",
            get(steam_friends),
        )
        .route("/steam/openid/login", get(steam_login).post(steam_check))
        .route("/discord/oauth2/authorize", get(discord_login))
        .route("/discord/api/oauth2/token", post(discord_token))
        .route("/discord/api/oauth2/token/revoke", post(discord_revoke))
        .route("/discord/api/users/@me", get(discord_user))
        .with_state(Fake { url, issued })
}

/// The running stand-ins. They stop when dropped.
pub struct Running {
    pub url: String,
    issued: Arc<Mutex<Issued>>,
    _runtime: tokio::runtime::Runtime,
}

impl Running {
    /// How often anybody asked Steam for a friends list.
    pub fn friends_asked(&self) -> usize {
        let issued = self.issued.lock().unwrap_or_else(PoisonError::into_inner);
        issued.friends_asked
    }

    /// Discord tokens that would still work, and those handed back.
    pub fn discord_tokens(&self) -> (usize, usize) {
        let issued = self.issued.lock().unwrap_or_else(PoisonError::into_inner);
        (issued.tokens.len(), issued.revoked.len())
    }
}

/// Starts both on a port of this computer, 0 for any.
pub fn open(port: u16) -> std::io::Result<Running> {
    open_on(SocketAddr::from(([127, 0, 0, 1], port)))
}

/// The same on any address. They still call themselves 127.0.0.1.
pub fn open_on(address: SocketAddr) -> std::io::Result<Running> {
    let runtime = tokio::runtime::Runtime::new()?;
    let listener = runtime.block_on(tokio::net::TcpListener::bind(address))?;
    let url = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
    let issued = Arc::default();
    let router = router(url.clone(), Arc::clone(&issued));
    runtime.spawn(async move { axum::serve(listener, router).await });
    Ok(Running {
        url,
        issued,
        _runtime: runtime,
    })
}
