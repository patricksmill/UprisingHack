//! The built relay as its own process, with the game's client on the other end.

mod common;

use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use common::{eventually, sees};
use room_conformance::room::Connection;

struct Relay(Child);

impl Drop for Relay {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn config(name: &str, text: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::write(&path, text).unwrap();
    path
}

fn relay() -> Command {
    Command::new(env!("CARGO_BIN_EXE_uprising-relay"))
}

#[test]
fn serves_the_example_rooms_and_logs_no_secrets() {
    // the example, on free ports so a relay that's already running is no trouble
    let example = include_str!("../../config/example.toml")
        .replace("port = 24901", "port = 0")
        .replace("port = 24902", "port = 0");
    let path = config("two-rooms.toml", &example);
    let mut child = relay()
        .arg("--config")
        .arg(&path)
        .env("RUST_LOG", "trace")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut stderr = child.stderr.take().unwrap();
    let relay = Relay(child);
    let mut addresses = Vec::new();
    loop {
        let line = lines.next().expect("the relay ended early").unwrap();
        if line == "ready" {
            break;
        }
        addresses.push(line.rsplit(' ').next().unwrap().to_owned());
    }
    let [a, b] = &addresses[..] else {
        panic!("expected two rooms, got {addresses:?}")
    };

    let wrong = Connection::join(a, "NICKMARK", "WRONGMARK").err().unwrap();
    assert!(wrong.ends_with("the password is wrong"));
    let [a1, a2] = ["NICKMARK-1", "NICKMARK-2"]
        .map(|name| Connection::join(a, name, "synthetic-room-a").unwrap());
    let b1 = Connection::join(b, "NICKMARK-1", "synthetic-room-b").unwrap();
    assert_eq!(
        (a1.room(), b1.room()),
        ("Synthetic Room A", "Synthetic Room B")
    );
    let (from, to, other) = (a1.link(), a2.link(), b1.link());
    from.send(a2.mac(), b"BODYMARK".to_vec());
    eventually("the packet", || {
        to.receive() == [(a1.mac(), b"BODYMARK".to_vec())]
    });
    assert!(other.receive().is_empty());
    drop(a2);
    sees(&a1, &["NICKMARK-1"]);
    sees(&b1, &["NICKMARK-1"]);

    drop(relay);
    let mut log = String::new();
    stderr.read_to_string(&mut log).unwrap();
    assert!(log.contains("member 2 left"), "{log}");
    for secret in ["synthetic-room", "WRONGMARK", "BODYMARK", "NICKMARK"] {
        assert!(!log.contains(secret), "{secret} is in the log:\n{log}");
    }
}

#[test]
fn a_bad_config_fails_without_quoting_it() {
    let text = "[[room]]\nname = \"a\"\nport = 0\npassword = 90210\n";
    let path = config("bad.toml", text);
    let output = relay().arg("--config").arg(path).output().unwrap();
    assert!(!output.status.success());
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("line 4"), "{error}");
    assert!(!error.contains("90210"), "{error}");
}

#[test]
fn check_opens_nothing() {
    let path = config("check.toml", include_str!("../../config/example.toml"));
    let output = relay()
        .arg("--check")
        .arg("--config")
        .arg(path)
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim(),
        "2 rooms, config ok"
    );
}
