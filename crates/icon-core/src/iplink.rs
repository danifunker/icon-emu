//! ARCNET over IP: ICONET stations in other processes or on other computers.
//!
//! A **hub** runs some stations (usually the fileserver) and accepts
//! **remote** links; each remote process runs its own stations (usually one
//! workstation) and has one link, its uplink, to the hub. Only ARCNET packets
//! and receiver states cross a link; every machine runs where it is. See
//! docs/NETWORK.md.
//!
//! The hub decides every delivery, as `Lan::network` does for local
//! stations. It keeps a mirror of each remote station's receiver (present,
//! listening, listening for broadcasts), which the remote reports whenever it
//! changes. A remote station's transmit goes to the hub, and its chip stays
//! busy until the hub answers delivered or not: a busy receiver is retried
//! there, as on a real segment the sender keeps the token until a free-buffer
//! reply.
//!
//! This module holds the protocol; the bytes travel through a [`Wire`] the
//! front end provides (a TCP socket in `icon-cli`).
//!
//! Frames are `len:u16 LE` (bytes after the length), `type:u8`, payload:
//!
//! | type | name | payload |
//! |---|---|---|
//! | 1 | Hello | version:u8 |
//! | 2 | Ready | node:u8, flags:u8 (1 present, 2 listening, 4 broadcasts too) |
//! | 3 | Tx | 512-byte page as the sender's chip holds it (SID at 0, DID at 1) |
//! | 4 | TxDone | acked:u8 (0: no such node, or a broadcast) |
//! | 5 | Rx | 512-byte page to deliver |
//! | 6 | Recon | (a station came out of reset: reconfigure) |
//! | 7 | Join | want:u8 (stations), icon2:u8, name (the joining computer) |
//! | 8 | Welcome | icon2:u8, name (the network), count:u8, nodes (to use; none: keep yours) |
//! | 9 | Refuse | reason |
//! | 10 | Challenge | 16-byte nonce (the hub has a password) |
//! | 11 | Proof | SHA-256 of nonce + password |
//!
//! Text is `len:u8` + UTF-8. A link starts with Hello both ways; the remote
//! sends Join, answers a Challenge with a Proof, and the hub answers Welcome
//! or Refuse. Until Welcome, the hub takes no packets from it and sends it
//! none ([`Peer::admitted`]). The front end runs this handshake: it knows
//! which node numbers are free (`Peer::control`).

use std::collections::{HashMap, VecDeque};

pub const VERSION: u8 = 2;
pub const PRESENT: u8 = 1;
pub const LISTENING: u8 = 2;
pub const BROADCASTS: u8 = 4;

/// Moves bytes to and from the other end. Both calls must return at once.
pub trait Wire: Send {
    /// Queue bytes for sending.
    fn write(&mut self, bytes: &[u8]);
    /// Append whatever has arrived to `into`. False once the link is closed.
    fn read(&mut self, into: &mut Vec<u8>) -> bool;
}

pub type Page = Box<[u8; 512]>;

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Hello(u8),
    Ready { node: u8, flags: u8 },
    Tx(Page),
    TxDone(bool),
    Rx(Page),
    Recon,
    Join { want: u8, icon2: bool, name: String },
    Welcome { icon2: bool, name: String, nodes: Vec<u8> },
    Refuse(String),
    Challenge([u8; 16]),
    Proof([u8; 32]),
}

impl Msg {
    /// Handshake messages go to the front end; the rest to the network.
    pub fn is_control(&self) -> bool {
        matches!(self, Msg::Hello(_) | Msg::Join { .. } | Msg::Welcome { .. } | Msg::Refuse(_) | Msg::Challenge(_) | Msg::Proof(_))
    }
}

/// The answer to a Challenge.
pub fn proof(nonce: &[u8; 16], password: &str) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(nonce);
    h.update(password.as_bytes());
    h.finalize().into()
}

fn text(b: &mut Vec<u8>, t: &str) {
    let t = &t.as_bytes()[..t.len().min(255)];
    b.push(t.len() as u8);
    b.extend_from_slice(t);
}

