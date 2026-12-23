//! Everything started on free ports, from the checked-in configs.
#![allow(dead_code)] // no program uses all of it

use std::io::{BufRead, BufReader, Read};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use uprising_local::client::Client;
use uprising_local::walkthrough::eventually;
use uprising_local::Running;

const CONFIG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../config");

pub struct World {
    pub running: Option<Running>,
    pub client: Client,
    pub url: String,
    pub folder: PathBuf,
}

pub fn free_ports<const N: usize>() -> [u16; N] {
    // all held at once, or two could be the same
    let held = [(); N].map(|()| TcpListener::bind("127.0.0.1:0").unwrap());
    held.map(|listener| listener.local_addr().unwrap().port())
}

/// The configs with `change` applied, in a new folder of their own.
pub fn configure(test: &str, ports: [u16; 3], change: impl Fn(&str, String) -> String) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = std::fs::remove_dir_all(&root);
    let folder = root.join("config");
    std::fs::create_dir_all(&folder).unwrap();
    for name in [
        "service-local.toml",
        "relay-service.toml",
        "synthetic-discord-secret.txt",
    ] {
        let mut text = std::fs::read_to_string(Path::new(CONFIG).join(name)).unwrap();
        for (standard, port) in ["24910", "24911", "24903"].iter().zip(ports) {
            text = text.replace(standard, &port.to_string());
        }
        for status in ["24920", "24921"] {
            text = text.replace(status, "0");
        }
        std::fs::write(folder.join(name), change(name, text)).unwrap();
    }
    folder
}

/// The built program as its own process, with everything it prints.
pub struct Program {
    child: Child,
    printed: Arc<Mutex<String>>,
    readers: Vec<JoinHandle<()>>,
}

impl Program {
    pub fn start(folder: &Path, sign_in_port: u16) -> Program {
        let mut child = Command::new(env!("CARGO_BIN_EXE_uprising-local"))
            .arg("--config-folder")
            .arg(folder)
            .args(["--sign-in-port", &sign_in_port.to_string()])
            .env("RUST_LOG", "trace,ureq=trace,ureq_proto::util=trace")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let printed = Arc::new(Mutex::new(String::new()));
        let pipes: [Box<dyn Read + Send>; 2] = [
            Box::new(child.stdout.take().unwrap()),
            Box::new(child.stderr.take().unwrap()),
        ];
        let readers = pipes.map(|pipe| {
            let printed = printed.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(pipe).lines() {
                    *printed.lock().unwrap() += &(line.unwrap() + "\n");
                }
            })
        });
        let program = Program {
            child,
            printed,
            readers: readers.into(),
        };
        program.prints("\nready\n");
        program
    }

    /// Waits for it to print this.
    pub fn prints(&self, text: &str) {
        eventually(text, || self.printed.lock().unwrap().contains(text));
    }

    /// Ends it. All it printed.
    pub fn stop(mut self) -> String {
        self.child.kill().unwrap();
        for reader in self.readers.drain(..) {
            reader.join().unwrap();
        }
        std::mem::take(&mut self.printed.lock().unwrap())
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl World {
    /// With the built program instead of all of it in this one.
    pub fn program(test: &str) -> (World, Program) {
        let ports = free_ports();
        let folder = configure(test, ports, |_, text| text);
        let program = Program::start(&folder, ports[1]);
        let url = format!("http://127.0.0.1:{}", ports[0]);
        let world = World {
            running: None,
            client: Client::new(&url),
            url,
            folder,
        };
        (world, program)
    }

    pub fn new(test: &str) -> World {
        World::with(test, |_, text| text)
    }

    pub fn with(test: &str, change: impl Fn(&str, String) -> String) -> World {
        let ports = free_ports();
        let folder = configure(test, ports, change);
        let url = format!("http://127.0.0.1:{}", ports[0]);
        World {
            running: Some(uprising_local::open(&folder, ports[1]).unwrap()),
            client: Client::new(&url),
            url,
            folder,
        }
    }

    pub fn providers(&self) -> &uprising_test_providers::Running {
        &self.running.as_ref().unwrap().providers
    }

    pub fn data(&self) -> PathBuf {
        self.folder.join("../data")
    }

    /// Starts only the service again, after its place in `running` was taken.
    pub fn restart(&self) -> uprising_service::program::Running {
        let path = self.folder.join("service-local.toml");
        let config = uprising_service::config::parse(&std::fs::read_to_string(&path).unwrap());
        uprising_service::program::open(&path, config.unwrap()).unwrap()
    }
}
