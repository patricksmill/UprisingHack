//! Accounts, their sign-ins and sessions.
//!
//! A sign-in goes thru the player's browser, so three things have to meet to
//! finish one: the provider's word, the flow secret that never left the client
//! that started it, and a code that only the browser's own computer gets.

use uprising_contract::*;

use crate::moderation::{not_suspended, suspended, suspended_until};
use crate::providers::{Attempt, Proof, Query, Rejected};
use crate::secret;
use crate::service::{left, session, told, Fail, Service};
use crate::store::{Flow, Identity, Proved, Rows, Session, Store};

/// longer than a provider's nonce is accepted
const REMEMBER_NONCE_MS: i64 = 20 * 60 * 1000;

/// What to do with the browser that came back from a provider.
#[derive(Debug, PartialEq, Eq)]
pub enum Returned {
    /// on to the client at this port of its own computer, with a code or an error
    ToClient {
        port: u16,
        code: Result<String, &'static str>,
    },
    /// belongs to no sign-in under way
    Nowhere,
}

fn provider_text(provider: ProviderName) -> &'static str {
    match provider {
        ProviderName::Steam => "steam",
        ProviderName::Discord => "discord",
    }
}

/// The path a provider sends the browser to.
pub(crate) fn callback_path(provider: ProviderName) -> String {
    format!("/v1/auth/{}/callback", provider_text(provider))
}

/// What stays of the identities of a suspended account that is deleted.
fn identity_hash(provider: ProviderName, subject: &str) -> String {
    secret::hash(&format!("{}:{subject}", provider_text(provider)))
}

impl<S: Store> Service<S> {
    pub(crate) fn account_answer(
        &self,
        rows: &dyn Rows,
        account_id: &str,
    ) -> Result<Account, Fail> {
        let identities = rows.identities(account_id)?;
        let identities = identities.into_iter().map(|identity| LinkedIdentity {
            provider: identity.provider,
            display_name: identity.display_name,
            avatar_url: identity.avatar_url,
        });
        Ok(Account {
            account_id: account_id.into(),
            identities: identities.collect(),
            profile: Some(self.profile(rows, account_id)?),
        })
    }

    fn recent(&self, session: &Session, now: i64) -> Result<(), Fail> {
        if now < session.signed_in_at + self.setup.timing.recent_sign_in_ms {
            return Ok(());
        }
        told(
            ErrorCode::Denied,
            "sign_in_again",
            "sign in again to change the account",
        )
    }

    fn attempt(&self, provider: ProviderName, state: &str, verifier: &str) -> Attempt {
        Attempt {
            callback: format!("{}{}", self.setup.public_url, callback_path(provider)),
            state: state.into(),
            verifier: verifier.into(),
        }
    }

    pub fn start_sign_in(
        &self,
        token: Option<&str>,
        request: &StartSignInRequest,
    ) -> Result<StartSignInResponse, Fail> {
        let Some(provider) = self.providers.get(&request.provider) else {
            return told(
                ErrorCode::Unavailable,
                "provider",
                "that sign-in is not set up here",
            );
        };
        if request.return_port < 1024 {
            return told(
                ErrorCode::InvalidRequest,
                "return_port",
                "return_port takes 1024 to 65535",
            );
        }
        let secret = secret::token("")?;
        let state = secret::token("")?;
        let verifier = secret::token("")?;
        self.store.transact(|rows| {
            let now = self.clock.now();
            let link_account_id = match request.intent {
                Intent::SignIn => None,
                Intent::Link => {
                    let session = session(rows, token, now)?;
                    self.recent(&session, now)?;
                    Some(session.account_id)
                }
            };
            rows.put_flow(&Flow {
                secret_hash: secret::hash(&secret),
                state_hash: secret::hash(&state),
                provider: request.provider,
                link_account_id,
                verifier: verifier.clone(),
                return_port: request.return_port,
                expires_at: now + self.setup.timing.sign_in_ms,
                called_back: false,
                proved: None,
            })
        })?;
        Ok(StartSignInResponse {
            authorize_url: provider.authorize_url(&self.attempt(
                request.provider,
                &state,
                &verifier,
            )),
            flow_secret: secret,
            expires_in_ms: self.setup.timing.sign_in_ms as u64,
        })
    }

