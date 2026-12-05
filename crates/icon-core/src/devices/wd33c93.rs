//! WD33C93-class SCSI bus interface controller (the ICON2 I/O card) and
//! simple SCSI disk targets, modelled at the level `/sys/scsi_admin_icon`
//! (release 5.00) drives them. See docs/icon2_hardware.md §10.4 and §11.
//!
//! Host side: writing the address port selects a register; reading it gives
//! the auxiliary status (bit 7 interrupt pending, bit 5 busy, bit 0 data
//! buffer ready); the data port reads or writes the selected register.
//! Register 17h is the SCSI status (reading it clears the interrupt), 18h
//! the command, 19h the data register for byte-by-byte (programmed) phases;
//! 12h-14h hold the transfer count, 15h the target ID, 01h bit 7 picks DMA
//! for data phases (through the ICON2's 80186 DMA channel 1).
//!
//! Every transaction is driven one phase at a time with "transfer info"
//! (20h, or A0h for a single byte), and each phase ends with an interrupt
//! whose status gives the next phase in its low bits (bit 3 = valid):
//! select (06h/07h) -> 11h then 8Ah (command), or 42h when nobody answers;
//! command -> 18h | next; data -> 18h | next; status -> 18h | 7 (message in);
//! message in -> 20h (ACK held), then 03h (negate ACK) -> 85h (disconnect).

const AUX_INT: u8 = 0x80;
const AUX_BSY: u8 = 0x20;
const AUX_DBR: u8 = 0x01;

/// SCSI phases (MCI bits).
const DATA_OUT: u8 = 0;
const DATA_IN: u8 = 1;
const COMMAND: u8 = 2;
const STATUS: u8 = 3;
const MSG_IN: u8 = 7;

/// A SCSI target on LUN 0: a disk (512-byte blocks) or a read-only CD-ROM
/// (2048-byte blocks), each a plain image.
#[derive(Debug, Clone)]
pub struct ScsiDisk {
    pub data: Vec<u8>,
    pub dirty: bool,
    pub cdrom: bool,
    sense_key: u8,
}

impl ScsiDisk {
    pub fn new(data: Vec<u8>) -> Self {
        Self { data, dirty: false, cdrom: false, sense_key: 0 }
    }

    /// A CD-ROM drive holding this ISO image.
    pub fn cdrom(data: Vec<u8>) -> Self {
        Self { cdrom: true, ..Self::new(data) }
    }

    fn block(&self) -> usize {
        if self.cdrom { 2048 } else { 512 }
    }

    fn blocks(&self) -> u32 {
        (self.data.len() / self.block()) as u32
    }
}

/// What one command does: the data it sends (data in) or how many bytes it
/// takes (data out), and its status byte.
enum Plan {
    In(Vec<u8>),
    Out { lba: u32, len: usize },
    Done,
}

#[derive(Debug, Default)]
pub struct Wd33c93 {
    regs: [u8; 0x20],
    addr: u8,
    int: bool,
    busy: bool,
    /// Targets by SCSI ID (0-7).
    pub targets: [Option<ScsiDisk>; 8],
    /// The selected target and where the transaction is.
    target: Option<usize>,
    phase: u8,
    cdb: Vec<u8>,
    data: std::collections::VecDeque<u8>,
    out: Vec<u8>,
    out_lba: u32,
    out_len: usize,
    status_byte: u8,
    /// Bytes left in the current transfer-info command.
    left: u32,
    dma: bool,
    /// An interrupt the target raises once the host has read the last
    /// status (after selection: 8Ah, it wants its command).
    pending_phase: Option<u8>,
    /// Every command a target ran: (SCSI ID, operation code).
    pub log: Vec<(u8, u8)>,
    /// Register accesses, when enabled (debugging).
    pub trace: Option<Vec<String>>,
}

impl Wd33c93 {
    pub fn new() -> Self {
        Self::default()
    }

