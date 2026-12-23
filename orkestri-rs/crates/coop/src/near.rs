//! Own (owner request 2026-12-23, BUGS #647): another Orkestri on the same network, found and paired with no link to carry.
//! Both have the Computers box open: each says its name on the network while it is, and answers there only then. One asks,
//! both screens show the same six digits, and only when both people agree does each side hand over a link of its own.
//!
//! The channel is made with a secret everyone knows, so by itself it stops only who listens. Who stands in between has two
//! channels with two hashes, and the digits are made of the hash and a number of each side; the asker's number is sealed
//! before it sees the other's, so nobody can look for numbers that make the digits agree.
use crate::channel::{Sealed, Secret};
use crate::link::{Outbox, PING, run};
use crate::protocol::{PROTOCOL, pack, unpack};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::cell::Cell;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Who knocks to be paired calls itself this, with this secret.
pub const ID: &str = "near";
pub const OPEN: Secret = *b"orkestri: two computers in sight";
/// How long the two people have to agree.
const PATIENCE: Duration = Duration::from_secs(180);

#[derive(Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase")]
enum Say {
    /// The first of each side. `seal`: the digest of the asker's number.
    Hello { protocol: u32, name: String, computer: String, seal: String },
    /// The answerer's number, and then the asker's.
    Number { n: String },
    /// The person agreed, or did not.
    Yes, No,
    /// Both did: the way in this side gives, if it gives one.
    Link { link: Option<String> },
    Ping,
}

/// A pairing on its way, as the window shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Pairing {
    /// The other computer, as it calls itself.
    pub name: String,
    pub computer: String,
    /// It was the other one that asked.
    pub asked: bool,
    /// The six digits, the same on both screens; empty until they are known.
    pub code: String,
    /// What the person here said, and whether the other computer may open this one's workspaces.
    pub agreed: Option<bool>,
    pub give: bool,
    pub theirs: bool,
    pub end: Option<End>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum End {
    /// Both agreed: the link the other side gave.
    Paired(Option<String>),
    /// The other person said no, the connection fell, or nobody said anything.
    Refused, Gone,
    Outdated,
}

/// What this side says of itself, and the link it hands over once both agreed.
pub struct Me<'a> { pub name: String, pub computer: String, pub link: &'a dyn Fn() -> String }

#[derive(Default)]
pub struct Near { open: AtomicBool, pairing: Mutex<Option<Pairing>> }

fn digits(hash: &[u8], asker: &str, other: &str) -> String {
    let d = Sha256::new().chain_update(hash).chain_update(asker).chain_update([0]).chain_update(other).finalize();
    format!("{:06}", u32::from_be_bytes([d[0], d[1], d[2], d[3]]) % 1_000_000)
}
fn hex(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() }
/// A name that came from the network, fit to be shown.
fn plain(name: &str) -> String { name.chars().filter(|c| !c.is_control()).take(60).collect() }

impl Near {
    /// The box is open: others see this computer and may ask. Closed, a pairing not finished is refused.
    pub fn open(&self, on: bool) { if self.open.swap(on, SeqCst) && !on { self.answer(false, false); } }
    pub fn is_open(&self) -> bool { self.open.load(SeqCst) }
    pub fn pairing(&self) -> Option<Pairing> { self.pairing.lock().unwrap().clone() }
    /// What the person said, once.
    pub fn answer(&self, yes: bool, give: bool) {
        if let Some(p) = self.pairing.lock().unwrap().as_mut().filter(|p| p.agreed.is_none()) { (p.agreed, p.give) = (Some(yes), give); }
    }
    /// The one that ended was seen.
    pub fn clear(&self) { self.pairing.lock().unwrap().take_if(|p| p.end.is_some()); }

    /// Takes the place of the pairing, one at a time. False: another is on its way.
    pub fn begin(&self, name: &str, asked: bool) -> bool {
        let mut p = self.pairing.lock().unwrap();
        if !self.is_open() || p.as_ref().is_some_and(|p| p.end.is_none()) { return false; }
        *p = Some(Pairing { name: plain(name), computer: String::new(), asked, code: String::new(), agreed: None, give: false, theirs: false, end: None });
        true
    }
    pub fn finish(&self, end: End) { if let Some(p) = self.pairing.lock().unwrap().as_mut().filter(|p| p.end.is_none()) { p.end = Some(end); } }

