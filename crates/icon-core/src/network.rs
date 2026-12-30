//! An ICONET segment: a LEXICON fileserver (slot 0) and ICON workstations
//! (slots 1.., node 15 + slot), each with its boot ROM, NVRAM and printer.
//! What the web page and the desktop apps run; neither adds emulation of its own.
//!
//! Each slot has a machine kind, and each kind its own boot ROM, so a
//! fileserver ROM and a workstation ROM can differ (later: ICON2, ICON3).

use crate::devices::nvram::presets;
use crate::devices::wd1002::Disk;
use crate::lan::Lan;
use crate::machine::{Config, Machine, CPU_HZ, STRAPS_NORMAL};
use crate::nvconfig;

pub const FILESERVER: usize = 0;

/// A 32 KB boot ROM image, or why not.
pub fn check_rom(rom: &[u8]) -> Result<(), String> {
    if rom.len() != 0x8000 {
        return Err("expected a 32 KB ROM image (the two 16 KB EPROMs interleaved, even bytes first)".to_string());
    }
    Ok(())
}

/// Machine kinds a slot can hold. Only the original ICON hardware is emulated so far.
pub const LEXICON: &str = "lexicon";
pub const ICON: &str = "icon";
/// An ICON2 workstation: its own board and the bundled MIT ROM; it needs a
/// release 5.00 fileserver (docs/PLAN-icon2.md).
pub const ICON2: &str = "icon2";
const NODE_KINDS: [&str; 2] = [ICON, ICON2];

pub struct Network {
    lan: Lan,
    /// Draw Math Maze's and iPaint II's pictures in other colours (`recolour`).
    recolour: bool,
    /// Which screens were found to be theirs, by slot.
    recoloured: std::cell::RefCell<std::collections::HashMap<usize, Option<[u8; 4]>>>,
    /// Kind of machine in each slot.
    kinds: Vec<String>,
    /// Boot ROM per machine kind.
    roms: std::collections::HashMap<String, Vec<u8>>,
    /// Memory fitted to every machine: 512, or 1024 for the 1 MB upgrade card.
    ram_kb: u32,
    /// Each slot's own NVRAM, if it has one (see `Rig::nvram`).
    nvram: Vec<Option<[u16; 16]>>,
    /// An ICON2 slot's own NVRAM (32 words), if it has one.
    icon2_nvram: Vec<Option<crate::icon2nv::Words>>,
    /// Which slots have a printer on their parallel port.
    printers: Vec<bool>,
}

impl Default for Network {
    fn default() -> Self {
        Self::new()
    }
}

impl Network {
    /// A segment with the fileserver and one ICON workstation, and no ROMs yet.
        pub fn new() -> Network {
        Network { recolour: true, recoloured: Default::default(), lan: Lan::new(2), kinds: vec![LEXICON.into(), ICON.into()], roms: Default::default(), ram_kb: 512, nvram: vec![None; 2], icon2_nvram: vec![None; 2], printers: vec![true, false] }
    }

    /// Set the boot ROM for one machine kind ("lexicon", "icon"). Machines
    /// pick it up at their next power-on.
    pub fn set_rom(&mut self, kind: &str, rom: &[u8]) -> Result<(), String> {
        check_rom(rom)?;
        self.roms.insert(kind.to_string(), rom.to_vec());
        Ok(())
    }

    /// Memory for machines powered on from now: 512 KB, or 1024 KB (the
    /// CEMCORP 1 MB upgrade card, which needs the Rel 2.11 boot ROM).
    pub fn set_ram_kb(&mut self, kb: u32) {
        self.ram_kb = if kb == 1024 { 1024 } else { 512 };
    }

    pub fn has_rom(&self, kind: &str) -> bool {
        kind == ICON2 || self.roms.contains_key(kind)
    }

    fn is_icon2(&self, slot: usize) -> bool {
        self.kinds.get(slot).is_some_and(|k| k == ICON2)
    }
    fn i2(&self, slot: usize) -> Option<&crate::icon2::Icon2> {
        self.lan.icon2.get(slot)?.as_ref()
    }
    fn i2_mut(&mut self, slot: usize) -> Option<&mut crate::icon2::Icon2> {
        self.lan.icon2.get_mut(slot)?.as_mut()
    }

