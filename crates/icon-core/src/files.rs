//! Files on the ICON's disks, for moving them in and out from the host: find
//! the QNX 2 volumes in a diskette or hard-disk image, and edit them with the
//! `qnx2fs` crate.
//!
//! Never edit a disk that a running fileserver has mounted: QNX caches it
//! (the hard disk especially) and would write its own view back over the change.

use std::io::Cursor;

pub use qnx2fs;
use qnx2fs::Volume;

/// One QNX 2 volume in a disk image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolumeInfo {
    pub label: String,
    /// Byte offset of the volume's block 1.
    pub offset: u64,
}

/// The QNX 2 volumes in a disk image. A diskette is one volume at offset 0.
/// An ICON hard disk has a PC-style partition table in its first sector;
/// types 07, 08 and 09 are QNX 2. Release 4.10 stores their starts as 1-based
/// block numbers; release 5.00 stores them 0-based on every machine, LEXICON
/// and PC fileservers alike (see [`start_base`]). Both are read here.
pub fn volumes(image: &[u8]) -> Vec<VolumeInfo> {
    if is_qnx(image, 0) {
        return vec![VolumeInfo { label: "whole disk".into(), offset: 0 }];
    }
    let back = match start_base(image) {
        Some(StartBase::Zero) => 0,
        _ => 1,
    };
    qnx2_entries(image)
        .into_iter()
        .filter_map(|(i, start)| {
            let offset = (u64::from(start) - back) * 512;
            is_qnx(image, offset).then(|| VolumeInfo { label: format!("partition {}", i + 1), offset })
        })
        .collect()
}

fn is_qnx(image: &[u8], offset: u64) -> bool {
    qnx2fs::looks_like_qnx2(&mut Cursor::new(image), offset)
}

/// How a hard disk's QNX 2 entries (types 07-09) count their starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartBase {
    /// The entry names the volume's first sector: release 5.00 (its fdisk, `mount` and disk drivers).
    Zero,
    /// The entry names the sector after it: release 4.10.
    One,
}

impl StartBase {
    pub fn other(self) -> Self {
        match self {
            StartBase::Zero => StartBase::One,
            StartBase::One => StartBase::Zero,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            StartBase::Zero => "0-based",
            StartBase::One => "1-based",
        }
    }

    /// `zero-based` / `one-based` (or `0` / `1`), as the command line spells it.
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "zero-based" | "0-based" | "zero" | "0" => Some(StartBase::Zero),
            "one-based" | "1-based" | "one" | "1" => Some(StartBase::One),
            _ => None,
        }
    }
}

/// The partition table's QNX 2 entries: (slot, stored start).
fn qnx2_entries(image: &[u8]) -> Vec<(usize, u32)> {
    if image.len() < 512 || image[510..512] != [0x55, 0xAA] {
        return Vec::new();
    }
    (0..4)
        .filter_map(|i| {
            let e = &image[0x1BE + 16 * i..0x1BE + 16 * (i + 1)];
            let start = u32::from_le_bytes([e[8], e[9], e[10], e[11]]);
            ((0x07..=0x09).contains(&e[4]) && start >= 1).then_some((i, start))
        })
        .collect()
}

/// Which convention a hard disk's QNX 2 entries use, judged by where their
/// volumes' roots actually are: one convention per disk, the same rule as
/// Rusty Backup's. `None` when no entry holds a formatted volume, or when the
/// entries disagree.
pub fn start_base(image: &[u8]) -> Option<StartBase> {
    let mut found = None;
    for (_, start) in qnx2_entries(image) {
        let at = u64::from(start) * 512;
        let base = if is_qnx(image, at) {
            StartBase::Zero
        } else if is_qnx(image, at - 512) {
            StartBase::One
        } else {
            continue;
        };
        if found.is_some_and(|f| f != base) {
            return None;
        }
        found = Some(base);
    }
    found
}

