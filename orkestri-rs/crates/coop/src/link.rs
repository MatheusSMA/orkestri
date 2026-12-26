//! One connection: a WebSocket with the encrypted channel in it. A single thread reads and writes (a TLS stream cannot be
//! split): it waits a few milliseconds for something to read, then sends what is in the outbox.
use crate::channel::{Broken, Handshake, Sealed, Secret};
use std::collections::VecDeque;
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tungstenite::protocol::{Role, WebSocketConfig};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

const WAIT: Duration = Duration::from_millis(10);
const ANSWER: Duration = Duration::from_secs(10);
/// Nothing heard for this long: the other side is gone (it pings every `PING`).
const SILENCE: Duration = Duration::from_secs(45);
pub const PING: Duration = Duration::from_secs(15);

#[derive(Debug, PartialEq)]
pub enum Ending {
    /// This side closed it.
    Closed,
    /// The other side closed it, or the network did.
    Gone,
    /// The secret is not good (any more), or the channel was tampered with.
    Refused,
}
impl From<Broken> for Ending { fn from(_: Broken) -> Ending { Ending::Refused } }

/// What waits to be sent. Anyone may put a message in; `close` sends what is waiting and ends the connection.
#[derive(Clone, Default)]
pub struct Outbox(Arc<Waiting>);
#[derive(Default)]
struct Waiting { queue: Mutex<VecDeque<Vec<u8>>>, bytes: AtomicUsize, closed: AtomicBool }
impl Outbox {
    pub fn send<T: serde::Serialize>(&self, message: &T) {
        let packed = crate::protocol::pack(message);
        self.0.bytes.fetch_add(packed.len(), SeqCst);
        self.0.queue.lock().unwrap().push_back(packed);
    }
    /// Bytes not sent yet.
    pub fn waiting(&self) -> usize { self.0.bytes.load(SeqCst) }
    pub fn close(&self) { self.0.closed.store(true, SeqCst); }
    pub fn is_closed(&self) -> bool { self.0.closed.load(SeqCst) }
}

/// What carries the WebSocket and can be told how long to wait.
pub trait Carrier: Read + Write { fn patience(&self, wait: Duration); }
impl Carrier for TcpStream {
    fn patience(&self, wait: Duration) {
        let _ = (self.set_read_timeout(Some(wait)), self.set_write_timeout(Some(Duration::from_secs(20))), self.set_nodelay(true));
    }
}
impl Carrier for MaybeTlsStream<TcpStream> {
    fn patience(&self, wait: Duration) {
        match self { MaybeTlsStream::Plain(s) => s.patience(wait), MaybeTlsStream::Rustls(s) => s.sock.patience(wait), _ => {} }
    }
}

fn config() -> WebSocketConfig { WebSocketConfig::default().max_message_size(Some(1 << 17)).max_frame_size(Some(1 << 17)) }

