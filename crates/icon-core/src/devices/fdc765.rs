//! NEC µPD765 / Intel 8272 floppy disk controller at the PC addresses, as
//! the ICON2's Disk card has it (docs/icon2_hardware.md §14): 3F2 digital
//! output register, 3F4 main status, 3F5 data, 3F7 digital input (read) /
//! data rate (write). Drives are plain sector images (360 KB, 720 KB,
//! 1.2 MB, 1.44 MB).
//!
//! Every command runs the 765's three phases: command bytes in, execution
//! (seeks complete at once; sector data moves by DMA, or through the data
//! register when Specify chose non-DMA mode), result bytes out. Seek,
//! recalibrate, reset and every read/write end with the interrupt line
//! raised; Sense Interrupt Status (08h) reports and clears it.

use std::collections::VecDeque;

const MSR_RQM: u8 = 0x80;
const MSR_DIO: u8 = 0x40;
const MSR_NDM: u8 = 0x20;
const MSR_CB: u8 = 0x10;

/// A floppy drive with a disk in it.
#[derive(Debug, Clone)]
pub struct Floppy {
    pub data: Vec<u8>,
    pub dirty: bool,
    pub cylinders: u8,
    pub heads: u8,
    pub sectors: u8,
}

impl Floppy {
    /// A disk image; its size picks the format.
    pub fn new(data: Vec<u8>) -> Result<Self, String> {
        let (c, h, s) = match data.len() {
            368_640 => (40, 2, 9),
            737_280 => (80, 2, 9),
            1_228_800 => (80, 2, 15),
            1_474_560 => (80, 2, 18),
            n => return Err(format!("{n} bytes is not a 360 KB, 720 KB, 1.2 MB or 1.44 MB floppy image")),
        };
        Ok(Self { data, dirty: false, cylinders: c, heads: h, sectors: s })
    }

