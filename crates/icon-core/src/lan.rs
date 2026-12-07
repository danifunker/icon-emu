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
/// How long a node may leave its receiver off after a boot request before
/// `revive_receivers` turns it on (1 s; a boot server takes 1 ms).
const DROPPED_REQUEST: u64 = crate::machine::CPU_HZ as u64;
/// Lockstep slice length in CPU cycles.
const SLICE: u64 = 500;

pub struct Lan {
    pub nodes: Vec<Option<Machine>>,
    /// ICON2 workstations, on the same segment. Network bookkeeping
    /// (`tx_seen`, `activity`) counts them after `nodes`: station
    /// `nodes.len() + k` is `icon2[k]`.
    pub icon2: Vec<Option<Icon2>>,
    /// The segment's time in CPU cycles. Machines run up to it, so one that
    /// went past the end of a slice (an instruction is never split) runs that
    /// much less in the next: counted from each machine's own clock, every
    /// slice added its overshoot and the machines ran 1 to 2% fast.
    clock: u64,
    /// Per node: when its current transmit was first seen.
    tx_seen: Vec<Option<u64>>,
    /// Per node: when it last received a boot request, until its receiver is
    /// on again.
    asked: Vec<Option<u64>>,
    pub packets: u64,
    /// Per node: packets it has sent or received (for activity lights).
    pub activity: Vec<u64>,
}

impl Lan {
    pub fn new(slots: usize) -> Self {
        Self { nodes: (0..slots).map(|_| None).collect(), icon2: Vec::new(), clock: 0, tx_seen: vec![None; slots], asked: vec![None; slots], packets: 0, activity: vec![0; slots] }
    }

    /// Keep internal per-slot state in step after `nodes` grows.
    pub fn grow(&mut self) {
        let n = self.nodes.len() + self.icon2.len();
        self.tx_seen.resize(n, None);
        self.asked.resize(n, None);
        self.activity.resize(n, 0);
    }

    /// Power on an ICON2 in its own slot `k` (slots grow as needed).
    pub fn power_on_icon2(&mut self, k: usize, mut m: Icon2) {
        m.board.arcnet.networked = true;
        self.restart_if_all_off();
        m.board.cycles = self.clock;
        m.board.audio_restart();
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
        self.restart_if_all_off();
        m.board.cycles = self.clock;
        m.board.audio_restart();
        self.nodes[slot] = Some(m);
        self.tx_seen[slot] = None;
    }

    pub fn power_off(&mut self, slot: usize) -> Option<Machine> {
        self.tx_seen[slot] = None;
        self.nodes[slot].take()
    }

    /// Time starts afresh with the first machine switched on.
    fn restart_if_all_off(&mut self) {
        if self.nodes.iter().all(Option::is_none) && self.icon2.iter().all(Option::is_none) {
            self.clock = 0;
        }
    }

    /// Run every powered machine for `cycles` CPU clocks.
    pub fn run(&mut self, cycles: u64) {
        let mut left = cycles;
        while left > 0 {
            let n = left.min(SLICE);
            self.clock += n;
            for m in self.nodes.iter_mut().flatten() {
                m.run_until(self.clock);
            }
            for m in self.icon2.iter_mut().flatten() {
                m.run_until(self.clock);
            }
            self.network();
            left -= n;
        }
    }