    /// One side of a pairing that `begin` took the place of, until it ends. `changed`: the window draws again.
    pub fn talk<S: crate::link::Carrier>(&self, ws: tungstenite::WebSocket<S>, sealed: Sealed, asker: bool, me: Me, changed: &dyn Fn()) {
        let (hash, number, out) = (sealed.hash(), hex(&crate::random::<16>()), Outbox::default());
        let hello = |seal: String| Say::Hello { protocol: PROTOCOL, name: me.name.clone(), computer: me.computer.clone(), seal };
        if asker { out.send(&hello(hex(&Sha256::digest(&number)))); }
        let with = |change: &dyn Fn(&mut Pairing)| { if let Some(p) = self.pairing.lock().unwrap().as_mut() { change(p); } changed(); };
        let end = |e: End| { self.finish(e); out.close(); changed(); };
        let gave = Cell::new(false);
        // This side's link, once, after both agreed.
        let give = |p: &Pairing| if !gave.replace(true) { out.send(&Say::Link { link: p.give.then(|| (me.link)()) }); };
        let (mut seal, mut said, started, mut pinged) = (None::<String>, false, Instant::now(), Instant::now());
        run(ws, sealed, &out, |bytes| match unpack::<Say>(&bytes) {
            Some(Say::Hello { protocol, .. }) if protocol != PROTOCOL => end(End::Outdated),
            Some(Say::Hello { name, computer, seal: s, .. }) if seal.is_none() => {
                seal = Some(s);
                with(&|p| (p.name, p.computer) = (plain(&name), plain(&computer)));
                if !asker { out.send(&hello(String::new())); out.send(&Say::Number { n: number.clone() }); }
            }
            Some(Say::Number { n }) if seal.is_some() && self.pairing().is_some_and(|p| p.code.is_empty()) => {
                // The answerer has the digest of this number since before it said its own.
                if !asker && seal.as_deref() != Some(&hex(&Sha256::digest(&n))) { return end(End::Gone); }
                if asker { out.send(&Say::Number { n: number.clone() }); }
                let code = if asker { digits(&hash, &number, &n) } else { digits(&hash, &n, &number) };
                with(&|p| p.code = code.clone());
            }
            Some(Say::Yes) => with(&|p| p.theirs = true),
            Some(Say::No) => end(End::Refused),
            Some(Say::Link { link }) => match self.pairing().filter(|p| p.agreed == Some(true) && p.theirs) {
                Some(p) => { give(&p); end(End::Paired(link)); }
                None => end(End::Gone),
            },
            Some(Say::Ping) => {}
            _ => end(End::Gone),
        }, || {
            let Some(p) = self.pairing() else { return out.close() };
            if pinged.elapsed() >= PING { pinged = Instant::now(); out.send(&Say::Ping); }
            match p.agreed {
                Some(false) => { if !std::mem::replace(&mut said, true) { out.send(&Say::No); } end(End::Refused); }
                Some(true) if !p.code.is_empty() => {
                    if !std::mem::replace(&mut said, true) { out.send(&Say::Yes); }
                    if p.theirs { give(&p); }
                }
                _ => {}
            }
            if started.elapsed() > PATIENCE { end(End::Gone); }
        });
        self.finish(End::Gone);
        changed();
    }
}

/// Another Orkestri seen on the network just now.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen { pub name: String, pub computer: String, pub address: String, at: Instant }
#[derive(Serialize, Deserialize)]
struct Call { orkestri: u32, run: String, name: String, computer: String, port: u16 }

/// Where they call each other: the first that is free on each, all of them called.
const CALLS: [u16; 4] = [47787, 47788, 47789, 47790];
const EVERY: Duration = Duration::from_millis(1500);