    /// Number of slots (fileserver plus workstations).
    pub fn slots(&self) -> usize {
        self.lan.nodes.len()
    }

    /// The machine kind in a slot.
    pub fn kind(&self, slot: usize) -> String {
        self.kinds.get(slot).cloned().unwrap_or_default()
    }

    /// Add a powered-off node of the given kind; returns its slot number.
    pub fn add_node(&mut self, kind: &str) -> Result<usize, String> {
        if !NODE_KINDS.contains(&kind) {
            return Err(format!("{kind} nodes are not emulated yet"));
        }
        self.lan.nodes.push(None);
        self.lan.grow();
        self.kinds.push(kind.to_string());
        self.nvram.push(None);
        self.icon2_nvram.push(None);
        self.printers.push(false);
        Ok(self.lan.nodes.len() - 1)
    }

    /// Change an off node's kind: a standalone ICON2 is the first slot made
    /// an ICON2 (with the Disk card, booting from the network's hard disk).
    pub fn set_kind(&mut self, slot: usize, kind: &str) -> Result<(), String> {
        if !NODE_KINDS.contains(&kind) {
            return Err(format!("{kind} nodes are not emulated yet"));
        }
        if self.is_on(slot) {
            return Err("power it off first".into());
        }
        *self.kinds.get_mut(slot).ok_or("no such node")? = kind.to_string();
        Ok(())
    }

    /// Remove the last node if it is off and not the only workstation.
    pub fn remove_last_node(&mut self) -> bool {
        let last = self.lan.nodes.len() - 1;
        if self.lan.nodes.len() <= 2 || self.is_on(last) {
            return false;
        }
        self.lan.nodes.pop();
        self.lan.icon2.truncate(last);
        self.lan.grow();
        self.kinds.pop();
        self.nvram.pop();
        self.icon2_nvram.pop();
        self.printers.pop();
        true
    }

    /// Keep only the first `slots` nodes (at least the fileserver), if the
    /// ones going are off: a solo ICON is the fileserver's board on its own.
    pub fn truncate(&mut self, slots: usize) -> bool {
        let slots = slots.max(1);
        if self.lan.nodes.iter().skip(slots).any(|n| n.is_some()) {
            return false;
        }
        if self.lan.icon2.iter().skip(slots).any(|n| n.is_some()) {
            return false;
        }
        self.lan.nodes.truncate(slots);
        self.lan.icon2.truncate(slots);
        self.lan.grow();
        self.kinds.truncate(slots);
        self.nvram.truncate(slots);
        self.icon2_nvram.truncate(slots);
        self.printers.truncate(slots);
        true
    }

    /// Packets this node has sent or received so far (for its coax light).
    pub fn activity(&self, slot: usize) -> f64 {
        // ICON2 slots count after every ICON slot in the network's books.
        let i = if self.is_icon2(slot) { self.lan.nodes.len() + slot } else { slot };
        self.lan.activity.get(i).copied().unwrap_or(0) as f64
    }

    /// Power a machine on. `host_time` is local wall-clock seconds (for the
    /// fileserver's battery clock); disks are attached separately. Fails if
    /// there is no ROM for the slot's kind.
    pub fn power_on(&mut self, slot: usize, host_time: f64) -> Result<(), String> {
        let Some(kind) = self.kinds.get(slot) else { return Err("no such node".to_string()) };
        if kind == ICON2 {
            // Its own NVRAM, or a workstation with the I/O card on the node an
            // ICON in this slot would have, booting from the fileserver. The
            // card fitted is the one the NVRAM names.
            use crate::icon2::{rom_with_nvram, Icon2, Variant};
            let words = self.icon2_words(slot);
            let mut m = Icon2::new(rom_with_nvram(words));
            m.board.variant = crate::icon2nv::card(&words).unwrap_or(Variant::Video);
            m.board.set_clock(host_time as i64);
            self.lan.power_on_icon2(slot, m);
            return Ok(());
        }
        let rom = self.roms.get(kind).ok_or_else(|| format!("no {kind} ROM loaded"))?.clone();
        let fs = slot == FILESERVER;
        let nvram = self.boot_nvram(slot);
        let mut m = Machine::new(Config {
            rom,
            patch_800k_floppy: false,
            ram_kb: self.ram_kb,
            nvram,
            straps: STRAPS_NORMAL,
            host_time: host_time as i64,
            disk_controller: fs,
        });
        m.board.parallel.online = self.printers.get(slot).copied().unwrap_or(false);
        self.lan.power_on(slot, m);
        Ok(())
    }

