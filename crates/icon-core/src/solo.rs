//! A fileserver set up to start like a standalone ("solo") ICON (see
//! icon/fileserver/README.md, which this follows). On ICON system software
//! 4.10.05:
//!
//! - [`patch_hd_boot`]: the fileserver kernel gets the `int 6Ch` handler the
//!   workstation kernel has, so programs with a second code segment (House's
//!   editor, `edite`, `configure`…) run instead of stopping with SHARED
//!   LIBRARY NOT MOUNTED. A port of `icon/fileserver/patch_hdboot.py`.
//! - [`patch_int10`]: then its console driver gets the `int 10h` video
//!   services the workstation's driver has, so MS-DOS under QDOS shows its
//!   output. A port of `icon/fileserver/patch_int10.py`.
//! - [`SYS_INIT_SOLO`]: `/config/sys.init` that also starts the workstation
//!   tasks and the solo extras (speech, snap_admin, ICON keyboard mode).
//!
//! [`prepare_disk`] does all three to a hard disk image, keeping the originals as
//! `/boot/hd_boot.orig` and `/config/sys.init.orig`. On a release 5.00 disk
//! it calls [`prepare_500`] instead, which patches no kernel: it starts
//! ICON-LOOK's environment manager and gives up the fileserver's disk cache.
//! Tested in icon-emu only.

use crate::files::{self, qnx2fs};

/// The modified `/config/sys.init` (LF line ends; the ICON's are RS).
pub const SYS_INIT_SOLO: &str = include_str!("../../../icon/fileserver/sys.init.solo");

/// Release 5.00's `/config/user_fs_sys.init`, which `/sys/_si` runs on a
/// fileserver after its own steps and before the login (LF line ends). An
/// ICON1 only, in case the disk ever starts another machine.
///
/// It also mounts the floating-point library, which `_si` mounts on
/// workstations only: without it a program that calculates stops with
/// "NO-SLIB exception 0040" (Offshore Fishing, opening its map).
pub const USER_INIT_500: &str = "\
\"icon-emu solo: ICON-LOOK on the fileserver's own console
/sys/machine_test +t
if eq #? 0000 then
 /sys/machine_test +8
 if eq #? 0000 then
  mount lib /config/float.slib
 else
  mount lib /config/float8087.slib
 endif
 /sys/env_mgr &
endif
";

/// [`USER_INIT_500`] as it was before December 8, 2026, to replace.
const USER_INIT_500_V1: &str = "\
\"icon-emu solo: ICON-LOOK on the fileserver's own console
/sys/machine_test +t
if eq #? 0000 then
 /sys/env_mgr &
endif
";

const KBASE: usize = 0x2C0; // kernel CS offset 0 in the image
const HD_KCODE: usize = 0x6D50; // hd_boot's kernel code size (0x6D5 paragraphs)
const WS_HANDLER: (usize, usize) = (0x5CBB, 0x5E6E); // int 6Ch handler in ws_boot's kernel
const DEFAULT_TRAP: usize = 0x01DC; // "SHARED LIBRARY NOT MOUNTED" (both kernels)
const STUB: usize = 0x5C4B; // hd_boot's empty stand-in for the installer, called at kern:222F
const STUB_BYTES: [u8; 7] = [0x55, 0x8b, 0xec, 0x8b, 0xe5, 0x5d, 0xc3];