/// The next binary message; None when nothing came within the carrier's patience.
fn next<S: Carrier>(ws: &mut WebSocket<S>) -> Result<Option<Vec<u8>>, Ending> {
    match ws.read() {
        Ok(Message::Binary(b)) => Ok(Some(b.to_vec())),
        Ok(Message::Close(_)) => Err(Ending::Gone),
        Ok(_) => Ok(None),
        Err(tungstenite::Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => Ok(None),
        Err(_) => Err(Ending::Gone),
    }
}
fn wait<S: Carrier>(ws: &mut WebSocket<S>, most: Duration) -> Result<Vec<u8>, Ending> {
    let until = Instant::now() + most;
    while Instant::now() < until {
        if let Some(m) = next(ws)? { return Ok(m); }
    }
    Err(Ending::Gone)
}

/// The host's side of a connection whose `Upgrade` was already answered; `early` is what came after its headers.
/// `secret_of` finds the secret of who knocks. Answers who it is.
pub fn welcome(stream: TcpStream, early: Vec<u8>, secret_of: impl FnOnce(&str) -> Option<Secret>) -> Result<(WebSocket<TcpStream>, Sealed, String), Ending> {
    stream.patience(WAIT);
    // One that sends a byte now and then would stay in a read for ever: its time ends from outside.
    let (_done, done) = std::sync::mpsc::channel::<()>();
    let line = stream.try_clone().map_err(|_| Ending::Gone)?;
    std::thread::spawn(move || if done.recv_timeout(ANSWER) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) { let _ = line.shutdown(std::net::Shutdown::Both); });
    let mut ws = WebSocket::from_partially_read(stream, early, Role::Server, Some(config()));
    let knock = wait(&mut ws, ANSWER)?;
    let (n, rest) = knock.split_first().ok_or(Ending::Refused)?;
    let (id, first) = rest.split_at_checked(*n as usize).ok_or(Ending::Refused)?;
    let id = std::str::from_utf8(id).map_err(|_| Ending::Refused)?.to_owned();
    let opened = secret_of(&id).ok_or(Broken::Refused).and_then(|secret| Handshake::host(&id, &secret, first));
    let (sealed, answer) = match opened {
        Ok(it) => it,
        Err(e) => {
            // An empty answer says the secret is not good, so the guest does not try for ever.
            let _ = (ws.send(Message::Binary(vec![].into())), ws.close(None));
            return Err(e.into());
        }
    };
    ws.send(Message::Binary(answer.into())).map_err(|_| Ending::Gone)?;
    Ok((ws, sealed, id))
}

/// The answer to the HTTP request that asks for a WebSocket.
pub fn upgrade(key: &str) -> String {
    format!("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n", tungstenite::handshake::derive_accept_key(key.as_bytes()))
}

/// The ports a host answers on, in the order it tries them (BUGS #643): Windows sets ranges of ports aside for WSL,
/// Docker and Hyper-V, other ones at each start, and another program may have the first.
pub const PORTS: [u16; 4] = [7787, 17787, 27787, 37787];

/// `addresses` with the host's other ports, those where something answers: it may have changed its port since.
pub fn elsewhere(addresses: &[String]) -> Vec<String> {
    let others: Vec<String> = addresses.iter().filter_map(|a| a.rsplit_once(':')).filter_map(|(host, port)| Some((host, port.parse::<u16>().ok().filter(|p| PORTS.contains(p))?)))
        .flat_map(|(host, port)| PORTS.into_iter().filter(move |p| *p != port).map(move |p| format!("{host}:{p}"))).collect();
    // All at once: a computer that is off takes the whole wait to say nothing.
    std::thread::scope(|s| {
        let asked: Vec<_> = others.iter().map(|a| s.spawn(move || a.parse().is_ok_and(|at| TcpStream::connect_timeout(&at, Duration::from_secs(3)).is_ok()))).collect();
        asked.into_iter().zip(&others).filter_map(|(t, a)| t.join().unwrap_or(false).then(|| a.clone())).collect()
    })
}

/// Where every quick tunnel answers, whatever its name: for a network whose DNS does not find it (BUGS #545, #659).
const TUNNELS: [std::net::Ipv4Addr; 2] = [std::net::Ipv4Addr::new(104, 16, 230, 132), std::net::Ipv4Addr::new(104, 16, 231, 132)];

