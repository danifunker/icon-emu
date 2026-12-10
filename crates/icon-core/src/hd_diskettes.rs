//! High-density (1.2 MB and 1.44 MB) diskettes on the ICON fileserver, an
//! emulator extra: no real ICON has a high-density drive.
//!
//! Release 5.00's `fdformat` 3.00 offers `+1200k` and `+1440k`, but the ICON
//! fileserver's diskette driver, `/boot/auxi/icon1_fd.auxi`, only takes 8 to
//! 10 sectors per track: given more, it falls back to a 640K diskette. Its
//! three checks are the only thing in the way. With them raised to 18,
//! `fdformat 2 +1440k`, `dinit 2`, `backup`, `copy` and `chkfsys 2` all work
//! on a 1.44 MB image (checked in icon-emu, 2026-12-10). The ICON2's and the
//! PC fileservers' drivers have no such limit.
//!
//! The driver runs from the kernel + auxi image that `lexicon::make_bootable`
//! stores before the first partition, not from `/boot/auxi`, so
//! [`set_hd_diskettes`] changes both copies.

use crate::files;

const DRIVER: &str = "/boot/auxi/icon1_fd.auxi";
/// Release 5.00's icon1_fd.auxi (2,510 bytes, 1992-07-24).
const DRIVER_LEN: usize = 2510;
/// Its three "sectors per track ≤ 10" checks: file offset of each and the
/// bytes before the limit (cmp byte [es:di+8] / [es:si+8] / cmp word [bp-16h]).
const CHECKS: [(usize, &[u8]); 3] = [
    (0x1EE, &[0x26, 0x80, 0x7D, 0x08]),
    (0x29D, &[0x26, 0x80, 0x7C, 0x08]),
    (0x63B, &[0x83, 0x7E, 0xEA]),
];
const STOCK_LIMIT: u8 = 10;
const HD_LIMIT: u8 = 18;

/// The auxi header's checksum (+0Eh): the byte sum of everything after the
/// 16-byte header, as `lexicon::build_image` checks it.
fn checksum(a: &[u8]) -> u16 {
    a[16..].iter().fold(0u16, |s, &b| s.wrapping_add(b as u16))
}

/// The driver's current limit: Some(10) for release 5.00's own, Some(18)
/// with high-density diskettes allowed, None for any other file.
fn limit(a: &[u8]) -> Option<u8> {
    if a.len() != DRIVER_LEN || &a[..4] != b"auxi" || u16::from_le_bytes([a[14], a[15]]) != checksum(a) {
        return None;
    }
    let mut seen = None;
    for (at, before) in CHECKS {
        let lim = at + before.len();
        if &a[at..lim] != before || !matches!(a[lim], STOCK_LIMIT | HD_LIMIT) || seen.is_some_and(|s| s != a[lim]) {
            return None;
        }
        seen = Some(a[lim]);
    }
    seen
}

fn with_limit(a: &[u8], to: u8) -> Vec<u8> {
    let mut b = a.to_vec();
    for (at, before) in CHECKS {
        b[at + before.len()] = to;
    }
    let sum = checksum(&b);
    b[14..16].copy_from_slice(&sum.to_le_bytes());
    b
}

/// Whether the disk's fileserver diskette driver allows high-density
/// diskettes: Some(true/false), or None if it isn't release 5.00's driver.
pub fn hd_diskettes(image: &mut Vec<u8>, offset: u64) -> Option<bool> {
    let a = files::read_file(image, offset, DRIVER, false).ok()?;
    limit(&a).map(|l| l == HD_LIMIT)
}

