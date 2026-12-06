//! An ICONET segment: several machines stepped in lockstep, with their
//! COM9026 controllers linked. Token passing is not modelled; a transmit is
//! delivered after a short delay once the chip has queued it:
//! - broadcast (DID 0): copied to every node receiving with broadcasts on;
//!   the sender gets TA without TMA;
//! - unicast to a node that is receiving: delivered, sender gets TA + TMA;
//! - unicast to a node that is not receiving yet: NAK, retried later;
//! - unicast to an absent node: TA without TMA.

use crate::devices::arcnet::Com9026;
use crate::icon2::Icon2;
use crate::machine::Machine;

/// CPU cycles between a transmit being queued and its delivery (~140 us).
const DELIVERY_DELAY: u64 = 1_000;
/// Lockstep slice length in CPU cycles.
const SLICE: u64 = 500;

pub struct Lan {
    pub nodes: Vec<Option<Machine>>,
    /// ICON2 workstations, on the same segment. Network bookkeeping
    /// (`tx_seen`, `activity`) counts them after `nodes`: station
    /// `nodes.len() + k` is `icon2[k]`.
    pub icon2: Vec<Option<Icon2>>,
    /// Per node: when its current transmit was first seen.
    tx_seen: Vec<Option<u64>>,
    pub packets: u64,
    /// Per node: packets it has sent or received (for activity lights).
    pub activity: Vec<u64>,
}

impl Lan {
    pub fn new(slots: usize) -> Self {
        Self { nodes: (0..slots).map(|_| None).collect(), icon2: Vec::new(), tx_seen: vec![None; slots], packets: 0, activity: vec![0; slots] }
    }

    /// Keep internal per-slot state in step after `nodes` grows.
    pub fn grow(&mut self) {
        let n = self.nodes.len() + self.icon2.len();
        self.tx_seen.resize(n, None);
        self.activity.resize(n, 0);
    }

    /// Power on an ICON2 in its own slot `k` (slots grow as needed).
    pub fn power_on_icon2(&mut self, k: usize, mut m: Icon2) {
        m.board.arcnet.networked = true;
        m.board.cycles = self.now();
        if self.icon2.len() <= k {
            self.icon2.resize_with(k + 1, || None);
        }
        self.icon2[k] = Some(m);
        self.grow();
        self.tx_seen[self.nodes.len() + k] = None;
    }

    /// The ARCNET chip and clock of station `i` (ICONs, then ICON2s).
    fn station(&mut self, i: usize) -> Option<(&mut Com9026, u64)> {
        let n = self.nodes.len();
        if i < n {
            self.nodes[i].as_mut().map(|m| (&mut m.board.arcnet, m.board.cycles))
        } else {
            self.icon2.get_mut(i - n).and_then(|m| m.as_mut()).map(|m| (&mut m.board.arcnet, m.board.cycles))
        }
    }

    fn stations(&self) -> usize {
        self.nodes.len() + self.icon2.len()
    }

    pub fn power_on(&mut self, slot: usize, mut m: Machine) {
        m.board.arcnet.networked = true;
        // Line up the new machine's clock with the others so delivery timing works.
        let now = self.now();
        m.board.cycles = now;
        self.nodes[slot] = Some(m);
        self.tx_seen[slot] = None;
    }

    pub fn power_off(&mut self, slot: usize) -> Option<Machine> {
        self.tx_seen[slot] = None;
        self.nodes[slot].take()
    }

    fn now(&self) -> u64 {
        let icons = self.nodes.iter().flatten().map(|m| m.board.cycles);
        icons.chain(self.icon2.iter().flatten().map(|m| m.board.cycles)).max().unwrap_or(0)
    }

    /// Run every powered machine for `cycles` CPU clocks.
    pub fn run(&mut self, cycles: u64) {
        let mut left = cycles;
        while left > 0 {
            let n = left.min(SLICE);
            for m in self.nodes.iter_mut().flatten() {
                m.run(n);
            }
            for m in self.icon2.iter_mut().flatten() {
                m.run(n);
            }
            self.network();
            left -= n;
        }
    }

    fn network(&mut self) {
        if self.tx_seen.len() < self.stations() {
            self.grow();
        }
        // A node that came out of reset makes everyone reconfigure.
        let mut joined = false;
        for i in 0..self.stations() {
            if let Some((c, _)) = self.station(i) {
                joined |= std::mem::take(&mut c.joined);
            }
        }
        if joined {
            for i in 0..self.stations() {
                if let Some((c, _)) = self.station(i) {
                    c.network_reconfigured();
                }
            }
        }
        for i in 0..self.stations() {
            let Some((did, packet, now)) = self.station(i).and_then(|(c, now)| c.pending_tx().map(|(d, p)| (d, p, now))) else {
                self.tx_seen[i] = None;
                continue;
            };
            let seen = *self.tx_seen[i].get_or_insert(now);
            if now < seen + DELIVERY_DELAY {
                continue;
            }
            let sid = packet[0];
            if std::env::var_os("ICON_NET_LOG").is_some() {
                // Short packets: data from offset packet[2] to 256; long: packet[3] (packet[2] = 0) to 512.
                let (start, end) = if packet[2] != 0 { (packet[2] as usize, 256) } else { (packet[3] as usize, 512) };
                let d = &packet[start..end];
                let hex: String = d.iter().take(24).map(|b| format!("{b:02x}")).collect();
                // Readable runs (file names in open requests).
                let text: Vec<String> = d
                    .split(|b| !(0x20..0x7F).contains(b))
                    .filter(|r| r.len() >= 5)
                    .map(|r| String::from_utf8_lossy(r).into_owned())
                    .collect();
                eprintln!("NET t={:.3}s {sid:>3} -> {did:>3} len {:>3}: {hex} {}", now as f64 / crate::machine::CPU_HZ as f64, d.len(), text.join(" | "));
            }
            if did == 0 {
                for j in (0..self.stations()).filter(|&j| j != i) {
                    if let Some((c, _)) = self.station(j) {
                        if c.rx_ready(true) {
                            c.deliver(&packet);
                            self.activity[j] += 1;
                        }
                    }
                }
                self.finish(i, false);
                continue;
            }
            let target = (0..self.stations()).find(|&j| self.station(j).is_some_and(|(c, _)| c.node_id == did && c.node_id != sid));
            match target {
                Some(j) if self.station(j).is_some_and(|(c, _)| c.rx_ready(false)) => {
                    if let Some((c, _)) = self.station(j) {
                        c.deliver(&packet);
                    }
                    self.activity[j] += 1;
                    self.finish(i, true);
                }
                Some(_) => {} // NAK: the receiver is busy; retry at the next pass
                None => self.finish(i, false),
            }
        }
    }

    fn finish(&mut self, i: usize, acked: bool) {
        if let Some((c, _)) = self.station(i) {
            c.complete_tx(acked);
        }
        self.tx_seen[i] = None;
        self.packets += 1;
        self.activity[i] += 1;
    }
}