/// One rewritten partition entry: its slot (0-3) and stored start before and after.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rebased {
    pub slot: usize,
    pub from: u32,
    pub to: u32,
}

/// Store a hard disk's QNX 2 starts `to` the given convention, in place. Only
/// the start fields of the 07-09 entries change; converting back gives the
/// same bytes. Fails when the disk has no formatted QNX 2 partition, mixes
/// conventions, or already uses `to`.
pub fn rebase_starts(image: &mut [u8], to: StartBase) -> Result<Vec<Rebased>, String> {
    let from = start_base(image).ok_or("not a hard disk with a formatted QNX 2 partition")?;
    if from == to {
        return Err(format!("its partition starts are already {}", to.label()));
    }
    let mut out = Vec::new();
    for (slot, start) in qnx2_entries(image) {
        let moved = match to {
            StartBase::One => start.checked_add(1),
            StartBase::Zero => start.checked_sub(1).filter(|&s| s >= 1),
        }
        .ok_or_else(|| format!("partition {} has no room to move", slot + 1))?;
        out.push(Rebased { slot, from: start, to: moved });
    }
    for r in &out {
        let at = 0x1BE + 16 * r.slot + 8;
        image[at..at + 4].copy_from_slice(&r.to.to_le_bytes());
    }
    Ok(out)
}

/// Open the volume at `offset` for reading and editing in place.
pub fn open(image: &mut Vec<u8>, offset: u64) -> qnx2fs::Result<Volume<Cursor<&mut Vec<u8>>>> {
    Volume::open(Cursor::new(image), offset)
}

/// The volume to use: `part` 0 means the first one (a diskette's only volume,
/// or a hard disk's first partition); `n` means hard-disk partition `n`.
pub fn select(image: &[u8], part: usize) -> Result<u64, String> {
    let vols = volumes(image);
    let found = if part == 0 {
        vols.first()
    } else {
        vols.iter().find(|v| v.label == format!("partition {part}") || (part == 1 && v.offset == 0))
    };
    found.map(|v| v.offset).ok_or_else(|| {
        if vols.is_empty() {
            "no QNX filesystem on this disk (a blank diskette must be formatted: use a new pre-formatted one)".into()
        } else {
            format!("no QNX partition {part} (found: {})", vols.iter().map(|v| v.label.as_str()).collect::<Vec<_>>().join(", "))
        }
    })
}

/// A file's contents. With `text`, an ICON text file comes back as UTF-8 with
/// LF line ends (accents and underline codes decoded, see [`crate::text`]);
/// anything else is returned as it is.
pub fn read_file(image: &mut Vec<u8>, offset: u64, path: &str, text: bool) -> qnx2fs::Result<Vec<u8>> {
    let data = open(image, offset)?.get(path)?;
    if !text {
        return Ok(data);
    }
    Ok(match crate::text::decode(&data) {
        Some(d) if d.exact => d.text.into_bytes(),
        _ if qnx2fs::looks_like_rs_text(&data) => qnx2fs::rs_to_lf(&data),
        _ => data,
    })
}

/// Host text as the ICON stores it: UTF-8 is encoded (RS line ends, Telidon
/// accents); other text only gets RS line ends; binary data is unchanged.
pub fn host_text_to_icon(data: &[u8]) -> qnx2fs::Result<Vec<u8>> {
    match std::str::from_utf8(data) {
        Ok(s) if crate::text::is_text(data) => {
            crate::text::encode(&s.replace("\r\n", "\n"), crate::text::ICON_DEFAULT).map_err(|bad| unstorable(&bad))
        }
        _ if looks_like_text(data) => Ok(qnx2fs::lf_to_rs(data)),
        _ => Ok(data.to_vec()),
    }
}

/// The error for characters the ICON has no way to store.
pub fn unstorable(bad: &[char]) -> qnx2fs::Error {
    let list: Vec<String> = bad.iter().map(|c| format!("{c} (U+{:04X})", *c as u32)).collect();
    qnx2fs::Error::InvalidData(format!("the ICON can't store these characters: {}", list.join(", ")))
}

