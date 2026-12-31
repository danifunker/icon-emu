//! Zilog Z8530 serial controller (SCC): its two channels' registers, and
//! sending and receiving. The transmitter is always ready and never
//! interrupts. Where the bytes go is the board's business: on the ICON2's
//! I/O card, a channel set to MIDI's speed has the synthesizer on it
//! (docs/PLAN-icon2.md, Goal C); a serial port to the host can use the rest.

use std::collections::VecDeque;

/// RR0: transmit buffer empty; transmit underrun (as after a reset).
const RR0_RECEIVED: u8 = 0x01;
const RR0_TX_EMPTY: u8 = 0x04;
const RR0_UNDERRUN: u8 = 0x40;
/// RR1: everything sent, and the residue code 011.
const RR1_ALL_SENT: u8 = 0x07;
/// Received bytes kept (the chip has room for 3, and the ICON2 empties it
/// at each interrupt).
const MAX_RECEIVED: usize = 1024;

#[derive(Clone, Debug, Default)]
pub struct Channel {
    /// The register the next control access is for.
    pointer: u8,
    pub wr: [u8; 16],
    received: VecDeque<u8>,
}

impl Channel {
    fn write_control(&mut self, v: u8) -> Option<(u8, u8)> {
        let reg = std::mem::take(&mut self.pointer);
        if reg != 0 {
            self.wr[reg as usize] = v;
            return Some((reg, v));
        }
        // WR0: the pointer, and a command; "point high" adds 8. The other
        // commands reset interrupts and errors, which never happen here.
        self.pointer = v & 7 | if v & 0x38 == 0x08 { 8 } else { 0 };
        None
    }

    fn read_control(&mut self) -> u8 {
        match std::mem::take(&mut self.pointer) {
            0 | 4 => RR0_TX_EMPTY | RR0_UNDERRUN | if self.received.is_empty() { 0 } else { RR0_RECEIVED },
            1 | 5 => RR1_ALL_SENT,
            2 => self.wr[2],
            r @ (12 | 13 | 15) => self.wr[r as usize],
            _ => 0,
        }
    }

    /// The speed the baud-rate generator gives, from `clock` Hz at its
    /// input; `None` if the generator is off.
    pub fn baud(&self, clock: u32) -> Option<u32> {
        let divider = [1, 16, 32, 64][(self.wr[4] >> 6) as usize];
        let count = u16::from_le_bytes([self.wr[12], self.wr[13]]) as u32;
        (self.wr[14] & 1 != 0).then(|| clock / (2 * divider * (count + 2)))
    }

    fn sends(&self) -> bool {
        self.wr[5] & 0x08 != 0
    }

    /// A received byte is waiting and may interrupt (WR1 bits 3-4, and the
    /// master enable, WR9 bit 3).
    fn interrupts(&self) -> bool {
        !self.received.is_empty() && self.wr[1] & 0x18 != 0 && self.wr[9] & 0x08 != 0
    }
}

/// The two channels, by the chip's names.
pub const A: usize = 0;
pub const B: usize = 1;

#[derive(Clone, Debug, Default)]
pub struct Z8530 {
    pub ch: [Channel; 2],
}

impl Z8530 {
    pub fn write_control(&mut self, ch: usize, v: u8) {
        // WR9 is one register for both channels; bits 7-6 reset them.
        if let Some((9, v)) = self.ch[ch].write_control(v) {
            for (c, bit) in [(A, 0x80), (B, 0x40)] {
                if v & bit != 0 {
                    self.ch[c] = Channel::default();
                }
                self.ch[c].wr[9] = v & 0x3F;
            }
        }
    }

    pub fn read_control(&mut self, ch: usize) -> u8 {
        if ch == A && self.ch[A].pointer & 11 == 3 {
            // RR3: both channels' requests, of which only receiving ever asks.
            self.ch[A].pointer = 0;
            return (self.ch[A].interrupts() as u8) << 5 | (self.ch[B].interrupts() as u8) << 2;
        }
        self.ch[ch].read_control()
    }

    /// A byte arrives; lost if the channel's receiver is off (WR3 bit 0).
    pub fn receive(&mut self, ch: usize, v: u8) {
        let c = &mut self.ch[ch];
        if c.wr[3] & 1 != 0 && c.received.len() < MAX_RECEIVED {
            c.received.push_back(v);
        }
    }

    pub fn irq(&self) -> bool {
        self.ch.iter().any(Channel::interrupts)
    }

    /// A data byte: returned if the channel's transmitter is on, to be sent
    /// at once.
    pub fn write_data(&mut self, ch: usize, v: u8) -> Option<u8> {
        self.ch[ch].sends().then_some(v)
    }

    pub fn read_data(&mut self, ch: usize) -> u8 {
        self.ch[ch].received.pop_front().unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_received_byte_interrupts_until_it_is_read() {
        let mut z = Z8530::default();
        z.receive(B, 1);
        assert_eq!(z.read_control(B) & RR0_RECEIVED, 0, "the receiver is off");
        for (r, v) in [(3u8, 0xC1), (1, 0x10), (9, 0x0A)] {
            z.write_control(B, r);
            z.write_control(B, v);
        }
        z.receive(B, 0x90);
        z.receive(B, 60);
        assert!(z.irq());
        z.write_control(A, 3);
        assert_eq!(z.read_control(A), 0x04, "RR3: channel B received");
        assert_eq!((z.read_control(B) & RR0_RECEIVED, z.read_data(B), z.read_data(B)), (1, 0x90, 60));
        assert!(!z.irq() && z.read_control(B) & RR0_RECEIVED == 0);
    }

    #[test]
    fn registers_go_through_the_pointer_and_wr9_resets() {
        let mut z = Z8530::default();
        assert_eq!(z.write_data(B, 1), None, "the transmitter is off");
        for (r, v) in [(4u8, 0x4C), (5, 0x68), (12, 4), (13, 0), (14, 1)] {
            z.write_control(B, r);
            z.write_control(B, v);
        }
        assert_eq!((z.ch[B].wr[12], z.ch[B].wr[14]), (4, 1), "0C and 0E point high");
        assert_eq!(z.ch[B].baud(6_000_000), Some(31_250));
        assert_eq!(z.read_control(B) & RR0_TX_EMPTY, RR0_TX_EMPTY);
        z.write_control(B, 12);
        assert_eq!((z.read_control(B), z.read_control(B) & 1), (4, 0), "RR12, then RR0 again");
        assert_eq!(z.write_data(B, 0x90), Some(0x90));
        z.write_control(A, 9);
        z.write_control(A, 0x82);
        assert!(z.ch[B].sends(), "channel A's reset leaves B");
        z.write_control(A, 9);
        z.write_control(A, 0xC2);
        assert!(!z.ch[B].sends() && z.ch[B].baud(6_000_000).is_none());
    }
}