    /// The INTRQ output.
    pub fn irq(&self) -> bool {
        self.int
    }

    /// DMA request: a data phase in DMA mode with bytes to move.
    pub fn drq(&self) -> bool {
        self.busy && self.dma && self.left > 0 && (self.phase == DATA_IN && !self.data.is_empty() || self.phase == DATA_OUT)
    }

    fn aux(&self) -> u8 {
        let dbr = self.busy && !self.dma && self.left > 0 && match self.phase {
            COMMAND | DATA_OUT => true,
            DATA_IN | STATUS | MSG_IN => !self.data.is_empty(),
            _ => false,
        };
        (if self.int { AUX_INT } else { 0 }) | (if self.busy { AUX_BSY } else { 0 }) | if dbr { AUX_DBR } else { 0 }
    }

    pub fn read_address(&mut self) -> u8 {
        let a = self.aux();
        if let Some(t) = &mut self.trace {
            if t.last().map_or(true, |l| l != &format!("aux {a:02X}")) { t.push(format!("aux {a:02X}")); }
        }
        a
    }

    pub fn write_address(&mut self, v: u8) {
        self.addr = v & 0x1F;
    }

    pub fn read_data(&mut self) -> u8 {
        let a = self.addr;
        let v = self.read_data_inner();
        if let Some(t) = &mut self.trace { t.push(format!("r{a:02X}={v:02X}")); }
        v
    }

    fn read_data_inner(&mut self) -> u8 {
        match self.addr {
            0x17 => {
                self.int = false;
                let s = self.regs[0x17];
                if let Some(p) = self.pending_phase.take() {
                    self.interrupt(p);
                }
                s
            }
            0x19 => self.take_byte(),
            0x12..=0x14 => {
                let shift = 8 * (0x14 - self.addr as u32);
                (self.left >> shift) as u8
            }
            a => self.regs[a as usize],
        }
    }

    pub fn write_data(&mut self, v: u8) {
        if let Some(t) = &mut self.trace { t.push(format!("w{:02X}<{v:02X}", self.addr)); }
        match self.addr {
            0x18 => self.command(v),
            0x19 => self.give_byte(v),
            a => self.regs[a as usize] = v,
        }
    }

    /// A DMA read from the data port (F080): the next byte of a data-in phase.
    pub fn dma_read(&mut self) -> u8 {
        self.take_byte()
    }

    /// A DMA write to the data port: the next byte of a data-out phase.
    pub fn dma_write(&mut self, v: u8) {
        self.give_byte(v);
    }

    fn interrupt(&mut self, status: u8) {
        self.regs[0x17] = status;
        self.int = true;
        self.busy = false;
    }

    fn command(&mut self, v: u8) {
        match v & 0x7F {
            0x00 => {
                // Reset: no target selected, status 00h.
                self.target = None;
                self.interrupt(0x00);
            }
            0x06 | 0x07 => {
                let id = (self.regs[0x15] & 7) as usize;
                if self.targets[id].is_some() && id != (self.regs[0] & 7) as usize {
                    self.target = Some(id);
                    self.phase = COMMAND;
                    self.cdb.clear();
                    // Selection complete; the target then asks for its command.
                    self.interrupt(0x11);
                    self.pending_phase = Some(0x88 | COMMAND);
                } else {
                    self.target = None;
                    self.interrupt(0x42);
                }
            }
            0x20 => {
                // Transfer info: a single byte (bit 7) or the transfer count.
                self.left = if v & 0x80 != 0 {
                    1
                } else {
                    (self.regs[0x12] as u32) << 16 | (self.regs[0x13] as u32) << 8 | self.regs[0x14] as u32
                };
                self.dma = v & 0x80 == 0 && self.regs[1] & 0x80 != 0 && matches!(self.phase, DATA_IN | DATA_OUT);
                self.busy = true;
                self.int = false;
                if self.left == 0 {
                    self.end_of_transfer();
                }
            }
            0x03 => {
                // Negate ACK after the message byte: the target disconnects.
                self.target = None;
                self.interrupt(0x85);
            }
            _ => self.interrupt(0x40 | 0x08 | self.phase),
        }
    }

