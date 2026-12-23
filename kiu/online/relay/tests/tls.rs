//! Grants over TLS 1.3. The game's client is plain TCP so far, so in the tests
//! with it a bridge on this computer does the TLS.

mod common;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{eventually, sees, Raw, SOON};
use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair};
use room_conformance::room::{Connection, BROADCAST};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{
    ClientConfig, ClientConnection, RootCertStore, StreamOwned, SupportedProtocolVersion,
};
use uprising_relay::authority::{Admitted, Authority, Refusal};
use uprising_relay::protocol::{frame, read, FromRoom, ToRoom, VERSION};
use uprising_relay::room::{Limits, Room};
use uprising_relay::tls::{renewing_config, server_config, ROOM_ALPN};

const NAME: &str = "relay.test";

/// Lets in every `kiug_<player>`.
struct Open;

impl Authority for Open {
    fn admit(&self, _: &str, grant: &str) -> Result<Admitted, Refusal> {
        let player = grant.trim_start_matches("kiug_").to_owned();
        Ok(Admitted {
            room_id: "a".into(),
            room_name: "Synthetic".into(),
            nickname: player.clone(),
            player_id: player,
            turn: 1,
        })
    }

    fn left(&self, _: &str) {}

    fn sync(&self, _: Vec<String>) -> Result<Vec<String>, Refusal> {
        Ok(Vec::new())
    }
}

/// A root made now, and a listener with a certificate from it for [`NAME`].
struct Relay {
    room: Room,
    root: String,
}

fn authority() -> (String, Issuer<'static, KeyPair>) {
    let mut params = CertificateParams::new([]).unwrap();
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let key = KeyPair::generate().unwrap();
    let root = params.self_signed(&key).unwrap().pem();
    (root, Issuer::new(params, key))
}

fn relay(test: &str, limits: Limits) -> Relay {
    let (root, issuer) = authority();
    let key = KeyPair::generate().unwrap();
    let params = CertificateParams::new([NAME.to_owned()]).unwrap();
    let certificate = params.signed_by(&key, &issuer).unwrap().pem();
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("tls-{test}"));
    std::fs::create_dir_all(&folder).unwrap();
    let (certificate_file, key_file) = (folder.join("certificate.pem"), folder.join("key.pem"));
    std::fs::write(&certificate_file, certificate).unwrap();
    std::fs::write(&key_file, key.serialize_pem()).unwrap();
    let tls = server_config(&certificate_file, &key_file, ROOM_ALPN).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    // with TLS it may listen anywhere, here it is still only this computer
    let any = "127.0.0.1:0".parse().unwrap();
    let room = Room::serve(any, Arc::new(Open), limits, Some(tls)).unwrap();
    Relay { room, root }
}

fn client(root: &str, versions: &[&'static SupportedProtocolVersion], alpn: &str) -> ClientConfig {
    let mut roots = RootCertStore::empty();
    roots
        .add(CertificateDer::from_pem_slice(root.as_bytes()).unwrap())
        .unwrap();
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(versions)
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    if !alpn.is_empty() {
        config.alpn_protocols = vec![alpn.into()];
    }
    config
}

type Stream = StreamOwned<ClientConnection, TcpStream>;

fn connect(relay: &Relay, config: ClientConfig, name: &'static str) -> Result<Stream, String> {
    let mut stream = TcpStream::connect(relay.room.address()).unwrap();
    stream.set_read_timeout(Some(SOON)).unwrap();
    let name = ServerName::try_from(name).unwrap();
    let mut connection = ClientConnection::new(Arc::new(config), name).unwrap();
    while connection.is_handshaking() {
        connection
            .complete_io(&mut stream)
            .map_err(|error| error.to_string())?;
    }
    Ok(StreamOwned::new(connection, stream))
}

fn good(relay: &Relay) -> ClientConfig {
    client(&relay.root, &[&rustls::version::TLS13], ROOM_ALPN)
}

/// Where the game's client can connect without TLS to get to the relay with it.
fn bridge(relay: &Relay) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let (config, target) = (Arc::new(good(relay)), relay.room.address());
    std::thread::spawn(move || {
        for near in listener.incoming() {
            let near = near.unwrap();
            let mut far = TcpStream::connect(target).unwrap();
            let name = ServerName::try_from(NAME).unwrap();
            let mut tls = ClientConnection::new(config.clone(), name).unwrap();
            std::thread::spawn(move || {
                while tls.is_handshaking() {
                    tls.complete_io(&mut far).unwrap();
                }
                far.set_nonblocking(true).unwrap();
                near.set_nonblocking(true).unwrap();
                pump(tls, near, far);
            });
        }
    });
    address
}

