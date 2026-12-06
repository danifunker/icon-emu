//! The Disk card's serial real-time clock, as release 5.00's `misl.icon2`
//! drives it (int 5Ch 4Ah/4Bh, its code at 0x31B–0x4B4; docs/icon2_hardware.md
//! §14). Which chip it is isn't known; this is its protocol.
//!
//! F040 bit 2 is chip select (active low), bit 1 data to the clock, bit 0
//! the shift clock. A command byte goes out MSB first, each bit taken on the
//! clock's rising edge: register | 00h to read, register | A0h to write.
//! A read then shifts eight bits back on F042 bit 6, each presented after a
//! falling edge; a write shifts in eight more bits. Raising chip select ends
//! the transfer. Registers 20h–26h: seconds, minutes, hours (bit 7 = 12-hour
//! mode, bit 5 = PM; this clock keeps 24 hours), weekday + 1, date, month,
//! year (two digits), all BCD (the board's side does the conversion).

#[derive(Debug, Default, Clone)]
pub struct SerialRtc {
    latch: u8,
    shift: u8,
    bits: u8,
    cmd: Option<u8>,
    out: u8,
    /// The data line back to the CPU (F042 bit 6).
    pub data: bool,
}

/// What the clock reads and writes: the seven registers as values.
pub trait Clock {
    fn get(&mut self) -> [u8; 7];
    fn set(&mut self, regs: [u8; 7]);
}

impl SerialRtc {
    pub fn latch(&self) -> u8 {
        self.latch
    }

    pub fn write(&mut self, v: u8, clock: &mut impl Clock) {
        let prev = self.latch;
        self.latch = v;
        if v & 0x04 != 0 {
            // Deselected: the next transfer starts with a command.
            self.bits = 0;
            self.cmd = None;
            return;
        }
        let rising = prev & 1 == 0 && v & 1 != 0;
        let falling = prev & 1 != 0 && v & 1 == 0;
        match self.cmd {
            Some(c) if c & 0x80 == 0 => {
                // Reading: present the next bit after each falling edge.
                if falling {
                    self.data = self.out & 0x80 != 0;
                    self.out <<= 1;
                }
            }
            _ if rising => {
                self.shift = self.shift << 1 | (v >> 1) & 1;
                self.bits += 1;
                if self.bits < 8 {
                    return;
                }
                self.bits = 0;
                match self.cmd {
                    None => {
                        self.cmd = Some(self.shift);
                        if self.shift & 0x80 == 0 {
                            self.out = Self::reg(clock, self.shift);
                        }
                    }
                    Some(c) => {
                        let r = (c & 0x3F) as usize;
                        if (0x20..0x27).contains(&r) {
                            let mut regs = clock.get();
                            regs[r - 0x20] = self.shift;
                            clock.set(regs);
                        }
                        self.cmd = None;
                    }
                }
            }
            _ => {}
        }
    }

    fn reg(clock: &mut impl Clock, cmd: u8) -> u8 {
        let r = (cmd & 0x3F) as usize;
        if (0x20..0x27).contains(&r) { clock.get()[r - 0x20] } else { 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed([u8; 7]);
    impl Clock for Fixed {
        fn get(&mut self) -> [u8; 7] {
            self.0
        }
        fn set(&mut self, r: [u8; 7]) {
            self.0 = r;
        }
    }

    // misl.icon2 0x490: one byte out, MSB first.
    fn send(rtc: &mut SerialRtc, c: &mut Fixed, mut b: u8) {
        for _ in 0..8 {
            let d = (b >> 7) << 1;
            b <<= 1;
            rtc.write(d | 1, c);
            rtc.write(d, c);
            rtc.write(d | 1, c);
        }
    }

    // misl.icon2 0x448: read register r.
    fn read(rtc: &mut SerialRtc, c: &mut Fixed, r: u8) -> u8 {
        rtc.write(rtc.latch() & !4, c);
        send(rtc, c, r);
        let mut v = 0u8;
        for _ in 0..8 {
            let l = rtc.latch() & !1;
            rtc.write(l, c);
            v = v << 1 | rtc.data as u8;
            rtc.write(l | 1, c);
        }
        rtc.write(7, c);
        v
    }

    #[test]
    fn reads_and_writes_registers_as_misl_icon2_does() {
        let mut c = Fixed([56, 34, 12, 3, 28, 10, 94]);
        let mut rtc = SerialRtc::default();
        rtc.write(7, &mut c);
        assert_eq!((0x20..0x27).map(|r| read(&mut rtc, &mut c, r)).collect::<Vec<_>>(), [56, 34, 12, 3, 28, 10, 94]);
        // misl.icon2 0x423: write register 21h = 45.
        rtc.write(rtc.latch() & !4, &mut c);
        send(&mut rtc, &mut c, 0x21 | 0xA0);
        send(&mut rtc, &mut c, 45);
        rtc.write(7, &mut c);
        assert_eq!(read(&mut rtc, &mut c, 0x21), 45);
    }
}