/// Write a file. With `text`, host text gets QNX's RS line endings; with
/// `replace`, an existing file of that name is deleted first. `now` is Unix
/// seconds as the ICON's clock reads (see `devices::rtc::icon_time`).
pub fn write_file(
    image: &mut Vec<u8>,
    offset: u64,
    path: &str,
    data: &[u8],
    text: bool,
    replace: bool,
    now: i64,
) -> qnx2fs::Result<qnx2fs::Entry> {
    let mut vol = open(image, offset)?;
    vol.set_clock(now);
    let body = if text { host_text_to_icon(data)? } else { data.to_vec() };
    if replace {
        // A file already there keeps its permissions and owner.
        vol.replace(path, &body, &qnx2fs::NewEntry::default())
    } else {
        vol.put(path, &body, &qnx2fs::NewEntry::default())
    }
}

/// Copy the file or folder at `src_path` (volume `src_offset` of `src`) into
/// the folder `dst_dir` of volume `dst_offset` in `dst`, keeping permissions,
/// owners and dates. `src` and `dst` may be the same disk's bytes: the source
/// is read from its own snapshot.
#[allow(clippy::too_many_arguments)]
pub fn copy(
    src: &[u8],
    src_offset: u64,
    src_path: &str,
    dst: &mut Vec<u8>,
    dst_offset: u64,
    dst_dir: &str,
    replace: bool,
    now: i64,
) -> qnx2fs::Result<qnx2fs::CopyReport> {
    let mut from = Volume::open(Cursor::new(src.to_vec()), src_offset)?;
    let mut to = open(dst, dst_offset)?;
    to.set_clock(now);
    let dst_dir = if dst_dir.is_empty() { "/" } else { dst_dir };
    // The source is its own snapshot, so even a folder copied into itself
    // is copied once, as it was.
    let report = to.copy_from(&mut from, src_path, dst_dir, replace)?;
    // A folder that was already there keeps its own owner and permissions in
    // copy_from; give every copied folder the source's, so a tree copied into
    // folders made beforehand (to keep them in the first 32 MB) still gives
    // each user their home and leaves /tmp open to all.
    let top = from.lookup(src_path)?;
    let mut stack = Vec::new();
    if top.is_dir {
        let target = if src_path.trim_matches('/').is_empty() { dst_dir.trim_end_matches('/').to_string() } else { join_path(dst_dir, &top.name) };
        stack.push((top, target));
    }
    while let Some((dir, target)) = stack.pop() {
        if !target.is_empty() {
            let t = to.lookup(&target)?;
            to.set_attributes(&t, dir.attributes())?;
        }
        for child in from.list(&dir.path)? {
            if child.is_dir {
                let t = join_path(&target, &child.name);
                stack.push((child, t));
            }
        }
    }
    Ok(report)
}

fn join_path(dir: &str, name: &str) -> String {
    format!("{}/{name}", dir.trim_end_matches('/'))
}

/// Parse a class of QNX 2 permission letters (`rwaem` for a file, `rcbm`
/// for a folder; `-` for none) into its bits.
pub fn perm_bits(letters: &str, dir: bool) -> Result<u8, String> {
    let table: &[(char, u8)] = if dir { &[('r', 1), ('c', 4), ('b', 8), ('m', 0x10)] } else { &[('r', 1), ('w', 2), ('a', 4), ('e', 8), ('m', 0x10)] };
    let mut bits = 0;
    for c in letters.chars().filter(|&c| c != '-') {
        bits |= table.iter().find(|(l, _)| *l == c).map(|&(_, b)| b).ok_or_else(|| format!("{letters:?}: expected the letters {}", if dir { "rcbm" } else { "rwaem" }))?;
    }
    Ok(bits)
}

