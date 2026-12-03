//! A fileserver set up to start like a standalone ("solo") ICON, on ICON
//! system software 4.10.05 (see icon/fileserver/README.md, which this
//! follows):
//!
//! - [`patch_hd_boot`]: the fileserver kernel gets the `int 6Ch` handler the
//!   workstation kernel has, so programs with a second code segment (House's
//!   editor, `edite`, `configure`…) run instead of stopping with SHARED
//!   LIBRARY NOT MOUNTED. A port of `icon/fileserver/patch_hdboot.py`.
//! - [`SYS_INIT_SOLO`]: `/config/sys.init` that also starts the workstation
//!   tasks and the solo extras (speech, snap_admin, ICON keyboard mode).
//!
//! [`prepare_disk`] does both to a hard disk image, keeping the originals as
//! `/boot/hd_boot.orig` and `/config/sys.init.orig`. Tested in icon-emu only.

use crate::files::{self, qnx2fs};

/// The modified `/config/sys.init` (LF line ends; the ICON's are RS).
pub const SYS_INIT_SOLO: &str = include_str!("../../../icon/fileserver/sys.init.solo");

const KBASE: usize = 0x2C0; // kernel CS offset 0 in the image
const HD_KCODE: usize = 0x6D50; // hd_boot's kernel code size (0x6D5 paragraphs)
const WS_HANDLER: (usize, usize) = (0x5CBB, 0x5E6E); // int 6Ch handler in ws_boot's kernel
const DEFAULT_TRAP: usize = 0x01DC; // "SHARED LIBRARY NOT MOUNTED" (both kernels)
const STUB: usize = 0x5C4B; // hd_boot's empty stand-in for the installer, called at kern:222F
const STUB_BYTES: [u8; 7] = [0x55, 0x8b, 0xec, 0x8b, 0xe5, 0x5d, 0xc3];

/// The boot file's image, from its 0x9D run-length coding at 0x180; and
/// where the coding ended.
fn unrle(d: &[u8]) -> Result<(Vec<u8>, usize), String> {
    let mut o = Vec::new();
    let mut i = 0x180;
    loop {
        let b = *d.get(i).ok_or("the boot file ends before its end mark")?;
        i += 1;
        if b == 0x9D {
            let n = *d.get(i).ok_or("the boot file ends inside a run")?;
            i += 1;
            match n {
                0 => o.push(0x9D),
                1 => return Ok((o, i)),
                n => o.extend(std::iter::repeat_n(0u8, n as usize)),
            }
        } else {
            o.push(b);
        }
    }
}

fn rle(o: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < o.len() {
        let b = o[i];
        if b == 0 {
            let mut j = i;
            while j < o.len() && o[j] == 0 && j - i < 255 {
                j += 1;
            }
            let n = j - i;
            if n >= 2 {
                out.extend([0x9D, n as u8]);
                i = j;
                continue;
            }
            out.push(0);
            i += 1;
            continue;
        }
        if b == 0x9D {
            out.extend([0x9D, 0x00]);
        } else {
            out.push(b);
        }
        i += 1;
    }
    out.extend([0x9D, 0x01]);
    out
}

fn rel16(from_next: usize, to: usize) -> [u8; 2] {
    ((to as i64 - from_next as i64) as i16).to_le_bytes()
}

fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

fn put16(b: &mut [u8], o: usize, v: u16) {
    b[o..o + 2].copy_from_slice(&v.to_le_bytes());
}

/// Whether `hd_boot` already has the handler (this patch was applied).
pub fn is_patched(hd_file: &[u8]) -> bool {
    unrle(hd_file).is_ok_and(|(hd, _)| hd.len() > KBASE + STUB + 7 && hd[KBASE + STUB] == 0xE8)
}

