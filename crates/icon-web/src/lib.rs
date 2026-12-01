//! WebAssembly front end: an ICONET segment with a LEXICON fileserver
//! (slot 0) and one or more ICON workstations (slots 1.., node 15 + slot).
//!
//! Each slot has a machine kind, and each kind its own boot ROM, so a
//! fileserver ROM and a workstation ROM can differ (later: ICON2, ICON3).

use icon_core::devices::nvram::presets;
use icon_core::devices::wd1002::Disk;
use icon_core::lan::Lan;
use icon_core::machine::{Config, Machine, CPU_HZ, STRAPS_NORMAL};
use icon_core::nvconfig;
use wasm_bindgen::prelude::*;

pub const FILESERVER: usize = 0;

/// A blank 10 MB (306 x 4 x 17) hard disk image.
#[wasm_bindgen]
pub fn blank_hard_disk_10mb() -> Vec<u8> {
    let (c, h, s) = icon_core::devices::wd1002::HD_10MB;
    Disk::blank_hard(c, h, s).data
}

/// A blank 64 MB-class (1024 x 8 x 17, Micropolis 1335) hard disk image.
#[wasm_bindgen]
pub fn blank_hard_disk_64mb() -> Vec<u8> {
    let (c, h, s) = icon_core::devices::wd1002::HD_64MB;
    Disk::blank_hard(c, h, s).data
}

/// A pre-formatted 640K QNX floppy (empty, as `dinit 2` leaves it).
#[wasm_bindgen]
pub fn blank_floppy_640k() -> Vec<u8> {
    Disk::formatted_floppy_640k()
}

// ---- Files on a disk image, for the page's Files panel. Each call takes the
// image and returns the changed copy; the page decides when that is safe (a
// diskette is swapped out and back in, a hard disk only while the fileserver
// is off). `offset` is a volume's byte offset from `disk_volumes`; `now` is
// local wall-clock seconds, dated into 1994 as the emulated clock does.

use icon_core::files::{self, qnx2fs};
use icon_core::text;

fn js_err(e: qnx2fs::Error) -> JsError {
    JsError::new(&e.to_string())
}

fn json_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// An NVRAM image (32 bytes) decoded, as JSON: `fields` (name, value,
/// meaning, in the order nv_config reports them), `other` (`[word, mask,
/// value]` for bits no field covers), `words` (16 numbers) and `report` (text).
#[wasm_bindgen]
pub fn nvram_decode(image: &[u8]) -> Result<String, JsError> {
    let w = nvconfig::from_bin(image).map_err(|e| JsError::new(&e))?;
    let fields: Vec<String> = nvconfig::fields(&w)
        .iter()
        .map(|f| format!("{{\"name\":{},\"value\":{},\"meaning\":{}}}", json_str(f.name), json_str(&f.value), json_str(&f.meaning)))
        .collect();
    let other: Vec<String> = nvconfig::other_bits(&w).iter().map(|(i, m, v)| format!("[{i},{m},{v}]")).collect();
    let words: Vec<String> = w.iter().map(|x| x.to_string()).collect();
    Ok(format!(
        "{{\"fields\":[{}],\"other\":[{}],\"words\":[{}],\"report\":{}}}",
        fields.join(","),
        other.join(","),
        words.join(","),
        json_str(&nvconfig::report(&w))
    ))
}

/// Change one NVRAM setting (`nvconfig::set`: a field name, `wN` or `wN.B`)
/// in a 32-byte image; returns the new image.
#[wasm_bindgen]
pub fn nvram_set(image: &[u8], name: &str, value: &str) -> Result<Vec<u8>, JsError> {
    let mut w = nvconfig::from_bin(image).map_err(|e| JsError::new(&e))?;
    nvconfig::set(&mut w, name, value).map_err(|e| JsError::new(&format!("{name}: {e}")))?;
    Ok(nvconfig::to_bin(&w))
}