/// One class of permissions as a release distribution file writes it: five
/// letters, `m e/b a/c w r` from the top bit down (`me--r`, `m-c-r`).
fn rdf_bits(letters: &str) -> Option<u8> {
    let l: Vec<char> = letters.chars().collect();
    if l.len() != 5 {
        return None;
    }
    Some(l.iter().zip([0x10u8, 0x08, 0x04, 0x02, 0x01]).filter(|(c, _)| **c != '-').map(|(_, b)| b).sum())
}

/// Apply a release distribution file (`/config/rdf_os`: `path version group
/// member owner group other flag`, `#` comments, RS or newline line ends):
/// make the folders it lists that are missing and give everything it lists
/// that is on the volume its owner and permissions. Lines flagged `d`
/// (obsolete files) are skipped. Returns (folders made, entries set).
pub fn apply_rdf(image: &mut Vec<u8>, offset: u64, text: &[u8], now: i64) -> Result<(usize, usize), String> {
    let mut vol = open(image, offset).map_err(|e| e.to_string())?;
    vol.set_clock(now);
    let text = String::from_utf8_lossy(text).replace('\u{1e}', "\n");
    let (mut made, mut set) = (0, 0);
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 8 || !f[0].starts_with('/') || f[7] == "d" {
            continue;
        }
        let (Ok(g), Ok(m), Some(o), Some(gp), Some(x)) = (f[2].parse::<u8>(), f[3].parse::<u8>(), rdf_bits(f[4]), rdf_bits(f[5]), rdf_bits(f[6])) else { continue };
        let path = f[0].trim_end_matches('/');
        if path.is_empty() {
            continue;
        }
        let e = match vol.lookup(path) {
            Ok(e) => e,
            Err(_) if f[0].ends_with('/') => {
                vol.mkdir(path, &qnx2fs::NewEntry::default()).map_err(|e| format!("{path}: {e}"))?;
                made += 1;
                vol.lookup(path).map_err(|e| e.to_string())?
            }
            Err(_) => continue,
        };
        let mut a = e.attributes();
        (a.group, a.member, a.attr, a.group_perms, a.other_perms) = (g, m, o, gp, x);
        vol.set_attributes(&e, a).map_err(|e| format!("{path}: {e}"))?;
        set += 1;
    }
    Ok((made, set))
}

/// Change a file's or folder's owner (group, member) and/or permissions
/// (owner, group, other as letters), keeping everything else.
pub fn set_owner_perms(image: &mut Vec<u8>, offset: u64, path: &str, owner: Option<(u8, u8)>, perms: Option<[&str; 3]>) -> Result<(), String> {
    let mut vol = open(image, offset).map_err(|e| e.to_string())?;
    let e = vol.lookup(path).map_err(|e| e.to_string())?;
    let mut a = e.attributes();
    if let Some((g, m)) = owner {
        a.group = g;
        a.member = m;
    }
    if let Some([o, g, x]) = perms {
        a.attr = perm_bits(o, e.is_dir)?;
        a.group_perms = perm_bits(g, e.is_dir)?;
        a.other_perms = perm_bits(x, e.is_dir)?;
    }
    vol.set_attributes(&e, a).map_err(|e| e.to_string())
}

// ---- Watcom 3.00 on system 4.10
//
// Watcom's 1987 programs for the ICON (the editor `wedit` and the Pascal
// runtime `pascal_m`, from the Pascal 3.00 diskette) save the screen palette
// at start-up from the kernel's word at sys:0x6C and set it again. In the
// 640-pixel mode they take colour registers 0-1 from the low nibble and 2-3
// from the high nibble of the word's *low byte*: right for the 4.01 kernel,
// which keeps NVRAM's palette word there as it is (F4F4), wrong for 4.10,
// which stores one nibble per register (FF44). On a 4.10 system every
// register becomes 4 and the screen is dark blue on dark blue. Taking registers 2-3 from
// the high nibble of the *high byte* (`mov ah,bh` for `mov ah,bl`) is right
// for both kernels.

