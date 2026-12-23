//! Where connections come in: over TLS if there is a configuration for it, only so
//! many, and none that says nothing for long.

use std::collections::HashMap;
use std::future::Future;
use std::io::{Error, ErrorKind, Result};
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{ready, Context, Poll};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::time::{Instant, Sleep};
use tokio_rustls::TlsAcceptor;
use uprising_relay::limits::neighbourhood;

const HANDSHAKE: Duration = Duration::from_secs(5);
/// without anything coming in
const SILENCE: Duration = Duration::from_secs(60);

/// How many connections there may be.
pub struct Gate {
    pub most: usize,
    pub most_per_address: usize,
    /// they speak for many
    pub trusted_proxies: Vec<IpAddr>,
    pub open: AtomicUsize,
    pub turned_away: AtomicU64,
    addresses: Mutex<HashMap<IpAddr, usize>>,
}

/// A connection's place, for as long as it lives.
struct Place {
    gate: Arc<Gate>,
    address: Option<IpAddr>,
}

impl Gate {
    pub fn new(most: usize, most_per_address: usize, trusted_proxies: Vec<IpAddr>) -> Gate {
        Gate {
            most,
            most_per_address,
            trusted_proxies,
            open: AtomicUsize::new(0),
            turned_away: AtomicU64::new(0),
            addresses: Mutex::default(),
        }
    }

    fn enter(self: &Arc<Gate>, from: IpAddr) -> Option<Place> {
        let trusted = self.trusted_proxies.contains(&from.to_canonical());
        let address = (!trusted).then(|| neighbourhood(from));
        let mut addresses = self
            .addresses
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let there = address.map_or(0, |address| addresses.get(&address).copied().unwrap_or(0));
        if self.open.load(Ordering::Relaxed) >= self.most || there >= self.most_per_address {
            self.turned_away.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        if let Some(address) = address {
            addresses.insert(address, there + 1);
        }
        self.open.fetch_add(1, Ordering::Relaxed);
        Some(Place {
            gate: self.clone(),
            address,
        })
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.gate.open.fetch_sub(1, Ordering::Relaxed);
        let mut addresses = self
            .gate
            .addresses
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(address) = self.address {
            match addresses.get_mut(&address) {
                Some(count) if *count > 1 => *count -= 1,
                _ => drop(addresses.remove(&address)),
            }
        }
    }
}

trait Both: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Both for T {}

/// One connection, ready for HTTP.
pub struct Held {
    io: Box<dyn Both>,
    silent_until: Pin<Box<Sleep>>,
    _place: Place,
}

impl AsyncRead for Held {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<Result<()>> {
        if let Poll::Ready(read) = Pin::new(&mut self.io).poll_read(context, buffer) {
            self.silent_until.as_mut().reset(Instant::now() + SILENCE);
            return Poll::Ready(read);
        }
        ready!(self.silent_until.as_mut().poll(context));
        Poll::Ready(Err(ErrorKind::TimedOut.into()))
    }
}

impl AsyncWrite for Held {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<Result<usize>> {
        Pin::new(&mut self.io).poll_write(context, bytes)
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Result<()>> {
        Pin::new(&mut self.io).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Result<()>> {
        Pin::new(&mut self.io).poll_shutdown(context)
    }
}

/// Hands over connections once their TLS handshake is done, so a slow one
/// doesn't hold up the rest.
pub struct Front {
    ready: mpsc::Receiver<(Held, SocketAddr)>,
    address: SocketAddr,
}

async fn greet(stream: TcpStream, tls: Option<TlsAcceptor>) -> Result<Box<dyn Both>> {
    stream.set_nodelay(true)?;
    let Some(tls) = tls else {
        return Ok(Box::new(stream));
    };
    match tokio::time::timeout(HANDSHAKE, tls.accept(stream)).await {
        Ok(stream) => Ok(Box::new(stream?)),
        Err(_) => Err(Error::from(ErrorKind::TimedOut)),
    }
}

impl Front {
    pub fn start(
        listener: TcpListener,
        tls: Option<Arc<rustls::ServerConfig>>,
        gate: Arc<Gate>,
    ) -> Result<Front> {
        let address = listener.local_addr()?;
        let (send, ready) = mpsc::channel(64);
        let tls = tls.map(TlsAcceptor::from);
        tokio::spawn(async move {
            loop {
                let accepted = tokio::select! {
                    accepted = listener.accept() => accepted,
                    // the server is gone
                    () = send.closed() => return,
                };
                let Ok((stream, from)) = accepted else {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    continue;
                };
                let Some(place) = gate.enter(from.ip()) else {
                    continue;
                };
                let (tls, send) = (tls.clone(), send.clone());
                tokio::spawn(async move {
                    match greet(stream, tls).await {
                        Ok(io) => {
                            let held = Held {
                                io,
                                silent_until: Box::pin(tokio::time::sleep(SILENCE)),
                                _place: place,
                            };
                            drop(send.send((held, from)).await);
                        }
                        Err(error) => log::debug!("a connection did not start, {error}"),
                    }
                });
            }
        });
        Ok(Front { ready, address })
    }
}

impl axum::serve::Listener for Front {
    type Io = Held;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        match self.ready.recv().await {
            Some(accepted) => accepted,
            None => std::future::pending().await,
        }
    }