/// A built-in NVRAM image (`fileserver` or `workstation`), 32 bytes.
#[wasm_bindgen]
pub fn nvram_preset(name: &str) -> Result<Vec<u8>, JsError> {
    nvconfig::preset(name).map(|w| nvconfig::to_bin(&w)).ok_or_else(|| JsError::new("unknown preset"))
}

fn printout_options(style: &str, green_bar: bool, worn: bool, tractor: bool) -> Result<icon_printer::Options, JsError> {
    icon_printer::Options::parse(style, green_bar, worn, tractor).map_err(|e| JsError::new(&e))
}

/// Pages in a print job.
#[wasm_bindgen]
pub fn printout_pages(job: &[u8]) -> u32 {
    icon_printer::interpret(job).pages.len() as u32
}

/// A print job as a PDF with the given title. `style` is `clean` or
/// `authentic`; `tractor` keeps the sprocket strips on (otherwise they are
/// torn off: 8.5 x 11 inches).
#[wasm_bindgen]
pub fn printout_pdf(job: &[u8], title: &str, style: &str, green_bar: bool, worn: bool, tractor: bool) -> Result<Vec<u8>, JsError> {
    let opt = printout_options(style, green_bar, worn, tractor)?;
    Ok(icon_printer::pdf_titled(&icon_printer::interpret(job), &opt, title))
}

/// How far a job in progress has got: `[page, fraction]`, the page being
/// printed (from 0) and how much of its sheet is printed (0-1), as JSON.
#[wasm_bindgen]
pub fn printout_progress(job: &[u8]) -> String {
    let doc = icon_printer::interpret(job);
    let Some(page) = doc.pages.last() else { return "[0,0]".into() };
    let y = page.chars.iter().map(|c| c.y).chain(page.dots.iter().map(|d| d.y)).fold(0.0f32, f32::max);
    // The first line is 0.25 inch down an 11-inch sheet; a line is about 30/216 inch.
    let frac = ((0.25 + (y + 30.0) / 216.0) / 11.0).clamp(0.0, 1.0);
    format!("[{},{frac}]", doc.pages.len() - 1)
}

/// One page of a print job drawn `width` pixels wide, as RGBA (its height
/// is the length / 4 / width). A page past the end gives blank paper.
#[wasm_bindgen]
pub fn printout_preview(job: &[u8], page: u32, style: &str, green_bar: bool, worn: bool, tractor: bool, width: u32) -> Result<Vec<u8>, JsError> {
    let opt = printout_options(style, green_bar, worn, tractor)?;
    Ok(icon_printer::preview(&icon_printer::interpret(job), page as usize, &opt, width).2)
}

/// The QNX volumes in a disk image, as JSON `[{"label", "offset"}]`.
#[wasm_bindgen]
pub fn disk_volumes(image: &[u8]) -> String {
    let v: Vec<String> = files::volumes(image)
        .iter()
        .map(|v| format!("{{\"label\":{},\"offset\":{}}}", json_str(&v.label), v.offset))
        .collect();
    format!("[{}]", v.join(","))
}

/// A directory's entries as JSON: name, dir, size, date, attrs; plus the volume's free space.
#[wasm_bindgen]
pub fn disk_list(image: &[u8], offset: f64, path: &str) -> Result<String, JsError> {
    let mut img = image.to_vec();
    let mut vol = files::open(&mut img, offset as u64).map_err(js_err)?;
    let mut list = vol.list(path).map_err(js_err)?;
    list.sort_by_key(|e| (!e.is_dir, e.name.to_lowercase()));
    let entries: Vec<String> = list
        .iter()
        .map(|e| {
            format!(
                "{{\"name\":{},\"dir\":{},\"size\":{},\"date\":{},\"attrs\":{}}}",
                json_str(&e.name),
                e.is_dir,
                e.size,
                json_str(&e.modified().map(qnx2fs::format_date).unwrap_or_default()),
                json_str(&e.describe())
            )
        })
        .collect();
    Ok(format!(
        "{{\"free\":{},\"total\":{},\"entries\":[{}]}}",
        vol.free_blocks() * 512,
        vol.total_blocks() * 512,
        entries.join(",")
    ))
}