/// The 640-pixel palette routine: regs 0,1 <- bl & 0F; regs 2,3 <- (bl|bh) & F0.
fn watcom_palette_routine(data: &[u8]) -> Option<(usize, bool)> {
    const HEAD: [u8; 7] = [0x8A, 0xE3, 0x80, 0xE4, 0x0F, 0x2A, 0xC0];
    data.windows(21).enumerate().find_map(|(i, w)| {
        let shape = w[..7] == HEAD
            && w[7] == 0xE8
            && w[10..12] == [0xFE, 0xC0]
            && w[12] == 0xE8
            && w[15] == 0x8A
            && w[17..20] == [0x80, 0xE4, 0xF0];
        match (shape, w[16]) {
            (true, 0xE3) => Some((i + 16, false)),
            (true, 0xE7) => Some((i + 16, true)),
            _ => None,
        }
    })
}

/// Programs in `/util` with Watcom's palette bug, not yet fixed.
pub fn watcom_unfixed(image: &mut Vec<u8>, offset: u64) -> qnx2fs::Result<Vec<String>> {
    let mut vol = open(image, offset)?;
    let mut out = Vec::new();
    for e in vol.list("/util").unwrap_or_default() {
        if !e.is_dir && e.size < 1 << 20 && matches!(watcom_palette_routine(&vol.read_file(&e, usize::MAX)?), Some((_, false))) {
            out.push(e.path);
        }
    }
    Ok(out)
}

/// Fix Watcom's palette bug in every program in `/util` that has it, keeping
/// each file's permissions, owner and date. Returns the paths it changed.
pub fn fix_watcom(image: &mut Vec<u8>, offset: u64) -> qnx2fs::Result<Vec<String>> {
    let paths = watcom_unfixed(image, offset)?;
    let mut vol = open(image, offset)?;
    for path in &paths {
        let e = vol.lookup(path)?;
        let mut data = vol.read_file(&e, usize::MAX)?;
        if let Some((at, false)) = watcom_palette_routine(&data) {
            data[at] = 0xE7; // mov ah,bh
            let keep = qnx2fs::NewEntry { mtime: e.modified(), ..qnx2fs::NewEntry::like(&e) };
            vol.replace(path, &data, &keep)?;
        }
    }
    Ok(paths)
}

// ---- Adventure Ontario on an ICON2
//
// The game (First Course, 1991) wraps its message boxes to 40 / (2 * size)
// characters, and asks for size 0. The ICON's kernel answers the divide error
// by going on with AX as it was, the 40, which is the width it wants. The
// ICON2's kernel (5.00, int 0 at kern:8690) loses AX, so the wrapping never
// ends: the box stays empty and the game writes over all its memory. 40 >> size
// is the same for sizes 1 and 2, and 40 for 0.

/// The game, where its own programs and ICON-LOOK look for it.
const ADVENTURE: &str = "/oess/ao.exe";
/// `mov ax,40; mov cx,[bp+10h]`, then `shl cx,1; cwd; push cx; mov cx,cx; idiv cx; pop cx`, then `push ax`.
const ADVENTURE_BUG: [u8; 16] = [0xB8, 0x28, 0x00, 0x8B, 0x4E, 0x10, 0xD1, 0xE1, 0x99, 0x51, 0x8B, 0xC9, 0xF7, 0xF9, 0x59, 0x50];
/// The same with `shr ax,cl` and NOPs in the middle.
const ADVENTURE_FIX: [u8; 16] = [0xB8, 0x28, 0x00, 0x8B, 0x4E, 0x10, 0xD3, 0xE8, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x50];

fn adventure_bug(data: &[u8]) -> Option<usize> {
    data.windows(ADVENTURE_BUG.len()).position(|w| w == ADVENTURE_BUG)
}

