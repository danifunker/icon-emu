//! Encrypted ARCNET-over-IP links, as MiSTerKVMS encrypts its viewers
//! (`mkvm/src/secure.rs` there): a Noise `NX_25519_ChaChaPoly_BLAKE2s`
//! handshake, one round trip, then every message inside Noise transport
//! messages. Each link gets fresh session keys (forward secrecy). The hub
//! proves a long-term identity ([`Identity`]); a computer that joined
//! remembers it and refuses a hub whose identity changed, so another computer
//! on the network can't pass itself off as the hub unnoticed.
//!
//! On the wire: the joining side opens with [`MAGIC`] and [`VERSION`]; then
//! frames of a u16 length (little-endian) and a Noise message: the two
//! handshake messages, then transport messages of at most 65535 bytes.
//! [`SecureWire`] wraps any [`Wire`], so `iplink::Peer` is unchanged.

use std::sync::{Arc, Mutex};

use snow::{Builder, HandshakeState, TransportState};

use crate::iplink::Wire;

/// First bytes of a link.
pub const MAGIC: &[u8; 4] = b"ICNX";
pub const VERSION: u8 = 1;
const NOISE: &str = "Noise_NX_25519_ChaChaPoly_BLAKE2s";
const MAX_MESSAGE: usize = 65535;
const TAG_LEN: usize = 16;
pub const KEY_LEN: usize = 32;

/// A hub's long-term key pair.
#[derive(Clone, PartialEq, Eq)]
pub struct Identity {
    private: [u8; KEY_LEN],
    pub public: [u8; KEY_LEN],
}

impl std::fmt::Debug for Identity {
    // Never print the private key.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Identity({})", fingerprint(&self.public))
    }
}

impl Identity {
    /// A new random key pair.
    pub fn generate() -> Result<Identity, String> {
        let k = Builder::new(NOISE.parse().map_err(|e| format!("{e:?}"))?).generate_keypair().map_err(|e| e.to_string())?;
        Ok(Identity { private: k.private.as_slice().try_into().map_err(|_| "key length")?, public: k.public.as_slice().try_into().map_err(|_| "key length")? })
    }

    /// Private then public key, hex: how it is kept in a file.
    pub fn to_hex(&self) -> String {
        format!("{}{}", hex(&self.private), hex(&self.public))
    }

    pub fn from_hex(s: &str) -> Option<Identity> {
        let s = s.trim();
        (s.len() == 4 * KEY_LEN).then(|| Some(Identity { private: unhex(&s[..2 * KEY_LEN])?, public: unhex(&s[2 * KEY_LEN..])? }))?
    }
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn unhex<const N: usize>(s: &str) -> Option<[u8; N]> {
    let s = s.trim();
    if s.len() != 2 * N || !s.is_ascii() {
        return None;
    }
    let mut out = [0u8; N];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// A short form of a public key for people to compare: 8 groups of 4 hex digits.
pub fn fingerprint(public: &[u8; KEY_LEN]) -> String {
    hex(&public[..16]).as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join(" ")
}

/// What a link has learnt: the other end's identity (once the handshake is
/// done), and whether it wasn't the one expected.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkInfo {
    pub remote: Option<[u8; KEY_LEN]>,
    /// The hub's identity differs from the one remembered: the link was closed.
    pub mismatch: bool,
    /// Something went wrong in the handshake or decryption.
    pub error: Option<String>,
}

enum State {
    Handshake(Box<HandshakeState>),
    Transport(Box<TransportState>),
    Dead,
}

/// A [`Wire`] whose bytes travel encrypted inside another.
pub struct SecureWire<W: Wire> {
    inner: W,
    state: State,
    initiator: bool,
    /// Responder: [`MAGIC`] and the version have arrived.
    opened: bool,
    expect: Option<[u8; KEY_LEN]>,
    info: Arc<Mutex<LinkInfo>>,
    /// Ciphertext read and not yet used.
    raw: Vec<u8>,
    /// Plaintext written before the handshake finished.
    pending: Vec<u8>,
}

impl<W: Wire> SecureWire<W> {
    /// The joining side. With `expect`, the hub must prove that identity.
    pub fn initiator(mut inner: W, expect: Option<[u8; KEY_LEN]>) -> Result<(Self, Arc<Mutex<LinkInfo>>), String> {
        let mut hs = Builder::new(NOISE.parse().map_err(|e| format!("{e:?}"))?).build_initiator().map_err(|e| e.to_string())?;
        let mut open = MAGIC.to_vec();
        open.push(VERSION);
        let mut buf = [0u8; 256];
        let n = hs.write_message(&[], &mut buf).map_err(|e| e.to_string())?;
        open.extend_from_slice(&(n as u16).to_le_bytes());
        open.extend_from_slice(&buf[..n]);
        inner.write(&open);
        let info = Arc::new(Mutex::new(LinkInfo::default()));
        Ok((SecureWire { inner, state: State::Handshake(Box::new(hs)), initiator: true, opened: true, expect, info: info.clone(), raw: Vec::new(), pending: Vec::new() }, info))
    }