/// Everything the file manager shows in one call, as JSON: the folder at
/// `path` (`entries` with name, dir, size, date, attrs, and `text` for files
/// that are text), the volume's free / total bytes, and `tree`: for each
/// folder in `expanded` (a JSON array of paths, plus `/` and the parents of
/// `path`), its subfolders as `[name, has_subfolders]`.
#[wasm_bindgen]
pub fn disk_view(image: &[u8], offset: f64, path: &str, expanded: &str) -> Result<String, JsError> {
    let mut img = image.to_vec();
    let mut vol = files::open(&mut img, offset as u64).map_err(js_err)?;
    let mut list = vol.list(path).map_err(js_err)?;
    list.sort_by_key(|e| (!e.is_dir, e.name.to_lowercase()));
    let mut entries = Vec::new();
    for e in &list {
        let text = !e.is_dir && vol.read_file(e, 4096).is_ok_and(|head| text::is_text(&head));
        entries.push(format!(
            "{{\"name\":{},\"dir\":{},\"size\":{},\"date\":{},\"attrs\":{},\"text\":{}}}",
            json_str(&e.name),
            e.is_dir,
            e.size,
            json_str(&e.modified().map(qnx2fs::format_date).unwrap_or_default()),
            json_str(&e.describe()),
            text
        ));
    }
    // Folders whose subfolders the tree needs: the root, the open folder's
    // ancestors and itself, and whatever the viewer expanded.
    let mut want: Vec<String> = vec!["/".into()];
    let mut acc = String::new();
    for part in path.split('/').filter(|p| !p.is_empty()) {
        acc = format!("{acc}/{part}");
        want.push(acc.clone());
    }
    want.extend(expanded.trim_matches(|c| c == '[' || c == ']').split(',').map(|p| p.trim().trim_matches('"').to_string()).filter(|p| p.starts_with('/')));
    want.sort();
    want.dedup();
    let mut tree = Vec::new();
    for dir in &want {
        if let Ok(children) = vol.list(dir) {
            let mut subs: Vec<qnx2fs::Entry> = children.into_iter().filter(|e| e.is_dir).collect();
            subs.sort_by_key(|e| e.name.to_lowercase());
            // Each subfolder with whether it has folders of its own (for the tree's ▸).
            let subs: Vec<String> = subs
                .iter()
                .map(|e| {
                    let deeper = vol.list_dir(e, false).is_ok_and(|c| c.iter().any(|x| x.is_dir));
                    format!("[{},{}]", json_str(&e.name), deeper)
                })
                .collect();
            tree.push(format!("{}:[{}]", json_str(dir), subs.join(",")));
        }
    }
    Ok(format!(
        "{{\"free\":{},\"total\":{},\"entries\":[{}],\"tree\":{{{}}}}}",
        vol.free_blocks() * 512,
        vol.total_blocks() * 512,
        entries.join(","),
        tree.join(",")
    ))
}

/// A file's contents; with `text`, QNX text gets LF line endings.
#[wasm_bindgen]
pub fn disk_read(image: &[u8], offset: f64, path: &str, text: bool) -> Result<Vec<u8>, JsError> {
    files::read_file(&mut image.to_vec(), offset as u64, path, text).map_err(js_err)
}

/// Write a file (its name must already be valid; see `qnx_name`). With `text`,
/// host text gets QNX's line endings. With `replace`, an existing file of that
/// name is deleted first.
#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn disk_put(image: Vec<u8>, offset: f64, path: &str, data: &[u8], text: bool, replace: bool, now: f64) -> Result<Vec<u8>, JsError> {
    let mut img = image;
    let now = icon_core::devices::rtc::icon_time(now as i64);
    files::write_file(&mut img, offset as u64, path, data, text, replace, now).map_err(js_err)?;
    Ok(img)
}

