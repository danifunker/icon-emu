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

use std::collections::{HashMap, VecDeque};

pub const VERSION: u8 = 1;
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
        if n == 0 || n > 513 {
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
        Ok(Some(match f[0] {
            1 => Msg::Hello(byte(1)?),
            2 => Msg::Ready { node: byte(1)?, flags: byte(2)? },
            3 => Msg::Tx(page(&f)?),
            4 => Msg::TxDone(byte(1)? != 0),
            5 => Msg::Rx(page(&f)?),
            6 => Msg::Recon,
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
}

impl Peer {
    pub fn new(wire: Box<dyn Wire>, name: &str) -> Peer {
        let mut p = Peer { wire, inbuf: Vec::new(), alive: true, name: name.into(), mirror: HashMap::new(), txq: VecDeque::new(), rxq: VecDeque::new(), reported: HashMap::new(), waiting: VecDeque::new() };
        p.send(&Msg::Hello(VERSION));
        p
    }

    pub fn send(&mut self, m: &Msg) {
        if self.alive {
            self.wire.write(&m.encode());
        }
    }

    /// Everything that has arrived.
    pub fn poll(&mut self) -> Vec<Msg> {
        let mut out = Vec::new();
        if !self.alive {
            return out;
        }
        if !self.wire.read(&mut self.inbuf) {
            self.alive = false;
        }
        loop {
            match Msg::decode(&mut self.inbuf) {
                Ok(Some(m)) => out.push(m),
                Ok(None) => break,
                Err(e) => {
                    eprintln!("ARCNET link {}: {e}; closing it", self.name);
                    self.alive = false;
                    break;
                }
            }
        }
        out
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
        let msgs = vec![Msg::Hello(VERSION), Msg::Ready { node: 16, flags: 7 }, Msg::Tx(Box::new(page)), Msg::TxDone(true), Msg::Rx(Box::new(page)), Msg::Recon];
        let bytes: Vec<u8> = msgs.iter().flat_map(Msg::encode).collect();
        for cut in [1, 2, 3, 517, 600] {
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