/// Carries bytes both ways until either side ends.
fn pump(mut tls: ClientConnection, mut near: TcpStream, mut far: TcpStream) {
    let waits = |error: &std::io::Error| error.kind() == std::io::ErrorKind::WouldBlock;
    let (mut buffer, mut to_near) = (vec![0; 16 * 1024], Vec::new());
    loop {
        let mut idle = true;
        if !tls.wants_write() {
            match near.read(&mut buffer) {
                Ok(0) => return,
                Ok(count) => {
                    tls.writer().write_all(&buffer[..count]).unwrap();
                    idle = false;
                }
                Err(error) if waits(&error) => {}
                Err(_) => return,
            }
        }
        while tls.wants_write() {
            match tls.write_tls(&mut far) {
                Ok(_) => idle = false,
                Err(error) if waits(&error) => break,
                Err(_) => return,
            }
        }
        if to_near.is_empty() {
            match tls.read_tls(&mut far) {
                Ok(0) => return,
                Ok(_) => idle = false,
                Err(error) if waits(&error) => {}
                Err(_) => return,
            }
            if tls.process_new_packets().is_err() {
                return;
            }
            while let Ok(count @ 1..) = tls.reader().read(&mut buffer) {
                to_near.extend_from_slice(&buffer[..count]);
            }
        }
        match near.write(&to_near) {
            Ok(count) => drop(to_near.drain(..count)),
            Err(error) if waits(&error) => {}
            Err(_) => return,
        }
        if idle {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

#[test]
fn the_games_client_plays_through_tls() {
    // this is about TLS, and 4 MB at once is far over what a member may send
    let limits = Limits {
        member_bytes_per_second: u64::MAX,
        room_bytes_per_second: u64::MAX,
        ..Limits::default()
    };
    let relay = relay("plays", limits);
    let address = bridge(&relay);
    let pit = Connection::join(&address, "Pit", "kiug_Pit").unwrap();
    let viridi = Connection::join(&address, "Viridi", "kiug_Viridi").unwrap();
    sees(&pit, &["Pit", "Viridi"]);
    // both ways at once, with frames of more than one TLS record between them
    let links = [pit.link(), viridi.link()];
    let packet = |from: usize, at: usize| vec![(from * 100 + at) as u8; 1 + at * 397 % 40_000];
    for at in 0..200 {
        links[0].send(viridi.mac(), packet(0, at));
        links[1].send(BROADCAST, packet(1, at));
    }
    let mut got = [Vec::new(), Vec::new()];
    eventually("every packet", || {
        for (link, got) in links.iter().zip(&mut got) {
            got.extend(link.receive().into_iter().map(|(_, body)| body));
        }
        got.iter().all(|got| got.len() >= 200)
    });
    for (at, got) in got.iter().enumerate() {
        let sent: Vec<_> = (0..200)
            .map(|packet_at| packet(1 - at, packet_at))
            .collect();
        assert!(*got == sent, "in order and whole");
    }
    drop(viridi);
    sees(&pit, &["Pit"]);
}

#[test]
fn speaks_tls_13_and_the_room_protocol() {
    let relay = relay("speaks", Limits::default());
    let mut stream = connect(&relay, good(&relay), NAME).unwrap();
    assert_eq!(
        stream.conn.protocol_version(),
        Some(rustls::ProtocolVersion::TLSv1_3)
    );
    assert_eq!(stream.conn.alpn_protocol(), Some(ROOM_ALPN.as_bytes()));
    let hello = ToRoom::Hello {
        version: VERSION,
        nickname: "Pit".into(),
        password: "not a grant".into(),
    };
    stream.write_all(&frame(&hello).unwrap()).unwrap();
    assert!(matches!(read(&mut stream).unwrap(), FromRoom::Refused(_)));
    // an orderly end, close_notify and all
    assert_eq!(stream.read(&mut [0; 16]).unwrap(), 0);
}

#[test]
fn a_certificate_has_to_be_for_the_name_and_from_a_trusted_root() {
    let relay = relay("certificate", Limits::default());
    let wrong_name = connect(&relay, good(&relay), "other.test").err().unwrap();
    assert!(wrong_name.contains("not valid for name"), "{wrong_name}");
    let stranger = client(&authority().0, &[&rustls::version::TLS13], ROOM_ALPN);
    let untrusted = connect(&relay, stranger, NAME).err().unwrap();
    assert!(
        untrusted.contains("UnknownIssuer") || untrusted.contains("BadSignature"),
        "{untrusted}"
    );
    connect(&relay, good(&relay), NAME).unwrap();
}

#[test]
fn an_older_tls_or_another_protocol_is_refused() {
    let relay = relay("older", Limits::default());
    let old = client(&relay.root, &[&rustls::version::TLS12], ROOM_ALPN);
    let refused = connect(&relay, old, NAME).err().unwrap();
    assert!(refused.contains("ProtocolVersion"), "{refused}");
    let web = client(&relay.root, &[&rustls::version::TLS13], "http/1.1");
    let refused = connect(&relay, web, NAME).err().unwrap();
    assert!(refused.contains("NoApplicationProtocol"), "{refused}");
}

#[test]
fn plain_tcp_gets_nowhere_on_a_tls_port() {
    let relay = relay("plain", Limits::default());
    let address = relay.room.address().to_string();
    let refused = Connection::join(&address, "Pit", "kiug_Pit").err().unwrap();
    assert!(
        !refused.contains("turned you away"),
        "it never read the grant: {refused}"
    );
    let mut raw = Raw::connect(&address);
    raw.hello(VERSION, "Pit", "kiug_Pit");
    raw.closed_within(SOON);
    assert!(relay.room.members().is_empty());
}

#[test]
fn a_handshake_that_never_ends_is_dropped_and_holds_nobody_up() {
    let limits = Limits {
        hello_timeout: Duration::from_secs(2),
        ..Limits::default()
    };
    let relay = relay("slow", limits);
    let start = Instant::now();
    let mut silent = Raw::connect(&relay.room.address().to_string());
    // done with the handshake, but no Hello
    let mut mute = connect(&relay, good(&relay), NAME).unwrap();
    let pit = Connection::join(&bridge(&relay), "Pit", "kiug_Pit").unwrap();
    assert!(start.elapsed() < Duration::from_secs(2));
    silent.closed_within(SOON);
    assert!(!matches!(mute.read(&mut [0; 16]), Ok(1..)));
    assert!(start.elapsed() < SOON);
    assert!(pit.open());
}

#[test]
fn a_new_certificate_is_used_and_costs_nobody_their_place() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("renewed");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let files = [folder.join("certificate.pem"), folder.join("key.pem")];
    let write = |issuer: &Issuer<'static, KeyPair>, both: bool| {
        let key = KeyPair::generate().unwrap();
        let params = CertificateParams::new([NAME.to_owned()]).unwrap();
        let certificate = params.signed_by(&key, issuer).unwrap();
        std::fs::write(&files[0], certificate.pem()).unwrap();
        if both {
            std::fs::write(&files[1], key.serialize_pem()).unwrap();
        }
    };
    let (old_root, old) = authority();
    let (new_root, new) = authority();
    write(&old, true);
    let tls = renewing_config(&files[0], &files[1], ROOM_ALPN, Duration::ZERO).unwrap();
    let any = "127.0.0.1:0".parse().unwrap();
    let room = Room::serve(any, Arc::new(Open), Limits::default(), Some(tls)).unwrap();
    let relay = Relay {
        room,
        root: old_root.clone(),
    };
    let trusts = |root: &str| {
        let config = client(root, &[&rustls::version::TLS13], ROOM_ALPN);
        connect(&relay, config, NAME)
    };
    let mut there = trusts(&old_root).unwrap();
    let hello = ToRoom::Hello {
        version: VERSION,
        nickname: "there".into(),
        password: "kiug_there".into(),
    };
    there.write_all(&frame(&hello).unwrap()).unwrap();
    assert!(matches!(
        read(&mut there).unwrap(),
        FromRoom::Welcome { .. }
    ));
    // a certificate without its key yet, or files gone: the old one goes on
    write(&new, false);
    trusts(&old_root).unwrap();
    std::fs::remove_file(&files[1]).unwrap();
    trusts(&old_root).unwrap();
    write(&new, true);
    trusts(&new_root).unwrap();
    assert!(trusts(&old_root).is_err());
    assert_eq!(relay.room.members().len(), 1);
    assert!(matches!(read(&mut there).unwrap(), FromRoom::Members(_)));
}