/// The guest's side: `address` is `host:port` on a network of its own, or the `https://` address of the tunnel.
pub fn enter(address: &str, id: &str, secret: &Secret) -> Result<(WebSocket<MaybeTlsStream<TcpStream>>, Sealed), Ending> {
    let url = match address.strip_prefix("https://") {
        Some(name) => format!("wss://{}/coop", name.trim_end_matches('/')),
        None => format!("ws://{address}/coop"),
    };
    let gone = |_| Ending::Gone;
    let (secure, place) = (url.starts_with("wss"), url.split('/').nth(2).unwrap_or_default().to_owned());
    let place = if secure && !place.contains(':') { format!("{place}:443") } else { place };
    let mut at: Vec<SocketAddr> = std::net::ToSocketAddrs::to_socket_addrs(&place).map(Iterator::collect).unwrap_or_default();
    if at.is_empty() && place.ends_with(".trycloudflare.com:443") { at = TUNNELS.map(|ip| (ip, 443).into()).to_vec(); }
    // Own (BUGS #659): rustls comes without a crypto engine and panics at the first `https://` when none was chosen.
    // Deprecated for having no post-quantum: what travels is sealed by the Noise channel inside anyway.
    #[allow(deprecated)]
    if secure { let _ = rustls::crypto::ring::default_provider().install_default(); }
    let stream = at.into_iter().find_map(|a| TcpStream::connect_timeout(&a, Duration::from_secs(if secure { 8 } else { 3 })).ok()).ok_or(Ending::Gone)?;
    stream.patience(ANSWER);
    let (mut ws, _) = tungstenite::client_tls_with_config(url, stream, Some(config()), None).map_err(|_| Ending::Gone)?;
    let (handshake, first) = Handshake::guest(id, secret)?;
    ws.send(Message::Binary([&[id.len() as u8][..], id.as_bytes(), &first].concat().into())).map_err(gone)?;
    ws.get_ref().patience(WAIT);
    let answer = wait(&mut ws, ANSWER)?;
    if answer.is_empty() { return Err(Ending::Refused); }
    Ok((ws, handshake.finish(&answer)?))
}

/// Runs the connection until it ends: `heard` is given each message, `tick` is called between reads (it may put more in
/// the outbox). Both run on this thread.
pub fn run<S: Carrier>(mut ws: WebSocket<S>, mut sealed: Sealed, outbox: &Outbox, mut heard: impl FnMut(Vec<u8>), mut tick: impl FnMut()) -> Ending {
    let mut last = Instant::now();
    loop {
        match next(&mut ws) {
            Ok(Some(frame)) => {
                last = Instant::now();
                match sealed.open(&frame) { Ok(Some(m)) => heard(m), Ok(None) => continue, Err(e) => return e.into() }
            }
            Ok(None) if last.elapsed() > SILENCE => return Ending::Gone,
            Ok(None) => {}
            Err(e) => return e,
        }
        tick();
        loop {
            let Some(message) = outbox.0.queue.lock().unwrap().pop_front() else { break };
            outbox.0.bytes.fetch_sub(message.len(), SeqCst);
            let Ok(frames) = sealed.seal(&message) else { return Ending::Refused };
            for f in frames { if ws.write(Message::Binary(f.into())).is_err() { return Ending::Gone; } }
        }
        if ws.flush().is_err() { return Ending::Gone; }
        if outbox.is_closed() {
            let _ = (ws.close(None), ws.flush());
            return Ending::Closed;
        }
    }
}

#[cfg(test)]
mod tests {
    /// BUGS #643: a host that had to take another port is found there; a port that was never one of its own is left alone.
    #[test]
    fn a_host_is_found_on_its_other_ports() {
        let _there = std::net::TcpListener::bind(("127.0.0.1", super::PORTS[2]));
        let found = super::elsewhere(&["127.0.0.1:7787".into(), "127.0.0.1:9".into()]);
        assert!(found.contains(&format!("127.0.0.1:{}", super::PORTS[2])), "{found:?}");
        assert!(super::elsewhere(&["127.0.0.1:9".into()]).is_empty());
    }
    /// BUGS #659: the first address of a tunnel (TLS) ended the guest's thread, so it never came back by any way.
    #[test]
    fn the_tunnel_is_tried_and_not_reached_without_a_crash() {
        let there = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("https://{}", there.local_addr().unwrap());
        std::thread::spawn(move || drop(there.accept()));
        assert_eq!(super::enter(&at, "m1", &[0; 32]).err(), Some(super::Ending::Gone));
    }
}