    fn offset(&self, c: u8, h: u8, r: u8) -> Option<usize> {
        (c < self.cylinders && h < self.heads && r >= 1 && r <= self.sectors)
            .then(|| ((c as usize * self.heads as usize + h as usize) * self.sectors as usize + r as usize - 1) * 512)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Phase {
    #[default]
    Idle,
    Command,
    Exec,
    Result,
}

#[derive(Debug, Default)]
pub struct Fdc765 {
    pub drives: [Option<Floppy>; 4],
    cyl: [u8; 4],
    dor: u8,
    phase: Phase,
    cmd: Vec<u8>,
    result: VecDeque<u8>,
    /// Pending interrupt reports for Sense Interrupt Status: (ST0, cylinder).
    pending: VecDeque<(u8, u8)>,
    int: bool,
    non_dma: bool,
    // The transfer in progress (read: bytes to give; write: bytes taken).
    xfer: VecDeque<u8>,
    writing: bool,
    xfer_len: usize,
    pos: (u8, u8, u8, u8), // drive, cylinder, head, sector being transferred
    eot: u8,
    /// Every command run: (first byte, parameters).
    pub log: Vec<Vec<u8>>,
}

impl Fdc765 {
    pub fn new() -> Self {
        Self::default()
    }

    /// The interrupt line (gated by DOR bit 3, as on the PC).
    pub fn irq(&self) -> bool {
        self.int && self.dor & 0x08 != 0
    }

    /// A DMA request: a DMA-mode transfer wants a byte moved.
    pub fn drq(&self) -> bool {
        self.phase == Phase::Exec && !self.non_dma && (self.writing || !self.xfer.is_empty())
    }

    pub fn read(&mut self, port: u16) -> u8 {
        match port & 7 {
            4 => self.msr(),
            5 => self.read_data(),
            7 => 0x00, // digital input: bit 7 = disk changed (never)
            _ => 0xFF,
        }
    }

    pub fn write(&mut self, port: u16, v: u8) {
        match port & 7 {
            2 => self.write_dor(v),
            5 => self.write_data(v),
            _ => {} // 3F7: data rate; 3F4 (82077 only)
        }
    }

    fn msr(&self) -> u8 {
        match self.phase {
            Phase::Idle => MSR_RQM,
            Phase::Command => MSR_RQM | MSR_CB,
            Phase::Result => MSR_RQM | MSR_DIO | MSR_CB,
            Phase::Exec if self.non_dma => MSR_RQM | MSR_NDM | MSR_CB | if self.writing { 0 } else { MSR_DIO },
            Phase::Exec => MSR_CB,
        }
    }

    fn write_dor(&mut self, v: u8) {
        let was_reset = self.dor & 0x04 == 0;
        self.dor = v;
        if v & 0x04 == 0 {
            // Reset: drop whatever was going on.
            self.phase = Phase::Idle;
            self.cmd.clear();
            self.result.clear();
            self.pending.clear();
            self.int = false;
        } else if was_reset {
            // Out of reset the 765 polls its four drives and interrupts once
            // for each (ST0 = C0h | drive: "ready line changed").
            for d in 0..4u8 {
                self.pending.push_back((0xC0 | d, self.cyl[d as usize]));
            }
            self.int = true;
        }
    }

    fn read_data(&mut self) -> u8 {
        match self.phase {
            Phase::Result => {
                let b = self.result.pop_front().unwrap_or(0);
                self.int = false;
                if self.result.is_empty() {
                    self.phase = Phase::Idle;
                }
                b
            }
            Phase::Exec if self.non_dma && !self.writing => self.dma_read(),
            _ => 0xFF,
        }
    }

    fn write_data(&mut self, v: u8) {
        match self.phase {
            Phase::Idle | Phase::Command => {
                self.cmd.push(v);
                self.phase = Phase::Command;
                if self.cmd.len() == Self::length(self.cmd[0]) {
                    let cmd = std::mem::take(&mut self.cmd);
                    self.log.push(cmd.clone());
                    self.execute(&cmd);
                }
            }
            Phase::Exec if self.non_dma && self.writing => self.dma_write(v),
            _ => {}
        }
    }

    /// Command length in bytes, first byte included.
    fn length(c: u8) -> usize {
        match c & 0x1F {
            0x02 | 0x05 | 0x06 | 0x09 | 0x0C | 0x11 | 0x19 | 0x1D => 9, // read/write/scan
            0x03 => 3,                                                    // specify
            0x04 | 0x07 | 0x0A => 2,                                      // sense drive, recalibrate, read ID
            0x0D => 6,                                                    // format
            0x0F => 3,                                                    // seek
            _ => 1,                                                       // sense interrupt, invalid
        }
    }

    fn finish(&mut self, bytes: &[u8], interrupt: bool) {
        self.result = bytes.iter().copied().collect();
        self.phase = if self.result.is_empty() { Phase::Idle } else { Phase::Result };
        if interrupt {
            self.int = true;
        }
    }

    fn execute(&mut self, c: &[u8]) {
        let ds = (c.get(1).copied().unwrap_or(0) & 3) as usize;
        let head = (c.get(1).copied().unwrap_or(0) >> 2) & 1;
        let present = self.drives[ds].is_some();
        match c[0] & 0x1F {
            0x03 => {
                self.non_dma = c[2] & 1 != 0;
                self.finish(&[], false);
            }
            0x04 => {
                let st3 = ds as u8 | head << 2
                    | if present { 0x20 | 0x08 | if self.cyl[ds] == 0 { 0x10 } else { 0 } } else { 0x80 };
                self.finish(&[st3], false);
            }
            0x07 | 0x0F => {
                let target = if c[0] & 0x1F == 0x07 { 0 } else { c[2] };
                let st0 = if present {
                    self.cyl[ds] = target;
                    0x20 | ds as u8 | head << 2
                } else {
                    0x70 | ds as u8 | head << 2 // abnormal end, seek end, equipment check
                };
                self.pending.push_back((st0, self.cyl[ds]));
                self.finish(&[], true);
            }
            0x08 => match self.pending.pop_front() {
                Some((st0, pcn)) => {
                    self.int = !self.pending.is_empty();
                    self.finish(&[st0, pcn], false);
                }
                None => self.finish(&[0x80], false),
            },
            0x0A => {
                let st0 = ds as u8 | head << 2;
                if present {
                    self.finish(&[st0, 0, 0, self.cyl[ds], head, 1, 2], true);
                } else {
                    self.finish(&[st0 | 0x48, 0x01, 0, self.cyl[ds], head, 1, 2], true);
                }
            }
            0x06 | 0x0C | 0x05 | 0x09 => {
                let writing = matches!(c[0] & 0x1F, 0x05 | 0x09);
                let (cy, hd, r, eot) = (c[2], c[3], c[4], c[6]);
                if !present {
                    return self.finish(&[0x48 | ds as u8 | head << 2, 0, 0, cy, hd, r, c[5]], true);
                }
                self.pos = (ds as u8, cy, hd, r);
                self.eot = eot;
                self.writing = writing;
                self.xfer.clear();
                self.xfer_len = 0;
                self.phase = Phase::Exec;
                if !writing && !self.load_sector() {
                    self.end_transfer(0x40, 0x04); // no data
                }
            }
            0x0D => {
                // Format: take the 4-byte IDs for each sector, fill them.
                let Some(d) = self.drives[ds].as_mut() else {
                    return self.finish(&[0x48 | ds as u8, 0, 0, 0, 0, 0, c[2]], true);
                };
                let (cy, fill) = (self.cyl[ds], c[5]);
                for r in 1..=d.sectors.min(c[3]) {
                    if let Some(o) = d.offset(cy, head, r) {
                        d.data[o..o + 512].fill(fill);
                        d.dirty = true;
                    }
                }
                self.finish(&[ds as u8 | head << 2, 0, 0, cy, head, 1, c[2]], true);
            }
            _ => self.finish(&[0x80], false),
        }
    }

    /// Load the sector at `pos` for reading; false if it doesn't exist.
    fn load_sector(&mut self) -> bool {
        let (d, c, h, r) = self.pos;
        let Some(f) = self.drives[d as usize].as_ref() else { return false };
        match f.offset(c, h, r) {
            Some(o) => {
                self.xfer.extend(&f.data[o..o + 512]);
                true
            }
            None => false,
        }
    }

    fn end_transfer(&mut self, st0_bits: u8, st1: u8) {
        let (d, c, h, r) = self.pos;
        self.finish(&[st0_bits | d | h << 2, st1, 0, c, h, r, 2], true);
    }

    /// Terminal count: the DMA controller has moved everything it was set up for.
    pub fn terminal_count(&mut self) {
        if self.phase == Phase::Exec {
            let (d, c, h, r) = self.pos;
            self.end_transfer(0, 0);
            self.result[5] = r.wrapping_add(1).max(1);
            let _ = (d, c, h);
        }
    }

    /// The next byte of a read (DMA, or the data register in non-DMA mode).
    pub fn dma_read(&mut self) -> u8 {
        if self.phase != Phase::Exec || self.writing {
            return 0xFF;
        }
        let b = self.xfer.pop_front().unwrap_or(0xFF);
        if self.xfer.is_empty() {
            self.advance(false);
        }
        b
    }

    /// The next byte of a write.
    pub fn dma_write(&mut self, v: u8) {
        if self.phase != Phase::Exec || !self.writing {
            return;
        }
        self.xfer.push_back(v);
        if self.xfer.len() == 512 {
            let (d, c, h, r) = self.pos;
            let bytes: Vec<u8> = self.xfer.drain(..).collect();
            if let Some(f) = self.drives[d as usize].as_mut() {
                if let Some(o) = f.offset(c, h, r) {
                    f.data[o..o + 512].copy_from_slice(&bytes);
                    f.dirty = true;
                }
            }
            self.advance(true);
        }
    }

    /// One sector done: on to the next, or the end of the track (EOT).
    fn advance(&mut self, _writing: bool) {
        let (d, c, h, r) = self.pos;
        if r >= self.eot {
            self.pos = (d, c, h, r);
            // The real chip stops at EOT and reports end of cylinder; DMA
            // users stop it first with terminal count.
            self.end_transfer(0x40, 0x80);
            return;
        }
        self.pos = (d, c, h, r + 1);
        if !self.writing && !self.load_sector() {
            self.end_transfer(0x40, 0x04);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(f: &mut Fdc765, bytes: &[u8]) -> Vec<u8> {
        for &b in bytes {
            assert_eq!(f.msr() & (MSR_RQM | MSR_DIO), MSR_RQM, "ready for a command byte");
            f.write_data(b);
        }
        let mut out = Vec::new();
        while f.msr() & (MSR_RQM | MSR_DIO) == MSR_RQM | MSR_DIO {
            out.push(f.read_data());
        }
        out
    }

    #[test]
    fn reset_reports_four_drives_then_an_empty_controller_answers() {
        let mut f = Fdc765::new();
        f.write_dor(0x00);
        f.write_dor(0x0C);
        assert!(f.irq());
        for d in 0..4 {
            assert_eq!(cmd(&mut f, &[0x08]), [0xC0 | d, 0]);
        }
        assert!(!f.irq());
        assert_eq!(cmd(&mut f, &[0x08]), [0x80], "nothing pending");
        assert_eq!(cmd(&mut f, &[0x03, 0xDF, 0x02]), [] as [u8; 0]);
        assert!(cmd(&mut f, &[0x07, 0x00]).is_empty());
        assert_eq!(cmd(&mut f, &[0x08]), [0x70, 0], "no drive: equipment check");
    }

    #[test]
    fn a_drive_seeks_and_reads_a_sector_by_dma() {
        let mut img = vec![0u8; 737_280];
        let at = ((2 * 2 + 1) * 9 + 3 - 1) * 512; // cylinder 2, head 1, sector 3
        img[at..at + 4].copy_from_slice(b"ICON");
        let mut f = Fdc765::new();
        f.drives[0] = Some(Floppy::new(img).unwrap());
        f.write_dor(0x1C);
        for _ in 0..4 {
            cmd(&mut f, &[0x08]);
        }
        cmd(&mut f, &[0x0F, 0x04, 2]);
        assert_eq!(cmd(&mut f, &[0x08]), [0x24, 2]);
        for b in [0xE6, 0x04, 2, 1, 3, 2, 3, 0x1B, 0xFF] {
            f.write_data(b);
        }
        let mut got = Vec::new();
        while f.drq() {
            got.push(f.dma_read());
        }
        assert_eq!(&got[..4], b"ICON");
        assert_eq!(got.len(), 512);
        assert!(f.irq());
        let res: Vec<u8> = (0..7).map(|_| f.read_data()).collect();
        assert_eq!(&res[3..5], [2, 1]);
    }
}