    pub fn power_off(&mut self, slot: usize) {
        if self.is_icon2(slot) {
            if let Some(m) = self.lan.icon2.get_mut(slot) {
                *m = None;
            }
            return;
        }
        let builtin = presets::for_slot(slot, self.ram_kb);
        if let (Some(m), Some(own)) = (self.lan.power_off(slot), self.nvram.get_mut(slot)) {
            presets::keep_written(own, m.board.nvram.words, builtin);
        }
    }

    /// The slot's NVRAM now, as a 32-byte image (words low byte first): the
    /// running machine's chip, else what it will power on with.
    pub fn nvram(&self, slot: usize) -> Vec<u8> {
        if self.is_icon2(slot) {
            return crate::icon2nv::to_bin(&self.icon2_words(slot));
        }
        let w = self.m(slot).map(|m| m.board.nvram.words).unwrap_or_else(|| self.boot_nvram(slot));
        nvconfig::to_bin(&w)
    }

    /// The built-in image the slot gets when it has no NVRAM of its own.
    pub fn default_nvram(&self, slot: usize) -> Vec<u8> {
        if self.is_icon2(slot) {
            return crate::icon2nv::to_bin(&self.icon2_default(slot));
        }
        nvconfig::to_bin(&presets::for_slot(slot, self.ram_kb))
    }

    /// True if the slot has its own NVRAM rather than the built-in image.
    pub fn has_own_nvram(&self, slot: usize) -> bool {
        self.nvram.get(slot).is_some_and(|n| n.is_some()) || self.icon2_nvram.get(slot).is_some_and(|n| n.is_some())
    }

    /// Give the slot its own NVRAM (32-byte image), or an empty array to go
    /// back to the built-in image. A running machine's chip changes at once;
    /// the ROM reads it at the next power-on.
    pub fn set_nvram(&mut self, slot: usize, image: &[u8]) -> Result<(), String> {
        if self.is_icon2(slot) {
            // The ROM carries the ICON2's NVRAM: a change takes effect at the next power-on.
            let words = if image.is_empty() { None } else { Some(crate::icon2nv::from_bin(image)?) };
            *self.icon2_nvram.get_mut(slot).ok_or_else(|| "no such node".to_string())? = words;
            return Ok(());
        }
        let words = if image.is_empty() { None } else { Some(nvconfig::from_bin(image)?) };
        let n = self.nvram.get_mut(slot).ok_or_else(|| "no such node".to_string())?;
        *n = words;
        let w = self.boot_nvram(slot);
        if let Some(m) = self.m_mut(slot) {
            m.board.nvram.words = w;
        }
        Ok(())
    }

    /// Attach or remove the printer on a slot's parallel port. With none (or
    /// switched off-line) the ICON waits, as for a real printer off-line.
    pub fn set_printer(&mut self, slot: usize, on: bool) {
        if let Some(p) = self.printers.get_mut(slot) {
            *p = on;
        }
        if let Some(m) = self.m_mut(slot) {
            m.board.parallel.online = on;
        }
    }

    pub fn has_printer(&self, slot: usize) -> bool {
        self.printers.get(slot).copied().unwrap_or(false)
    }

    /// A finished print job from the slot's printer (empty if none): the
    /// bytes sent, once the printer has been idle for 3 emulated seconds.
    pub fn take_printout(&mut self, slot: usize) -> Vec<u8> {
        let idle = (crate::session::PRINT_IDLE * CPU_HZ as f64) as u64;
        self.m_mut(slot).and_then(|m| m.board.parallel.take_job(m.board.cycles, idle)).unwrap_or_default()
    }

