//! An AT (WD1003 / IDE task-file) hard disk at the PC addresses, as the
//! ICON2 Disk card's `icon2_hd.auxi` drives it (docs/icon2_hardware.md §14):
//! 1F0 data (16-bit), 1F1 error, 1F2 sector count, 1F3 sector, 1F4/1F5
//! cylinder, 1F6 drive/head, 1F7 status/command, 3F6 device control and
//! alternate status. Sectors move by programmed I/O; every sector of a read,
//! every sector written and every other command raise the interrupt, which
//! reading the status register clears.
//!
//! Like a real drive it takes a moment: after a command, and after each
//! sector written, it is busy for [`DELAY`] CPU clocks before data is ready
//! or the interrupt comes. Drivers issue a command and then wait for the
//! interrupt; an interrupt at the instant of the command can come before
//! they wait for it (icon2_hd's kernel event is then lost).
//!
//! The disk is a plain image of 512-byte sectors, addressed by cylinder,
//! head and sector in the geometry INITIALIZE DRIVE PARAMETERS (91h) sets,
//! or the drive's own until then.

const BSY: u8 = 0x80;
const DRDY: u8 = 0x40;
const DSC: u8 = 0x10;
const DRQ: u8 = 0x08;
const ERR: u8 = 0x01;
/// CPU clocks a command or a sector takes (about 0.5 ms at 7 MHz).
pub const DELAY: u32 = 4000;

/// What happens when the busy time is up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pending {
    /// Done: no data; DRDY, interrupt.
    Done,
    /// Failed with this error.
    Fail(u8),
    /// The next sector of a read is ready.
    Load,
    /// A written sector is stored; ready for the next, or done.
    Wrote,
    /// IDENTIFY data is ready.
    Identify,
    /// A write may start (no interrupt for the first sector).
    WriteReady,
}
const ABRT: u8 = 0x04;
const IDNF: u8 = 0x10;

#[derive(Debug, Clone)]
pub struct AtDisk {
    pub data: Vec<u8>,
    pub dirty: bool,
    /// The drive's own geometry (reported by IDENTIFY).
    pub cylinders: u16,
    pub heads: u8,
    pub sectors: u8,
    /// Translation in force (after 91h).
    xheads: u8,
    xsectors: u8,
    regs: [u8; 8],
    status: u8,
    int: bool,
    nien: bool,
    buf: Vec<u8>,
    pos: usize,
    left: u32,
    writing: bool,
    lba: u64,
    pending: Option<(Pending, u32)>,
    /// Commands run: (command, cylinder, head, sector, count).
    pub log: Vec<(u8, u16, u8, u8, u8)>,
}

impl AtDisk {
    /// A disk image, with the geometry its ICON drive record gives (sector 0:
    /// +13h heads, +1Ch sectors per track), or 8 heads x 32 sectors.
    pub fn from_image(data: Vec<u8>) -> Self {
        let rec = data.len() >= 512 && data[0x10] == 2;
        let (h, spt) = if rec { (data[0x13], u16::from_le_bytes([data[0x1C], data[0x1D]])) } else { (8, 32) };
        let (h, spt) = if (1..=16).contains(&h) && (1..=255).contains(&spt) { (h, spt as u8) } else { (8, 32) };
        Self::new(data, h, spt)
    }

    /// A disk image with the given geometry (its size is rounded down to
    /// whole cylinders for IDENTIFY; the image itself is used as it is).
    pub fn new(data: Vec<u8>, heads: u8, sectors: u8) -> Self {
        let cylinders = (data.len() / (512 * heads as usize * sectors as usize)).min(0xFFFF) as u16;
        AtDisk {
            data,
            dirty: false,
            cylinders,
            heads,
            sectors,
            xheads: heads,
            xsectors: sectors,
            regs: [0; 8],
            status: DRDY | DSC,
            int: false,
            nien: false,
            buf: Vec::new(),
            pos: 0,
            left: 0,
            writing: false,
            lba: 0,
            pending: None,
            log: Vec::new(),
        }
    }

    pub fn irq(&self) -> bool {
        self.int && !self.nien
    }

    fn drive1(&self) -> bool {
        self.regs[6] & 0x10 != 0
    }

    pub fn read8(&mut self, port: u16) -> u8 {
        match port {
            0x3F6 => {
                if self.drive1() { 0 } else { self.status }
            }
            0x1F0 => self.read16() as u8,
            0x1F7 => {
                self.int = false;
                if self.drive1() { 0 } else { self.status }
            }
            0x1F1..=0x1F6 => self.regs[(port - 0x1F0) as usize],
            _ => 0xFF,
        }
    }