/// Whether the volume has Adventure Ontario with its divide by zero.
pub fn adventure_unfixed(image: &mut Vec<u8>, offset: u64) -> qnx2fs::Result<bool> {
    let mut vol = open(image, offset)?;
    let Ok(e) = vol.lookup(ADVENTURE) else { return Ok(false) };
    Ok(!e.is_dir && e.size < 1 << 20 && adventure_bug(&vol.read_file(&e, usize::MAX)?).is_some())
}

/// Fix Adventure Ontario's divide by zero, keeping the file's permissions,
/// owner and date. Returns the path if it changed it.
pub fn fix_adventure(image: &mut Vec<u8>, offset: u64) -> qnx2fs::Result<Option<String>> {
    if !adventure_unfixed(image, offset)? {
        return Ok(None);
    }
    let mut vol = open(image, offset)?;
    let e = vol.lookup(ADVENTURE)?;
    let mut data = vol.read_file(&e, usize::MAX)?;
    let Some(at) = adventure_bug(&data) else { return Ok(None) };
    data[at..at + ADVENTURE_FIX.len()].copy_from_slice(&ADVENTURE_FIX);
    let keep = qnx2fs::NewEntry { mtime: e.modified(), ..qnx2fs::NewEntry::like(&e) };
    vol.replace(ADVENTURE, &data, &keep)?;
    Ok(Some(ADVENTURE.to_string()))
}

/// Files and folders inside the folder at `path` (not counting it).
pub fn count_tree<D: std::io::Read + std::io::Seek>(vol: &mut Volume<D>, path: &str) -> qnx2fs::Result<(usize, usize)> {
    let (mut files, mut dirs) = (0, 0);
    for e in vol.list(path)? {
        if e.is_dir {
            let (f, d) = count_tree(vol, &e.path)?;
            files += f;
            dirs += d + 1;
        } else {
            files += 1;
        }
    }
    Ok((files, dirs))
}

/// Delete a file, or a folder and everything in it. Returns (files, folders) deleted.
pub fn remove_tree<D: std::io::Read + std::io::Write + std::io::Seek>(
    vol: &mut Volume<D>,
    path: &str,
) -> qnx2fs::Result<(usize, usize)> {
    let e = vol.lookup(path)?;
    if path.trim_matches('/').is_empty() {
        return Err(qnx2fs::Error::InvalidData("the top folder of a disk can't be deleted".into()));
    }
    let mut n = (0, 0);
    if e.is_dir {
        for child in vol.list(path)? {
            let (f, d) = remove_tree(vol, &child.path)?;
            n.0 += f;
            n.1 += d;
        }
        n.1 += 1;
    } else {
        n.0 += 1;
    }
    vol.remove(path)?;
    Ok(n)
}