// The int 10h patch (see patch_int10.py, which these follow).
const DEV: usize = 2; // task 2, the device admin (console driver)
const WS_DEV: (usize, usize) = (0x6A30, 0x3A30); // ws_boot's driver: code, data bytes
const HD_DEV: (usize, usize) = (0x5CF0, 0x5910); // hd_boot's (after patch_hd_boot)
const WS_DEV_FNV: u32 = 0xCCEF_9EC9; // FNV-1a of each driver's code
const HD_DEV_FNV: u32 = 0x7621_F77A;
const INT10_BLK: (usize, usize) = (0x3D91, 0x4ABF); // ws: the int 10h module
const INT10_HANDLER: usize = 0x4323; // ws: its entry
const INT10_HOOK: usize = 0x2C70; // hd init: "mov [016A],cs", after the other vectors
const INT10_SWITCH: (usize, usize) = (0x392, 7); // ws data: the module's switch table
const INT10_STACK: usize = 0x200; // new data: the module's private stack, then
const INT10_SAVE: usize = 8; // its 4 words
/// Words written into the copied module (offset in it, value): calls into
/// the rest of the driver re-aimed at hd's copies, jump tables and code
/// constants moved, data addresses mapped to hd's driver data.
/// `icon/fileserver/derive_int10.py` works them out from the two kernels.
#[rustfmt::skip]
const INT10_FIX: [(u16, u16); 179] = [
    (0x001, 0xA334), (0x041, 0xE0D2), (0x087, 0xE7B9), (0x08D, 0xA2B3), (0x090, 0xA2A5), (0x155, 0xDFBE),
    (0x1B2, 0xE6E7), (0x1F1, 0xE64F), (0x1F7, 0xA149), (0x201, 0xE63F), (0x207, 0xA139), (0x20A, 0xA12B),
    (0x22B, 0xE0AC), (0x24E, 0xA0F2), (0x251, 0xA0E4), (0x2D8, 0xDE3B), (0x337, 0xE562), (0x361, 0xE4DF),
    (0x367, 0x9FD9), (0x371, 0xE4CF), (0x377, 0x9FC9), (0x37A, 0x9FBB), (0x3A7, 0x9F99), (0x3AA, 0x9F8B),
    (0x3C7, 0x9F79), (0x3EC, 0x9F54), (0x3EF, 0x9F46), (0x416, 0xE483), (0x42B, 0xE415), (0x431, 0x9F0F),
    (0x434, 0x9F01), (0x443, 0xE482), (0x449, 0x9EF7), (0x459, 0xE49C), (0x45F, 0x9EE1), (0x462, 0x9ED3),
    (0x4C7, 0x9E79), (0x4CA, 0x9E6B), (0x4E7, 0x9E59), (0x4EA, 0x9E4B), (0x4FF, 0xDF87), (0x505, 0x9E3B),
    (0x508, 0x9E2D), (0x522, 0xE01F), (0x54F, 0xE2F1), (0x558, 0x9DE8), (0x55A, 0x5CF0), (0x55C, 0x5D7F),
    (0x55E, 0x5EF9), (0x560, 0x5F40), (0x562, 0x6069), (0x564, 0x6099), (0x566, 0x60DE), (0x568, 0x6123),
    (0x56A, 0x6151), (0x56C, 0x61B9), (0x56E, 0x61D9), (0x570, 0x61F7), (0x572, 0x6357), (0x574, 0x6389),
    (0x576, 0x638F), (0x578, 0x63D4), (0x57A, 0x6814), (0x57C, 0x63F7), (0x57E, 0x6402), (0x580, 0x6462),
    (0x582, 0x64C2), (0x584, 0x6524), (0x586, 0x662E), (0x588, 0x680E), (0x58A, 0x6814), (0x58C, 0x6814),
    (0x58E, 0x670A), (0x590, 0x67EE), (0x5B7, 0x3FBF), (0x5DC, 0x5B26), (0x5E2, 0x5B26), (0x5F4, 0x624A),
    (0x5F8, 0x6262), (0x614, 0x5B22), (0x618, 0x5B20), (0x61F, 0x5B20), (0x629, 0x5B24), (0x62C, 0x3FBF),
    (0x63C, 0x5B26), (0x646, 0x6262), (0x64A, 0x6282), (0x65D, 0x5B20), (0x661, 0x5B22), (0x668, 0x9CCD),
    (0x66C, 0x5B26), (0x66F, 0x5B24), (0x682, 0xE3F4), (0x691, 0xE1AF), (0x697, 0x9CA9), (0x69A, 0x9C9B),
    (0x69D, 0x9CA3), (0x6A0, 0x9C95), (0x6A4, 0x5B26), (0x6A7, 0x5B24), (0x6AD, 0xE1EC), (0x6DC, 0xE164),
    (0x6E2, 0x9C5E), (0x6E5, 0x9C50), (0x6E9, 0x5B26), (0x6EC, 0x5B24), (0x705, 0x9C3B), (0x708, 0x9C2D),
    (0x70B, 0x5B24), (0x710, 0x9C30), (0x713, 0x9C22), (0x717, 0x5B26), (0x71A, 0x5B24), (0x720, 0xE179),
    (0x763, 0xE438), (0x76A, 0xE0D6), (0x770, 0x9BD0), (0x773, 0x9BC2), (0x777, 0x5B26), (0x77A, 0x5B24),
    (0x780, 0xE119), (0x7C3, 0xE3D8), (0x7CA, 0xE076), (0x7D0, 0x9B70), (0x7D3, 0x9B62), (0x7DB, 0x5B26),
    (0x7DE, 0x5B24), (0x7F7, 0xDB7D), (0x80D, 0x9B33), (0x832, 0x9B0E), (0x835, 0x9B00), (0x83D, 0x5B26),
    (0x840, 0x5B24), (0x8C8, 0xD84B), (0x924, 0xD7EF), (0x936, 0xDF0A), (0x93C, 0x9A04), (0x93F, 0x99F6),
    (0x947, 0x5B26), (0x94A, 0x5B24), (0x9A6, 0xD76D), (0xA00, 0xD713), (0xA12, 0xDE2E), (0xA18, 0x9928),
    (0xA1B, 0x991A), (0xA1F, 0x5B26), (0xA22, 0x5B24), (0xA2F, 0xCC98), (0xA32, 0x990E), (0xA36, 0xDE63),
    (0xA5D, 0xDDE3), (0xA63, 0x98DD), (0xA67, 0xDE32), (0xA76, 0xDF0B), (0xA85, 0xDDBB), (0xA8B, 0x98B5),
    (0xA8F, 0xDE0A), (0xA9A, 0xDDA6), (0xAA0, 0x98A0), (0xAA8, 0xD5ED), (0xABF, 0xDEC2), (0xADE, 0xDD62),
    (0xAE4, 0x985C), (0xAEA, 0x5910), (0xAFC, 0x9844), (0xAFF, 0x9836), (0xB03, 0x5B26), (0xB06, 0x5B24),
    (0xB1C, 0x9824), (0xB1F, 0x9816), (0xB22, 0x981E), (0xB25, 0x9810), (0xB2D, 0x5B26), (0xB30, 0x5B24),
    (0xB4C, 0x69A9), (0xBA8, 0xD56B), (0xBCE, 0xD545), (0xBF4, 0xD51F), (0xC1D, 0x9723),
];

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