/// Calls and listens until `on` says no. `me`: this computer's name, which it is, the port it answers on and its address on
/// the home network (none: only this computer, for tests). `seen` has who called in the last seconds.
pub fn look(on: &dyn Fn() -> bool, me: &dyn Fn() -> (String, String, u16, Option<Ipv4Addr>), seen: &Mutex<Vec<Seen>>, changed: &dyn Fn()) {
    let run = hex(&crate::random::<8>());
    let Some(ear) = CALLS.iter().find_map(|p| UdpSocket::bind((Ipv4Addr::UNSPECIFIED, *p)).ok()) else { return };
    let _ = ear.set_read_timeout(Some(Duration::from_millis(300)));
    let mut called: Option<Instant> = None;
    while on() {
        if called.is_none_or(|at| at.elapsed() >= EVERY) {
            called = Some(Instant::now());
            let (name, computer, port, home) = me();
            // From the home network's address: Windows sends a broadcast by one adapter only, and it may be a virtual one.
            if let Ok(mouth) = UdpSocket::bind((home.unwrap_or(Ipv4Addr::LOCALHOST), 0)) {
                let _ = mouth.set_broadcast(true);
                let text = pack(&Call { orkestri: 1, run: run.clone(), name, computer, port });
                let mut to: Vec<IpAddr> = match home {
                    // ponytail: a network wider than /24 is reached by the first address alone.
                    Some(ip) => { let o = ip.octets(); vec![Ipv4Addr::BROADCAST.into(), Ipv4Addr::new(o[0], o[1], o[2], 255).into()] }
                    None => vec![Ipv4Addr::LOCALHOST.into()],
                };
                // Some routers keep broadcasts from going one way: who was heard is also called by name.
                to.extend(seen.lock().unwrap().iter().filter_map(|s| s.address.parse::<std::net::SocketAddr>().ok()).map(|a| a.ip()));
                for ip in to { for p in CALLS { let _ = mouth.send_to(&text, (ip, p)); } }
            }
            let mut all = seen.lock().unwrap();
            let before = all.len();
            all.retain(|s| s.at.elapsed() < Duration::from_secs(7));
            if all.len() != before { drop(all); changed(); }
        }
        let mut bytes = [0; 1024];
        let Ok((n, from)) = ear.recv_from(&mut bytes) else { continue };
        let near = matches!(from.ip(), IpAddr::V4(v) if v.is_private() || v.is_loopback());
        let Some(c) = unpack::<Call>(&bytes[..n]).filter(|c| near && c.orkestri == 1 && c.run != run && c.port != 0) else { continue };
        let one = Seen { name: plain(&c.name), computer: plain(&c.computer), address: format!("{}:{}", from.ip(), c.port), at: Instant::now() };
        let mut all = seen.lock().unwrap();
        let known = all.iter().position(|s| s.address == one.address);
        if let Some(i) = known { all[i] = one; }
        else if all.len() < 32 { all.push(one); drop(all); changed(); }
    }
    seen.lock().unwrap().clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_stands_in_between_has_other_digits() {
        assert_eq!(digits(b"one channel", "a", "b"), digits(b"one channel", "a", "b"));
        assert_ne!(digits(b"one channel", "a", "b"), digits(b"another", "a", "b"), "the same numbers passed on through two channels");
        assert_ne!(digits(b"one channel", "a", "b"), digits(b"one channel", "b", "a"));
        assert_eq!(digits(b"x", "a", "b").len(), 6);
    }

    #[test]
    fn two_on_one_network_see_each_other_and_not_themselves() {
        let (a, b) = (Mutex::new(vec![]), Mutex::new(vec![]));
        let start = Instant::now();
        let names: Mutex<(Vec<(String, String)>, Vec<(String, String)>)> = Mutex::default();
        let on = || { let n = names.lock().unwrap(); start.elapsed() < Duration::from_secs(6) && (n.0.is_empty() || n.1.is_empty()) };
        let keep = |all: &Mutex<Vec<Seen>>| all.lock().unwrap().iter().map(|s| (s.name.clone(), s.address.clone())).collect::<Vec<_>>();
        std::thread::scope(|s| {
            s.spawn(|| look(&on, &|| ("Ana\n".into(), "a".into(), 7001, None), &a, &|| names.lock().unwrap().0 = keep(&a)));
            s.spawn(|| look(&on, &|| ("Bia".into(), "b".into(), 7002, None), &b, &|| names.lock().unwrap().1 = keep(&b)));
        });
        let (a, b) = names.into_inner().unwrap();
        assert!(a.contains(&("Bia".into(), "127.0.0.1:7002".into())) && !a.iter().any(|s| s.0 == "Ana"), "{a:?}");
        assert!(b.contains(&("Ana".into(), "127.0.0.1:7001".into())), "{b:?}");
    }
}
