//! Orkestri coop: a workspace of one Orkestri opened in another (docs/superpowers/specs/2026-12-18-coop-design.md).
//! What both sides agree on, with no window, store or socket in it: the messages, the encrypted channel, who may come in,
//! what each may do and see, and how a document's changes travel.
pub mod channel;
pub mod diff;
pub mod guest;
pub mod host;
pub mod link;
pub mod members;
pub mod near;
pub mod policy;
pub mod protocol;
pub mod roles;

pub fn random<const N: usize>() -> [u8; N] {
    let mut out = [0; N];
    getrandom::fill(&mut out).expect("the system gives random bytes");
    out
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}
