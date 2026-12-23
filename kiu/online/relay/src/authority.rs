//! Who says which grants are good: the room service, asked over HTTP.
//!
//! These calls are between the relay and its own service, not part of the
//! contract with the client.

use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

pub const ADMIT: &str = "/relay/v1/admit";
pub const LEFT: &str = "/relay/v1/left";
pub const SYNC: &str = "/relay/v1/sync";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdmitRequest {
    /// the relay's name for the connection
    pub connection: String,
    pub grant: String,
}

/// The seat a grant was for. The grant is used up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Admitted {
    pub room_id: String,
    pub room_name: String,
    pub player_id: String,
    pub nickname: String,
    /// goes up with each connection of the seat, the highest is the real one
    pub turn: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeftRequest {
    pub connection: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncRequest {
    /// everyone connected right now
    pub connections: Vec<String>,
}

#[derive(Serialize, Deserialize)]
pub struct SyncResponse {
    /// those of them that have no seat any more
    pub close: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// unknown, used, expired: not told apart
    Invalid,
    /// the service didn't answer
    Unavailable,
}

pub trait Authority: Send + Sync {
    fn admit(&self, connection: &str, grant: &str) -> Result<Admitted, Refusal>;
    /// A connection ended. Best effort, the next sync says the same.
    fn left(&self, connection: &str);
    fn sync(&self, connections: Vec<String>) -> Result<Vec<String>, Refusal>;
}

/// The service at a URL.
pub struct Service {
    url: String,
    key: String,
    agent: ureq::Agent,
}

impl Service {
    /// `roots`: PEM of the only certificates to trust, the usual ones if none.
    pub fn new(url: &str, key: &str, roots: Option<&str>) -> Result<Service, String> {
        let mut tls = ureq::tls::TlsConfig::builder();
        if let Some(roots) = roots {
            let roots = ureq::tls::parse_pem(roots.as_bytes())
                .filter_map(|item| match item {
                    Ok(ureq::tls::PemItem::Certificate(root)) => Some(Ok(root)),
                    Ok(_) => None,
                    Err(error) => Some(Err(error.to_string())),
                })
                .collect::<Result<Vec<_>, _>>()?;
            tls = tls.root_certs(ureq::tls::RootCerts::from(roots));
        }
        // under the 5 s a joining client waits
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(3)))
            .http_status_as_error(false)
            .max_redirects(0)
            .proxy(None)
            .tls_config(tls.build())
            .build();
        Ok(Service {
            url: url.trim_end_matches('/').to_owned(),
            key: format!("Bearer {}", key.trim()),
            agent: config.into(),
        })
    }

    fn call<T: DeserializeOwned>(&self, path: &str, body: &impl Serialize) -> Result<T, Refusal> {
        let answer = self
            .agent
            .post(format!("{}{path}", self.url))
            .header("Authorization", &self.key)
            .send_json(body);
        let mut answer = answer.map_err(|error| {
            log::debug!("the service did not answer, {error}");
            Refusal::Unavailable
        })?;
        match answer.status().as_u16() {
            200 => answer
                .body_mut()
                .read_json()
                .map_err(|_| Refusal::Unavailable),
            403 => Err(Refusal::Invalid),
            status => {
                log::warn!("the service answered {status}");
                Err(Refusal::Unavailable)
            }
        }
    }
}

impl Authority for Service {
    fn admit(&self, connection: &str, grant: &str) -> Result<Admitted, Refusal> {
        let (connection, grant) = (connection.to_owned(), grant.to_owned());
        self.call(ADMIT, &AdmitRequest { connection, grant })
    }

    fn left(&self, connection: &str) {
        let connection = connection.to_owned();
        let _: Result<serde::de::IgnoredAny, _> = self.call(LEFT, &LeftRequest { connection });
    }

    fn sync(&self, connections: Vec<String>) -> Result<Vec<String>, Refusal> {
        let answer: SyncResponse = self.call(SYNC, &SyncRequest { connections })?;
        Ok(answer.close)
    }
}