fn fnv1a(b: &[u8]) -> u32 {
    b.iter().fold(0x811C_9DC5u32, |h, &x| (h ^ x as u32).wrapping_mul(0x0100_0193))
}

/// Task `t`'s entry in the image's task table, where its code starts in
/// the image, and its code and data sizes in bytes.
fn task(img: &[u8], t: usize) -> Option<(usize, usize, usize, usize)> {
    let o = 0x138 + 0x40 * t;
    if img.len() < o + 0x12 {
        return None;
    }
    Some((o, 0x100 + u16_at(img, o + 8) as usize * 16, u16_at(img, o + 0xE) as usize * 16, u16_at(img, o + 0x10) as usize * 16))
}

/// The boot file for a changed image: `hd_file`'s header, the re-coded
/// image, its sizes and sums.
fn rebuild(hd_file: &[u8], img: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = hd_file[..0x180].to_vec();
    out.extend(rle(img));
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

    rebuild(hd_file, &img)
}

/// Whether `hd_boot`'s console driver already serves int 10h ([`patch_int10`]).
pub fn is_int10_patched(hd_file: &[u8]) -> bool {
    unrle(hd_file).is_ok_and(|(hd, _)| task(&hd, DEV).is_some_and(|(_, start, _, _)| hd.get(start + INT10_HOOK) == Some(&0xE8)))
}