    /// The hub's side.
    pub fn responder(inner: W, identity: &Identity) -> Result<(Self, Arc<Mutex<LinkInfo>>), String> {
        let hs = Builder::new(NOISE.parse().map_err(|e| format!("{e:?}"))?)
            .local_private_key(&identity.private)
            .and_then(|b| b.build_responder())
            .map_err(|e| e.to_string())?;
        let info = Arc::new(Mutex::new(LinkInfo::default()));
        Ok((SecureWire { inner, state: State::Handshake(Box::new(hs)), initiator: false, opened: false, expect: None, info: info.clone(), raw: Vec::new(), pending: Vec::new() }, info))
    }

    fn fail(&mut self, why: impl Into<String>) {
        self.state = State::Dead;
        self.info.lock().unwrap().error = Some(why.into());
    }

    /// Encrypt and send `bytes` (in transport mode).
    fn seal(&mut self, bytes: &[u8]) {
        let State::Transport(t) = &mut self.state else { return };
        let mut buf = vec![0u8; MAX_MESSAGE];
        for chunk in bytes.chunks(MAX_MESSAGE - TAG_LEN) {
            match t.write_message(chunk, &mut buf) {
                Ok(n) => {
                    let mut f = (n as u16).to_le_bytes().to_vec();
                    f.extend_from_slice(&buf[..n]);
                    self.inner.write(&f);
                }
                Err(e) => return self.fail(e.to_string()),
            }
        }
    }

    fn to_transport(&mut self) {
        let State::Handshake(hs) = std::mem::replace(&mut self.state, State::Dead) else { return };
        let remote: Option<[u8; KEY_LEN]> = hs.get_remote_static().and_then(|k| k.try_into().ok());
        match hs.into_transport_mode() {
            Ok(t) => self.state = State::Transport(Box::new(t)),
            Err(e) => return self.fail(e.to_string()),
        }
        let mut info = self.info.lock().unwrap();
        info.remote = remote;
        if self.initiator && self.expect.is_some() && remote != self.expect {
            info.mismatch = true;
            drop(info);
            self.state = State::Dead;
            return;
        }
        drop(info);
        let pending = std::mem::take(&mut self.pending);
        self.seal(&pending);
    }
}

impl<W: Wire> Wire for SecureWire<W> {
    fn write(&mut self, bytes: &[u8]) {
        match self.state {
            State::Transport(_) => self.seal(bytes),
            State::Handshake(_) => self.pending.extend_from_slice(bytes),
            State::Dead => {}
        }
    }

