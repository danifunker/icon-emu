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
/// The ICON2 Disk card's loader (atload.asm, MIT): lexload's parameter
/// block, reading through the AT task file at 1F0.
pub const AT_LOADER: &[u8] = include_bytes!("atload.bin");

/// Where the loader's parameter block starts, after `call start` and the magic.
const PARM: usize = 0x0B;
const MAGIC: &[u8] = b"LEXLOAD1";
const AT_MAGIC: &[u8] = b"ATLOAD01";

/// Which machine a disk is made to boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Target {
    /// The LEXICON fileserver: the ICON ROM, lexload, the WD1002 (sectors from 0).
    #[default]
    Lexicon,
    /// An ICON2 with the Disk card: icon-emu's ICON2 ROM, atload, the AT
    /// disk (sectors from 1, as a PC BIOS numbers them).
    Icon2Disk,
}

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
        self.loader_sector_for(Target::Lexicon)
    }

    /// The target's loader with these parameters filled in, padded to a sector.
    pub fn loader_sector_for(&self, target: Target) -> [u8; 512] {
        let (loader, magic) = match target {
            Target::Lexicon => (LOADER, MAGIC),
            Target::Icon2Disk => (AT_LOADER, AT_MAGIC),
        };
        debug_assert_eq!(&loader[3..PARM], magic, "the loader does not match the parameter layout");
        let mut out = [0u8; 512];
        out[..loader.len()].copy_from_slice(loader);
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

/// Heads the LEXICON's 5.00 disk driver can address: it ORs the head into
/// the WD1002's SDH register unmasked, so bits above 2 would change the drive.
pub const MAX_HEADS: u8 = 8;
/// Sector of the loader (1-based block 17): after the bad-block table
/// (blocks 2-6) and a PC fileserver's own loader (blocks 7-16).
pub const LOADER_SECTOR: usize = 16;
/// First sector of the kernel + auxi image.
pub const IMAGE_SECTOR: usize = 32;
/// The kernel's start-up code moves everything below this up by 128 KB.
const IMAGE_LIMIT: usize = 0x40000;

/// How to make a disk boot on a LEXICON.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// The fileserver's node: AX = node:node at the kernel entry.
    pub node: u8,
    /// The partition (1-4) holding the system; 0 = the first QNX one.
    pub partition: usize,
    /// The `/config/boot_config` machine type to boot (0 = ICON1 fileserver,
    /// 20 = ICON2 with the Disk card).
    pub boot_type: u32,
    /// The machine it boots on.
    pub target: Target,
}

impl Default for Options {
    fn default() -> Self {
        Self { node: 1, partition: 0, boot_type: 0, target: Target::Lexicon }
    }
}

/// What `make_bootable` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub kernel: String,
    pub auxi: Vec<String>,
    pub image_sectors: usize,
    pub heads: u8,
    pub sectors_per_track: u16,
    pub cylinders: usize,
    pub partition: usize,
}

/// Whether a hard disk was set up for a drive the LEXICON cannot address:
/// an ICON drive record with more than 8 heads, or sectors numbered from 1
/// (a PC BIOS's convention, drive record +1E), and a formatted QNX partition.
/// `make_bootable` makes such a disk boot on the LEXICON.
pub fn needs_conversion(image: &[u8]) -> bool {
    image.len() >= 512
        && image[0x10] == 2
        && image[0x2F] == 3
        && (image[0x13] > MAX_HEADS || word(image, 0x1E) != 0)
        && !crate::files::volumes(image).is_empty()
}

/// Whether a hard disk boots an ICON2 with the Disk card: `make_bootable`
/// for [`Target::Icon2Disk`] put atload in its loader sector.
pub fn boots_icon2(image: &[u8]) -> bool {
    image.get(LOADER_SECTOR * 512 + 3..LOADER_SECTOR * 512 + 3 + AT_MAGIC.len()) == Some(AT_MAGIC)
}

/// A 16-bit byte sum, as the kernel and auxi headers store it.
fn byte_sum(b: &[u8]) -> u16 {
    b.iter().fold(0u16, |s, &x| s.wrapping_add(x as u16))
}

