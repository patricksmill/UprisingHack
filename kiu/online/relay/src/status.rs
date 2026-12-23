//! How a program is doing, for its operator: `/health` and `/metrics` over
//! plain HTTP on an address of their own. Nothing in it is about a person.

use std::io::{ErrorKind, Read, Result, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{Builder, JoinHandle};
use std::time::{Duration, Instant};

use serde::Deserialize;

const POLL: Duration = Duration::from_millis(50);
/// for one question and its answer
const PATIENCE: Duration = Duration::from_secs(2);

/// Where to say it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatusConfig {
    pub listen: SocketAddr,
    /// has to be set for an address others can reach
    #[serde(default)]
    pub not_private: bool,
}

impl StatusConfig {
    pub fn check(&self) -> std::result::Result<(), String> {
        if self.listen.ip().is_loopback() || self.not_private {
            return Ok(());
        }
        Err(format!(
            "status: {} is not loopback. It is for the operator only, set not_private = true if \
             nobody else gets there",
            self.listen
        ))
    }
}

/// What there is to say. Asked anew each time.
pub trait Report: Send + 'static {
    /// whether it works, and a line on what does
    fn health(&self) -> (bool, String);
    fn metrics(&self) -> Metrics;
}

/// Numbers in the text format of Prometheus.
#[derive(Default)]
pub struct Metrics(String);

impl Metrics {
    /// `kind` is `counter` or `gauge`.
    pub fn family(
        &mut self,
        name: &str,
        kind: &str,
        help: &str,
        label: &str,
        values: impl IntoIterator<Item = (String, f64)>,
    ) {
        self.0 += &format!("# HELP {name} {help}\n# TYPE {name} {kind}\n");
        for (of, value) in values {
            self.0 += &format!("{name}{{{label}=\"{of}\"}} {value}\n");
        }
    }

    pub fn one(&mut self, name: &str, kind: &str, help: &str, value: f64) {
        self.0 += &format!("# HELP {name} {help}\n# TYPE {name} {kind}\n{name} {value}\n");
    }
}

/// Answers until dropped.
pub struct Status {
    pub address: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Status {
    pub fn open(address: SocketAddr, report: impl Report) -> Result<Status> {
        let listener = TcpListener::bind(address)?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let thread = Builder::new().name("status".into()).spawn(move || {
            while !stopped.load(Ordering::Relaxed) {
                match listener.accept() {
                    // one after the other, only the operator asks
                    Ok((stream, _)) => drop(answer(stream, &report)),
                    Err(_) => std::thread::sleep(POLL),
                }
            }
        })?;
        Ok(Status {
            address,
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for Status {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn answer(mut stream: TcpStream, report: &impl Report) -> Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    let end = Instant::now() + PATIENCE;
    let mut request = Vec::new();
    let mut part = [0; 1024];
    while !request.windows(4).any(|it| it == b"\r\n\r\n") {
        let count = stream.read(&mut part)?;
        if count == 0 || request.len() > 8 * 1024 || Instant::now() > end {
            return Err(ErrorKind::InvalidData.into());
        }
        request.extend_from_slice(&part[..count]);
    }
    let line = request.split(|byte| *byte == b'\r').next();
    let (status, body) = match line.unwrap_or_default() {
        line if line.starts_with(b"GET /health ") => {
            let (works, text) = report.health();
            (
                if works { "200 OK" } else { "503 Not Working" },
                text + "\n",
            )
        }
        line if line.starts_with(b"GET /metrics ") => ("200 OK", report.metrics().0),
        _ => ("404 Not Found", "/health or /metrics\n".into()),
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; version=0.0.4\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all((head + &body).as_bytes())
}

/// Asks a running program on this computer. Whether it said 200, and what.
pub fn ask(config: &StatusConfig, path: &str) -> std::result::Result<(bool, String), String> {
    let mut address = config.listen;
    if address.ip().is_unspecified() {
        address.set_ip(match address {
            SocketAddr::V4(_) => std::net::Ipv4Addr::LOCALHOST.into(),
            SocketAddr::V6(_) => std::net::Ipv6Addr::LOCALHOST.into(),
        });
    }
    let ask = || -> Result<String> {
        let mut stream = TcpStream::connect_timeout(&address, PATIENCE)?;
        stream.set_read_timeout(Some(PATIENCE))?;
        write!(stream, "GET {path} HTTP/1.1\r\nHost: status\r\n\r\n")?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer)?;
        Ok(answer)
    };
    let answer = ask().map_err(|error| format!("nothing answers on {address}, {error}"))?;
    let (head, body) = answer.split_once("\r\n\r\n").ok_or("that was no answer")?;
    Ok((head.starts_with("HTTP/1.1 200 "), body.into()))
}