    /// The job the slot's printer is printing now, so far.
    pub fn printer_job(&self, slot: usize) -> Vec<u8> {
        self.m(slot).map(|m| m.board.parallel.job.clone()).unwrap_or_default()
    }

    /// The printer received a byte in the last half second.
    pub fn printer_busy(&self, slot: usize) -> bool {
        self.m(slot).is_some_and(|m| m.board.parallel.active(m.board.cycles, CPU_HZ as u64 / 2))
    }

    /// True if the ICON wrote its NVRAM since the last call (then clears the
    /// flag). What it wrote is kept as the slot's own NVRAM, as the real chip
    /// keeps it (see `presets::keep_written`).
    pub fn take_nvram_dirty(&mut self, slot: usize) -> bool {
        let builtin = presets::for_slot(slot, self.ram_kb);
        let Some(m) = self.m_mut(slot) else { return false };
        if !std::mem::take(&mut m.board.nvram.dirty) {
            return false;
        }
        let chip = m.board.nvram.words;
        if let Some(own) = self.nvram.get_mut(slot) {
            presets::keep_written(own, chip, builtin);
        }
        true
    }

    pub fn is_on(&self, slot: usize) -> bool {
        self.lan.nodes.get(slot).is_some_and(|n| n.is_some()) || self.i2(slot).is_some()
    }

    /// ARCNET over IP: the remote computers that joined this network.
    pub fn peers_mut(&mut self) -> &mut Vec<crate::iplink::Peer> {
        &mut self.lan.peers
    }

    /// ARCNET over IP: the link to the hub this network joined.
    pub fn uplink_mut(&mut self) -> &mut Option<crate::iplink::Peer> {
        &mut self.lan.uplink
    }

    /// Exchange packets on the links without running any machine (nothing
    /// is powered, but a link still wants answering).
    /// While a link is open, run in real time (`Lan::keep_pace`).
    pub fn keep_pace(&mut self, on: bool) {
        self.lan.keep_pace = on;
    }

    pub fn poll_links(&mut self) {
        self.lan.network_only();
    }

    /// Run every powered machine for one 60 Hz frame.
    pub fn run_frame(&mut self) {
        self.lan.run((CPU_HZ / 60) as u64);
    }

    /// The NVRAM an ICON2 slot powers on with.
    fn icon2_words(&self, slot: usize) -> crate::icon2nv::Words {
        self.icon2_nvram.get(slot).copied().flatten().unwrap_or_else(|| self.icon2_default(slot))
    }

    /// An ICON2 slot's built-in NVRAM: a workstation with the I/O card (which
    /// has MIDI) on
    /// the node an ICON in this slot would have, booting from node 1; in the
    /// first slot (a standalone ICON2), node 1 with the Disk card, booting
    /// from its hard disk (`icon-cli disk IMG icon2 OUT` makes one).
    fn icon2_default(&self, slot: usize) -> crate::icon2nv::Words {
        if slot == FILESERVER {
            let mut w = crate::icon2nv::workstation(1, 1, crate::icon2::Variant::Disk);
            let _ = crate::icon2nv::set(&mut w, "loaders", "hd");
            return w;
        }
        let node = (self.boot_nvram(slot)[10] >> 8) as u8;
        crate::icon2nv::workstation(node, 1, crate::icon2::Variant::Io)
    }

    fn boot_nvram(&self, slot: usize) -> [u16; 16] {
        self.nvram.get(slot).copied().flatten().unwrap_or_else(|| presets::for_slot(slot, self.ram_kb))
    }
    fn m(&self, slot: usize) -> Option<&Machine> {
        self.lan.nodes.get(slot)?.as_ref()
    }
    fn m_mut(&mut self, slot: usize) -> Option<&mut Machine> {
        self.lan.nodes.get_mut(slot)?.as_mut()
    }

    /// The display as 640x240 RGBA (empty when off).
    pub fn screen(&self, slot: usize) -> Vec<u8> {
        let (mut rgba, four) = if let Some(m) = self.i2(slot) {
            (m.board.render_rgba(), m.board.four_colour_screen())
        } else if let Some(m) = self.m(slot) {
            (m.board.render_rgba(), m.board.four_colour_screen())
        } else {
            return Vec::new();
        };
        if let Some(s) = four.filter(|_| self.recolour) {
            crate::recolour::redraw(&mut rgba, &s, self.recoloured.borrow_mut().entry(slot).or_default());
        }
        rgba
    }

