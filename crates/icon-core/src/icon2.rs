//! The ICON2 workstation: an 80186 board with its own memory and I/O map.
//! See docs/icon2_hardware.md and docs/PLAN-icon2.md (goal B).
//!
//! What is modelled so far (B2): RAM below F0000, the ARCNET packet RAM at
//! F7800-F7FFF (byte-addressed), the boot ROM at F8000-FFFFF, and an I/O
//! space at F000-F7FF whose ports, until their devices exist, keep the last
//! value written and log every access. The 80186's peripheral control
//! block is the CPU's own; the ROM relocates it to F600.

use crate::cpu::I80186;
use crate::cpu::CpuBus;
use crate::devices::arcnet::Com9026;
use std::collections::HashMap;

/// The ROM's size and place: 32 KB at F8000 (the reset vector is at FFFF0).
pub const ROM_SIZE: usize = 0x8000;
pub const ROM_BASE: u32 = 0xF8000;
/// RAM ends below the I/O-card window; the 5.00 kernel loads itself to end
/// at F7800 (just below the ARCNET RAM).
pub const RAM_TOP: u32 = 0xF0000;
/// The COM9026's 2 KB packet RAM, one byte per address.
pub const ARCNET_RAM: u32 = 0xF7800;

pub struct Board {
    pub ram: Vec<u8>,
    pub rom: Vec<u8>,
    pub arcnet: Com9026,
    /// Ports without a device yet: the last value written (FFh until then).
    pub ports: HashMap<u16, u8>,
    /// Every access to such a port: (port, value, write), for tests and tracing.
    pub port_log: Vec<(u16, u8, bool)>,
    pub cycles: u64,
}

impl Board {
    pub fn new(rom: Vec<u8>) -> Self {
        assert_eq!(rom.len(), ROM_SIZE, "an ICON2 ROM is 32 KB");
        Self { ram: vec![0; RAM_TOP as usize], rom, arcnet: Com9026::default(), ports: HashMap::new(), port_log: Vec::new(), cycles: 0 }
    }
}

impl CpuBus for Board {
    fn mem_read8(&mut self, addr: u32) -> u8 {
        let addr = addr & 0xF_FFFF;
        match addr {
            a if a < RAM_TOP => self.ram[a as usize],
            a if (ARCNET_RAM..ROM_BASE).contains(&a) => self.arcnet.ram[(a - ARCNET_RAM) as usize],
            a if a >= ROM_BASE => self.rom[(a - ROM_BASE) as usize],
            _ => 0xFF,
        }
    }

    fn mem_write8(&mut self, addr: u32, val: u8) {
        let addr = addr & 0xF_FFFF;
        match addr {
            a if a < RAM_TOP => self.ram[a as usize] = val,
            a if (ARCNET_RAM..ROM_BASE).contains(&a) => self.arcnet.ram[(a - ARCNET_RAM) as usize] = val,
            _ => {}
        }
    }

    fn io_read8(&mut self, port: u16) -> u8 {
        let v = self.ports.get(&port).copied().unwrap_or(0xFF);
        self.port_log.push((port, v, false));
        v
    }

    fn io_write8(&mut self, port: u16, val: u8) {
        self.ports.insert(port, val);
        self.port_log.push((port, val, true));
    }
}

/// An ICON2: the CPU and its board.
pub struct Icon2 {
    pub cpu: I80186,
    pub board: Board,
}

impl Icon2 {
    pub fn new(rom: Vec<u8>) -> Self {
        let mut cpu = I80186::default();
        cpu.reset();
        Self { cpu, board: Board::new(rom) }
    }

    /// One instruction; returns its clocks.
    pub fn step(&mut self) -> u32 {
        let c = self.cpu.step(&mut self.board);
        self.board.cycles += c as u64;
        self.board.arcnet.tick(self.board.cycles);
        c
    }

    /// Run for at least `cycles` CPU clocks.
    pub fn run(&mut self, cycles: u64) {
        let end = self.board.cycles + cycles;
        while self.board.cycles < end {
            self.step();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ROM whose reset vector jumps to `code` at F800:0000.
    fn rom_with(code: &[u8]) -> Vec<u8> {
        let mut rom = vec![0xFF; ROM_SIZE];
        rom[..code.len()].copy_from_slice(code);
        rom[0x7FF0..0x7FF5].copy_from_slice(&[0xEA, 0x00, 0x00, 0x00, 0xF8]); // jmp F800:0000
        rom
    }

    #[test]
    fn the_rom_moves_the_pcb_to_f600_and_drives_the_board_ports() {
        let code: &[u8] = &[
            0xBA, 0xFE, 0xFF, // mov dx,FFFE   (the relocation register, PCB at FF00 after reset)
            0xB8, 0xF6, 0x20, // mov ax,20F6   (PCB to I/O F600)
            0xEF, //             out dx,ax
            0xBA, 0xFE, 0xF6, // mov dx,F6FE   (the relocation register at its new place)
            0xED, //             in ax,dx
            0xA3, 0x00, 0x05, // mov [0500],ax
            0xBA, 0x00, 0xF7, // mov dx,F700   (video mode)
            0xB0, 0x27, //       mov al,27
            0xEE, //             out dx,al
            0xC6, 0x06, 0x10, 0x00, 0x5A, // mov byte [0010],5A (RAM)
            0xEB, 0xFE, //       jmp $
        ];
        let mut m = Icon2::new(rom_with(code));
        m.run(10_000);
        assert_eq!(u16::from_le_bytes([m.board.ram[0x500], m.board.ram[0x501]]), 0x20F6, "the PCB answers at F600");
        assert_eq!(m.board.ports.get(&0xF700), Some(&0x27));
        assert!(m.board.port_log.contains(&(0xF700, 0x27, true)));
        assert!(!m.board.port_log.iter().any(|&(p, ..)| (0xF600..0xF700).contains(&p) || p >= 0xFF00), "PCB accesses stay in the CPU");
        assert_eq!(m.board.ram[0x10], 0x5A);
    }

    #[test]
    fn the_arcnet_buffer_is_byte_addressed_at_f7800() {
        let mut b = Board::new(vec![0; ROM_SIZE]);
        b.mem_write8(0xF7801, 0x42);
        assert_eq!(b.arcnet.ram[1], 0x42);
        assert_eq!(b.mem_read8(0xF7801), 0x42);
        b.mem_write8(0xF8000, 1);
        assert_eq!(b.mem_read8(0xF8000), 0, "the ROM is read-only");
    }
}