    fn take_byte(&mut self) -> u8 {
        if !self.busy || self.left == 0 {
            return 0;
        }
        let b = self.data.pop_front().unwrap_or(0);
        self.left -= 1;
        if self.left == 0 || self.data.is_empty() {
            self.end_of_transfer();
        }
        b
    }

    fn give_byte(&mut self, v: u8) {
        if !self.busy || self.left == 0 {
            return;
        }
        self.left -= 1;
        match self.phase {
            COMMAND => {
                self.cdb.push(v);
                let want = match self.cdb[0] >> 5 {
                    0 => 6,
                    1 | 2 => 10,
                    5 => 12,
                    _ => 6,
                };
                if self.cdb.len() >= want {
                    self.left = 0;
                    self.execute();
                    return;
                }
            }
            DATA_OUT => {
                self.out.push(v);
                if self.out.len() >= self.out_len {
                    self.left = 0;
                    self.finish_write();
                    return;
                }
            }
            _ => {}
        }
        if self.left == 0 {
            self.end_of_transfer();
        }
    }

    /// The current transfer-info command has moved its bytes, or the target
    /// changed phase: interrupt with the next phase.
    fn end_of_transfer(&mut self) {
        match self.phase {
            DATA_IN if self.data.is_empty() => self.next_phase(STATUS),
            STATUS if self.data.is_empty() => {
                self.data.push_back(0x00); // command complete
                self.next_phase(MSG_IN)
            }
            MSG_IN if self.data.is_empty() => self.interrupt(0x20), // ACK held until 03h
            p => self.interrupt(0x18 | p),
        }
    }

    fn next_phase(&mut self, p: u8) {
        self.phase = p;
        if p == STATUS {
            self.data.clear();
            self.data.push_back(self.status_byte);
        }
        self.interrupt(0x18 | p);
    }

    /// The command bytes are in: run the command on the selected target.
    fn execute(&mut self) {
        let Some(id) = self.target else { return self.interrupt(0x42) };
        let cdb = std::mem::take(&mut self.cdb);
        self.log.push((id as u8, cdb[0]));
        let plan = Self::plan(self.targets[id].as_mut().unwrap(), &cdb);
        let check = self.targets[id].as_ref().unwrap().sense_key != 0 && cdb[0] != 0x03;
        self.status_byte = if check { 0x02 } else { 0x00 };
        match plan {
            Plan::In(bytes) if !bytes.is_empty() => {
                self.data = bytes.into();
                self.next_phase(DATA_IN);
            }
            Plan::Out { lba, len } if len > 0 => {
                self.out.clear();
                self.out_lba = lba;
                self.out_len = len;
                self.next_phase(DATA_OUT);
            }
            _ => self.next_phase(STATUS),
        }
    }

    fn finish_write(&mut self) {
        if let Some(d) = self.target.and_then(|id| self.targets[id].as_mut()) {
            let at = self.out_lba as usize * 512;
            if at + self.out.len() <= d.data.len() {
                d.data[at..at + self.out.len()].copy_from_slice(&self.out);
                d.dirty = true;
            }
        }
        self.next_phase(STATUS);
    }

