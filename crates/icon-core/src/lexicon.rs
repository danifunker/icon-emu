//! Boot a release 5.00 system from a LEXICON (ICON1 fileserver) hard disk of
//! any size. See docs/PLAN-icon2.md (goal A) and docs/atp_fileserver.md.
//!
//! The ICON ROM loads `+04` sectors from 1-based block `+02` of the drive
//! record to 7000:0000 and far-calls them, after checking that byte 0 is
//! `E8` and that the call lands on `58` (POP AX). 5.00's own ICON1 loader is
//! not on the disks we have, so `lexload` (lexload.asm) stands in for it: it
//! reads a ready-made kernel + auxi image from the reserved sectors before
//! the first partition, through the WD1002, and jumps to the kernel.

/// The assembled loader (`nasm -f bin -o lexload.bin lexload.asm`).
pub const LOADER: &[u8] = include_bytes!("lexload.bin");

/// Where the loader's parameter block starts, after `call start` and the magic.
const PARM: usize = 0x0B;
const MAGIC: &[u8] = b"LEXLOAD1";

/// What the loader reads and how it hands over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoaderParams {
    /// First sector of the image (0-based) and its length in sectors.
    pub image_sector: u16,
    pub image_sectors: u16,
    /// Segment the image is read to (a 5.00 kernel's header +2: 0060).
    pub dest_segment: u16,
    /// Drive geometry, as in the drive record (+18, +1C, +1E).
    pub sectors_per_cylinder: u16,
    pub sectors_per_track: u16,
    pub first_sector: u16,
    /// Entry point, ES:BX, AX and CX at the jump to the kernel.
    pub entry: (u16, u16),
    pub es_bx: (u16, u16),
    pub ax: u16,
    pub cx: u16,
}

impl LoaderParams {
    /// The loader with these parameters filled in, padded to a sector.
    pub fn loader_sector(&self) -> [u8; 512] {
        let mut out = [0u8; 512];
        out[..LOADER.len()].copy_from_slice(LOADER);
        let words = [
            self.image_sector,
            self.image_sectors,
            self.dest_segment,
            self.sectors_per_cylinder,
            self.sectors_per_track,
            self.first_sector,
            self.entry.1,
            self.entry.0,
            self.es_bx.1,
            self.es_bx.0,
            self.ax,
            self.cx,
        ];
        for (i, w) in words.iter().enumerate() {
            out[PARM + 2 * i..PARM + 2 * i + 2].copy_from_slice(&w.to_le_bytes());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loader_is_what_the_rom_accepts() {
        // byte 0 = E8 (CALL rel16), and the call lands on 58 (POP AX).
        assert_eq!(LOADER[0], 0xE8);
        let target = 3 + u16::from_le_bytes([LOADER[1], LOADER[2]]) as usize;
        assert_eq!(LOADER[target], 0x58);
        assert_eq!(&LOADER[3..PARM], MAGIC);
        assert!(LOADER.len() <= 512);
    }

    /// A small 8-head disk with the loader at block 17 and a fake kernel at
    /// sector 32 that stores AX, CX, ES and BX at 0060:0100 and stops.
    fn boot_disk() -> Vec<u8> {
        let (heads, spt, cyls) = (8u16, 32u16, 40u32);
        let total = cyls * heads as u32 * spt as u32;
        let mut img = vec![0u8; total as usize * 512];
        let s0 = &mut img[..512];
        s0[0x02..0x04].copy_from_slice(&17u16.to_le_bytes());
        s0[0x04..0x06].copy_from_slice(&1u16.to_le_bytes());
        s0[0x10] = 2;
        s0[0x11] = 1;
        s0[0x13] = heads as u8;
        s0[0x14..0x18].copy_from_slice(&total.to_le_bytes());
        s0[0x18..0x1C].copy_from_slice(&((heads * spt) as u32).to_le_bytes());
        s0[0x1C..0x1E].copy_from_slice(&spt.to_le_bytes());
        s0[0x2F] = 3;
        s0[0x1FE] = 0x55;
        s0[0x1FF] = 0xAA;
        let p = LoaderParams {
            image_sector: 300, // cylinder 1, head 1: exercises the CHS arithmetic
            image_sectors: 1,
            dest_segment: 0x0060,
            sectors_per_cylinder: heads * spt,
            sectors_per_track: spt,
            first_sector: 0,
            entry: (0x0060, 0x0000),
            es_bx: (0x0123, 0x0456),
            ax: 0x0101,
            cx: 0x0102,
        };
        img[16 * 512..17 * 512].copy_from_slice(&p.loader_sector());
        let kernel: &[u8] = &[
            0x2E, 0xA3, 0x00, 0x01, // mov [cs:0100],ax
            0x2E, 0x89, 0x0E, 0x02, 0x01, // mov [cs:0102],cx
            0x2E, 0x8C, 0x06, 0x04, 0x01, // mov [cs:0104],es
            0x2E, 0x89, 0x1E, 0x06, 0x01, // mov [cs:0106],bx
            0xEB, 0xFE, // jmp $
        ];
        img[300 * 512..300 * 512 + kernel.len()].copy_from_slice(kernel);
        img
    }

    #[test]
    fn the_rom_boots_a_kernel_through_the_loader() {
        let Ok(rom) = std::fs::read("../../web/rom/icon1_rom_rel2.11_combined.bin") else { return };
        use crate::devices::{nvram::presets, wd1002::Disk};
        use crate::machine::{Config, Machine, STRAPS_NORMAL};
        let mut m = Machine::new(Config {
            rom,
            patch_800k_floppy: false,
            ram_kb: 512,
            nvram: presets::fileserver(),
            straps: STRAPS_NORMAL,
            host_time: 0,
            disk_controller: true,
        });
        m.board.attach_hard_disk(Some(Disk::hard_auto(boot_disk())));
        let marker = |m: &Machine| -> [u16; 4] { std::array::from_fn(|i| u16::from_le_bytes([m.board.ram[0x700 + 2 * i], m.board.ram[0x701 + 2 * i]])) };
        let want = [0x0101, 0x0102, 0x0123, 0x0456];
        for _ in 0..60 {
            m.run(7_159_090); // one emulated second
            if marker(&m) == want {
                break;
            }
        }
        assert_eq!(marker(&m), want, "AX, CX, ES, BX at the kernel");
    }
}
