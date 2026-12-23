//! TLS for the game's own client, which has none yet: it connects to this
//! computer, and from there it goes on as the contract says.

use std::io::Result;
use std::net::SocketAddr;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{ClientConfig, RootCertStore};
use tokio::io::{copy_bidirectional, AsyncRead, AsyncWrite};
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::Runtime;
use tokio_rustls::TlsConnector;
use uprising_contract::Endpoint;

fn runtime() -> &'static Runtime {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| Runtime::new().unwrap())
}

async fn join(mut near: TcpStream, mut far: impl AsyncRead + AsyncWrite + Unpin) {
    let _ = copy_bidirectional(&mut near, &mut far).await;
}

async fn reach(address: &str) -> Result<TcpStream> {
    let far = tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(address)).await??;
    far.set_nodelay(true)?;
    Ok(far)
}

/// An address on this computer for one connection to the relay, over TLS 1.3 with
/// `root` as the only root to trust.
pub fn to_relay(relay: &Endpoint, root: &str) -> SocketAddr {
    let mut roots = RootCertStore::empty();
    for root in CertificateDer::pem_slice_iter(root.as_bytes()) {
        roots.add(root.unwrap()).unwrap();
    }
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    config.alpn_protocols = vec![b"uprising-room/1".to_vec()];
    let name = relay.server_name.clone().unwrap();
    let name = ServerName::try_from(name).unwrap();
    let target = format!("{}:{}", relay.host, relay.port);
    let tls = TlsConnector::from(Arc::new(config));
    runtime().block_on(async move {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (near, _) = listener.accept().await?;
            near.set_nodelay(true)?;
            let far = tls.connect(name, reach(&target).await?).await?;
            join(near, far).await;
            Ok::<_, std::io::Error>(())
        });
        address
    })
}

/// Everything that connects to `port` here ends up at `target`.
pub fn forward(port: u16, target: String) -> Result<()> {
    let listener = runtime().block_on(TcpListener::bind(("127.0.0.1", port)))?;
    runtime().spawn(async move {
        while let Ok((near, _)) = listener.accept().await {
            let target = target.clone();
            tokio::spawn(async move {
                if let Ok(far) = reach(&target).await {
                    join(near, far).await;
                }
            });
        }
    });
    Ok(())
}