/// Create a directory.
#[wasm_bindgen]
pub fn disk_mkdir(image: Vec<u8>, offset: f64, path: &str, now: f64) -> Result<Vec<u8>, JsError> {
    let mut img = image;
    {
        let mut vol = files::open(&mut img, offset as u64).map_err(js_err)?;
        vol.set_clock(icon_core::devices::rtc::icon_time(now as i64));
        vol.mkdir(path, &qnx2fs::NewEntry::default()).map_err(js_err)?;
    }
    Ok(img)
}

/// Delete a file, or a folder with everything in it.
#[wasm_bindgen]
pub fn disk_remove(image: Vec<u8>, offset: f64, path: &str, now: f64) -> Result<Vec<u8>, JsError> {
    let mut img = image;
    {
        let mut vol = files::open(&mut img, offset as u64).map_err(js_err)?;
        vol.set_clock(icon_core::devices::rtc::icon_time(now as i64));
        files::remove_tree(&mut vol, path).map_err(js_err)?;
    }
    Ok(img)
}

/// Copy a file or folder from one disk (or volume) into a folder on another,
/// or the same, keeping permissions, owners and dates. Returns the changed
/// target image.
#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn disk_copy(src: &[u8], src_offset: f64, src_path: &str, dst: Vec<u8>, dst_offset: f64, dst_dir: &str, replace: bool, now: f64) -> Result<Vec<u8>, JsError> {
    let mut img = dst;
    let now = icon_core::devices::rtc::icon_time(now as i64);
    files::copy(src, src_offset as u64, src_path, &mut img, dst_offset as u64, dst_dir, replace, now).map_err(js_err)?;
    Ok(img)
}

/// Programs in /util with the Watcom 3.00 palette bug (blank screen on 4.10), as JSON.
#[wasm_bindgen]
pub fn watcom_unfixed(image: &[u8], offset: f64) -> String {
    let list = files::watcom_unfixed(&mut image.to_vec(), offset as u64).unwrap_or_default();
    format!("[{}]", list.iter().map(|p| json_str(p)).collect::<Vec<_>>().join(","))
}

/// Fix them (see `icon_core::files::fix_watcom`); returns the changed image.
#[wasm_bindgen]
pub fn fix_watcom(image: Vec<u8>, offset: f64) -> Result<Vec<u8>, JsError> {
    let mut img = image;
    files::fix_watcom(&mut img, offset as u64).map_err(js_err)?;
    Ok(img)
}

/// How many files and folders are inside a folder, as JSON `{"files", "folders"}`.
#[wasm_bindgen]
pub fn disk_count(image: &[u8], offset: f64, path: &str) -> Result<String, JsError> {
    let mut img = image.to_vec();
    let mut vol = files::open(&mut img, offset as u64).map_err(js_err)?;
    let (f, d) = files::count_tree(&mut vol, path).map_err(js_err)?;
    Ok(format!("{{\"files\":{f},\"folders\":{d}}}"))
}

fn newline_name(n: text::Newline) -> &'static str {
    match n {
        text::Newline::Rs => "rs",
        text::Newline::Lf => "lf",
        text::Newline::CrLf => "crlf",
    }
}

/// Open a file for the text editor, as JSON: `binary`, or `text` with its
/// `newline` ("rs" / "lf" / "crlf") and `accents` ("telidon" / "cp437") and
/// `exact` (saving it unchanged gives back the same bytes).
#[wasm_bindgen]
pub fn text_open(image: &[u8], offset: f64, path: &str) -> Result<String, JsError> {
    let data = files::read_file(&mut image.to_vec(), offset as u64, path, false).map_err(js_err)?;
    Ok(match text::decode(&data) {
        None => format!("{{\"binary\":true,\"size\":{}}}", data.len()),
        Some(d) => format!(
            "{{\"binary\":false,\"size\":{},\"text\":{},\"newline\":\"{}\",\"accents\":\"{}\",\"exact\":{}}}",
            data.len(),
            json_str(&d.text),
            newline_name(d.format.newline),
            if d.format.accents == text::Accents::Cp437 { "cp437" } else { "telidon" },
            d.exact
        ),
    })
}