    fn local_addr(&self) -> Result<Self::Addr> {
        Ok(self.address)
    }
}

/// Who a request is from: whoever connected or, if that is one of our proxies, the
/// last one before our proxies that it names. What a client wrote itself is further left.
pub fn asking(peer: IpAddr, forwarded: &[&str], trusted: &[IpAddr]) -> IpAddr {
    let mut asking = peer.to_canonical();
    let named = forwarded.iter().rev().flat_map(|line| line.rsplit(','));
    for name in named {
        if !trusted.contains(&asking) {
            break;
        }
        match name.trim().parse::<IpAddr>() {
            Ok(address) => asking = address.to_canonical(),
            Err(_) => break,
        }
    }
    asking
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_proxies_are_believed() {
        let ip = |text: &str| text.parse::<IpAddr>().unwrap();
        let ours = [ip("10.0.0.1"), ip("10.0.0.2")];
        let ask = |peer: &str, lines: &[&str]| asking(ip(peer), lines, &ours).to_string();
        // a client that writes the header itself gets nothing from it
        assert_eq!(ask("192.0.2.9", &["198.51.100.1"]), "192.0.2.9");
        assert_eq!(ask("10.0.0.1", &["192.0.2.9"]), "192.0.2.9");
        assert_eq!(ask("10.0.0.1", &["198.51.100.1, 192.0.2.9"]), "192.0.2.9");
        let two = ["198.51.100.1", "192.0.2.9, 10.0.0.2"];
        assert_eq!(ask("::ffff:10.0.0.1", &two), "192.0.2.9");
        assert_eq!(ask("10.0.0.1", &[]), "10.0.0.1");
        assert_eq!(ask("10.0.0.1", &["nonsense"]), "10.0.0.1");
        assert_eq!(asking(ip("10.0.0.1"), &["192.0.2.9"], &[]), ip("10.0.0.1"));
    }

    #[test]
    fn a_gate_lets_in_only_so_many() {
        let ip = |text: &str| text.parse::<IpAddr>().unwrap();
        let gate = Arc::new(Gate::new(4, 2, vec![ip("10.0.0.1")]));
        let home = [1, 2].map(|_| gate.enter(ip("192.0.2.1")).unwrap());
        assert!(gate.enter(ip("192.0.2.1")).is_none());
        let proxy = [1, 2].map(|_| gate.enter(ip("10.0.0.1")).unwrap());
        assert!(gate.enter(ip("192.0.2.2")).is_none(), "four in all");
        drop(proxy);
        gate.enter(ip("192.0.2.2")).unwrap();
        drop(home);
        gate.enter(ip("192.0.2.1")).unwrap();
        assert_eq!(gate.open.load(Ordering::Relaxed), 0);
        assert_eq!(gate.turned_away.load(Ordering::Relaxed), 2);
        assert!(gate.addresses.lock().unwrap().is_empty());
    }
}
