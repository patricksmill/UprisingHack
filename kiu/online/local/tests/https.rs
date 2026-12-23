//! The service over HTTPS and the relay over TLS, with a root made for the
//! test. This is how it has to run beyond one computer.

mod common;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use common::{configure, free_ports};
use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{
    ClientConfig, ClientConnection, RootCertStore, StreamOwned, SupportedProtocolVersion,
};
use uprising_contract::{ProviderName, Transport, Visibility};
use uprising_local::client::{agent, Client};
use uprising_relay::protocol::{frame, read, FromRoom, ToRoom, VERSION};

/// A root, and a certificate from it for `localhost` with its key.
fn certificates() -> (String, String, String) {
    let mut params = CertificateParams::new([]).unwrap();
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let root_key = KeyPair::generate().unwrap();
    let root = params.self_signed(&root_key).unwrap().pem();
    let key = KeyPair::generate().unwrap();
    let certificate = CertificateParams::new(["localhost".to_owned()])
        .unwrap()
        .signed_by(&key, &Issuer::new(params, root_key))
        .unwrap();
    (root, certificate.pem(), key.serialize_pem())
}

struct World {
    _running: uprising_local::Running,
    root: String,
    port: u16,
}

/// `relay_root`: the only root the relay is to trust the service by.
fn world(test: &str, relay_root: Option<&str>) -> World {
    let ports = free_ports();
    let (root, certificate, key) = certificates();
    let tls = "certificate_file = \"certificate.pem\"\nkey_file = \"key.pem\"\n";
    let folder: PathBuf = configure(test, ports, |name, text| {
        let http = format!("http://127.0.0.1:{}", ports[0]);
        let https = format!("https://localhost:{}", ports[0]);
        assert!(name.ends_with(".txt") || text.contains(&http));
        let text = text.replace(&http, &https);
        match name {
            "service-local.toml" => {
                text.replace(
                    "# server_name = \"relay.example\"",
                    "server_name = \"localhost\"",
                ) + &format!("\n[tls]\n{tls}")
            }
            "relay-service.toml" => text.replace(
                "[status]",
                &format!("ca_file = \"root.pem\"\n\n[service.tls]\n{tls}\n[status]"),
            ),
            _ => text,
        }
    });
    for (name, text) in [
        ("root.pem", relay_root.unwrap_or(&root)),
        ("certificate.pem", &certificate),
        ("key.pem", &key),
    ] {
        std::fs::write(folder.join(name), text).unwrap();
    }
    let running = uprising_local::open(&folder, ports[1]).unwrap();
    // read once at the start; no key stays behind
    std::fs::remove_file(folder.join("key.pem")).unwrap();
    World {
        _running: running,
        root,
        port: ports[0],
    }
}

fn trusting(root: &str) -> ureq::Agent {
    let root = ureq::tls::Certificate::from_pem(root.as_bytes()).unwrap();
    let roots = ureq::tls::RootCerts::new_with_certs(&[root]);
    agent(ureq::tls::TlsConfig::builder().root_certs(roots).build())
}

fn connect(
    port: u16,
    root: &str,
    version: &'static SupportedProtocolVersion,
    alpn: &str,
) -> Result<StreamOwned<ClientConnection, TcpStream>, String> {
    let mut roots = RootCertStore::empty();
    let root = CertificateDer::from_pem_slice(root.as_bytes()).unwrap();
    roots.add(root).unwrap();
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[version])
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    config.alpn_protocols = vec![alpn.into()];
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let name = ServerName::try_from("localhost").unwrap();
    let mut connection = ClientConnection::new(Arc::new(config), name).unwrap();
    while connection.is_handshaking() {
        connection
            .complete_io(&mut stream)
            .map_err(|error| error.to_string())?;
    }
    Ok(StreamOwned::new(connection, stream))
}

fn client(world: &World) -> Client {
    let url = format!("https://localhost:{}", world.port);
    Client::with(&url, trusting(&world.root))
}

#[test]
fn a_room_over_https_and_tls_from_sign_in_to_welcome() {
    let world = world("https", None);
    let client = client(&world);
    let session = client.sign_in(ProviderName::Discord, "0").session_token;
    let host = client.create(&session, Visibility::Invite).seat;
    let admission = client.grant("join", &host).unwrap();
    let relay = admission.grant.relay;
    assert_eq!(relay.transport, Transport::Tls);
    assert_eq!(relay.server_name.as_deref(), Some("localhost"));
    let version = &rustls::version::TLS13;
    let mut stream = connect(relay.port, &world.root, version, "uprising-room/1").unwrap();
    let hello = ToRoom::Hello {
        version: VERSION,
        nickname: admission.grant.nickname,
        password: admission.grant.grant,
    };
    stream.write_all(&frame(&hello).unwrap()).unwrap();
    let welcome = read(&mut stream).unwrap();
    assert!(matches!(welcome, FromRoom::Welcome { name, .. } if name == "Synthetic Skyworld"));
}

#[test]
fn a_relay_that_does_not_trust_the_service_lets_nobody_in() {
    let stranger = certificates().0;
    let world = world("https-relay", Some(&stranger));
    let client = client(&world);
    let session = client.sign_in(ProviderName::Discord, "0").session_token;
    // more than the second in which it would have reported
    std::thread::sleep(Duration::from_millis(1500));
    let refused = client.try_create(&session, Visibility::Invite).err();
    assert_eq!(refused.unwrap().reason, "relay_offline");
}

#[test]
fn https_takes_no_shortcuts() {
    let world = world("https-strict", None);
    let get = |agent: ureq::Agent, host: &str| {
        let url = format!("{host}:{}/v1/rooms", world.port);
        let answer = agent.get(url).call();
        answer
            .map(|answer| answer.status().as_u16())
            .map_err(|error| error.to_string())
    };
    assert_eq!(get(trusting(&world.root), "https://localhost"), Ok(401));
    let wrong_name = get(trusting(&world.root), "https://127.0.0.1").unwrap_err();
    assert!(wrong_name.contains("not valid for name"), "{wrong_name}");
    let untrusted = get(trusting(&certificates().0), "https://localhost").unwrap_err();
    assert!(untrusted.contains("certificate"), "{untrusted}");
    get(agent(Default::default()), "https://localhost").unwrap_err();
    get(agent(Default::default()), "http://localhost").unwrap_err();

    let old = connect(world.port, &world.root, &rustls::version::TLS12, "http/1.1");
    let old = old.err().unwrap();
    assert!(old.contains("ProtocolVersion"), "{old}");
    // plain HTTP on the port gets no HTTP back
    let mut plain = TcpStream::connect(("127.0.0.1", world.port)).unwrap();
    plain
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    plain
        .write_all(b"GET /v1/rooms HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .unwrap();
    let mut answer = Vec::new();
    let _ = plain.read_to_end(&mut answer);
    assert!(!answer.starts_with(b"HTTP"), "{answer:?}");
}
