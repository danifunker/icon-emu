//! An ICONET segment: several machines stepped in lockstep, with their
//! COM9026 controllers linked. Token passing is not modelled; a transmit is
//! delivered after a short delay once the chip has queued it:
//! - broadcast (DID 0): copied to every node receiving with broadcasts on;
//!   the sender gets TA without TMA;
//! - unicast to a node that is receiving: delivered, sender gets TA + TMA;
//! - unicast to a node that is not receiving yet: NAK, retried later;
//! - unicast to an absent node: TA without TMA.
//!
//! Stations in other processes join through ARCNET-over-IP links
//! (`iplink`): a hub has `peers`, a remote has an `uplink`.

use crate::devices::arcnet::Com9026;
use crate::icon2::Icon2;
use crate::iplink::{Msg, Peer, BROADCASTS, LISTENING, PRESENT};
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
    /// Hub: remote processes' stations, over ARCNET-over-IP links.
    pub peers: Vec<Peer>,
    /// Remote: the link to the hub that has the rest of the segment.
    pub uplink: Option<Peer>,
    /// Remote: per station, its transmit is with the hub.
    up_sent: Vec<bool>,
    /// Run the links' handshake here: a hub admits every remote and leaves
    /// its node numbers alone; a remote takes any Welcome (`icon-cli`). The
    /// desktop apps run it themselves, to give out node numbers and check a
    /// password.
    pub auto_handshake: bool,
    /// While a link is open, spread each `run` over the wall-clock time it
    /// stands for (`PACE` of it), answering the links in between. Run in one
    /// burst a frame, a packet would wait for the other computer's next
    /// burst, up to a frame each way: a few dozen packets a second. The
    /// desktop apps and `icon-cli serve --hub/--join` turn it on.
    pub keep_pace: bool,
}

/// The share of real time a paced `run` takes: the rest is the frontend's,
/// to draw and take input.
const PACE: f64 = 0.75;
/// How long a paced `run` sleeps between looks at the links.
const LOOK_EVERY: std::time::Duration = std::time::Duration::from_micros(200);

impl Lan {
    pub fn new(slots: usize) -> Self {
        Self { nodes: (0..slots).map(|_| None).collect(), icon2: Vec::new(), clock: 0, tx_seen: vec![None; slots], asked: vec![None; slots], packets: 0, activity: vec![0; slots], peers: Vec::new(), uplink: None, up_sent: vec![false; slots], auto_handshake: false, keep_pace: false }
    }

