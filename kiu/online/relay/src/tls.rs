//! TLS 1.3 around the room protocol, and what the room service needs for HTTPS.

use std::io::{Error, ErrorKind, Read, Result, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::{ServerConfig, ServerConnection};

use crate::room::lock;

/// The ALPN protocol of the room protocol inside TLS.
pub const ROOM_ALPN: &str = "uprising-room/1";

/// Loads a certificate chain and its key, both PEM. TLS 1.3 only.
pub fn server_config(
    certificates: &Path,
    key: &Path,
    alpn: &str,
) -> std::result::Result<Arc<ServerConfig>, String> {
    let chain = CertificateDer::pem_file_iter(certificates)
        .and_then(|chain| chain.collect::<std::result::Result<Vec<_>, _>>())
        .map_err(|error| format!("could not read {}, {error}", certificates.display()))?;
    // the error isn't shown, it is about a private key
    let key = PrivateKeyDer::from_pem_file(key)
        .map_err(|_| format!("could not read a private key from {}", key.display()))?;
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut config = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|error| error.to_string())?
        .with_no_client_auth()
        .with_single_cert(chain, key)
        .map_err(|error| format!("the certificate and key don't work, {error}"))?;
    config.alpn_protocols = vec![alpn.as_bytes().to_vec()];
    Ok(Arc::new(config))
}

/// The server's end of one connection. One thread reads and another writes, and
/// neither holds the other up for longer than a cipher takes.
pub(crate) struct Tls {
    state: Mutex<State>,
    /// held while writing, so records go out in the order they were made; always
    /// taken before `state`
    order: Mutex<()>,
}

struct State {
    connection: ServerConnection,
    /// came in and is not yet decrypted
    raw: Vec<u8>,
}

impl Tls {
    pub fn new(config: Arc<ServerConfig>) -> Result<Tls> {
        let connection = ServerConnection::new(config).map_err(Error::other)?;
        Ok(Tls {
            state: Mutex::new(State {
                connection,
                raw: Vec::new(),
            }),
            order: Mutex::new(()),
        })
    }

    /// Reads what was sent, thru `receive` for more of what came in.
    pub fn read(
        &self,
        buffer: &mut [u8],
        output: &mut impl Write,
        mut receive: impl FnMut(&mut [u8]) -> Result<usize>,
    ) -> Result<usize> {
        let mut incoming = [0; 16 * 1024];
        loop {
            let (failed, reply) = {
                let mut state = lock(&self.state);
                let State { connection, raw } = &mut *state;
                match connection.reader().read(buffer) {
                    Err(error) if error.kind() == ErrorKind::WouldBlock => {}
                    result => return result,
                }
                let mut rest = &raw[..];
                if !rest.is_empty() {
                    connection.read_tls(&mut rest)?;
                }
                let left = rest.len();
                raw.drain(..raw.len() - left);
                let failed = connection.process_new_packets().err();
                (failed, connection.wants_write())
            };
            if reply {
                self.flush(output)?;
            }
            if let Some(error) = failed {
                return Err(Error::new(ErrorKind::InvalidData, error));
            }
            let more = {
                let mut state = lock(&self.state);
                let readable = !state.raw.is_empty()
                    || state
                        .connection
                        .process_new_packets()
                        .is_ok_and(|now| now.plaintext_bytes_to_read() > 0);
                !readable
            };
            if more {
                let count = receive(&mut incoming)?;
                if count == 0 {
                    return Ok(0);
                }
                lock(&self.state).raw.extend_from_slice(&incoming[..count]);
            }
        }
    }

    pub fn write_all(&self, bytes: &[u8], output: &mut impl Write) -> Result<()> {
        // in pieces: rustls takes only so much before it wants it written
        for piece in bytes.chunks(16 * 1024) {
            let _order = lock(&self.order);
            lock(&self.state).connection.writer().write_all(piece)?;
            self.write_out(output)?;
        }
        Ok(())
    }

    /// Says that nothing more comes.
    pub fn finish(&self, output: &mut impl Write) -> Result<()> {
        let _order = lock(&self.order);
        lock(&self.state).connection.send_close_notify();
        self.write_out(output)
    }

    fn flush(&self, output: &mut impl Write) -> Result<()> {
        let _order = lock(&self.order);
        self.write_out(output)
    }

    /// With `order` held.
    fn write_out(&self, output: &mut impl Write) -> Result<()> {
        let mut records = Vec::new();
        {
            let mut state = lock(&self.state);
            while state.connection.wants_write() {
                state.connection.write_tls(&mut records)?;
            }
        }
        output.write_all(&records)
    }
}