/// Save the editor's text back over the file (or as a new one), in the given
/// line-ending and accent style. Fails, naming them, on characters the ICON
/// can't store.
#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn text_save(image: Vec<u8>, offset: f64, path: &str, body: &str, newline: &str, accents: &str, now: f64) -> Result<Vec<u8>, JsError> {
    let format = text::Format {
        newline: match newline {
            "lf" => text::Newline::Lf,
            "crlf" => text::Newline::CrLf,
            _ => text::Newline::Rs,
        },
        accents: if accents == "cp437" { text::Accents::Cp437 } else { text::Accents::Telidon },
    };
    let bytes = text::encode(&body.replace("\r\n", "\n"), format).map_err(|bad| js_err(files::unstorable(&bad)))?;
    let mut img = image;
    let now = icon_core::devices::rtc::icon_time(now as i64);
    files::write_file(&mut img, offset as u64, path, &bytes, false, true, now).map_err(js_err)?;
    Ok(img)
}

/// The closest valid QNX 2 file name (1-16 of A-Z a-z 0-9 _ . $).
#[wasm_bindgen]
pub fn qnx_name(name: &str) -> String {
    qnx2fs::sanitize_name(name)
}

/// A hard-disk image laid out as the emulator uses it (drops the padding
/// heads some disk readers add), so partition offsets line up.
#[wasm_bindgen]
pub fn normalize_hard_disk(image: Vec<u8>) -> Vec<u8> {
    Disk::hard_auto(image).data
}

fn check_rom(rom: &[u8]) -> Result<(), JsError> {
    if rom.len() != 0x8000 {
        return Err(JsError::new("expected a 32 KB ROM image (the two 16 KB EPROMs interleaved, even bytes first)"));
    }
    Ok(())
}

/// Machine kinds a slot can hold. Only the original ICON hardware is emulated so far.
pub const LEXICON: &str = "lexicon";
pub const ICON: &str = "icon";
const NODE_KINDS: [&str; 1] = [ICON];

#[wasm_bindgen]
pub struct Network {
    lan: Lan,
    /// Kind of machine in each slot.
    kinds: Vec<String>,
    /// Boot ROM per machine kind.
    roms: std::collections::HashMap<String, Vec<u8>>,
    /// Memory fitted to every machine: 512, or 1024 for the 1 MB upgrade card.
    ram_kb: u32,
    /// Each slot's own NVRAM, if it has one (see `Rig::nvram`).
    nvram: Vec<Option<[u16; 16]>>,
    /// Which slots have a printer on their parallel port.
    printers: Vec<bool>,
}

impl Default for Network {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl Network {
    /// A segment with the fileserver and one ICON workstation, and no ROMs yet.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Network {
        Network { lan: Lan::new(2), kinds: vec![LEXICON.into(), ICON.into()], roms: Default::default(), ram_kb: 512, nvram: vec![None; 2], printers: vec![true, false] }
    }

    /// Set the boot ROM for one machine kind ("lexicon", "icon"). Machines
    /// pick it up at their next power-on.
    pub fn set_rom(&mut self, kind: &str, rom: &[u8]) -> Result<(), JsError> {
        check_rom(rom)?;
        self.roms.insert(kind.to_string(), rom.to_vec());
        Ok(())
    }

    /// Memory for machines powered on from now: 512 KB, or 1024 KB (the
    /// CEMCORP 1 MB upgrade card, which needs the Rel 2.11 boot ROM).
    pub fn set_ram_kb(&mut self, kb: u32) {
        self.ram_kb = if kb == 1024 { 1024 } else { 512 };
    }

    pub fn has_rom(&self, kind: &str) -> bool {
        self.roms.contains_key(kind)
    }

    /// Number of slots (fileserver plus workstations).
    pub fn slots(&self) -> usize {
        self.lan.nodes.len()
    }