/// Whether `data` looks like host text (LF or CR LF lines) that should get
/// QNX's RS line endings: no NULs and hardly any other control bytes.
pub fn looks_like_text(data: &[u8]) -> bool {
    if data.is_empty() || data.contains(&0) || !data.contains(&b'\n') {
        return false;
    }
    let odd = data
        .iter()
        .filter(|&&b| b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r' | 0x0C | 0x1B))
        .count();
    odd * 100 <= data.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::wd1002::Disk;
    use qnx2fs::NewEntry;

    #[test]
    fn a_blank_diskette_takes_a_file_and_gives_it_back() {
        let mut img = Disk::formatted_floppy_640k();
        let vols = volumes(&img);
        assert_eq!(vols, [VolumeInfo { label: "whole disk".into(), offset: 0 }]);
        let text = b"one\ntwo\n";
        assert!(looks_like_text(text));
        {
            let mut vol = open(&mut img, 0).unwrap();
            vol.set_clock(700_000_000);
            vol.put("/notes", &qnx2fs::lf_to_rs(text), &NewEntry::default()).unwrap();
        }
        let mut vol = open(&mut img, 0).unwrap();
        assert_eq!(qnx2fs::rs_to_lf(&vol.get("/notes").unwrap()), text);
        assert!(vol.check().unwrap().is_clean());
    }

    #[test]
    fn host_text_gets_icon_accents_and_folders_delete_recursively() {
        assert_eq!(host_text_to_icon("café\r\nça\n".as_bytes()).unwrap(), b"caf\x19\x42e\x1e\x19\x4bca\x1e");
        assert_eq!(host_text_to_icon("é".as_bytes()).unwrap(), b"\x19\x42e");
        assert!(host_text_to_icon("emoji 😀\n".as_bytes()).is_err());
        let bin = [0u8, 1, 2, b'\n', 0xFF];
        assert_eq!(host_text_to_icon(&bin).unwrap(), bin);

        let mut img = Disk::formatted_floppy_640k();
        let mut vol = open(&mut img, 0).unwrap();
        vol.set_clock(700_000_000);
        vol.mkdir("/a", &NewEntry::default()).unwrap();
        vol.mkdir("/a/b", &NewEntry::default()).unwrap();
        vol.put("/a/one", b"1", &NewEntry::default()).unwrap();
        vol.put("/a/b/two", b"2", &NewEntry::default()).unwrap();
        let free = vol.free_blocks();
        assert_eq!(count_tree(&mut vol, "/a").unwrap(), (2, 1));
        assert_eq!(remove_tree(&mut vol, "/a").unwrap(), (2, 2));
        assert!(vol.lookup("/a").is_err());
        assert!(vol.free_blocks() > free);
        assert!(remove_tree(&mut vol, "/").is_err());
        assert!(vol.check().unwrap().is_clean());
    }

    #[test]
    fn adventure_ontarios_divide_by_zero_is_fixed_once_and_dates_kept() {
        let mut prog = vec![0x90u8; 700];
        prog.extend_from_slice(&ADVENTURE_BUG);
        prog.push(0xC3);
        let mut img = Disk::formatted_floppy_640k();
        assert!(!adventure_unfixed(&mut img, 0).unwrap());
        {
            let mut vol = open(&mut img, 0).unwrap();
            vol.set_clock(670_000_000); // 1991
            vol.mkdir("/oess", &NewEntry::default()).unwrap();
            vol.put("/oess/ao.exe", &prog, &NewEntry { mode: Some(0o555), ..Default::default() }).unwrap();
        }
        let before = open(&mut img, 0).unwrap().lookup("/oess/ao.exe").unwrap();
        assert_eq!(fix_adventure(&mut img, 0).unwrap().as_deref(), Some("/oess/ao.exe"));
        assert_eq!(fix_adventure(&mut img, 0).unwrap(), None);
        let mut vol = open(&mut img, 0).unwrap();
        let after = vol.lookup("/oess/ao.exe").unwrap();
        assert_eq!(after.attributes(), before.attributes());
        assert_eq!(after.modified(), before.modified());
        let data = vol.get("/oess/ao.exe").unwrap();
        assert_eq!((data.len(), &data[700..716]), (prog.len(), &ADVENTURE_FIX[..]));
        assert!(vol.check().unwrap().is_clean());
    }

    #[test]
    fn watcom_palette_bug_is_found_fixed_once_and_dates_kept() {
        // wedit's 640-pixel palette routine, with calls to a setter at +0x15.
        let routine = [
            0x8A, 0xE3, 0x80, 0xE4, 0x0F, 0x2A, 0xC0, 0xE8, 0x19, 0x00, 0xFE, 0xC0, 0xE8, 0x14, 0x00, 0x8A, 0xE3, 0x80,
            0xE4, 0xF0, 0xD0, 0xEC,
        ];
        let mut prog = vec![0x90u8; 64];
        prog.extend_from_slice(&routine);
        assert_eq!(watcom_palette_routine(&prog), Some((64 + 16, false)));
        let mut img = Disk::formatted_floppy_640k();
        {
            let mut vol = open(&mut img, 0).unwrap();
            vol.set_clock(560_000_000); // 1987
            vol.mkdir("/util", &NewEntry::default()).unwrap();
            vol.put("/util/wedit", &prog, &NewEntry { mode: Some(0o555), ..Default::default() }).unwrap();
            vol.put("/util/other", b"not watcom", &NewEntry::default()).unwrap();
        }
        let before = open(&mut img, 0).unwrap().lookup("/util/wedit").unwrap();
        assert_eq!(watcom_unfixed(&mut img, 0).unwrap(), ["/util/wedit"]);
        assert_eq!(fix_watcom(&mut img, 0).unwrap(), ["/util/wedit"]);
        assert!(fix_watcom(&mut img, 0).unwrap().is_empty());
        let mut vol = open(&mut img, 0).unwrap();
        let after = vol.lookup("/util/wedit").unwrap();
        assert_eq!(after.attributes(), before.attributes());
        assert_eq!(vol.get("/util/wedit").unwrap()[64 + 16], 0xE7);
        assert!(vol.check().unwrap().is_clean());
    }

    #[test]
    fn hard_disk_partitions_are_found_by_type_and_one_based_start() {
        // A 64 MB-style table: one QNX partition starting at block 30, holding a diskette's volume.
        let fd = Disk::formatted_floppy_640k();
        let mut img = vec![0u8; 29 * 512 + fd.len()];
        img[29 * 512..].copy_from_slice(&fd);
        img[0x1BE + 4] = 0x07;
        img[0x1BE + 8..0x1BE + 12].copy_from_slice(&30u32.to_le_bytes());
        img[510] = 0x55;
        img[511] = 0xAA;
        assert_eq!(volumes(&img), [VolumeInfo { label: "partition 1".into(), offset: 29 * 512 }]);
        assert_eq!(start_base(&img), Some(StartBase::One));
        assert!(!looks_like_text(b"\x00binary\n"));
    }

    /// A table with an empty DOS partition and a QNX one whose volume starts at
    /// sector `root`, its entry storing `stored`.
    fn pc_style_disk(stored: u32, root: usize) -> Vec<u8> {
        let fd = Disk::formatted_floppy_640k();
        let mut img = vec![0u8; root * 512 + fd.len()];
        img[root * 512..].copy_from_slice(&fd);
        img[0x1BE + 4] = 0x04;
        img[0x1BE + 8..0x1BE + 12].copy_from_slice(&2u32.to_le_bytes());
        img[0x1CE + 4] = 0x07;
        img[0x1CE + 8..0x1CE + 12].copy_from_slice(&stored.to_le_bytes());
        img[510] = 0x55;
        img[511] = 0xAA;
        img
    }

    #[test]
    fn zero_based_starts_are_found_where_the_root_is() {
        let img = pc_style_disk(40, 40);
        assert_eq!(start_base(&img), Some(StartBase::Zero));
        assert_eq!(volumes(&img), [VolumeInfo { label: "partition 2".into(), offset: 40 * 512 }]);
    }

    #[test]
    fn rebasing_changes_only_the_qnx_starts_and_round_trips() {
        let orig = pc_style_disk(40, 40);
        let mut img = orig.clone();
        assert_eq!(rebase_starts(&mut img, StartBase::One).unwrap(), [Rebased { slot: 1, from: 40, to: 41 }]);
        assert_eq!(start_base(&img), Some(StartBase::One));
        assert_eq!(volumes(&img)[0].offset, 40 * 512);
        let differ: Vec<usize> = (0..img.len()).filter(|&i| img[i] != orig[i]).collect();
        assert_eq!(differ, [0x1CE + 8]);
        assert!(rebase_starts(&mut img, StartBase::One).is_err());
        rebase_starts(&mut img, StartBase::Zero).unwrap();
        assert_eq!(img, orig);
    }
}