    pub fn write8(&mut self, port: u16, v: u8) {
        match port {
            0x3F6 => {
                self.nien = v & 0x02 != 0;
                if v & 0x04 != 0 {
                    // Software reset.
                    self.status = DRDY | DSC;
                    self.regs[1] = 0x01; // diagnostics passed
                    self.left = 0;
                    self.buf.clear();
                }
            }
            0x1F0 => self.write16(v as u16),
            0x1F7 => self.command(v),
            0x1F1..=0x1F6 => self.regs[(port - 0x1F0) as usize] = v,
            _ => {}
        }
    }

    pub fn read16(&mut self) -> u16 {
        if self.writing || self.status & DRQ == 0 {
            return 0xFFFF;
        }
        let w = u16::from_le_bytes([self.buf[self.pos], self.buf[self.pos + 1]]);
        self.pos += 2;
        if self.pos >= self.buf.len() {
            self.status &= !DRQ;
            self.left = self.left.saturating_sub(1);
            if self.left > 0 {
                self.lba += 1;
                self.busy(Pending::Load);
            }
        }
        w
    }

    pub fn write16(&mut self, w: u16) {
        if !self.writing || self.status & DRQ == 0 {
            return;
        }
        self.buf[self.pos..self.pos + 2].copy_from_slice(&w.to_le_bytes());
        self.pos += 2;
        if self.pos >= 512 {
            let at = self.lba as usize * 512;
            if at + 512 <= self.data.len() {
                self.data[at..at + 512].copy_from_slice(&self.buf);
                self.dirty = true;
            }
            self.left -= 1;
            self.lba += 1;
            self.pos = 0;
            self.busy(Pending::Wrote);
        }
    }

    fn chs(&self) -> (u16, u8, u8) {
        let cyl = self.regs[4] as u16 | (self.regs[5] as u16) << 8;
        (cyl, self.regs[6] & 0x0F, self.regs[3])
    }

    /// The addressed sector, or None if it is outside the disk.
    fn address(&self) -> Option<u64> {
        let (c, h, s) = self.chs();
        if self.regs[6] & 0x40 != 0 {
            let lba = (h as u64) << 24 | (c as u64) << 8 | s as u64;
            return (lba * 512 < self.data.len() as u64).then_some(lba);
        }
        if s == 0 || s > self.xsectors || h >= self.xheads {
            return None;
        }
        let lba = (c as u64 * self.xheads as u64 + h as u64) * self.xsectors as u64 + s as u64 - 1;
        (lba * 512 < self.data.len() as u64).then_some(lba)
    }

    /// Busy for a moment, then `then`.
    fn busy(&mut self, then: Pending) {
        self.status = BSY | DSC;
        self.pending = Some((then, DELAY));
    }

    /// Let `clocks` CPU clocks pass.
    pub fn tick(&mut self, clocks: u32) {
        let Some((then, left)) = self.pending else { return };
        if left > clocks {
            self.pending = Some((then, left - clocks));
            return;
        }
        self.pending = None;
        match then {
            Pending::Done => {
                if self.regs[1] != 0x01 {
                    self.regs[1] = 0;
                }
                self.status = DRDY | DSC;
                self.int = true;
            }
            Pending::Fail(e) => {
                self.regs[1] = e;
                self.status = DRDY | DSC | ERR;
                self.int = true;
            }
            Pending::Load => self.load(),
            Pending::Wrote => {
                self.status = if self.left == 0 { DRDY | DSC } else { DRDY | DSC | DRQ };
                self.int = true;
            }
            Pending::Identify => {
                self.pos = 0;
                self.left = 1;
                self.status = DRDY | DSC | DRQ;
                self.int = true;
            }
            Pending::WriteReady => self.status = DRDY | DSC | DRQ,
        }
    }

    /// Whether a command is still running.
    pub fn is_busy(&self) -> bool {
        self.pending.is_some()
    }

    fn fail(&mut self, error: u8) {
        self.busy(Pending::Fail(error));
    }

    fn done(&mut self) {
        self.busy(Pending::Done);
    }

    fn load(&mut self) {
        let at = self.lba as usize * 512;
        self.buf = self.data.get(at..at + 512).map(|s| s.to_vec()).unwrap_or_else(|| vec![0; 512]);
        self.pos = 0;
        self.status = DRDY | DSC | DRQ;
        self.int = true;
    }