fn word(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

/// The files `/config/boot_config` names for `boot_type`: the kernel, then
/// its auxi files. Lines are `type KB path…` (RS or newline line ends); a
/// path may carry an `N:` drive prefix, which names the boot volume here.
pub fn boot_config_entry(text: &[u8], boot_type: u32) -> Option<Vec<String>> {
    let text = String::from_utf8_lossy(text);
    text.split(['\x1e', '\n', '\r']).find_map(|line| {
        let mut f = line.split_whitespace();
        (f.next()?.parse::<u32>().ok()? == boot_type).then(|| {
            f.skip(1)
                .map(|p| p.split_once(':').filter(|(d, _)| d.chars().all(|c| c.is_ascii_digit())).map_or(p, |(_, rest)| rest).to_string())
                .collect::<Vec<_>>()
        })
    })
    .filter(|files| !files.is_empty())
}

/// The kernel + auxi image as a 5.00 loader leaves it in memory, from the
/// destination segment up: the kernel body (file +40h), then each auxi file
/// at the next 512-byte step. Byte FDh = 1 marks a disk boot, as the PC
/// fileservers' loader sets it. Checks both kinds of checksum.
pub fn build_image(kernel: &[u8], auxi: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    if kernel.len() <= 0x40 {
        return Err("the kernel file is too short".into());
    }
    if word(kernel, 0x12) != byte_sum(&kernel[0x40..]) {
        return Err("the kernel's checksum (header +12h) does not match".into());
    }
    let pad = |v: &mut Vec<u8>| v.resize(v.len().div_ceil(512) * 512, 0);
    let mut image = kernel[0x40..].to_vec();
    pad(&mut image);
    if image.len() > 0xFD {
        image[0xFD] = 1;
    }
    for (name, a) in auxi {
        if a.len() < 16 || &a[..4] != b"auxi" {
            return Err(format!("{name} is not an auxi file"));
        }
        if word(a, 0x0E) != byte_sum(&a[16..]) {
            return Err(format!("{name}: its checksum (header +0Eh) does not match"));
        }
        image.extend_from_slice(a);
        pad(&mut image);
    }
    let dest = word(kernel, 2) as usize * 16;
    if dest + image.len() > IMAGE_LIMIT {
        return Err(format!("the kernel and its auxi files ({} KB) do not fit below 256 KB", image.len() / 1024));
    }
    Ok(image)
}

/// Make a release 5.00 disk boot on a LEXICON, in place: describe the drive
/// with at most 8 heads (the same sectors, so nothing moves), install
/// `lexload` at block 17 and the kernel + auxi image named by
/// `/config/boot_config` from sector 32. The partition starts stay as
/// stored (0-based, as 5.00 reads them). The image must already be laid
/// out plainly (no padding heads).
pub fn make_bootable(image: &mut [u8], opts: Options) -> Result<Report, String> {
    if image.len() < 512 || image[0x10] != 2 || image[0x2F] != 3 || image[0x1FE..0x200] != [0x55, 0xAA] {
        return Err("not an ICON hard disk (no drive record and partition table in sector 0)".into());
    }
    let offset = crate::files::select(image, opts.partition)?;
    let partition = crate::files::volumes(image).iter().find(|v| v.offset == offset).map(|v| v.label.clone()).unwrap_or_default();
    let partition: usize = partition.strip_prefix("partition ").and_then(|n| n.parse().ok()).ok_or("the system must be on a partition, not the whole disk")?;
    if crate::files::start_base(image) == Some(crate::files::StartBase::One) {
        return Err("its partition starts are 1-based (release 4.10); 5.00 needs them as written by its fdisk, 0-based (icon-cli disk IMG fix-starts OUT --to zero-based)".into());
    }

    // Read the boot files from the volume.
    let mut buf = image.to_vec();
    let mut vol = crate::files::open(&mut buf, offset).map_err(|e| e.to_string())?;
    let config = vol.get("/config/boot_config").map_err(|e| format!("/config/boot_config: {e}"))?;
    let files = boot_config_entry(&config, opts.boot_type).ok_or_else(|| format!("/config/boot_config has no line for type {}", opts.boot_type))?;
    let mut read = |p: &str| vol.get(p).map_err(|e| format!("{p}: {e}"));
    let kernel = read(&files[0])?;
    let auxi = files[1..].iter().map(|p| read(p).map(|b| (p.clone(), b))).collect::<Result<Vec<_>, _>>()?;
    let boot = build_image(&kernel, &auxi)?;

    // The reserved sectors must hold it all, before the first partition.
    let first_partition = (0..4)
        .filter(|i| image[0x1BE + 16 * i + 4] != 0)
        .map(|i| u32::from_le_bytes(image[0x1BE + 16 * i + 8..0x1BE + 16 * i + 12].try_into().unwrap()) as usize)
        .min()
        .unwrap_or(0);
    let sectors = boot.len() / 512;
    if IMAGE_SECTOR + sectors > first_partition {
        return Err(format!("the boot image needs sectors {IMAGE_SECTOR}-{}, but the first partition starts at {first_partition}", IMAGE_SECTOR + sectors - 1));
    }
    if sectors > u16::MAX as usize {
        return Err("the boot image is too large".into());
    }

    // Geometry the WD1002 can address: the same total, at most 8 heads, first
    // sector 0. An AT disk numbers its sectors from 1; the same sectors, so
    // nothing moves.
    let (heads, spt) = (image[0x13].clamp(1, MAX_HEADS), word(image, 0x1C).clamp(1, 255));
    let spc = heads as u32 * spt as u32;
    let first: u16 = if opts.target == Target::Icon2Disk { 1 } else { 0 };
    image[0x13] = heads;
    image[0x18..0x1C].copy_from_slice(&spc.to_le_bytes());
    image[0x1C..0x1E].copy_from_slice(&spt.to_le_bytes());
    image[0x1E..0x20].copy_from_slice(&first.to_le_bytes());
    image[0x02..0x04].copy_from_slice(&(LOADER_SECTOR as u16 + 1).to_le_bytes());
    image[0x04..0x06].copy_from_slice(&1u16.to_le_bytes());
    // The PC netcard ROM reads the loader's place from +24 (u32) and +28 (u16);
    // keep them in step. +2A is not ours: 5.00 needs it as written (3).
    image[0x24..0x28].copy_from_slice(&(LOADER_SECTOR as u32 + 1).to_le_bytes());
    image[0x28..0x2A].copy_from_slice(&1u16.to_le_bytes());

    let params = LoaderParams {
        image_sector: IMAGE_SECTOR as u16,
        image_sectors: sectors as u16,
        dest_segment: word(&kernel, 2),
        sectors_per_cylinder: spc as u16,
        sectors_per_track: spt,
        first_sector: first,
        entry: (word(&kernel, 0x0A), word(&kernel, 0x08)),
        es_bx: (word(&kernel, 0x0E), word(&kernel, 0x0C)),
        ax: u16::from_le_bytes([opts.node, opts.node]),
        cx: u16::from_le_bytes([2, partition as u8]),
    };
    image[LOADER_SECTOR * 512..(LOADER_SECTOR + 1) * 512].copy_from_slice(&params.loader_sector_for(opts.target));
    image[IMAGE_SECTOR * 512..IMAGE_SECTOR * 512 + boot.len()].copy_from_slice(&boot);
    Ok(Report {
        kernel: files[0].clone(),
        auxi: files[1..].to_vec(),
        image_sectors: sectors,
        heads,
        sectors_per_track: spt,
        cylinders: image.len().div_ceil(spc as usize * 512),
        partition,
    })
}

/// Format a QNX 2 volume of `blocks` blocks at `offset`, as `dinit` does:
/// block 1 holds the root directory's entry, the `bitmap` file (one bit per
/// block) starts at block 2, and the one-block root directory follows it.
/// Built by scaling the 640K diskette `dinit` leaves (devices/fd640_blank.bin).
pub fn format_volume(image: &mut [u8], offset: usize, blocks: u32) -> Result<(), String> {
    let template = crate::devices::wd1002::Disk::formatted_floppy_640k();
    let bm_bytes = blocks.div_ceil(8) as usize;
    let bm_blocks = (bm_bytes + 16).div_ceil(512);
    let root = 2 + bm_blocks;
    if blocks < root as u32 + 1 || root >= 65536 {
        return Err(format!("a QNX volume of {blocks} blocks is too small or too large"));
    }
    if offset + blocks as usize * 512 > image.len() {
        return Err("the volume does not fit in the image".into());
    }
    let vol = &mut image[offset..offset + blocks as usize * 512];
    vol[..root * 512].fill(0);
    let put32 = |b: &mut [u8], at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    // An entry's first block (+1), last extent's block (+5) and blocks - 1 (+9).
    let point = |b: &mut [u8], entry: usize, first: u32, len: u32| {
        put32(b, entry + 1, first);
        put32(b, entry + 5, first);
        put32(b, entry + 9, len - 1);
    };
    // Block 1: the volume's own entries, the root's at +44h.
    vol[..512].copy_from_slice(&template[..512]);
    point(&mut vol[..512], 0x44, root as u32, 1);
    // The bitmap: one extent of bm_blocks blocks; blocks 1..=root are in use.
    let bm = &mut vol[512..(1 + bm_blocks) * 512];
    put32(bm, 8, bm_bytes as u32);
    put32(bm, 12, bm_blocks as u32 - 1);
    bm[16 + bm_bytes..].fill(0xFF);
    for b in 0..root {
        bm[16 + b / 8] |= 1 << (b % 8);
    }
    // The root directory, holding the bitmap's entry.
    let r = &mut vol[(root - 1) * 512..root * 512];
    r.copy_from_slice(&template[2 * 512..3 * 512]);
    point(r, 20, 2, bm_blocks as u32);
    Ok(())
}

/// Sectors per track and heads of a new large disk: the 8-head limit of the
/// LEXICON's 5.00 driver, with 32 sectors (as the PC fileservers' SCSI drives).
pub const NEW_HEADS: u8 = 8;
pub const NEW_SPT: u16 = 32;
/// First sector of the partition on a new disk: room for the loader and a
/// 5.00 kernel + auxi image (about 300 sectors) before it, cylinder-aligned.
pub const NEW_PARTITION: u32 = 2048;
/// The size the app's New Hard Disk offers, in MB.
pub const NEW_MB: u32 = 256;
/// The largest new disk, in MB (QNX 2 has not been tried beyond).
pub const MAX_NEW_MB: u32 = 1024;

/// A blank hard disk of `megabytes` for a release 5.00 LEXICON: a drive
/// record for 8 heads x 32 sectors (first sector 0), an empty bad-block
/// table, and one bootable QNX partition (type 07) from sector 2048 to the
/// end, its start 0-based as 5.00 writes it, formatted and empty. Copy a
/// system onto it, then `make_bootable` it.
pub fn blank_disk(megabytes: u32) -> Result<Vec<u8>, String> {
    if !(4..=MAX_NEW_MB).contains(&megabytes) {
        return Err(format!("a new disk is 4 to {MAX_NEW_MB} MB"));
    }
    let spc = NEW_HEADS as u32 * NEW_SPT as u32;
    let cylinders = megabytes * 2048 / spc;
    let total = cylinders * spc;
    let mut img = vec![0u8; total as usize * 512];
    let s0 = &mut img[..512];
    s0[0x06..0x08].copy_from_slice(&NEW_SPT.to_le_bytes());
    s0[0x10] = 2;
    s0[0x11] = 1;
    s0[0x12] = 1;
    s0[0x13] = NEW_HEADS;
    s0[0x14..0x18].copy_from_slice(&total.to_le_bytes());
    s0[0x18..0x1C].copy_from_slice(&spc.to_le_bytes());
    s0[0x1C..0x1E].copy_from_slice(&NEW_SPT.to_le_bytes());
    // Release 5.00 needs 3 here: with 0, as 4.10 disks have it, /sys/_si cannot
    // start the system tasks ("System Initialization Error: error creating /sys/poll").
    s0[0x2A] = 3;
    s0[0x2F] = 3;
    // Bad-block record: 64 spares, a 5-block table at block 2, every entry unused.
    s0[0x30] = 2;
    s0[0x33] = 64;
    s0[0x34] = 1;
    s0[0x35..0x37].copy_from_slice(&2u16.to_le_bytes());
    s0[0x39..0x3B].copy_from_slice(&5u16.to_le_bytes());
    s0[0x3F] = 3;
    // The partition, with standard CHS bytes for its geometry.
    let chs = |lba: u32| -> [u8; 3] {
        let c = (lba / spc).min(1023);
        let h = lba % spc / NEW_SPT as u32;
        let sct = lba % NEW_SPT as u32 + 1;
        [h as u8, ((c >> 2) & 0xC0) as u8 | sct as u8, c as u8]
    };
    let e = 0x1BE;
    s0[e] = 0x80;
    s0[e + 1..e + 4].copy_from_slice(&chs(NEW_PARTITION));
    s0[e + 4] = 0x07;
    s0[e + 5..e + 8].copy_from_slice(&chs(total - 1));
    s0[e + 8..e + 12].copy_from_slice(&NEW_PARTITION.to_le_bytes());
    s0[e + 12..e + 16].copy_from_slice(&(total - NEW_PARTITION).to_le_bytes());
    s0[0x1FE] = 0x55;
    s0[0x1FF] = 0xAA;
    format_volume(&mut img, NEW_PARTITION as usize * 512, total - NEW_PARTITION)?;
    Ok(img)
}

/// A release 5.00 disk as a PC fileserver's fdisk leaves it: 16 heads x
/// 32 sectors (first sector 1), a 0-based QNX partition at sector 2048
/// holding /config/boot_config, a kernel and one auxi file. The kernel
/// stores AX, CX, ES and BX at 0060:0100 and stops.
#[doc(hidden)]
pub fn example_pc_disk() -> Vec<u8> {
    let fd = crate::devices::wd1002::Disk::formatted_floppy_640k();
    let start = 2048usize;
    let total = start + fd.len() / 512;
    let mut img = vec![0u8; total * 512];
    img[start * 512..].copy_from_slice(&fd);
    let s0 = &mut img[..512];
    s0[0x10] = 2;
    s0[0x11] = 1;
    s0[0x13] = 16;
    s0[0x14..0x18].copy_from_slice(&(total as u32).to_le_bytes());
    s0[0x18..0x1C].copy_from_slice(&512u32.to_le_bytes());
    s0[0x1C..0x1E].copy_from_slice(&32u16.to_le_bytes());
    s0[0x1E..0x20].copy_from_slice(&1u16.to_le_bytes());
    s0[0x2F] = 3;
    s0[0x1BE] = 0x80;
    s0[0x1BE + 4] = 0x07;
    s0[0x1BE + 8..0x1BE + 12].copy_from_slice(&(start as u32).to_le_bytes());
    s0[0x1BE + 12..0x1BE + 16].copy_from_slice(&((total - start) as u32).to_le_bytes());
    s0[0x1FE] = 0x55;
    s0[0x1FF] = 0xAA;

    let mut kernel = vec![0u8; 0x40 + 0x300];
    kernel[2..4].copy_from_slice(&0x0060u16.to_le_bytes()); // load segment
    kernel[0x0A..0x0C].copy_from_slice(&0x0060u16.to_le_bytes()); // entry 0060:0000
    kernel[0x0C..0x0E].copy_from_slice(&0x0456u16.to_le_bytes()); // BX
    kernel[0x0E..0x10].copy_from_slice(&0x0123u16.to_le_bytes()); // ES
    let code: &[u8] = &[0x2E, 0xA3, 0x00, 0x01, 0x2E, 0x89, 0x0E, 0x02, 0x01, 0x2E, 0x8C, 0x06, 0x04, 0x01, 0x2E, 0x89, 0x1E, 0x06, 0x01, 0xEB, 0xFE];
    kernel[0x40..0x40 + code.len()].copy_from_slice(code);
    let sum = byte_sum(&kernel[0x40..]);
    kernel[0x12..0x14].copy_from_slice(&sum.to_le_bytes());
    let mut auxi = b"auxi".to_vec();
    auxi.resize(16, 0);
    auxi.extend_from_slice(b"the first auxi body");
    let sum = byte_sum(&auxi[16..]);
    auxi[0x0E..0x10].copy_from_slice(&sum.to_le_bytes());

    let off = (start * 512) as u64;
    let mut vol = crate::files::open(&mut img, off).unwrap();
    let new = qnx2fs::NewEntry::default();
    for d in ["/config", "/boot", "/boot/auxi"] {
        vol.mkdir(d, &new).unwrap();
    }
    vol.put("/config/boot_config", b"0   256 /boot/k1   1:/boot/auxi/a1\x1e2   256 /boot/other\x1e", &new).unwrap();
    vol.put("/boot/k1", &kernel, &new).unwrap();
    vol.put("/boot/auxi/a1", &auxi, &new).unwrap();
    img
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
    fn a_formatted_volume_matches_dinit_and_scales() {
        // At 1,280 blocks the result is the 640K diskette dinit leaves.
        let fd = crate::devices::wd1002::Disk::formatted_floppy_640k();
        let mut v = vec![0u8; fd.len()];
        format_volume(&mut v, 0, 1280).unwrap();
        let differ: Vec<usize> = (0..3 * 512).filter(|&i| v[i] != fd[i]).collect();
        assert!(differ.is_empty(), "differs at {differ:x?}");

        // A 256 MB disk: 524,288 sectors, the volume from 2048, 160 bitmap blocks.
        let mut img = blank_disk(256).unwrap();
        assert_eq!(img.len(), 256 << 20);
        assert_eq!(crate::files::volumes(&img)[0].offset, 2048 * 512);
        assert_eq!(crate::files::start_base(&img), Some(crate::files::StartBase::Zero));
        assert!(!needs_conversion(&img));
        assert_eq!(img[0x2A], 3, "release 5.00 needs drive record +2A = 3");
        let mut vol = crate::files::open(&mut img, 2048 * 512).unwrap();
        assert_eq!(vol.total_blocks(), 524_288 - 2048);
        assert_eq!(vol.free_blocks(), 524_288 - 2048 - 130, "block 1, a 128-block bitmap and the root directory are used");
        assert!(vol.list("/").unwrap().iter().any(|e| e.name == "bitmap"));
        vol.mkdir("/boot", &qnx2fs::NewEntry::default()).unwrap();
        vol.put("/boot/x", &vec![7u8; 100_000], &qnx2fs::NewEntry::default()).unwrap();
        assert!(vol.check().unwrap().is_clean(), "{:?}", vol.check().unwrap());
    }

    #[test]
    fn boot_config_lines_name_the_kernel_and_its_auxi_files() {
        let text = b"0   256 /boot/icon1_fs_boot   /boot/auxi/fs_icon.cfg\x1e16  512 1:/boot/icon2_ws_boot\x1e";
        assert_eq!(boot_config_entry(text, 0).unwrap(), ["/boot/icon1_fs_boot", "/boot/auxi/fs_icon.cfg"]);
        assert_eq!(boot_config_entry(text, 16).unwrap(), ["/boot/icon2_ws_boot"]);
        assert_eq!(boot_config_entry(text, 1), None);
    }

    #[test]
    fn a_pc_fileserver_disk_is_made_bootable_on_a_lexicon() {
        let mut img = example_pc_disk();
        let before = img.clone();
        let r = make_bootable(&mut img, Options::default()).unwrap();
        assert_eq!((r.heads, r.sectors_per_track, r.partition), (8, 32, 1));
        assert_eq!(r.auxi, ["/boot/auxi/a1"]);
        // The drive record says 8 heads, first sector 0; the partition table is untouched.
        assert_eq!((img[0x13], word(&img, 0x18), word(&img, 0x1E), word(&img, 0x02)), (8, 256, 0, 17));
        assert_eq!(img[0x1BE..0x200], before[0x1BE..0x200]);
        assert_eq!(img[0x2A], before[0x2A], "+2A is kept");
        assert_eq!(img[2048 * 512..], before[2048 * 512..], "the volume is not touched");
        assert_eq!(crate::files::volumes(&img)[0].offset, 2048 * 512);
        // A 1-based disk is refused: 5.00 would read it one sector late.
        let mut one = example_pc_disk();
        crate::files::rebase_starts(&mut one, crate::files::StartBase::One).unwrap();
        assert!(make_bootable(&mut one, Options::default()).unwrap_err().contains("1-based"));

        let Some(mut m) = fileserver() else { return };
        m.board.attach_hard_disk(Some(crate::devices::wd1002::Disk::hard_auto(img)));
        assert_eq!(run_to_marker(&mut m, [0x0101, 0x0102, 0x0123, 0x0456]), [0x0101, 0x0102, 0x0123, 0x0456]);
        assert_eq!(m.board.ram[0x600 + 0xFD], 1, "disk-boot flag at 0060:00FD");
        assert_eq!(&m.board.ram[0x600 + 0x400..0x600 + 0x404], b"auxi", "the auxi file at the next 512-byte step after the 300h-byte body");
    }

    #[test]
    fn an_icon2_with_the_disk_card_boots_its_at_disk_through_atload() {
        let mut img = example_pc_disk();
        let opts = Options { target: Target::Icon2Disk, boot_type: 0, ..Options::default() };
        make_bootable(&mut img, opts).unwrap();
        // Sectors numbered from 1 (the AT disk's convention), atload at block 17.
        assert_eq!((word(&img, 0x1E), word(&img, 0x02)), (1, 17));
        assert_eq!(&img[LOADER_SECTOR * 512 + 3..LOADER_SECTOR * 512 + 11], AT_MAGIC);

        use crate::icon2::{rom_with_nvram, workstation_nvram, Icon2, Variant};
        let mut nv = workstation_nvram(1, 1, Variant::Disk);
        crate::icon2nv::set(&mut nv, "loaders", "hd").unwrap();
        let mut m = Icon2::new(rom_with_nvram(nv));
        m.board.variant = Variant::Disk;
        m.board.atdisk = Some(crate::devices::atdisk::AtDisk::from_image(img));
        let marker = |m: &Icon2| -> [u16; 4] { std::array::from_fn(|i| u16::from_le_bytes([m.board.ram[0x700 + 2 * i], m.board.ram[0x701 + 2 * i]])) };
        for _ in 0..20 {
            m.run(7_159_090);
            if marker(&m)[0] != 0 {
                break;
            }
        }
        assert_eq!(marker(&m), [0x0101, 0x0102, 0x0123, 0x0456], "the fake kernel ran with AX = 0101h, CX = 0102h");
        assert_eq!(m.board.ram[0x600 + 0xFD], 1, "disk-boot flag at 0060:00FD");
    }

    fn fileserver() -> Option<crate::machine::Machine> {
        let rom = std::fs::read("../../web/rom/icon1_rom_rel2.11_combined.bin").ok()?;
        use crate::machine::{Config, Machine, STRAPS_NORMAL};
        Some(Machine::new(Config {
            rom,
            patch_800k_floppy: false,
            ram_kb: 512,
            nvram: crate::devices::nvram::presets::fileserver(),
            straps: STRAPS_NORMAL,
            host_time: 0,
            disk_controller: true,
        }))
    }

    /// Run up to a minute until the fake kernel's marker at 0060:0100 reads `want`.
    fn run_to_marker(m: &mut crate::machine::Machine, want: [u16; 4]) -> [u16; 4] {
        let marker = |m: &crate::machine::Machine| -> [u16; 4] { std::array::from_fn(|i| u16::from_le_bytes([m.board.ram[0x700 + 2 * i], m.board.ram[0x701 + 2 * i]])) };
        for _ in 0..60 {
            m.run(7_159_090);
            if marker(m) == want {
                break;
            }
        }
        marker(m)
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
