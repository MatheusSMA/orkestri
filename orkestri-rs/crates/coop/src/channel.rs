//! The encrypted channel between a guest and the host, whatever carries it (the home network is plain HTTP, the tunnel is
//! opened by Cloudflare). Noise NNpsk0: both sides prove they hold the member's secret, and what was recorded cannot be
//! read later with it. A message of any size is cut into frames; each frame is one binary WebSocket message.
use crate::random;

const PATTERN: &str = "Noise_NNpsk0_25519_ChaChaPoly_BLAKE2s";
/// The most one frame of Noise carries (65 535 with its tag of 16), less the byte that says whether more follows.
const CHUNK: usize = 65_535 - 16 - 1;
/// A message over this is refused: a broken or hostile side cannot fill the memory.
pub const MAX_MESSAGE: usize = 32 << 20;

pub type Secret = [u8; 32];

pub fn secret() -> Secret {
    random()
}

/// Why a channel is over: nothing more is read from it or written to it.
#[derive(Debug, PartialEq)]
pub enum Broken {
    /// Not the secret of this member, or a frame changed, repeated or out of order.
    Refused,
    TooLarge,
}

/// The handshake: the guest writes first, the host answers, and both have the channel.
pub struct Handshake(Box<snow::HandshakeState>);

fn builder<'a>(member: &'a str, secret: &'a Secret) -> Result<snow::Builder<'a>, snow::Error> {
    snow::Builder::new(PATTERN.parse()?).prologue(member.as_bytes())?.psk(0, secret)
}

impl Handshake {
    /// The guest's side, with its first frame. `member` goes in the clear beside it and is bound to the handshake.
    pub fn guest(member: &str, secret: &Secret) -> Result<(Handshake, Vec<u8>), Broken> {
        let mut state = builder(member, secret).and_then(|b| b.build_initiator()).map_err(|_| Broken::Refused)?;
        let mut out = vec![0; 1024];
        let n = state.write_message(&[], &mut out).map_err(|_| Broken::Refused)?;
        out.truncate(n);
        Ok((Handshake(Box::new(state)), out))
    }

    /// The guest, given the host's answer.
    pub fn finish(mut self, answer: &[u8]) -> Result<Sealed, Broken> {
        self.0.read_message(answer, &mut [0; 1024]).map_err(|_| Broken::Refused)?;
        Sealed::new(*self.0)
    }

    /// The host's side, given the guest's first frame: the channel and the answer to send.
    pub fn host(member: &str, secret: &Secret, first: &[u8]) -> Result<(Sealed, Vec<u8>), Broken> {
        let mut state = builder(member, secret).and_then(|b| b.build_responder()).map_err(|_| Broken::Refused)?;
        state.read_message(first, &mut [0; 1024]).map_err(|_| Broken::Refused)?;
        let mut out = vec![0; 1024];
        let n = state.write_message(&[], &mut out).map_err(|_| Broken::Refused)?;
        out.truncate(n);
        Ok((Sealed::new(state)?, out))
    }
}

/// The open channel, one side of it.
pub struct Sealed {
    state: snow::TransportState,
    part: Vec<u8>,
    limit: usize,
    hash: Vec<u8>,
}

impl Sealed {
    fn new(state: snow::HandshakeState) -> Result<Sealed, Broken> {
        let hash = state.get_handshake_hash().to_vec();
        Ok(Sealed { hash, state: state.into_transport_mode().map_err(|_| Broken::Refused)?, part: vec![], limit: MAX_MESSAGE })
    }

    /// What only the two ends of this channel share (near.rs).
    pub fn hash(&self) -> Vec<u8> { self.hash.clone() }

    /// `message` as the frames to send, in order.
    pub fn seal(&mut self, message: &[u8]) -> Result<Vec<Vec<u8>>, Broken> {
        if message.len() > self.limit {
            return Err(Broken::TooLarge);
        }
        let parts = message.len().div_ceil(CHUNK).max(1);
        (0..parts).map(|i| {
            let piece = &message[i * CHUNK..message.len().min((i + 1) * CHUNK)];
            let plain = [&[(i + 1 < parts) as u8], piece].concat();
            let mut out = vec![0; plain.len() + 16];
            let n = self.state.write_message(&plain, &mut out).map_err(|_| Broken::Refused)?;
            out.truncate(n);
            Ok(out)
        }).collect()
    }