    fn plan(d: &mut ScsiDisk, cdb: &[u8]) -> Plan {
        let be32 = |b: &[u8]| u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        let (lba, count) = match cdb[0] {
            0x08 | 0x0A => ((((cdb[1] & 0x1F) as u32) << 16) | (cdb[2] as u32) << 8 | cdb[3] as u32, if cdb[4] == 0 { 256 } else { cdb[4] as u32 }),
            0x28 | 0x2A => (be32(&cdb[2..6]), u16::from_be_bytes([cdb[7], cdb[8]]) as u32),
            _ => (0, 0),
        };
        if cdb[0] != 0x03 {
            d.sense_key = 0;
        }
        let bs = d.block();
        if cdb[1] >> 5 != 0 && cdb[0] != 0x12 && cdb[0] != 0x03 {
            d.sense_key = 5; // only LUN 0
            return Plan::Done;
        }
        match cdb[0] {
            0x00 => Plan::Done, // TEST UNIT READY
            0x03 => {
                // REQUEST SENSE
                let mut s = vec![0u8; 18];
                s[0] = 0x70;
                s[2] = d.sense_key;
                s[7] = 10;
                d.sense_key = 0;
                Plan::In(s)
            }
            0x12 => {
                // INQUIRY: a direct-access disk or a removable CD-ROM; on
                // other LUNs, "no device here" (7Fh).
                let mut s = vec![0u8; 36];
                if cdb[1] >> 5 != 0 {
                    s[0] = 0x7F;
                } else if d.cdrom {
                    s[0] = 5;
                    s[1] = 0x80;
                }
                s[2] = 1;
                s[4] = 31;
                s[8..16].copy_from_slice(b"ICON-EMU");
                s[16..32].copy_from_slice(if d.cdrom { b"CD-ROM          " } else { b"SCSI DISK       " });
                s[32..36].copy_from_slice(b"1.0 ");
                let n = (cdb[4] as usize).clamp(1, 36);
                s.truncate(n);
                Plan::In(s)
            }
            0x25 => {
                // READ CAPACITY
                let mut s = (d.blocks().saturating_sub(1)).to_be_bytes().to_vec();
                s.extend_from_slice(&(bs as u32).to_be_bytes());
                Plan::In(s)
            }
            0x1A => Plan::In(vec![3, 0, 0, 0]), // MODE SENSE: no pages
            0x08 | 0x28 => {
                let (a, n) = (lba as usize * bs, count as usize * bs);
                if a + n > d.data.len() {
                    d.sense_key = 5;
                    return Plan::Done;
                }
                Plan::In(d.data[a..a + n].to_vec())
            }
            0x0A | 0x2A => {
                if d.cdrom {
                    d.sense_key = 7; // DATA PROTECT
                    return Plan::Done;
                }
                if (lba as usize + count as usize) * 512 > d.data.len() {
                    d.sense_key = 5;
                    return Plan::Done;
                }
                Plan::Out { lba, len: count as usize * 512 }
            }
            _ => {
                d.sense_key = 5; // ILLEGAL REQUEST
                Plan::Done
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reg(c: &mut Wd33c93, r: u8, v: u8) {
        c.write_address(r);
        c.write_data(v);
    }
    fn get(c: &mut Wd33c93, r: u8) -> u8 {
        c.write_address(r);
        c.read_data()
    }
    /// Wait for the interrupt and read the status, as scsi_admin_icon's ISR does.
    fn status(c: &mut Wd33c93) -> u8 {
        assert!(c.read_address() & AUX_INT != 0, "an interrupt is pending");
        get(c, 0x17)
    }

    /// One command the way scsi_admin_icon runs it: select, CDB by
    /// programmed I/O, data in by DMA, then the status and message bytes.
    fn run(c: &mut Wd33c93, id: u8, cdb: &[u8], expect: usize) -> (Vec<u8>, u8) {
        reg(c, 0x15, id);
        reg(c, 0x18, 0x07);
        assert_eq!(status(c), 0x11, "selection complete");
        assert_eq!(status(c), 0x8A, "the target wants its command");
        reg(c, 0x12, 0);
        reg(c, 0x13, 0);
        reg(c, 0x14, cdb.len() as u8);
        reg(c, 0x18, 0x20);
        for &b in cdb {
            assert!(c.read_address() & (AUX_BSY | AUX_DBR) == AUX_BSY | AUX_DBR);
            reg(c, 0x19, b);
        }
        let mut s = status(c);
        let mut data = Vec::new();
        if s & 0x0F == 0x08 | DATA_IN {
            reg(c, 0x01, 0x80); // DMA mode
            reg(c, 0x12, 0);
            reg(c, 0x13, (expect >> 8) as u8);
            reg(c, 0x14, expect as u8);
            reg(c, 0x18, 0x20);
            while c.drq() {
                data.push(c.dma_read());
            }
            s = status(c);
        }
        assert_eq!(s, 0x18 | STATUS, "status phase next");
        reg(c, 0x18, 0xA0);
        let st = get(c, 0x19);
        assert_eq!(status(c), 0x18 | MSG_IN);
        reg(c, 0x18, 0xA0);
        assert_eq!(get(c, 0x19), 0x00, "command complete");
        assert_eq!(status(c), 0x20, "ACK held");
        reg(c, 0x18, 0x03);
        assert_eq!(status(c), 0x85, "disconnected");
        (data, st)
    }

    #[test]
    fn a_disk_answers_inquiry_capacity_and_read_and_a_missing_id_times_out() {
        let mut img = vec![0u8; 64 * 512];
        img[512..516].copy_from_slice(b"BLK1");
        let mut c = Wd33c93::new();
        c.targets[2] = Some(ScsiDisk::new(img));
        reg(&mut c, 0x00, 7); // own ID
        reg(&mut c, 0x18, 0x00);
        assert_eq!(status(&mut c), 0x00, "reset");

        reg(&mut c, 0x15, 5);
        reg(&mut c, 0x18, 0x07);
        assert_eq!(status(&mut c), 0x42, "no device at ID 5: selection timeout");

        let (inq, st) = run(&mut c, 2, &[0x12, 0, 0, 0, 36, 0], 255);
        assert_eq!((inq.len(), inq[0], &inq[8..16], st), (36, 0, &b"ICON-EMU"[..], 0));
        let (cap, _) = run(&mut c, 2, &[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], 8);
        assert_eq!(cap, [0, 0, 0, 63, 0, 0, 2, 0]);
        let (blk, _) = run(&mut c, 2, &[0x28, 0, 0, 0, 0, 1, 0, 0, 1, 0], 512);
        assert_eq!(&blk[..4], b"BLK1");
        let (_, st) = run(&mut c, 2, &[0x00, 0, 0, 0, 0, 0], 0);
        assert_eq!(st, 0, "test unit ready: good");
    }

    #[test]
    fn a_cdrom_has_2048_byte_blocks_is_read_only_and_only_lun_0_answers() {
        let mut iso = vec![0u8; 20 * 2048];
        iso[16 * 2048 + 1..16 * 2048 + 6].copy_from_slice(b"CD001");
        let mut c = Wd33c93::new();
        c.targets[1] = Some(ScsiDisk::cdrom(iso));
        let (inq, _) = run(&mut c, 1, &[0x12, 0, 0, 0, 36, 0], 100);
        assert_eq!((inq[0], inq[1], &inq[16..22]), (5, 0x80, &b"CD-ROM"[..]));
        let (inq, _) = run(&mut c, 1, &[0x12, 0x20, 0, 0, 36, 0], 100);
        assert_eq!(inq[0], 0x7F, "LUN 1: no device");
        let (cap, _) = run(&mut c, 1, &[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], 8);
        assert_eq!(cap, [0, 0, 0, 19, 0, 0, 8, 0]);
        let (pvd, st) = run(&mut c, 1, &[0x08, 0, 0, 16, 1, 0], 2048);
        assert_eq!((&pvd[1..6], pvd.len(), st), (&b"CD001"[..], 2048, 0));
        let (_, st) = run(&mut c, 1, &[0x28, 0, 0, 0, 0, 30, 0, 0, 1, 0], 2048);
        assert_eq!(st, 2, "past the end: check condition");
        let (sense, _) = run(&mut c, 1, &[0x03, 0, 0, 0, 18, 0], 18);
        assert_eq!(sense[2], 5, "illegal request");
    }
}