    fn read(&mut self, into: &mut Vec<u8>) -> bool {
        let alive = self.inner.read(&mut self.raw);
        if !self.opened {
            if self.raw.len() < MAGIC.len() + 1 {
                return alive;
            }
            if &self.raw[..4] != MAGIC || self.raw[4] != VERSION {
                self.fail("not an encrypted ICON link (an older version?)");
                return false;
            }
            self.raw.drain(..5);
            self.opened = true;
        }
        let mut payload = vec![0u8; MAX_MESSAGE];
        while self.raw.len() >= 2 {
            let n = u16::from_le_bytes([self.raw[0], self.raw[1]]) as usize;
            if self.raw.len() < 2 + n {
                break;
            }
            let msg: Vec<u8> = self.raw.drain(..2 + n).skip(2).collect();
            match &mut self.state {
                State::Handshake(hs) => {
                    if let Err(e) = hs.read_message(&msg, &mut payload) {
                        self.fail(format!("handshake: {e}"));
                        break;
                    }
                    if !self.initiator {
                        // NX: answer with our identity, and the handshake is done.
                        let mut buf = [0u8; 256];
                        match hs.write_message(&[], &mut buf) {
                            Ok(n) => {
                                let mut f = (n as u16).to_le_bytes().to_vec();
                                f.extend_from_slice(&buf[..n]);
                                self.inner.write(&f);
                            }
                            Err(e) => {
                                self.fail(format!("handshake: {e}"));
                                break;
                            }
                        }
                    }
                    if matches!(&self.state, State::Handshake(h) if h.is_handshake_finished()) {
                        self.to_transport();
                    }
                }
                State::Transport(t) => match t.read_message(&msg, &mut payload) {
                    Ok(k) => into.extend_from_slice(&payload[..k]),
                    Err(e) => {
                        self.fail(format!("decrypt: {e}"));
                        break;
                    }
                },
                State::Dead => break,
            }
        }
        alive && !matches!(self.state, State::Dead)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::iplink::tests::pipe;

    #[test]
    fn the_link_is_encrypted_and_the_hub_identified() {
        let id = Identity::generate().unwrap();
        assert_eq!(Identity::from_hex(&id.to_hex()), Some(id.clone()));
        let (a, b) = pipe();
        let (mut hub, hub_info) = SecureWire::responder(a.clone(), &id).unwrap();
        let (mut ws, ws_info) = SecureWire::initiator(b.clone(), Some(id.public)).unwrap();
        ws.write(b"before the handshake");
        let mut got = Vec::new();
        for _ in 0..3 {
            assert!(hub.read(&mut got));
            assert!(ws.read(&mut Vec::new()));
        }
        hub.write(b"secret page");
        let mut back = Vec::new();
        assert!(ws.read(&mut back));
        assert_eq!(got, b"before the handshake");
        assert_eq!(back, b"secret page");
        assert_eq!(ws_info.lock().unwrap().remote, Some(id.public));
        assert!(hub_info.lock().unwrap().error.is_none());
        // Nothing readable crosses the wire.
        let wire = [a.a_to_b.lock().unwrap().clone(), a.b_to_a.lock().unwrap().clone()].concat();
        assert!(!wire.windows(6).any(|w| w == b"secret"));

        // Another hub than the one remembered: refused.
        let other = Identity::generate().unwrap();
        let (a, b) = pipe();
        let (mut hub, _) = SecureWire::responder(a, &other).unwrap();
        let (mut ws, info) = SecureWire::initiator(b, Some(id.public)).unwrap();
        hub.read(&mut Vec::new());
        assert!(!ws.read(&mut Vec::new()));
        assert!(info.lock().unwrap().mismatch);

        // A plain (unencrypted) client is refused by the hub.
        let (a, mut b) = pipe();
        let (mut hub, info) = SecureWire::responder(a, &id).unwrap();
        b.write(&crate::iplink::Msg::Hello(2).encode());
        b.write(&[0; 8]);
        assert!(!hub.read(&mut Vec::new()));
        assert!(info.lock().unwrap().error.is_some());
    }
}