    fn network(&mut self) {
        if self.tx_seen.len() < self.stations() {
            self.grow();
        }
        self.revive_receivers();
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
                    if is_boot_request(&packet) {
                        self.asked[j] = Some(now);
                    }
                    self.activity[j] += 1;
                    self.finish(i, true);
                }
                Some(_) => {} // NAK: the receiver is busy; retry at the next pass
                None => self.finish(i, false),
            }
        }
    }

    /// The fileserver's network driver turns its receiver on about 5 seconds
    /// before its boot server runs. A boot request in between is dropped, and
    /// the driver returns without turning the receiver on again (release 5.00,
    /// net driver 0x1F9D: no task has the boot server's name), so a
    /// workstation switched on too early would cut the fileserver off from
    /// every workstation until it is restarted. The emulator turns it on.
    fn revive_receivers(&mut self) {
        for i in 0..self.stations() {
            let Some(at) = self.asked[i] else { continue };
            match self.station(i) {
                Some((c, now)) if c.receiver_left_off() => {
                    if now < at + DROPPED_REQUEST {
                        continue;
                    }
                    c.listen_again();
                }
                _ => {}
            }
            self.asked[i] = None;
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

/// A workstation ROM's request for a system to boot: `FF FF 00 03 n 00 's'
/// 'e' 'g' type`, in a short packet.
fn is_boot_request(packet: &[u8; 512]) -> bool {
    let at = packet[2] as usize;
    at != 0 && packet[at..].starts_with(&[0xFF, 0xFF, 0x00, 0x03]) && packet[at + 6..].starts_with(b"seg")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::{Config, CPU_HZ, STRAPS_NORMAL};

    /// An ICON whose ROM is one endless loop of slow instructions.
    fn looping() -> Machine {
        let mut rom = vec![0x90; 0x8000];
        rom[..6].copy_from_slice(&[0xB1, 0x1F, 0xD3, 0xE0, 0xEB, 0xFC]); // mov cl,31; shl ax,cl; jmp $-2
        rom[0x7FF0..0x7FF5].copy_from_slice(&[0xEA, 0x00, 0x00, 0x00, 0xF8]); // jmp F800:0000
        Machine::new(Config { rom, patch_800k_floppy: false, ram_kb: 512, nvram: crate::devices::nvram::presets::workstation(), straps: STRAPS_NORMAL, host_time: 0, disk_controller: false })
    }

    /// Slices do not add up their overshoot: after ten seconds each machine
    /// is within an instruction or so of ten seconds, and they stay together.
    #[test]
    fn machines_keep_the_segments_time() {
        let mut lan = Lan::new(2);
        lan.power_on(0, looping());
        let frame = CPU_HZ as u64 / 60;
        for i in 0..600u64 {
            if i == 300 {
                lan.power_on(1, looping());
            }
            lan.run(frame);
        }
        for m in lan.nodes.iter().flatten() {
            let over = m.board.cycles - 600 * frame;
            assert!(over < 200, "{over} cycles ahead");
        }
    }

    /// A machine switched on later has only its own time's sound to give,
    /// and time starts again once every machine has been off.
    #[test]
    fn a_later_machine_starts_its_sound_at_power_on() {
        let mut lan = Lan::new(2);
        lan.power_on(0, looping());
        lan.run(CPU_HZ as u64);
        lan.power_on(1, looping());
        lan.run(CPU_HZ as u64 / 10);
        let n = lan.nodes[1].as_mut().unwrap().board.take_audio(48_000).len();
        assert!((4_700..4_900).contains(&n), "{n} samples for a tenth of a second");
        lan.power_off(0);
        lan.power_off(1);
        lan.power_on(0, looping());
        assert_eq!(lan.nodes[0].as_ref().unwrap().board.cycles, 0);
    }

    /// A boot request whose receiver never turns on again (the fileserver's
    /// driver, before its boot server runs) does not cut that node off; any
    /// other packet leaves its receiver to the driver.
    #[test]
    fn a_dropped_boot_request_leaves_the_fileserver_reachable() {
        for (kind, heard_again) in [(*b"seg", true), (*b"xyz", false)] {
            let mut lan = Lan::new(2);
            for i in 0..2 {
                lan.power_on(i, looping());
                let c = &mut lan.nodes[i].as_mut().unwrap().board.arcnet;
                c.node_id = 1 + i as u8;
                c.command(0x1E);
            }
            let server = &mut lan.nodes[0].as_mut().unwrap().board.arcnet;
            server.command(0x04);
            server.write_mask(0x80);
            let ask = &mut lan.nodes[1].as_mut().unwrap().board.arcnet;
            ask.ram[1..3].copy_from_slice(&[1, 0xF6]);
            ask.ram[0xF6..0xFC].copy_from_slice(&[0xFF, 0xFF, 0, 3, 5, 0]);
            ask.ram[0xFC..0xFF].copy_from_slice(&kind);
            ask.command(0x03);
            lan.run(CPU_HZ as u64 / 10);
            let server = &mut lan.nodes[0].as_mut().unwrap().board.arcnet;
            assert!(server.receiver_left_off(), "the request arrived");
            server.write_mask(0); // the driver's interrupt handler, and no more
            lan.run(CPU_HZ as u64 * 3 / 2);
            let server = &lan.nodes[0].as_ref().unwrap().board.arcnet;
            assert_eq!((server.rx_ready(false), server.mask == 0x80), (heard_again, heard_again));
        }
    }
}