impl Msg {
    pub fn encode(&self) -> Vec<u8> {
        let mut b = vec![0, 0];
        match self {
            Msg::Hello(v) => b.extend([1, *v]),
            Msg::Ready { node, flags } => b.extend([2, *node, *flags]),
            Msg::Tx(p) => {
                b.push(3);
                b.extend_from_slice(&p[..]);
            }
            Msg::TxDone(a) => b.extend([4, *a as u8]),
            Msg::Rx(p) => {
                b.push(5);
                b.extend_from_slice(&p[..]);
            }
            Msg::Recon => b.push(6),
            Msg::Join { want, icon2, name } => {
                b.extend([7, *want, *icon2 as u8]);
                text(&mut b, name);
            }
            Msg::Welcome { icon2, name, nodes } => {
                b.extend([8, *icon2 as u8]);
                text(&mut b, name);
                b.push(nodes.len().min(255) as u8);
                b.extend(nodes.iter().take(255));
            }
            Msg::Refuse(why) => {
                b.push(9);
                text(&mut b, why);
            }
            Msg::Challenge(n) => {
                b.push(10);
                b.extend_from_slice(n);
            }
            Msg::Proof(p) => {
                b.push(11);
                b.extend_from_slice(p);
            }
        }
        let n = (b.len() - 2) as u16;
        b[..2].copy_from_slice(&n.to_le_bytes());
        b
    }

    /// Take one whole frame off the front of `buf`. `Err` for a frame that
    /// can't be ours (the link should be dropped).
    pub fn decode(buf: &mut Vec<u8>) -> Result<Option<Msg>, String> {
        if buf.len() < 2 {
            return Ok(None);
        }
        let n = u16::from_le_bytes([buf[0], buf[1]]) as usize;
        if n == 0 || n > 600 {
            return Err(format!("bad frame length {n}"));
        }
        if buf.len() < 2 + n {
            return Ok(None);
        }
        let f: Vec<u8> = buf.drain(..2 + n).skip(2).collect();
        let page = |f: &[u8]| -> Result<Page, String> {
            let p: [u8; 512] = f.get(1..513).and_then(|s| s.try_into().ok()).ok_or("short page")?;
            Ok(Box::new(p))
        };
        let byte = |i: usize| f.get(i).copied().ok_or_else(|| "short frame".to_string());
        let text = |i: usize| -> Result<(String, usize), String> {
            let n = byte(i)? as usize;
            let t = f.get(i + 1..i + 1 + n).ok_or("short text")?;
            Ok((String::from_utf8_lossy(t).into_owned(), i + 1 + n))
        };
        let bytes = |n: usize| f.get(1..1 + n).ok_or_else(|| "short frame".to_string());
        Ok(Some(match f[0] {
            1 => Msg::Hello(byte(1)?),
            2 => Msg::Ready { node: byte(1)?, flags: byte(2)? },
            3 => Msg::Tx(page(&f)?),
            4 => Msg::TxDone(byte(1)? != 0),
            5 => Msg::Rx(page(&f)?),
            6 => Msg::Recon,
            7 => Msg::Join { want: byte(1)?, icon2: byte(2)? != 0, name: text(3)?.0 },
            8 => {
                let (name, at) = text(2)?;
                let n = byte(at)? as usize;
                Msg::Welcome { icon2: byte(1)? != 0, name, nodes: f.get(at + 1..at + 1 + n).ok_or("short node list")?.to_vec() }
            }
            9 => Msg::Refuse(text(1)?.0),
            10 => Msg::Challenge(bytes(16)?.try_into().unwrap()),
            11 => Msg::Proof(bytes(32)?.try_into().unwrap()),
            t => return Err(format!("unknown frame type {t}")),
        }))
    }
}

/// One end of a link, with what this side knows about the other.
pub struct Peer {
    wire: Box<dyn Wire>,
    inbuf: Vec<u8>,
    pub alive: bool,
    /// A name for messages (the remote address).
    pub name: String,
    /// Hub side: the remote's stations by node, as it last reported them.
    pub mirror: HashMap<u8, u8>,
    /// Hub side: the remote's transmits waiting for a decision, oldest first.
    pub txq: VecDeque<Page>,
    /// Remote side: packets from the hub not yet taken by a receiver.
    pub rxq: VecDeque<Page>,
    /// Remote side: what was last reported for each local node.
    pub reported: HashMap<u8, u8>,
    /// Remote side: stations whose transmit is with the hub, in order.
    pub waiting: VecDeque<usize>,
    /// Packets may flow (the handshake is done). `Lan` ignores a link until then.
    pub admitted: bool,
    /// Handshake messages for the front end, oldest first.
    pub control: VecDeque<Msg>,
    /// Network messages for `Lan`, oldest first.
    inbox: VecDeque<Msg>,
}

impl Peer {
    pub fn new(wire: Box<dyn Wire>, name: &str) -> Peer {
        let mut p = Peer {
            wire,
            inbuf: Vec::new(),
            alive: true,
            name: name.into(),
            mirror: HashMap::new(),
            txq: VecDeque::new(),
            rxq: VecDeque::new(),
            reported: HashMap::new(),
            waiting: VecDeque::new(),
            admitted: false,
            control: VecDeque::new(),
            inbox: VecDeque::new(),
        };
        p.send(&Msg::Hello(VERSION));
        p
    }