    /// The browser is back from a provider. A sign-in gets one such return,
    /// whatever comes of it, so nothing can be tried twice.
    pub fn callback(&self, name: ProviderName, query: &Query) -> Result<Returned, Fail> {
        let mut states = query.iter().filter(|(key, _)| key == "state");
        let (Some((_, state)), None) = (states.next(), states.next()) else {
            return Ok(Returned::Nowhere);
        };
        let state_hash = secret::hash(state);
        let flow = self.store.transact(|rows| {
            let flow = rows.flow_by_state(&state_hash)?;
            let Some(mut flow) = flow.filter(|flow| flow.provider == name && !flow.called_back)
            else {
                return Ok(None);
            };
            flow.called_back = true;
            rows.put_flow(&flow)?;
            Ok(Some(flow))
        })?;
        let (Some(flow), Some(provider)) = (flow, self.providers.get(&name)) else {
            return Ok(Returned::Nowhere);
        };
        let back = |code| {
            Ok(Returned::ToClient {
                port: flow.return_port,
                code,
            })
        };
        let now = self.clock.now();
        if flow.expires_at <= now {
            return back(Err("expired"));
        }
        // asks the provider, so not within a transaction
        let attempt = self.attempt(name, state, &flow.verifier);
        let proof = match provider.verify(&attempt, query, now) {
            Ok(proof) => proof,
            Err(Rejected::Cancelled) => return back(Err("cancelled")),
            Err(Rejected::Invalid(why)) => {
                log::warn!("refused a {} sign-in: {why}", provider_text(name));
                return back(Err("invalid"));
            }
            Err(Rejected::Unreachable(why)) => {
                log::warn!("{} did not answer: {why}", provider_text(name));
                return back(Err("unavailable"));
            }
        };
        let code = secret::token("")?;
        let kept = self
            .store
            .transact(|rows| self.keep_proof(rows, name, &flow, &proof, &code))?;
        back(if kept { Ok(code) } else { Err("invalid") })
    }

    fn keep_proof(
        &self,
        rows: &dyn Rows,
        name: ProviderName,
        flow: &Flow,
        proof: &Proof,
        code: &str,
    ) -> Result<bool, Fail> {
        if let Some(nonce) = &proof.nonce {
            let until = self.clock.now() + REMEMBER_NONCE_MS;
            if !rows.use_nonce(name, nonce, until)? {
                log::warn!("refused a replayed {} sign-in", provider_text(name));
                return Ok(false);
            }
        }
        rows.put_flow(&Flow {
            proved: Some(Proved {
                code_hash: secret::hash(code),
                subject: proof.subject.clone(),
                display_name: proof.display_name.clone(),
                avatar_url: proof.avatar_url.clone(),
            }),
            ..flow.clone()
        })?;
        Ok(true)
    }

    /// Ends a sign-in with a session, for the account the identity belongs to or
    /// is linked to now.
    pub fn finish_sign_in(
        &self,
        token: Option<&str>,
        request: &FinishSignInRequest,
    ) -> Result<FinishSignInResponse, Fail> {
        let secret_hash = secret::hash(&request.flow_secret);
        let code_hash = secret::hash(&request.code);
        self.store.transact(|rows| {
            let now = self.clock.now();
            let invalid = || {
                told(
                    ErrorCode::Denied,
                    "sign_in_invalid",
                    "this sign-in is not valid",
                )
            };
            let Some(flow) = rows.flow_by_secret(&secret_hash)? else {
                return invalid();
            };
            if flow.expires_at <= now {
                return told(ErrorCode::Expired, "sign_in", "the sign-in took too long");
            }
            let Some(proved) = flow.proved.filter(|proved| proved.code_hash == code_hash) else {
                return invalid();
            };
            let known = rows.identity(flow.provider, &proved.subject)?;
            let identity_hash = identity_hash(flow.provider, &proved.subject);
            let suspension = rows
                .suspended_identity(&identity_hash)?
                .filter(|(_, expires)| expires.is_none_or(|expires| expires > now));
            let account_id = match &flow.link_account_id {
                Some(account_id) => {
                    let session = session(rows, token, now)?;
                    if session.account_id != *account_id {
                        return invalid();
                    }
                    if known.is_some_and(|known| known.account_id != *account_id) {
                        return told(
                            ErrorCode::Conflict,
                            "identity_taken",
                            "that sign-in belongs to another account",
                        );
                    }
                    let other = rows.identities(account_id)?.into_iter().any(|identity| {
                        identity.provider == flow.provider && identity.subject != proved.subject
                    });
                    if other {
                        return told(
                            ErrorCode::Conflict,
                            "provider_linked",
                            "the account already has one of these, unlink it first",
                        );
                    }
                    if let Some((_, expires_at)) = suspension {
                        return suspended_until(expires_at, now);
                    }
                    // the new session takes its place
                    rows.drop_session(&session.token_hash)?;
                    account_id.clone()
                }
                None => match known {
                    Some(known) => known.account_id,
                    None => {
                        let account_id = secret::id("a_")?;
                        rows.put_account(&account_id, now)?;
                        if let Some((reason, expires_at)) = suspension {
                            // deleting the account was no way out of it
                            self.put_suspension(rows, &account_id, &reason, expires_at)?;
                            rows.drop_suspended_identity(&identity_hash)?;
                        }
                        account_id
                    }
                },
            };
            rows.put_identity(&Identity {
                provider: flow.provider,
                subject: proved.subject,
                account_id: account_id.clone(),
                display_name: proved.display_name,
                avatar_url: proved.avatar_url,
                linked_at: now,
            })?;
            rows.drop_flow(&secret_hash)?;
            let token = secret::token(SESSION_PREFIX)?;
            let expires_at = now + self.setup.timing.session_ms;
            rows.put_session(&Session {
                token_hash: secret::hash(&token),
                account_id: account_id.clone(),
                signed_in_at: now,
                expires_at,
            })?;
            Ok(FinishSignInResponse {
                session_token: token,
                expires_in_ms: left(expires_at, now),
                account: self.account_answer(rows, &account_id)?,
            })
        })
    }