    fn command(&mut self, cmd: u8) {
        let (c, h, s) = self.chs();
        let count = self.regs[2];
        self.log.push((cmd, c, h, s, count));
        self.int = false;
        self.writing = false;
        if self.drive1() {
            return; // no second drive: nothing answers
        }
        let n = if count == 0 { 256 } else { count as u32 };
        match cmd {
            0x10..=0x1F => {
                self.regs[4] = 0;
                self.regs[5] = 0;
                self.done();
            }
            0x20 | 0x21 => match self.address() {
                Some(lba) => {
                    self.lba = lba;
                    self.left = n;
                    self.busy(Pending::Load);
                }
                None => self.fail(IDNF),
            },
            0x30 | 0x31 => match self.address() {
                Some(lba) => {
                    self.lba = lba;
                    self.left = n;
                    self.writing = true;
                    self.buf = vec![0; 512];
                    self.pos = 0;
                    self.busy(Pending::WriteReady); // no interrupt for the first sector
                }
                None => self.fail(IDNF),
            },
            0x40 | 0x41 | 0x70..=0x7F => match self.address() {
                Some(_) => self.done(),
                None => self.fail(IDNF),
            },
            0x90 => {
                self.regs[1] = 0x01;
                self.busy(Pending::Done);
                self.pending = Some((Pending::Done, DELAY));
            }
            0x91 => {
                self.xheads = (self.regs[6] & 0x0F) + 1;
                self.xsectors = count.max(1);
                self.done();
            }
            0xEC => {
                let mut id = [0u16; 256];
                id[0] = 0x0040; // fixed disk
                id[1] = self.cylinders;
                id[3] = self.heads as u16;
                id[4] = 512 * self.sectors as u16;
                id[5] = 512;
                id[6] = self.sectors as u16;
                for (i, pair) in b"ICON-EMU AT DISK        ".chunks(2).enumerate() {
                    id[27 + i] = (pair[0] as u16) << 8 | pair[1] as u16;
                }
                self.buf = id.iter().flat_map(|w| w.to_le_bytes()).collect();
                self.busy(Pending::Identify);
            }
            _ => self.fail(ABRT),
        }
        let _ = BSY;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_writes_sectors_by_chs_as_icon2_hd_does() {
        let mut img = vec![0u8; 4 * 17 * 512 * 10];
        let lba = (3 * 4 + 2) * 17 + 5 - 1; // cylinder 3, head 2, sector 5
        img[lba * 512..lba * 512 + 4].copy_from_slice(b"QNX2");
        let mut d = AtDisk::new(img, 4, 17);
        // icon2_hd 0x7EA: sector, cylinder, drive/head, then the command.
        for (p, v) in [(0x1F2, 1), (0x1F3, 5), (0x1F4, 3), (0x1F5, 0), (0x1F6, 0xA2)] {
            d.write8(p, v);
        }
        d.write8(0x1F7, 0x20);
        assert!(!d.irq() && d.read8(0x3F6) & 0x80 != 0, "busy at first");
        d.tick(DELAY);
        assert!(d.irq());
        assert_eq!(d.read8(0x1F7) & 0x88, 0x08, "data ready, not busy");
        assert!(!d.irq(), "reading the status clears the interrupt");
        let words: Vec<u16> = (0..256).map(|_| d.read16()).collect();
        assert_eq!(&words[..2], &[u16::from_le_bytes(*b"QN"), u16::from_le_bytes(*b"X2")]);
        assert_eq!(d.read8(0x1F7) & 0x08, 0);

        for (p, v) in [(0x1F2, 1), (0x1F3, 1), (0x1F4, 0), (0x1F6, 0xA0)] {
            d.write8(p, v);
        }
        d.write8(0x1F7, 0x30);
        d.tick(DELAY);
        assert_eq!(d.read8(0x3F6) & 0x08, 0x08, "ready for data");
        for i in 0..256 {
            d.write16(i);
        }
        d.tick(DELAY);
        assert!(d.irq() && d.dirty);
        assert_eq!(&d.data[2..4], &[1, 0]);

        d.write8(0x1F7, 0xC4); // read multiple: not supported
        d.tick(DELAY);
        assert_eq!((d.read8(0x1F7) & 0x01, d.read8(0x1F1)), (1, 0x04));
    }
}