    /// Draw Math Maze's pictures in the colours stored in their files, and
    /// iPaint II's title in green and black (the default), or both in what
    /// the programs set (`recolour` says why).
    pub fn set_recolour(&mut self, on: bool) {
        self.recolour = on;
    }

    /// The text on a machine's screen, as `icon-ci screen` reads it (empty
    /// when off).
    pub fn screen_text(&self, slot: usize) -> String {
        if let Some(m) = self.i2(slot) {
            return m.board.screen_text();
        }
        self.m(slot).map(|m| m.board.screen_text()).unwrap_or_default()
    }

    /// Queue a raw ICON key code (key number; bit 7 set = release).
    pub fn key(&mut self, slot: usize, code: u8) {
        if let Some(m) = self.i2_mut(slot) {
            return m.board.icon_key(code);
        }
        if let Some(m) = self.m_mut(slot) {
            m.board.key(code);
        }
    }

    /// Type ASCII text on a machine's keyboard (`\r` = Enter).
    pub fn type_text(&mut self, slot: usize, text: &str) {
        if let Some(m) = self.i2_mut(slot) {
            return m.board.type_text(text);
        }
        if let Some(m) = self.m_mut(slot) {
            for k in crate::devices::keyboard::type_text(text) {
                m.board.key(k);
            }
        }
    }

    /// Key events still waiting to be sent to a machine's keyboard.
    pub fn keys_pending(&self, slot: usize) -> usize {
        if let Some(m) = self.i2(slot) {
            return m.board.kbd_queue.len();
        }
        self.m(slot).map(|m| m.board.kbd_queue.len()).unwrap_or(0)
    }

    /// Trackball motion in mouse counts (+x right, +y down). The ICON2's
    /// ICON emulator halves host counts; the X chip is select 01, Y is 00.
    pub fn trackball(&mut self, slot: usize, dx: i32, dy: i32) {
        if let Some(m) = self.i2_mut(slot) {
            // a is X (right +), b is Y (up +), measured on the ICON-LOOK pointer
            // (docs/icon2_hardware.md §12); host dy grows downwards.
            return m.board.host_motion(dx, dy);
        }
        if let Some(m) = self.m_mut(slot) {
            m.board.counters[1].motion(dx / 2);
            m.board.counters[0].motion(dy / 2);
        }
    }

    /// Bytes from the host's MIDI keyboard, for machine `slot`: heard from
    /// its synthesizer, and received by its MIDI interface.
    pub fn midi_in(&mut self, slot: usize, bytes: &[u8]) {
        if let Some(m) = self.i2_mut(slot) {
            m.board.midi_in(bytes);
        } else if let Some(m) = self.m_mut(slot) {
            m.board.midi_in(bytes);
        }
    }

    /// Speaker audio from all machines (ICON2s too), mixed, since the last call.
    pub fn audio(&mut self, rate: u32) -> Vec<f32> {
        self.audio_and(rate, None).0
    }

    /// [`Self::audio`], and machine `slot`'s own part of it (a recording has
    /// only the machine it shows).
    pub fn audio_and(&mut self, rate: u32, slot: Option<usize>) -> (Vec<f32>, Vec<f32>) {
        let (mut mix, mut own): (Vec<f32>, Vec<f32>) = Default::default();
        let blocks = self.lan.nodes.iter_mut().enumerate().filter_map(|(i, m)| Some((i, m.as_mut()?.board.take_audio(rate)))).collect::<Vec<_>>();
        let icon2 = self.lan.icon2.iter_mut().enumerate().filter_map(|(i, m)| Some((i, m.as_mut()?.board.take_audio(rate)))).collect::<Vec<_>>();
        for (i, a) in blocks.into_iter().chain(icon2) {
            if slot == Some(i) {
                own = a.clone();
            }
            if mix.len() < a.len() {
                mix.resize(a.len(), 0.0);
            }
            for (o, x) in mix.iter_mut().zip(a) {
                *o += x;
            }
        }
        (mix, own)
    }