/// The patched `hd_boot`, from the 4.10.05 (or 4.10.01) `hd_boot` and
/// `ws_boot`. Refuses any other build.
pub fn patch_hd_boot(hd_file: &[u8], ws_file: &[u8]) -> Result<Vec<u8>, String> {
    let (hd, end) = unrle(hd_file)?;
    let (ws, _) = unrle(ws_file)?;
    if end != hd_file.len() {
        return Err("hd_boot has data after its end mark".into());
    }
    if unrle(&[&hd_file[..0x180], &rle(&hd)[..]].concat())?.0 != hd {
        return Err("hd_boot does not survive re-coding".into());
    }
    if hd.get(KBASE + STUB..KBASE + STUB + 7) != Some(&STUB_BYTES[..]) {
        return Err(if is_patched(hd_file) { "hd_boot is already patched".into() } else { "not the 4.10.05 hd_boot (the stub is not where it should be)".into() });
    }
    if u16_at(&hd, 0x138 + 0xE) as usize * 16 != HD_KCODE {
        return Err("not the 4.10.05 hd_boot (its kernel code is another size)".into());
    }
    if ws.len() < KBASE + WS_HANDLER.1 {
        return Err("ws_boot is too short".into());
    }

    // New code, right after the old kernel code: an installer, then the handler.
    let k = HD_KCODE;
    let handler_off = k + 0x20;
    let mut h = ws[KBASE + WS_HANDLER.0..KBASE + WS_HANDLER.1].to_vec();
    let hbase = WS_HANDLER.0;
    let err_off = handler_off + h.len(); // ERR: jmp DEFAULT_TRAP
    // Slow-path helper calls (overlay modes) go to ERR.
    for at in [0x5D11, 0x5D37, 0x5D63, 0x5DA3, 0x5DFA, 0x5E3A] {
        let i = at - hbase;
        if h[i] != 0xE8 {
            return Err("not the 4.10.05 ws_boot (a handler call is not where it should be)".into());
        }
        h[i + 1..i + 3].copy_from_slice(&rel16(handler_off + i + 3, err_off));
    }
    // The error exit "call 6E53 / ret" becomes "pop ax / jmp DEFAULT_TRAP".
    let i = 0x5E6A - hbase;
    if h[i..i + 4] != [0xE8, 0xE6, 0x0F, 0xC3] {
        return Err("not the 4.10.05 ws_boot (its error exit differs)".into());
    }
    let jmp = rel16(handler_off + i + 4, DEFAULT_TRAP);
    h[i..i + 4].copy_from_slice(&[0x58, 0xE9, jmp[0], jmp[1]]);

    let mut inst = vec![0xFA, 0x06, 0x31, 0xC0, 0x8E, 0xC0]; // cli; push es; xor ax,ax; mov es,ax
    inst.extend([0x26, 0xC7, 0x06, 0xB0, 0x01]); // mov word [es:01B0], handler
    inst.extend((handler_off as u16).to_le_bytes());
    inst.extend([0x26, 0x8C, 0x0E, 0xB2, 0x01]); // mov [es:01B2], cs
    inst.extend([0x07, 0xFB, 0xC3]); // pop es; sti; ret
    inst.resize(0x20, 0x90);
    let mut blob = inst;
    blob.extend(&h);
    blob.push(0xE9);
    blob.extend(rel16(err_off + 3, DEFAULT_TRAP));
    blob.resize(blob.len().div_ceil(16) * 16, 0x90);
    let n = (blob.len() / 16) as u16;

    let mut img = [&hd[..KBASE + k], &blob[..], &hd[KBASE + k..]].concat();
    // The stub calls the installer.
    let s = KBASE + STUB;
    let call = rel16(STUB + 3, k);
    img[s..s + 7].copy_from_slice(&[0xE8, call[0], call[1], 0xC3, 0x90, 0x90, 0x90]);
    // The kernel code grows by n paragraphs; everything after it moves up.
    let v = u16_at(&img, 0x138 + 0xE) + n;
    put16(&mut img, 0x138 + 0xE, v);
    for t in 1..6 {
        let o = 0x138 + 0x40 * t + 0x8;
        let v = u16_at(&img, o) + n;
        put16(&mut img, o, v);
    }
    for o in [0x6, 0xA, 0xE, 0x12, 0x16] {
        let v = u16_at(&img, o) + n;
        put16(&mut img, o, v);
    }

    // The boot file again: header, re-coded image, sizes and sums.
    let mut out = hd_file[..0x180].to_vec();
    out.extend(rle(&img));
    let size = out.len() - 0x40;
    for base in [0x0, 0x140] {
        put16(&mut out, base + 0x16, size as u16);
        put16(&mut out, base + 0x18, (size >> 16) as u16);
    }
    put16(&mut out, 0x152, img.iter().map(|&b| b as u32).sum::<u32>() as u16);
    let sum = out[0x40..].iter().map(|&b| b as u32).sum::<u32>() as u16;
    put16(&mut out, 0x12, sum);
    if unrle(&out)?.0 != img {
        return Err("the patched hd_boot does not decode to its image".into());
    }
    Ok(out)
}