    /// Keep internal per-slot state in step after `nodes` grows.
    pub fn grow(&mut self) {
        let n = self.nodes.len() + self.icon2.len();
        self.tx_seen.resize(n, None);
        self.asked.resize(n, None);
        self.activity.resize(n, 0);
        self.up_sent.resize(n, false);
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
        // Never on the web page (no links there, and no clock to read).
        let start = (self.keep_pace && (!self.peers.is_empty() || self.uplink.is_some())).then(std::time::Instant::now);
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
            if let Some(start) = start {
                let due = std::time::Duration::from_secs_f64((cycles - left) as f64 / crate::machine::CPU_HZ as f64 * PACE);
                loop {
                    let now = start.elapsed();
                    if now >= due {
                        break;
                    }
                    std::thread::sleep(LOOK_EVERY.min(due - now));
                    self.network();
                }
            }
        }
    }

    /// Exchange packets without running any machine: links still want
    /// answering while every machine here is off.
    pub fn network_only(&mut self) {
        self.network();
    }

    fn network(&mut self) {
        if self.tx_seen.len() < self.stations() {
            self.grow();
        }
        self.revive_receivers();
        self.poll_links();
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
            for p in self.peers.iter_mut().chain(self.uplink.as_mut()) {
                p.send(&Msg::Recon);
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
                if self.up_sent[i] {
                    continue; // with the hub already
                }
                for j in (0..self.stations()).filter(|&j| j != i) {
                    if let Some((c, _)) = self.station(j) {
                        if c.rx_ready(true) {
                            c.deliver(&packet);
                            self.activity[j] += 1;
                        }
                    }
                }
                for p in self.peers.iter_mut().filter(|p| p.mirror.values().any(|f| f & BROADCASTS != 0)) {
                    p.deliver(&packet);
                }
                if !self.send_to_hub(i, &packet) {
                    self.finish(i, false);
                }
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
                None => match self.peers.iter().position(|p| p.has(did)) {
                    Some(p) if self.peers[p].takes(did, false) => {
                        self.peers[p].deliver(&packet);
                        self.finish(i, true);
                    }
                    Some(_) => {} // NAK, as above
                    None => {
                        if !self.up_sent[i] && !self.send_to_hub(i, &packet) {
                            self.finish(i, false);
                        }
                    }
                },
            }
        }
        self.serve_peers();
        self.report_up();
    }

    /// Remote: hand a transmit to the hub, which answers with `TxDone`.
    /// False without an uplink.
    fn send_to_hub(&mut self, i: usize, packet: &[u8; 512]) -> bool {
        let Some(up) = self.uplink.as_mut().filter(|u| u.alive) else { return false };
        up.send(&Msg::Tx(Box::new(*packet)));
        up.waiting.push_back(i);
        self.up_sent[i] = true;
        true
    }

    /// Read every link: receiver reports and transmits from remotes, answers
    /// and packets from the hub.
    fn poll_links(&mut self) {
        if self.auto_handshake {
            self.handshake();
        }
        for p in 0..self.peers.len() {
            for m in self.peers[p].poll() {
                match m {
                    Msg::Ready { node, flags } => {
                        if flags & PRESENT == 0 {
                            self.peers[p].mirror.remove(&node);
                        } else {
                            self.peers[p].mirror.insert(node, flags);
                        }
                    }
                    Msg::Tx(page) => self.peers[p].txq.push_back(page),
                    Msg::Recon => {
                        self.reconfigure_local();
                        for (q, peer) in self.peers.iter_mut().enumerate() {
                            if q != p {
                                peer.send(&Msg::Recon);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        self.peers.retain(|p| {
            if !p.alive {
                eprintln!("ARCNET link {} closed", p.name);
            }
            p.alive
        });
        let Some(up) = self.uplink.as_mut() else { return };
        let mut done = Vec::new();
        let mut recon = false;
        for m in up.poll() {
            match m {
                Msg::TxDone(acked) => {
                    if let Some(i) = up.waiting.pop_front() {
                        done.push((i, acked));
                    }
                }
                Msg::Rx(page) => up.rxq.push_back(page),
                Msg::Recon => recon = true,
                _ => {}
            }
        }
        if !up.alive {
            // The hub went away: everything still with it was never delivered.
            done.extend(up.waiting.drain(..).map(|i| (i, false)));
        }
        for (i, acked) in done {
            self.up_sent[i] = false;
            if self.station(i).is_some_and(|(c, _)| c.pending_tx().is_some()) {
                self.finish(i, acked);
            }
        }
        if recon {
            self.reconfigure_local();
        }
        self.take_from_hub();
    }

    /// `auto_handshake`: admit every remote that joins, take the hub's welcome.
    fn handshake(&mut self) {
        for p in self.peers.iter_mut() {
            p.pump();
            while let Some(m) = p.control.pop_front() {
                if let Msg::Join { .. } = m {
                    p.admitted = true;
                    p.send(&Msg::Welcome { icon2: false, name: String::new(), nodes: Vec::new() });
                }
            }
        }
        let Some(up) = self.uplink.as_mut() else { return };
        up.pump();
        while let Some(m) = up.control.pop_front() {
            match m {
                Msg::Welcome { .. } => up.admitted = true,
                Msg::Refuse(why) => {
                    eprintln!("ARCNET hub {} refused: {why}", up.name);
                    up.alive = false;
                }
                Msg::Challenge(_) => {
                    eprintln!("ARCNET hub {} wants a password; icon-cli can't give one", up.name);
                    up.alive = false;
                }
                _ => {}
            }
        }
    }

    fn reconfigure_local(&mut self) {
        for i in 0..self.stations() {
            if let Some((c, _)) = self.station(i) {
                c.network_reconfigured();
            }
        }
    }

    /// Remote: give packets from the hub to their receivers. One whose
    /// receiver isn't on yet waits (the hub sent it on the last report).
    fn take_from_hub(&mut self) {
        let Some(mut q) = self.uplink.as_mut().map(|u| std::mem::take(&mut u.rxq)) else { return };
        let mut keep = std::collections::VecDeque::new();
        while let Some(page) = q.pop_front() {
            let did = page[1];
            if did == 0 {
                for j in 0..self.stations() {
                    if let Some((c, _)) = self.station(j) {
                        if c.rx_ready(true) {
                            c.deliver(&page);
                            self.activity[j] += 1;
                        }
                    }
                }
                continue;
            }
            let Some(j) = (0..self.stations()).find(|&j| self.station(j).is_some_and(|(c, _)| c.node_id == did)) else { continue };
            let Some((c, now)) = self.station(j) else { continue };
            if c.rx_ready(false) {
                c.deliver(&page);
                if is_boot_request(&page) {
                    self.asked[j] = Some(now);
                }
                self.activity[j] += 1;
            } else {
                keep.push_back(page);
            }
        }
        if let Some(u) = self.uplink.as_mut() {
            u.rxq = keep;
        }
    }

    /// Hub: decide each remote's oldest transmit, as for a local one.
    fn serve_peers(&mut self) {
        for p in 0..self.peers.len() {
            let Some(page) = self.peers[p].txq.front().cloned() else { continue };
            let did = page[1];
            let outcome = if did == 0 {
                for j in 0..self.stations() {
                    if let Some((c, _)) = self.station(j) {
                        if c.rx_ready(true) {
                            c.deliver(&page);
                            self.activity[j] += 1;
                        }
                    }
                }
                for q in (0..self.peers.len()).filter(|&q| q != p) {
                    if self.peers[q].mirror.values().any(|f| f & BROADCASTS != 0) {
                        self.peers[q].deliver(&page);
                    }
                }
                Some(false)
            } else if let Some(j) = (0..self.stations()).find(|&j| self.station(j).is_some_and(|(c, _)| c.node_id == did)) {
                match self.station(j) {
                    Some((c, now)) if c.rx_ready(false) => {
                        c.deliver(&page);
                        if is_boot_request(&page) {
                            self.asked[j] = Some(now);
                        }
                        self.activity[j] += 1;
                        Some(true)
                    }
                    _ => None, // busy: try again next pass
                }
            } else if let Some(q) = (0..self.peers.len()).find(|&q| q != p && self.peers[q].has(did)) {
                if self.peers[q].takes(did, false) {
                    self.peers[q].deliver(&page);
                    Some(true)
                } else {
                    None
                }
            } else {
                Some(false)
            };
            if let Some(acked) = outcome {
                self.peers[p].txq.pop_front();
                self.peers[p].send(&Msg::TxDone(acked));
                self.packets += 1;
            }
        }
    }

    /// Remote: tell the hub about every receiver that changed.
    fn report_up(&mut self) {
        if self.uplink.is_none() {
            return;
        }
        let mut now: std::collections::HashMap<u8, u8> = std::collections::HashMap::new();
        for i in 0..self.stations() {
            if let Some((c, _)) = self.station(i) {
                let f = PRESENT | if c.rx_ready(false) { LISTENING } else { 0 } | if c.rx_ready(true) { BROADCASTS } else { 0 };
                now.insert(c.node_id, f);
            }
        }
        let Some(up) = self.uplink.as_mut() else { return };
        let gone: Vec<u8> = up.reported.keys().filter(|n| !now.contains_key(n)).copied().collect();
        for node in gone {
            up.send(&Msg::Ready { node, flags: 0 });
            up.reported.remove(&node);
        }
        for (node, flags) in now {
            if up.reported.get(&node) != Some(&flags) {
                up.send(&Msg::Ready { node, flags });
                up.reported.insert(node, flags);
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
    /// A remote process's station and the hub's fileserver talk over a link:
    /// a unicast is delivered and acknowledged, a busy receiver is retried
    /// until it listens, and the hub's broadcasts reach the remote.
    #[test]
    fn a_remote_station_reaches_the_hub_and_back() {
        use crate::devices::arcnet::{ST_TA, ST_TMA};
        let (a, b) = crate::iplink::tests::pipe();
        let mut hub = Lan::new(1);
        let mut rem = Lan::new(2);
        hub.peers.push(Peer::new(Box::new(a), "remote"));
        rem.uplink = Some(Peer::new(Box::new(b), "hub"));
        hub.auto_handshake = true;
        rem.auto_handshake = true;
        rem.uplink.as_mut().unwrap().send(&Msg::Join { want: 1, icon2: false, name: "test".into() });
        hub.power_on(0, looping());
        rem.power_on(1, looping());
        fn server(l: &mut Lan) -> &mut Com9026 {
            &mut l.nodes[0].as_mut().unwrap().board.arcnet
        }
        fn ws(l: &mut Lan) -> &mut Com9026 {
            &mut l.nodes[1].as_mut().unwrap().board.arcnet
        }
        server(&mut hub).node_id = 1;
        ws(&mut rem).node_id = 16;
        let run = |hub: &mut Lan, rem: &mut Lan| {
            for _ in 0..200 {
                hub.run(1_000);
                rem.run(1_000);
            }
        };
        // Station 16 sends to the fileserver, whose receiver is off.
        let w = ws(&mut rem);
        w.ram[1..3].copy_from_slice(&[1, 0xF6]);
        w.ram[0xF6..0xFA].copy_from_slice(b"ping");
        w.command(0x03);
        run(&mut hub, &mut rem);
        assert_eq!(ws(&mut rem).read_status() & ST_TA, 0, "held while the receiver is off");
        server(&mut hub).command(0x04);
        run(&mut hub, &mut rem);
        assert_eq!(&server(&mut hub).ram[0xF6..0xFA], b"ping");
        assert_eq!(server(&mut hub).ram[0], 16, "SID");
        assert_eq!(ws(&mut rem).read_status() & (ST_TA | ST_TMA), ST_TA | ST_TMA, "acknowledged");
        // The fileserver broadcasts; station 16 listens for broadcasts in page 1.
        ws(&mut rem).command(0x04 | 1 << 3 | 0x80);
        run(&mut hub, &mut rem);
        let s = server(&mut hub);
        s.ram[0x200 + 1..0x200 + 3].copy_from_slice(&[0, 0xF6]);
        s.ram[0x200 + 0xF6..0x200 + 0xFA].copy_from_slice(b"boot");
        s.command(0x03 | 1 << 3);
        run(&mut hub, &mut rem);
        assert_eq!(&ws(&mut rem).ram[0x200 + 0xF6..0x200 + 0xFA], b"boot");
        assert!(!ws(&mut rem).rx_ready(true), "one packet per receive enable");
        // A unicast to a node nobody has completes unacknowledged.
        let w = ws(&mut rem);
        w.ram[1] = 77;
        w.command(0x03);
        run(&mut hub, &mut rem);
        assert_eq!(ws(&mut rem).read_status() & (ST_TA | ST_TMA), ST_TA);
    }
}