/// `hd_boot` (already through [`patch_hd_boot`]) with ws_boot's int 10h
/// module added to its console driver: the PC video BIOS calls MS-DOS makes
/// under QDOS, which the fileserver's driver was built without, so on a solo
/// ICON DOS ran but showed nothing. The module goes after the driver's code,
/// its own data (a switch table, a private stack, 4 words) after the
/// driver's data, and the driver's start-up sets the vector. Refuses any
/// build but 4.10.05.
pub fn patch_int10(hd_file: &[u8], ws_file: &[u8]) -> Result<Vec<u8>, String> {
    let (hd, end) = unrle(hd_file)?;
    let (ws, _) = unrle(ws_file)?;
    if end != hd_file.len() {
        return Err("hd_boot has data after its end mark".into());
    }
    if !is_patched(hd_file) {
        return Err("hd_boot needs the int 6Ch patch first".into());
    }
    if is_int10_patched(hd_file) {
        return Err("hd_boot already serves int 10h".into());
    }
    let (ho, hs, hcl, hdl) = task(&hd, DEV).ok_or("hd_boot is too short")?;
    let (_, wss, wcl, wdl) = task(&ws, DEV).ok_or("ws_boot is too short")?;
    if (hcl, hdl) != HD_DEV || hd.len() < hs + hcl + hdl || fnv1a(&hd[hs..hs + hcl]) != HD_DEV_FNV {
        return Err("not the 4.10.05 hd_boot (its console driver differs)".into());
    }
    if (wcl, wdl) != WS_DEV || ws.len() < wss + wcl + wdl || fnv1a(&ws[wss..wss + wcl]) != WS_DEV_FNV {
        return Err("not the 4.10.05 ws_boot (its console driver differs)".into());
    }
    let new = HD_DEV.0; // the module goes right after the driver's code
    let db = new as i64 - INT10_BLK.0 as i64;
    let moved = |a: u16| (a as i64 + db) as u16;

    let mut blk = ws[wss + INT10_BLK.0..wss + INT10_BLK.1].to_vec();
    for (o, v) in INT10_FIX {
        put16(&mut blk, o as usize, v);
    }
    let stub_off = new + blk.len();
    blk.extend([0x8C, 0x0E, 0x6A, 0x01]); // mov [016A],cs (what the hook replaces)
    blk.extend([0xC7, 0x06, 0x40, 0x00]); // mov word [0040],handler
    blk.extend(moved(INT10_HANDLER as u16).to_le_bytes());
    blk.extend([0x8C, 0x0E, 0x42, 0x00, 0xC3]); // mov [0042],cs ; ret
    let ncode = blk.len().div_ceil(16);
    blk.resize(ncode * 16, 0x90);
    let mut code = [&hd[hs..hs + hcl], &blk[..]].concat();
    let call = rel16(INT10_HOOK + 3, stub_off);
    code[INT10_HOOK..INT10_HOOK + 4].copy_from_slice(&[0xE8, call[0], call[1], 0x90]);

    let ndata = (16 + INT10_STACK + INT10_SAVE).div_ceil(16);
    let mut data = vec![0u8; ndata * 16];
    let wd = &ws[wss + wcl..];
    for i in 0..INT10_SWITCH.1 {
        put16(&mut data, 2 * i, moved(u16_at(wd, INT10_SWITCH.0 + 2 * i)));
    }

    let mut img = [&hd[..hs], &code[..], &hd[hs + hcl..hs + hcl + hdl], &data[..], &hd[hs + hcl + hdl..]].concat();
    let (nc, nd) = (ncode as u16, ndata as u16);
    // The driver's code and data grow; the later tasks move up.
    let v = u16_at(&img, ho + 0xE) + nc;
    put16(&mut img, ho + 0xE, v);
    let v = u16_at(&img, ho + 0x10) + nd;
    put16(&mut img, ho + 0x10, v);
    for t in DEV + 1..6 {
        let o = 0x138 + 0x40 * t + 8;
        let v = u16_at(&img, o) + nc + nd;
        put16(&mut img, o, v);
    }
    let v = u16_at(&img, 0xE) + nc; // the driver's data segment
    put16(&mut img, 0xE, v);
    for o in [0x12, 0x16] {
        // tasks 3 and 4's data segments
        let v = u16_at(&img, o) + nc + nd;
        put16(&mut img, o, v);
    }
    rebuild(hd_file, &img)
}