    /// Front-panel lights: bit 0 trouble LED lit by the ROM's self-test, bit 1
    /// hard disk, bit 2 floppy, bit 3 receiver armed (network ready), bit 4
    /// the same LED lit by the running system, whose timer drives it (4.10
    /// flickers it, 5.00's fileserver keeps it on).
    pub fn lights(&self, slot: usize) -> u8 {
        let Some(m) = self.m(slot) else { return 0 };
        let a = &m.board.wd.activity;
        let self_test = m.board.fa88_by_rom && m.boot_entry.is_none();
        (m.board.fa88 & 1) << if self_test { 0 } else { 4 }
            | ((a[0] > 0) as u8) << 1
            | ((a[3] > 0) as u8) << 2
            | ((m.board.arcnet.status & 0x80 == 0) as u8) << 3
    }

    pub fn status(&self, slot: usize) -> String {
        let (r, node) = match (self.i2(slot), self.m(slot)) {
            (Some(m), _) => (m.cpu.regs(), m.board.arcnet.node_id),
            (_, Some(m)) => (m.cpu.regs(), m.board.arcnet.node_id),
            _ => return "off".into(),
        };
        format!("node {node} · {:04X}:{:04X}", r.cs, r.ip)
    }

    /// A running machine's node number on the network.
    pub fn node(&self, slot: usize) -> Option<u8> {
        self.i2(slot).map(|m| m.board.arcnet.node_id).or_else(|| self.m(slot).map(|m| m.board.arcnet.node_id))
    }

    pub fn packets(&self) -> f64 {
        self.lan.packets as f64
    }

    /// Insert a floppy image into the fileserver's drive.
    pub fn insert_floppy(&mut self, data: &[u8]) -> Result<(), String> {
        self.insert_floppy_with_protection(data, false)
    }

    pub fn insert_floppy_with_protection(&mut self, data: &[u8], protected: bool) -> Result<(), String> {
        let mut disk = Disk::floppy_from_image(data.to_vec())
            .ok_or_else(|| "unrecognised floppy image size".to_string())?;
        if let Some(m) = self.m_mut(FILESERVER) {
            disk.write_protected = protected;
            m.board.insert_floppy(Some(disk));
        }
        Ok(())
    }

    pub fn eject_floppy(&mut self) {
        if let Some(m) = self.m_mut(FILESERVER) {
            m.board.insert_floppy(None);
        }
    }

    /// Current floppy contents, including what QNX wrote (empty if none).
    pub fn floppy_image(&self) -> Vec<u8> {
        self.m(FILESERVER)
            .and_then(|m| m.board.wd.drives[3].as_ref())
            .map(|d| d.data.clone())
            .unwrap_or_default()
    }

    /// Attach the fileserver's hard disk. Geometry comes from a geometry
    /// record in block 1 when present, otherwise 4 heads x 17 sectors.
    /// A standalone ICON2's (first slot ICON2) goes on its Disk card.
    pub fn attach_hard_disk(&mut self, data: &[u8]) {
        if let Some(m) = self.i2_mut(FILESERVER) {
            m.board.atdisk = Some(crate::devices::atdisk::AtDisk::from_image(data.to_vec()));
            return;
        }
        if let Some(m) = self.m_mut(FILESERVER) {
            m.board.attach_hard_disk(Some(Disk::hard_auto(data.to_vec())));
        }
    }

    /// Current hard disk contents (empty if none).
    pub fn hard_disk_image(&self) -> Vec<u8> {
        if let Some(d) = self.i2(FILESERVER).and_then(|m| m.board.atdisk.as_ref()) {
            return d.data.clone();
        }
        self.m(FILESERVER)
            .and_then(|m| m.board.wd.drives[0].as_ref())
            .map(|d| d.data.clone())
            .unwrap_or_default()
    }

    /// True if the diskette changed since the last call (then clears the flag).
    pub fn take_floppy_dirty(&mut self) -> bool {
        match self.m_mut(FILESERVER).and_then(|m| m.board.wd.drives[3].as_mut()) {
            Some(d) if d.dirty => {
                d.dirty = false;
                true
            }
            _ => false,
        }
    }