    /// The machine kind in a slot.
    pub fn kind(&self, slot: usize) -> String {
        self.kinds.get(slot).cloned().unwrap_or_default()
    }

    /// Add a powered-off node of the given kind; returns its slot number.
    pub fn add_node(&mut self, kind: &str) -> Result<usize, JsError> {
        if !NODE_KINDS.contains(&kind) {
            return Err(JsError::new(&format!("{kind} nodes are not emulated yet")));
        }
        self.lan.nodes.push(None);
        self.lan.grow();
        self.kinds.push(kind.to_string());
        self.nvram.push(None);
        self.printers.push(false);
        Ok(self.lan.nodes.len() - 1)
    }

    /// Remove the last node if it is off and not the only workstation.
    pub fn remove_last_node(&mut self) -> bool {
        if self.lan.nodes.len() <= 2 || self.lan.nodes.last().is_some_and(|n| n.is_some()) {
            return false;
        }
        self.lan.nodes.pop();
        self.lan.grow();
        self.kinds.pop();
        self.nvram.pop();
        self.printers.pop();
        true
    }

    /// Packets this node has sent or received so far (for its coax light).
    pub fn activity(&self, slot: usize) -> f64 {
        self.lan.activity.get(slot).copied().unwrap_or(0) as f64
    }

    /// Power a machine on. `host_time` is local wall-clock seconds (for the
    /// fileserver's battery clock); disks are attached separately. Fails if
    /// there is no ROM for the slot's kind.
    pub fn power_on(&mut self, slot: usize, host_time: f64) -> Result<(), JsError> {
        let Some(kind) = self.kinds.get(slot) else { return Err(JsError::new("no such node")) };
        let rom = self.roms.get(kind).ok_or_else(|| JsError::new(&format!("no {kind} ROM loaded")))?.clone();
        let fs = slot == FILESERVER;
        let nvram = self.boot_nvram(slot);
        let mut m = Machine::new(Config {
            rom,
            patch_800k_floppy: false,
            ram_kb: self.ram_kb,
            nvram,
            straps: STRAPS_NORMAL,
            host_time: host_time as i64,
            disk_controller: fs,
        });
        m.board.parallel.online = self.printers.get(slot).copied().unwrap_or(false);
        self.lan.power_on(slot, m);
        Ok(())
    }

    pub fn power_off(&mut self, slot: usize) {
        let builtin = presets::for_slot(slot, self.ram_kb);
        if let (Some(m), Some(own)) = (self.lan.power_off(slot), self.nvram.get_mut(slot)) {
            presets::keep_written(own, m.board.nvram.words, builtin);
        }
    }

    /// The slot's NVRAM now, as a 32-byte image (words low byte first): the
    /// running machine's chip, else what it will power on with.
    pub fn nvram(&self, slot: usize) -> Vec<u8> {
        let w = self.m(slot).map(|m| m.board.nvram.words).unwrap_or_else(|| self.boot_nvram(slot));
        nvconfig::to_bin(&w)
    }

    /// The built-in image the slot gets when it has no NVRAM of its own.
    pub fn default_nvram(&self, slot: usize) -> Vec<u8> {
        nvconfig::to_bin(&presets::for_slot(slot, self.ram_kb))
    }

    /// True if the slot has its own NVRAM rather than the built-in image.
    pub fn has_own_nvram(&self, slot: usize) -> bool {
        self.nvram.get(slot).is_some_and(|n| n.is_some())
    }

    /// Give the slot its own NVRAM (32-byte image), or an empty array to go
    /// back to the built-in image. A running machine's chip changes at once;
    /// the ROM reads it at the next power-on.
    pub fn set_nvram(&mut self, slot: usize, image: &[u8]) -> Result<(), JsError> {
        let words = if image.is_empty() { None } else { Some(nvconfig::from_bin(image).map_err(|e| JsError::new(&e))?) };
        let n = self.nvram.get_mut(slot).ok_or_else(|| JsError::new("no such node"))?;
        *n = words;
        let w = self.boot_nvram(slot);
        if let Some(m) = self.m_mut(slot) {
            m.board.nvram.words = w;
        }
        Ok(())
    }