    pub fn send(&mut self, m: &Msg) {
        if self.alive {
            self.wire.write(&m.encode());
        }
    }

    /// Read what has arrived: handshake messages to `control`, the rest
    /// kept for [`Peer::poll`]. The front end may call it while the network
    /// isn't running.
    pub fn pump(&mut self) {
        if !self.alive {
            return;
        }
        if !self.wire.read(&mut self.inbuf) {
            self.alive = false;
        }
        loop {
            match Msg::decode(&mut self.inbuf) {
                Ok(Some(m)) if m.is_control() => self.control.push_back(m),
                Ok(Some(m)) => self.inbox.push_back(m),
                Ok(None) => break,
                Err(e) => {
                    eprintln!("ARCNET link {}: {e}; closing it", self.name);
                    self.alive = false;
                    break;
                }
            }
        }
    }

    /// The network messages that have arrived (none before admission).
    pub fn poll(&mut self) -> Vec<Msg> {
        self.pump();
        if !self.admitted {
            return Vec::new();
        }
        self.inbox.drain(..).collect()
    }

    /// Hub side: a node of this remote that would take a packet now.
    pub fn takes(&self, node: u8, broadcast: bool) -> bool {
        self.mirror.get(&node).is_some_and(|f| f & if broadcast { BROADCASTS } else { LISTENING } != 0)
    }

    /// Hub side: this remote has the node at all.
    pub fn has(&self, node: u8) -> bool {
        self.mirror.get(&node).is_some_and(|f| f & PRESENT != 0)
    }

    /// Hub side: send a packet; the receivers it fills stop listening until
    /// the remote says otherwise (one packet per receive enable).
    pub fn deliver(&mut self, packet: &[u8; 512]) {
        let did = packet[1];
        for (&node, f) in self.mirror.iter_mut() {
            if did == 0 && *f & BROADCASTS != 0 || did != 0 && node == did {
                *f &= !(LISTENING | BROADCASTS);
            }
        }
        self.send(&Msg::Rx(Box::new(*packet)));
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// Two ends of an in-memory link.
    #[derive(Clone, Default)]
    pub struct Pipe {
        pub a_to_b: Arc<Mutex<Vec<u8>>>,
        pub b_to_a: Arc<Mutex<Vec<u8>>>,
        pub b_side: bool,
    }

    impl Wire for Pipe {
        fn write(&mut self, bytes: &[u8]) {
            let q = if self.b_side { &self.b_to_a } else { &self.a_to_b };
            q.lock().unwrap().extend_from_slice(bytes);
        }
        fn read(&mut self, into: &mut Vec<u8>) -> bool {
            let q = if self.b_side { &self.a_to_b } else { &self.b_to_a };
            into.append(&mut q.lock().unwrap());
            true
        }
    }

    pub fn pipe() -> (Pipe, Pipe) {
        let a = Pipe::default();
        let b = Pipe { b_side: true, ..a.clone() };
        (a, b)
    }

    #[test]
    fn frames_round_trip_and_split_anywhere() {
        let mut page = [0u8; 512];
        page[0] = 16;
        page[1] = 1;
        page[511] = 0x9D;
        let msgs = vec![
            Msg::Hello(VERSION),
            Msg::Ready { node: 16, flags: 7 },
            Msg::Tx(Box::new(page)),
            Msg::TxDone(true),
            Msg::Rx(Box::new(page)),
            Msg::Recon,
            Msg::Join { want: 2, icon2: true, name: "Lab PC".into() },
            Msg::Welcome { icon2: false, name: "Lab 3".into(), nodes: vec![16, 17] },
            Msg::Refuse("wrong password".into()),
            Msg::Challenge([7; 16]),
            Msg::Proof(proof(&[7; 16], "secret")),
        ];
        let bytes: Vec<u8> = msgs.iter().flat_map(Msg::encode).collect();
        for cut in [1, 2, 3, 517, 600, 1100, 1130] {
            let mut buf = bytes[..cut].to_vec();
            let mut got = Vec::new();
            while let Some(m) = Msg::decode(&mut buf).unwrap() {
                got.push(m);
            }
            buf.extend_from_slice(&bytes[cut..]);
            while let Some(m) = Msg::decode(&mut buf).unwrap() {
                got.push(m);
            }
            assert_eq!(got, msgs, "cut at {cut}");
        }
        assert!(Msg::decode(&mut vec![0, 0]).is_err());
        assert!(Msg::decode(&mut vec![1, 0, 99]).is_err());
    }
}