/// Set a 4.10.05 hard disk volume up to start like a solo ICON: patch
/// `/boot/hd_boot` for int 6Ch and int 10h (keeping the original as
/// `/boot/hd_boot.orig`; a disk with only the int 6Ch patch gets the int
/// 10h one added) and install the solo
/// `/config/sys.init` (keeping `/config/sys.init.orig`). `now` is the ICON's
/// clock (Unix seconds). Returns what it did; a disk already set up is left
/// as it is.
pub fn prepare_disk(image: &mut Vec<u8>, offset: u64, now: i64) -> Result<Vec<String>, String> {
    if is_500(image, offset) {
        return prepare_500(image, offset, now);
    }
    let qerr = |e: qnx2fs::Error| e.to_string();
    let mut done = Vec::new();
    let orig = files::read_file(image, offset, "/boot/hd_boot", false).map_err(|e| format!("/boot/hd_boot: {e} (is ICON system software installed?)"))?;
    let mut hd = orig.clone();
    let mut ws = None;
    let mut read_ws = |image: &mut Vec<u8>| -> Result<Vec<u8>, String> {
        if ws.is_none() {
            ws = Some(files::read_file(image, offset, "/boot/ws_boot", false).map_err(|e| format!("/boot/ws_boot: {e}"))?);
        }
        Ok(ws.clone().unwrap_or_default())
    };
    if is_patched(&hd) {
        done.push("/boot/hd_boot already patched".to_string());
    } else {
        hd = patch_hd_boot(&hd, &read_ws(image)?)?;
        done.push("patched /boot/hd_boot (the original is /boot/hd_boot.orig)".into());
    }
    if is_int10_patched(&hd) {
        done.push("/boot/hd_boot already serves int 10h".to_string());
    } else {
        // A build this can't patch keeps the int 6Ch patch, without QDOS's screen.
        match patch_int10(&hd, &read_ws(image)?) {
            Ok(p) => {
                hd = p;
                done.push("gave /boot/hd_boot the int 10h video services, so QDOS shows MS-DOS".into());
            }
            Err(e) => done.push(format!("did not add int 10h to /boot/hd_boot ({e}), so QDOS shows nothing")),
        }
    }
    if hd != orig {
        if files::read_file(image, offset, "/boot/hd_boot.orig", false).is_err() {
            files::write_file(image, offset, "/boot/hd_boot.orig", &orig, false, false, now).map_err(qerr)?;
        }
        files::write_file(image, offset, "/boot/hd_boot", &hd, false, true, now).map_err(qerr)?;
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

/// Whether the volume holds release 5.00: its fileserver kernel and the
/// start-up program that replaced `/config/sys.init`.
pub fn is_500(image: &mut Vec<u8>, offset: u64) -> bool {
    ["/boot/icon1_fs_boot", "/sys/_si"].iter().all(|p| files::read_file(image, offset, p, false).is_ok())
}

/// Set a release 5.00 volume up for a LEXICON on its own (1 MB): the
/// graphical login and ICON-LOOK on its console. Its kernel needs no patch.
///
/// - [`USER_INIT_500`]: `_si` starts `/sys/env_mgr` on workstations and
///   standalone ICON2s only, and without it ICON-LOOK users fall back to
///   `Login:`. With it running, `_si` goes on to the graphical login.
/// - `/sys/add_cache`: on a 1 MB fileserver `_si` always takes 35 tracks of
///   17 blocks, about 300K, for a disk cache, and nothing gives them back;
///   the student's desktop does not fit beside it. `_si` only starts that
///   program, so one that does nothing ([`cache_stand_in`]) takes its
///   place; the original is `/sys/add_cache.orig`.
/// - `/util/stop_dbase` is not executable: QDOS would stop the database
///   administrator ICON-LOOK is using (docs/REBUILD.md).
///
/// A disk that boots a standalone ICON2 is solo already (`_si` starts the
/// manager and takes no cache), and gets the last change only. The start-up
/// file would do nothing there but run, and that alone moves QNX's tasks in
/// memory so that DOS's largest free block falls below the 390K Crosscountry
/// Canada needs.
pub fn prepare_500(image: &mut Vec<u8>, offset: u64, now: i64) -> Result<Vec<String>, String> {
    let qerr = |e: qnx2fs::Error| e.to_string();
    let mut done = Vec::new();
    let icon2 = crate::lexicon::boots_icon2(image);
    if icon2 {
        done.push("this disk boots a standalone ICON2, which is already solo".to_string());
    } else {
        prepare_500_lexicon(image, offset, now, &mut done)?;
    }

    const STOP: &str = "/util/stop_dbase";
    let perms = |image: &mut Vec<u8>| -> Result<String, String> {
        let mut vol = files::open(image, offset).map_err(qerr)?;
        Ok(vol.lookup(STOP).map_err(|e| format!("{STOP}: {e}"))?.describe())
    };
    let before = perms(image)?;
    files::set_owner_perms(image, offset, STOP, None, Some(["rm", "-", "-"]))?;
    done.push(if perms(image)? == before {
        format!("{STOP} already not executable")
    } else {
        format!("{STOP} is not executable, so QDOS leaves ICON-LOOK's database running")
    });
    Ok(done)
}

/// A program that ends at once, successfully, whatever its arguments: the
/// release's `/sys/net_blink_on` with one jump changed. As it is, the
/// arguments `_si` gives `add_cache` make it print its syntax and fail, and
/// `_si` says "System Initialization Error: error creating /sys/add_cache".
fn cache_stand_in(net_blink_on: &[u8]) -> Result<Vec<u8>, String> {
    // main: cmp argc,1 / je run, and its end: exit(0).
    const JUMP: usize = 0x8C;
    const EXIT: usize = 0xDE;
    if net_blink_on.get(JUMP - 4..JUMP + 2) != Some(&[0x83, 0x7E, 0x0E, 0x01, 0x74, 0x26]) || net_blink_on.get(EXIT..EXIT + 5) != Some(&[0xB8, 0x00, 0x00, 0x50, 0xE8]) {
        return Err("/sys/net_blink_on is not release 5.00's".into());
    }
    let mut p = net_blink_on.to_vec();
    p[JUMP] = 0xEB; // jmp EXIT
    p[JUMP + 1] = (EXIT - JUMP - 2) as u8;
    Ok(p)
}

/// [`prepare_500`]'s changes for a LEXICON: the environment manager and the
/// disk cache.
fn prepare_500_lexicon(image: &mut Vec<u8>, offset: u64, now: i64, done: &mut Vec<String>) -> Result<(), String> {
    let qerr = |e: qnx2fs::Error| e.to_string();
    const INIT: &str = "/config/user_fs_sys.init";
    let ours = files::host_text_to_icon(USER_INIT_500.as_bytes()).map_err(qerr)?;
    let current = files::read_file(image, offset, INIT, false).ok();
    if current.as_ref().is_some_and(|c| c.starts_with(&ours)) {
        done.push(format!("{INIT} already starts ICON-LOOK's environment manager"));
    } else {
        // The site's own commands stay, after ours.
        let v1 = files::host_text_to_icon(USER_INIT_500_V1.as_bytes()).map_err(qerr)?;
        let theirs = current.as_deref().unwrap_or_default();
        let text = [&ours[..], theirs.strip_prefix(&v1[..]).unwrap_or(theirs)].concat();
        files::write_file(image, offset, INIT, &text, false, current.is_some(), now).map_err(qerr)?;
        files::set_owner_perms(image, offset, INIT, None, Some(["rwaem", "re", "re"]))?;
        done.push(format!("{INIT} mounts the floating-point library and starts ICON-LOOK's environment manager"));
    }

    const CACHE: &str = "/sys/add_cache";
    let blink = files::read_file(image, offset, "/sys/net_blink_on", false).map_err(|e| format!("/sys/net_blink_on: {e}"))?;
    let stand_in = cache_stand_in(&blink)?;
    let cache = files::read_file(image, offset, CACHE, false).map_err(|e| format!("{CACHE}: {e}"))?;
    if cache == stand_in {
        done.push(format!("{CACHE} already left out"));
    } else if cache == blink {
        // Set up before December 7, 2026: net_blink_on as it is.
        files::write_file(image, offset, CACHE, &stand_in, false, true, now).map_err(qerr)?;
        done.push(format!("{CACHE}, left out before, no longer shows an error at start-up"));
    } else {
        let orig = format!("{CACHE}.orig");
        if files::read_file(image, offset, &orig, false).is_err() {
            files::write_file(image, offset, &orig, &cache, false, false, now).map_err(qerr)?;
        }
        files::write_file(image, offset, CACHE, &stand_in, false, true, now).map_err(qerr)?;
        done.push(format!("left out the 300K disk cache, for ICON-LOOK's memory (the original program is {orig})"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With a real 5.00 disk (`ICON_500_DISK`): the three changes, a site's
    /// own start-up commands kept, and nothing on a second run.
    #[test]
    fn prepares_a_real_500_disk() {
        let Some(path) = std::env::var_os("ICON_500_DISK") else { return };
        let mut img = crate::devices::wd1002::Disk::hard_auto(std::fs::read(path).unwrap()).data;
        let off = files::select(&img, 0).unwrap();
        assert!(is_500(&mut img, off));
        const INIT: &str = "/config/user_fs_sys.init";
        let had = files::read_file(&mut img, off, INIT, false).is_ok();
        files::write_file(&mut img, off, INIT, b"mine\n", true, had, 0).unwrap();
        prepare_disk(&mut img, off, 0).unwrap();
        let text = files::read_file(&mut img, off, INIT, true).unwrap();
        assert_eq!(text, format!("{USER_INIT_500}mine\n").as_bytes());
        let read = |img: &mut Vec<u8>, p: &str| files::read_file(img, off, p, false).unwrap();
        let blink = read(&mut img, "/sys/net_blink_on");
        assert_eq!(read(&mut img, "/sys/add_cache"), cache_stand_in(&blink).unwrap());
        assert_ne!(read(&mut img, "/sys/add_cache.orig"), read(&mut img, "/sys/add_cache"));
        let again = img.clone();
        let done = prepare_disk(&mut img, off, 0).unwrap();
        assert!(done.iter().all(|d| d.contains("already")), "{done:?}");
        assert!(img == again, "a second run changed the disk");
        // An older set-up's start-up commands are replaced, the site's kept.
        let old = format!("{USER_INIT_500_V1}mine\n");
        files::write_file(&mut img, off, INIT, old.as_bytes(), true, true, 0).unwrap();
        prepare_disk(&mut img, off, 0).unwrap();
        assert_eq!(files::read_file(&mut img, off, INIT, true).unwrap(), format!("{USER_INIT_500}mine\n").as_bytes());
        // A disk set up with net_blink_on itself gets the quiet one; the original stays.
        let orig = read(&mut img, "/sys/add_cache.orig");
        files::write_file(&mut img, off, "/sys/add_cache", &blink, false, true, 0).unwrap();
        prepare_disk(&mut img, off, 0).unwrap();
        assert_eq!(read(&mut img, "/sys/add_cache"), cache_stand_in(&blink).unwrap());
        assert_eq!(read(&mut img, "/sys/add_cache.orig"), orig);
    }

    /// With a real standalone ICON2's 5.00 disk (`ICON2_500_DISK`): no
    /// start-up file, and the disk cache program stays.
    #[test]
    fn a_standalone_icon2_disk_is_solo_already() {
        let Some(path) = std::env::var_os("ICON2_500_DISK") else { return };
        let mut img = std::fs::read(path).unwrap();
        let off = files::select(&img, 0).unwrap();
        let cache = files::read_file(&mut img, off, "/sys/add_cache", false).unwrap();
        let done = prepare_disk(&mut img, off, 0).unwrap();
        assert!(done[0].contains("already solo"), "{done:?}");
        assert!(files::read_file(&mut img, off, "/config/user_fs_sys.init", false).is_err());
        assert_eq!(files::read_file(&mut img, off, "/sys/add_cache", false).unwrap(), cache);
    }

    /// An ICON fileserver's 300K disk cache leaves ICON-LOOK too little of
    /// 1 MB beside the speech service, which a real ICON's chip keeps loaded.
    #[test]
    fn the_solo_start_up_takes_no_disk_cache_on_an_icon() {
        // A Windows checkout may have CRLF (installing converts it).
        let all = SYS_INIT_SOLO.replace("\r\n", "\n");
        let icon = all.split_once("\n:icon_fs\n").unwrap().1;
        assert!(!icon.contains("/sys/add_cache"), "{icon}");
        assert!(icon.contains("/sys/speech &"));
    }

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
        assert!(done[1].starts_with("gave /boot/hd_boot the int 10h"), "{done:?}");
        assert_eq!(files::read_file(&mut img, off, "/boot/hd_boot.orig", false).unwrap(), hd);
        // The same bytes as patch_hdboot.py then patch_int10.py (MD5 75612296ad88604d5e2d0d66e64eabbb).
        let both = files::read_file(&mut img, off, "/boot/hd_boot", false).unwrap();
        assert!(is_patched(&both) && is_int10_patched(&both));
        assert_eq!((both.len(), fnv1a(&both)), (106_430, 0xC55F_B445), "not the Python scripts' hd_boot");
        assert_eq!(patch_int10(&patched, &ws).unwrap(), both);
        assert!(patch_int10(&both, &ws).unwrap_err().contains("already"));
        assert!(patch_int10(&hd, &ws).unwrap_err().contains("int 6Ch"));
        let again = prepare_disk(&mut img, off, 0).unwrap();
        assert!(again.iter().all(|d| d.contains("already")), "{again:?}");

        // A disk set up before the int 10h patch existed gets it added.
        files::write_file(&mut img, off, "/boot/hd_boot", &patched, false, true, 0).unwrap();
        let done = prepare_disk(&mut img, off, 0).unwrap();
        assert_eq!(done[0], "/boot/hd_boot already patched", "{done:?}");
        assert!(done[1].starts_with("gave"), "{done:?}");
        assert_eq!(files::read_file(&mut img, off, "/boot/hd_boot", false).unwrap(), both);
        assert_eq!(files::read_file(&mut img, off, "/boot/hd_boot.orig", false).unwrap(), hd, "the original kept");
    }

    /// The fix-up table stays inside the module and covers whole words.
    #[test]
    fn int10_fixups_fit_the_module() {
        let len = INT10_BLK.1 - INT10_BLK.0;
        assert!(INT10_FIX.iter().all(|&(o, _)| o as usize + 2 <= len));
        assert!(INT10_FIX.windows(2).all(|w| w[0].0 + 2 <= w[1].0), "sorted, not overlapping");
        assert!(INT10_HANDLER > INT10_BLK.0 && INT10_HANDLER < INT10_BLK.1);
    }
}