/// Set a 4.10.05 hard disk volume up to start like a solo ICON: patch
/// `/boot/hd_boot` (keeping `/boot/hd_boot.orig`) and install the solo
/// `/config/sys.init` (keeping `/config/sys.init.orig`). `now` is the ICON's
/// clock (Unix seconds). Returns what it did; a disk already set up is left
/// as it is.
pub fn prepare_disk(image: &mut Vec<u8>, offset: u64, now: i64) -> Result<Vec<String>, String> {
    let qerr = |e: qnx2fs::Error| e.to_string();
    let mut done = Vec::new();
    let hd = files::read_file(image, offset, "/boot/hd_boot", false).map_err(|e| format!("/boot/hd_boot: {e} (is ICON system software installed?)"))?;
    if is_patched(&hd) {
        done.push("/boot/hd_boot already patched".to_string());
    } else {
        let ws = files::read_file(image, offset, "/boot/ws_boot", false).map_err(|e| format!("/boot/ws_boot: {e}"))?;
        let patched = patch_hd_boot(&hd, &ws)?;
        if files::read_file(image, offset, "/boot/hd_boot.orig", false).is_err() {
            files::write_file(image, offset, "/boot/hd_boot.orig", &hd, false, false, now).map_err(qerr)?;
        }
        files::write_file(image, offset, "/boot/hd_boot", &patched, false, true, now).map_err(qerr)?;
        done.push("patched /boot/hd_boot (the original is /boot/hd_boot.orig)".into());
    }
    let solo = files::host_text_to_icon(SYS_INIT_SOLO.as_bytes()).map_err(qerr)?;
    let current = files::read_file(image, offset, "/config/sys.init", false).ok();
    if current.as_deref() == Some(&solo[..]) {
        done.push("/config/sys.init already the solo one".into());
    } else {
        if let (Some(cur), Err(_)) = (&current, files::read_file(image, offset, "/config/sys.init.orig", false)) {
            files::write_file(image, offset, "/config/sys.init.orig", cur, false, false, now).map_err(qerr)?;
        }
        files::write_file(image, offset, "/config/sys.init", &solo, false, current.is_some(), now).map_err(qerr)?;
        done.push("installed the solo /config/sys.init (the original is /config/sys.init.orig)".into());
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rle_round_trips() {
        let data = [0u8, 0, 0, 1, 0x9D, 2, 0, 3, 0, 0];
        let mut file = vec![0u8; 0x180];
        file.extend(rle(&data));
        assert_eq!(unrle(&file).unwrap().0, data);
    }

    /// With a real 4.10.05 disk (`ICON_TEST_DISK`), the patch matches the
    /// Python script's output (MD5 cd2ad3e3e21079e43478c71c30fdfa05) and a
    /// second run changes nothing.
    #[test]
    fn prepares_a_real_disk() {
        let Some(path) = std::env::var_os("ICON_TEST_DISK") else { return };
        let mut img = crate::devices::wd1002::Disk::hard_auto(std::fs::read(path).unwrap()).data;
        let off = files::select(&img, 0).unwrap();
        let hd = files::read_file(&mut img, off, "/boot/hd_boot", false).unwrap();
        let ws = files::read_file(&mut img, off, "/boot/ws_boot", false).unwrap();
        let patched = patch_hd_boot(&hd, &ws).unwrap();
        if let Some(expect) = std::env::var_os("ICON_TEST_PATCHED") {
            assert_eq!(patched, std::fs::read(expect).unwrap(), "same bytes as patch_hdboot.py");
        }
        // The same disk patched by patch_hdboot.py and rb-cli
        // (`ICON_TEST_PATCHED_DISK`): the same /boot/hd_boot, byte for byte.
        if let Some(other) = std::env::var_os("ICON_TEST_PATCHED_DISK") {
            let mut img2 = crate::devices::wd1002::Disk::hard_auto(std::fs::read(other).unwrap()).data;
            let off2 = files::select(&img2, 0).unwrap();
            let theirs = files::read_file(&mut img2, off2, "/boot/hd_boot", false).unwrap();
            assert!(is_patched(&theirs), "the patched disk's /boot/hd_boot is not patched");
            assert_eq!(patched, theirs, "the same /boot/hd_boot as the disk patched by patch_hdboot.py");
        }
        let done = prepare_disk(&mut img, off, 0).unwrap();
        assert!(done[0].starts_with("patched"), "{done:?}");
        assert_eq!(files::read_file(&mut img, off, "/boot/hd_boot.orig", false).unwrap(), hd);
        let again = prepare_disk(&mut img, off, 0).unwrap();
        assert!(again.iter().all(|d| d.contains("already")), "{again:?}");
    }
}