    /// Attach or remove the printer on a slot's parallel port. With none (or
    /// switched off-line) the ICON waits, as for a real printer off-line.
    pub fn set_printer(&mut self, slot: usize, on: bool) {
        if let Some(p) = self.printers.get_mut(slot) {
            *p = on;
        }
        if let Some(m) = self.m_mut(slot) {
            m.board.parallel.online = on;
        }
    }

    pub fn has_printer(&self, slot: usize) -> bool {
        self.printers.get(slot).copied().unwrap_or(false)
    }

    /// A finished print job from the slot's printer (empty if none): the
    /// bytes sent, once the printer has been idle for 3 emulated seconds.
    pub fn take_printout(&mut self, slot: usize) -> Vec<u8> {
        let idle = (icon_core::session::PRINT_IDLE * CPU_HZ as f64) as u64;
        self.m_mut(slot).and_then(|m| m.board.parallel.take_job(m.board.cycles, idle)).unwrap_or_default()
    }

    /// The job the slot's printer is printing now, so far.
    pub fn printer_job(&self, slot: usize) -> Vec<u8> {
        self.m(slot).map(|m| m.board.parallel.job.clone()).unwrap_or_default()
    }

    /// The printer received a byte in the last half second.
    pub fn printer_busy(&self, slot: usize) -> bool {
        self.m(slot).is_some_and(|m| m.board.parallel.active(m.board.cycles, CPU_HZ as u64 / 2))
    }

    /// True if the ICON wrote its NVRAM since the last call (then clears the
    /// flag). What it wrote is kept as the slot's own NVRAM, as the real chip
    /// keeps it (see `presets::keep_written`).
    pub fn take_nvram_dirty(&mut self, slot: usize) -> bool {
        let builtin = presets::for_slot(slot, self.ram_kb);
        let Some(m) = self.m_mut(slot) else { return false };
        if !std::mem::take(&mut m.board.nvram.dirty) {
            return false;
        }
        let chip = m.board.nvram.words;
        if let Some(own) = self.nvram.get_mut(slot) {
            presets::keep_written(own, chip, builtin);
        }
        true
    }

    pub fn is_on(&self, slot: usize) -> bool {
        self.lan.nodes.get(slot).is_some_and(|n| n.is_some())
    }

    /// Run every powered machine for one 60 Hz frame.
    pub fn run_frame(&mut self) {
        self.lan.run((CPU_HZ / 60) as u64);
    }

    fn boot_nvram(&self, slot: usize) -> [u16; 16] {
        self.nvram.get(slot).copied().flatten().unwrap_or_else(|| presets::for_slot(slot, self.ram_kb))
    }
    fn m(&self, slot: usize) -> Option<&Machine> {
        self.lan.nodes.get(slot)?.as_ref()
    }
    fn m_mut(&mut self, slot: usize) -> Option<&mut Machine> {
        self.lan.nodes.get_mut(slot)?.as_mut()
    }

    /// The display as 640x240 RGBA (empty when off).
    pub fn screen(&self, slot: usize) -> Vec<u8> {
        self.m(slot).map(|m| m.board.render_rgba()).unwrap_or_default()
    }

    /// Queue a raw ICON key code (key number; bit 7 set = release).
    pub fn key(&mut self, slot: usize, code: u8) {
        if let Some(m) = self.m_mut(slot) {
            m.board.key(code);
        }
    }

    /// Type ASCII text on a machine's keyboard (`\r` = Enter).
    pub fn type_text(&mut self, slot: usize, text: &str) {
        if let Some(m) = self.m_mut(slot) {
            for k in icon_core::devices::keyboard::type_text(text) {
                m.board.key(k);
            }
        }
    }