    /// One frame received: the message it completes, or None while more follows.
    pub fn open(&mut self, frame: &[u8]) -> Result<Option<Vec<u8>>, Broken> {
        let mut plain = vec![0; frame.len()];
        let n = self.state.read_message(frame, &mut plain).map_err(|_| Broken::Refused)?;
        let Some((more, piece)) = plain[..n].split_first() else { return Err(Broken::Refused) };
        if self.part.len() + piece.len() > self.limit {
            return Err(Broken::TooLarge);
        }
        self.part.extend_from_slice(piece);
        Ok((*more == 0).then(|| std::mem::take(&mut self.part)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> (Sealed, Sealed) {
        let s = secret();
        let (guest, first) = Handshake::guest("m1", &s).unwrap();
        let (host, answer) = Handshake::host("m1", &s, &first).unwrap();
        (guest.finish(&answer).unwrap(), host)
    }
    fn through(from: &mut Sealed, to: &mut Sealed, message: &[u8]) -> Vec<u8> {
        let mut got = None;
        for frame in from.seal(message).unwrap() {
            assert!(got.is_none() && frame.len() <= 65_535);
            got = to.open(&frame).unwrap();
        }
        got.expect("the last frame completes it")
    }

    #[test]
    fn both_sides_talk_and_a_long_message_arrives_whole() {
        let (mut guest, mut host) = pair();
        assert_eq!(through(&mut guest, &mut host, b"ola"), b"ola");
        assert_eq!(through(&mut host, &mut guest, b""), b"");
        let long: Vec<u8> = (0..300_000u32).map(|i| (i * 31 % 251) as u8).collect();
        assert_eq!(through(&mut host, &mut guest, &long), long);
        assert_eq!(through(&mut guest, &mut host, &long[..CHUNK]), &long[..CHUNK], "exactly one frame");
        assert!(!guest.seal(b"senha-secreta").unwrap()[0].windows(5).any(|w| w == b"senha"));
    }

    #[test]
    fn another_secret_or_another_member_does_not_come_in() {
        let s = secret();
        let (_, first) = Handshake::guest("m1", &s).unwrap();
        assert!(Handshake::host("m1", &secret(), &first).is_err());
        assert!(Handshake::host("m2", &s, &first).is_err(), "the name in the clear is bound to the handshake");
        assert!(Handshake::host("m1", &s, b"nonsense").is_err());
        // A host that does not hold the secret is no host.
        let (guest, first) = Handshake::guest("m1", &s).unwrap();
        let (_, answer) = Handshake::host("m1", &s, &first).unwrap();
        let mut wrong = answer.clone();
        wrong[5] ^= 1;
        assert!(guest.finish(&wrong).is_err());
    }

    #[test]
    fn a_frame_changed_repeated_or_out_of_order_ends_it() {
        let (mut guest, mut host) = pair();
        let mut frame = guest.seal(b"apaga nada").unwrap().remove(0);
        frame[3] ^= 1;
        assert_eq!(host.open(&frame), Err(Broken::Refused));
        let (mut guest, mut host) = pair();
        let frame = guest.seal(b"uma vez").unwrap().remove(0);
        assert!(host.open(&frame).unwrap().is_some());
        assert_eq!(host.open(&frame), Err(Broken::Refused), "repeated");
        let (mut guest, mut host) = pair();
        let (_, second) = (guest.seal(b"1").unwrap(), guest.seal(b"2").unwrap().remove(0));
        assert_eq!(host.open(&second), Err(Broken::Refused), "out of order");
    }

    #[test]
    fn a_message_over_the_limit_is_refused_by_both_sides() {
        let (mut guest, mut host) = pair();
        assert_eq!((guest.limit, host.limit), (MAX_MESSAGE, MAX_MESSAGE));
        (guest.limit, host.limit) = (500_000, 500_000);
        assert_eq!(guest.seal(&vec![0; 500_001]), Err(Broken::TooLarge));
        // A side that keeps saying "more follows".
        let mut end = None;
        for _ in 0..10 {
            let mut out = vec![0; 65_535];
            let n = guest.state.write_message(&[&[1u8][..], &vec![0; CHUNK]].concat(), &mut out).unwrap();
            if let Err(e) = host.open(&out[..n]) { end = Some(e); break; }
        }
        assert_eq!(end, Some(Broken::TooLarge));
    }
}