    /// True if the hard disk changed since the last call (then clears the flag).
    pub fn take_hard_disk_dirty(&mut self) -> bool {
        if let Some(d) = self.i2_mut(FILESERVER).and_then(|m| m.board.atdisk.as_mut()) {
            return std::mem::take(&mut d.dirty);
        }
        match self.m_mut(FILESERVER).and_then(|m| m.board.wd.drives[0].as_mut()) {
            Some(d) if d.dirty => {
                d.dirty = false;
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod icon2_tests {
    use super::*;

    #[test]
    fn an_icon2_slot_runs_the_bundled_rom_and_takes_icon_keys() {
        let mut net = Network::new();
        let slot = net.add_node(ICON2).unwrap();
        assert!(net.has_rom(ICON2));
        net.power_on(slot, 0.0).unwrap();
        assert!(net.is_on(slot));
        for _ in 0..30 {
            net.run_frame();
        }
        assert_eq!(net.screen(slot).len(), 640 * 240 * 4);
        // ICON 'a' (key 22h) then its release arrive as ICON2 1Eh, F0h 1Eh.
        net.key(slot, 0x22);
        net.key(slot, 0x22 | 0x80);
        assert!(net.keys_pending(slot) >= 3);
        net.power_off(slot);
        assert!(!net.is_on(slot));
        assert!(net.remove_last_node() || net.slots() == 3);
    }

    /// An ICON2 workstation has the I/O card unless its NVRAM says otherwise,
    /// and what the card's MIDI port sends is in the network's sound.
    #[test]
    fn a_new_icon2_workstation_plays_midi_in_the_mix() {
        use crate::cpu::CpuBus;
        use crate::icon2::{SCC_B_CTL, SCC_B_DATA};
        let mut net = Network::new();
        let slot = net.add_node(ICON2).unwrap();
        net.power_on(slot, 0.0).unwrap();
        let b = &mut net.i2_mut(slot).unwrap().board;
        for v in [4, 0x4C, 5, 0x68, 12, 4, 13, 0, 14, 1] {
            b.io_write8(SCC_B_CTL, v);
        }
        for v in [0xC0, 19, 0x90, 69, 127] {
            b.io_write8(SCC_B_DATA, v);
        }
        (0..30).for_each(|_| net.run_frame());
        let (mix, own) = net.audio_and(48_000, Some(slot));
        assert_eq!(mix, own);
        assert!(own[10_000..].iter().any(|x| x.abs() > 0.1), "heard");
    }

    /// An ICON's MPU-401 is heard in the mix too, through the same synthesizer.
    #[test]
    fn an_icon_plays_midi_in_the_mix() {
        use crate::cpu::CpuBus;
        use crate::machine::{MPU_COMMAND, MPU_DATA};
        let mut net = Network::new();
        // A ROM that waits for ever: jmp $ at the reset vector.
        let mut rom = vec![0xFF; 0x8000];
        rom[0x7FF0..0x7FF2].copy_from_slice(&[0xEB, 0xFE]);
        net.set_rom(ICON, &rom).unwrap();
        net.power_on(1, 0.0).unwrap();
        let b = &mut net.m_mut(1).unwrap().board;
        b.io_write8(MPU_COMMAND, 0x3F);
        assert_eq!((b.io_read8(MPU_COMMAND) & 0x80, b.io_read8(MPU_DATA)), (0, 0xFE), "acknowledged");
        for v in [0xC0, 19, 0x90, 69, 127] {
            b.io_write8(MPU_DATA, v);
        }
        (0..30).for_each(|_| net.run_frame());
        let (_, own) = net.audio_and(48_000, Some(1));
        assert!(own[10_000..].iter().any(|x| x.abs() > 0.1), "heard");
    }

    #[test]
    fn a_standalone_icon2_boots_from_the_networks_hard_disk() {
        let mut net = Network::new();
        net.truncate(1);
        net.set_kind(FILESERVER, ICON2).unwrap();
        let nv = crate::icon2nv::from_bin(&net.nvram(FILESERVER)).unwrap();
        assert_eq!(crate::icon2nv::card(&nv), Some(crate::icon2::Variant::Disk));
        assert_eq!(crate::icon2nv::loaders(&nv), vec!["hd"]);
        net.power_on(FILESERVER, 0.0).unwrap();
        let disk = vec![0x5A; 1 << 20];
        net.attach_hard_disk(&disk);
        assert_eq!(net.hard_disk_image(), disk);
        assert!(!net.take_hard_disk_dirty());
        assert!(net.set_kind(FILESERVER, LEXICON).is_err(), "it is on");
    }

    #[test]
    fn host_motion_becomes_icon2_trackball_packets() {
        let mut net = Network::new();
        let slot = net.add_node(ICON2).unwrap();
        net.power_on(slot, 0.0).unwrap();
        let m = net.i2_mut(slot).unwrap();
        m.board.kbd_queue.clear();
        net.trackball(slot, 12, 18); // right and down: +a, -b
        let m = net.i2_mut(slot).unwrap();
        assert_eq!(m.board.kbd_queue.iter().copied().collect::<Vec<u8>>(), [0xF2, 20, 20]);
    }

    /// What the app sends for the mouse buttons and the keys without a letter.
    #[test]
    fn the_icons_own_keys_reach_an_icon2() {
        let mut net = Network::new();
        let slot = net.add_node(ICON2).unwrap();
        net.power_on(slot, 0.0).unwrap();
        let mut sent = |codes: &[u8]| {
            net.i2_mut(slot).unwrap().board.kbd_queue.clear();
            for &c in codes {
                net.key(slot, c);
            }
            net.i2_mut(slot).unwrap().board.kbd_queue.iter().copied().collect::<Vec<u8>>()
        };
        assert_eq!(sent(&[0x45, 0xC5]), [0x49, 0xF0, 0x49], "left ACTION");
        assert_eq!(sent(&[0x52, 0xD2]), [0x56, 0xF0, 0x56], "right ACTION");
        assert_eq!(sent(&[0x47, 0xC7, 0x50, 0xD0]), [0x4A, 0xF0, 0x4A, 0x53, 0xF0, 0x53], "F1, F10");
        assert_eq!(sent(&[0x3D, 0xBD]), [0x43, 0xF0, 0x43], "HELP");
        // An arrow is SHIFT and a keypad key on the ICON; SHIFT may go first.
        assert_eq!(sent(&[0x30, 0x5C, 0xB0, 0xDC]), [0x2A, 0x45, 0xF0, 0x2A, 0xF0, 0x45], "up");
        assert_eq!(sent(&[0x5C, 0xDC]), [0x06, 0xF0, 0x06], "keypad 5");
        assert_eq!(sent(&[0x3F, 0xBF]), [0x39, 0xF0, 0x39, 0x39, 0xF0, 0x39], "CAPS LOCK on, then off");
    }

    #[test]
    fn fast_movement_is_added_up_and_stays_before_a_click() {
        let mut net = Network::new();
        let slot = net.add_node(ICON2).unwrap();
        net.power_on(slot, 0.0).unwrap();
        net.i2_mut(slot).unwrap().board.kbd_queue.clear();
        for _ in 0..20 {
            net.trackball(slot, 3, 0);
        }
        net.key(slot, 0x45);
        let q: Vec<u8> = net.i2_mut(slot).unwrap().board.kbd_queue.iter().copied().collect();
        assert_eq!(q, [0xF1, 5, 0, 0xF1, 95, 0, 0x49]);
    }

    #[test]
    fn icon_keys_map_to_icon2_keys() {
        use crate::icon2::{from_icon_key, keys};
        assert_eq!(from_icon_key(0x22), Some(0x1E)); // a
        assert_eq!(from_icon_key(0x02), Some(0x02)); // 1
        assert_eq!(from_icon_key(0x2D), Some(keys::ENTER));
        assert_eq!(from_icon_key(crate::devices::keyboard::SHIFT), Some(keys::SHIFT));
        assert_eq!(from_icon_key(0x3A), Some(0x34)); // /
    }
}