    /// Key events still waiting to be sent to a machine's keyboard.
    pub fn keys_pending(&self, slot: usize) -> usize {
        self.m(slot).map(|m| m.board.kbd_queue.len()).unwrap_or(0)
    }

    /// Trackball motion in mouse counts (+x right, +y down). The ICON2's
    /// ICON emulator halves host counts; the X chip is select 01, Y is 00.
    pub fn trackball(&mut self, slot: usize, dx: i32, dy: i32) {
        if let Some(m) = self.m_mut(slot) {
            m.board.counters[1].motion(dx / 2);
            m.board.counters[0].motion(dy / 2);
        }
    }

    /// Speaker audio from all machines, mixed, since the last call.
    pub fn audio(&mut self, rate: u32) -> Vec<f32> {
        let mut mix: Vec<f32> = Vec::new();
        for m in self.lan.nodes.iter_mut().flatten() {
            let a = m.board.take_audio(rate);
            if mix.len() < a.len() {
                mix.resize(a.len(), 0.0);
            }
            for (o, x) in mix.iter_mut().zip(a) {
                *o += x;
            }
        }
        mix
    }

    /// Front-panel lights: bit 0 trouble LED, bit 1 hard disk, bit 2 floppy,
    /// bit 3 receiver armed (network ready).
    pub fn lights(&self, slot: usize) -> u8 {
        let Some(m) = self.m(slot) else { return 0 };
        let a = &m.board.wd.activity;
        (m.board.fa88 & 1)
            | ((a[0] > 0) as u8) << 1
            | ((a[3] > 0) as u8) << 2
            | ((m.board.arcnet.status & 0x80 == 0) as u8) << 3
    }

    pub fn status(&self, slot: usize) -> String {
        let Some(m) = self.m(slot) else { return "off".into() };
        let r = m.cpu.regs();
        format!("node {} · {:04X}:{:04X}", m.board.arcnet.node_id, r.cs, r.ip)
    }

    pub fn packets(&self) -> f64 {
        self.lan.packets as f64
    }

    /// Insert a floppy image into the fileserver's drive.
    pub fn insert_floppy(&mut self, data: &[u8]) -> Result<(), JsError> {
        let disk = Disk::floppy_from_image(data.to_vec())
            .ok_or_else(|| JsError::new("unrecognised floppy image size"))?;
        if let Some(m) = self.m_mut(FILESERVER) {
            m.board.insert_floppy(Some(disk));
        }
        Ok(())
    }

    pub fn eject_floppy(&mut self) {
        if let Some(m) = self.m_mut(FILESERVER) {
            m.board.insert_floppy(None);
        }
    }

    /// Current floppy contents, including what QNX wrote (empty if none).
    pub fn floppy_image(&self) -> Vec<u8> {
        self.m(FILESERVER)
            .and_then(|m| m.board.wd.drives[3].as_ref())
            .map(|d| d.data.clone())
            .unwrap_or_default()
    }

    /// Attach the fileserver's hard disk. Geometry comes from a geometry
    /// record in block 1 when present, otherwise 4 heads x 17 sectors.
    pub fn attach_hard_disk(&mut self, data: &[u8]) {
        if let Some(m) = self.m_mut(FILESERVER) {
            m.board.attach_hard_disk(Some(Disk::hard_auto(data.to_vec())));
        }
    }

    /// Current hard disk contents (empty if none).
    pub fn hard_disk_image(&self) -> Vec<u8> {
        self.m(FILESERVER)
            .and_then(|m| m.board.wd.drives[0].as_ref())
            .map(|d| d.data.clone())
            .unwrap_or_default()
    }

    /// True if the hard disk changed since the last call (then clears the flag).
    pub fn take_hard_disk_dirty(&mut self) -> bool {
        match self.m_mut(FILESERVER).and_then(|m| m.board.wd.drives[0].as_mut()) {
            Some(d) if d.dirty => {
                d.dirty = false;
                true
            }
            _ => false,
        }
    }
}