    pub fn account(&self, token: Option<&str>) -> Result<AccountResponse, Fail> {
        self.store.transact(|rows| {
            let session = session(rows, token, self.clock.now())?;
            Ok(AccountResponse {
                account: self.account_answer(rows, &session.account_id)?,
            })
        })
    }

    /// Takes a sign-in off the account and ends every other session: whoever
    /// got in with it is out. The account keeps at least one way in.
    pub fn unlink(
        &self,
        token: Option<&str>,
        request: &UnlinkRequest,
    ) -> Result<AccountResponse, Fail> {
        self.store.transact(|rows| {
            let now = self.clock.now();
            let session = session(rows, token, now)?;
            self.recent(&session, now)?;
            // or the sign-in that is let go would start a new account
            not_suspended(rows, &session.account_id, now)?;
            let identities = rows.identities(&session.account_id)?;
            let Some(identity) = identities
                .iter()
                .find(|identity| identity.provider == request.provider)
            else {
                return told(
                    ErrorCode::NotFound,
                    "identity",
                    "that sign-in is not linked",
                );
            };
            if identities.len() == 1 {
                return told(
                    ErrorCode::Conflict,
                    "last_identity",
                    "link another sign-in first",
                );
            }
            rows.drop_identity(identity.provider, &identity.subject)?;
            rows.drop_other_sessions(&session.account_id, &session.token_hash)?;
            Ok(AccountResponse {
                account: self.account_answer(rows, &session.account_id)?,
            })
        })
    }

    /// Deletes the account with everything that is only for it.
    pub fn delete_account(
        &self,
        token: Option<&str>,
        request: &DeleteAccountRequest,
    ) -> Result<Done, Fail> {
        self.store.transact(|rows| {
            let now = self.clock.now();
            let session = session(rows, token, now)?;
            self.recent(&session, now)?;
            if request.confirm != "delete my account" {
                return told(
                    ErrorCode::InvalidRequest,
                    "confirm",
                    "confirm takes `delete my account`",
                );
            }
            let own = &session.account_id;
            if let Some(suspension) = suspended(rows, own, now)? {
                for identity in rows.identities(own)? {
                    let hash = identity_hash(identity.provider, &identity.subject);
                    let (reason, expires_at) = (&suspension.reason, suspension.expires_at);
                    rows.put_suspended_identity(&hash, reason, expires_at)?;
                }
            }
            // so rooms get another host
            self.leave_everything(rows, own, "left", now)?;
            rows.drop_account(own)?;
            Ok(Done {})
        })
    }

    pub fn sign_out(&self, token: Option<&str>) -> Result<Done, Fail> {
        self.store.transact(|rows| {
            let session = session(rows, token, self.clock.now())?;
            rows.drop_session(&session.token_hash)?;
            Ok(Done {})
        })
    }
}