/// Allow (or, with `allow` false, stop allowing) 1.2 MB and 1.44 MB
/// diskettes on a release 5.00 ICON fileserver disk: set the driver's
/// sectors-per-track limit in `/boot/auxi/icon1_fd.auxi` (keeping its date
/// and permissions) and in the boot image before the first partition.
/// Returns what it did. Turning it off puts back release 5.00's own bytes.
pub fn set_hd_diskettes(image: &mut Vec<u8>, offset: u64, allow: bool) -> Result<String, String> {
    let to = if allow { HD_LIMIT } else { STOCK_LIMIT };
    let (e, old) = {
        let mut vol = files::open(image, offset).map_err(|e| e.to_string())?;
        let e = vol.lookup(DRIVER).map_err(|_| format!("{DRIVER} is missing: this is not a release 5.00 disk"))?;
        let old = vol.read_file(&e, usize::MAX).map_err(|e| e.to_string())?;
        (e, old)
    };
    let Some(now) = limit(&old) else {
        return Err(format!("{DRIVER} is not release 5.00's own driver, so it is left alone"));
    };
    let new = with_limit(&old, to);
    let what = if allow { "allowed" } else { "turned off" };

    // The copy the fileserver runs: in the boot image before the partition.
    let first_partition = offset as usize;
    let boot_has = |img: &[u8], a: &[u8]| img[..first_partition.min(img.len())].windows(a.len()).position(|w| w == a);
    let in_boot = boot_has(image, &old).or_else(|| boot_has(image, &new));

    if now == to && in_boot.is_none_or(|at| image[at..at + new.len()] == new[..]) {
        return Ok(format!("High-density diskettes were already {what}"));
    }
    let mut vol = files::open(image, offset).map_err(|e| e.to_string())?;
    let keep = qnx2fs::NewEntry { mtime: e.modified(), ..qnx2fs::NewEntry::like(&e) };
    vol.replace(DRIVER, &new, &keep).map_err(|e| e.to_string())?;
    drop(vol);
    match in_boot {
        Some(at) => {
            image[at..at + new.len()].copy_from_slice(&new);
            Ok(format!("High-density diskettes {what}: {DRIVER} and the boot image changed. Turn the fileserver off and on again"))
        }
        None => Ok(format!(
            "High-density diskettes {what} in {DRIVER}. The disk has no LEXICON boot image with the driver in it, so remake it bootable (icon-cli disk IMG lexicon OUT) for this to take effect"
        )),
    }
}

/// A blank QNX diskette, as `fdformat` and `dinit` leave it: 640, 1200 or
/// 1440 KB. The high-density ones carry `fdformat`'s geometry record at
/// the end of block 1 (offset 1EEh: 12 34, four zero bytes, blocks, blocks
/// per cylinder, sectors per track, first sector), which the driver reads.
pub fn blank_diskette(kb: u32) -> Result<Vec<u8>, String> {
    let spt: u8 = match kb {
        640 => return Ok(crate::devices::wd1002::Disk::formatted_floppy_640k()),
        1200 => 15,
        1440 => 18,
        _ => return Err(format!("no {kb}K diskette: 640, 1200 or 1440")),
    };
    let blocks = kb * 2;
    let mut img = vec![0u8; blocks as usize * 512];
    crate::lexicon::format_volume(&mut img, 0, blocks)?;
    let rec = &mut img[0x1EE..0x1FA];
    rec[..2].copy_from_slice(&[0x12, 0x34]);
    rec[6..8].copy_from_slice(&(blocks as u16).to_le_bytes());
    rec[8..10].copy_from_slice(&(spt as u16 * 2).to_le_bytes());
    rec[10] = spt;
    rec[11] = 1;
    Ok(img)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in driver: the right length, the checks' bytes, a valid checksum.
    fn fake_driver(lim: u8) -> Vec<u8> {
        let mut a = vec![0x90u8; DRIVER_LEN];
        a[..4].copy_from_slice(b"auxi");
        a[4..14].fill(0);
        for (at, before) in CHECKS {
            a[at..at + before.len()].copy_from_slice(before);
            a[at + before.len()] = lim;
        }
        let s = checksum(&a);
        a[14..16].copy_from_slice(&s.to_le_bytes());
        a
    }

    #[test]
    fn the_limit_round_trips_and_keeps_the_checksum_valid() {
        let stock = fake_driver(10);
        assert_eq!(limit(&stock), Some(10));
        let hd = with_limit(&stock, 18);
        assert_eq!(limit(&hd), Some(18));
        assert_eq!(with_limit(&hd, 10), stock);
        let mut other = stock.clone();
        other[0x63E] = 12;
        assert_eq!(limit(&other), None);
    }

    #[test]
    fn a_blank_1440k_diskette_is_what_dinit_and_fdformat_leave() {
        let img = blank_diskette(1440).unwrap();
        assert_eq!(img.len(), 1_474_560);
        assert_eq!(img[0x1EE..0x1FA], [0x12, 0x34, 0, 0, 0, 0, 0x40, 0x0B, 0x24, 0x00, 0x12, 0x01]);
        let mut v = img.clone();
        let mut vol = files::open(&mut v, 0).unwrap();
        assert!(vol.lookup("/bitmap").is_ok());
        assert_eq!(blank_diskette(1200).unwrap()[0x1F4..0x1FA], [0x60, 0x09, 0x1E, 0x00, 0x0F, 0x01]);
        assert!(crate::devices::wd1002::Disk::floppy_from_image(img).is_some());
    }
}
