//! WebAssembly front end: an ICONET segment with a LEXICON fileserver
//! (slot 0) and one or more ICON workstations (slots 1.., node 15 + slot).
//!
//! Each slot has a machine kind, and each kind its own boot ROM, so a
//! fileserver ROM and a workstation ROM can differ (later: ICON2, ICON3).

use icon_core::devices::wd1002::Disk;
use icon_core::network;
use icon_core::nvconfig;
use wasm_bindgen::prelude::*;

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

/// An NVRAM image decoded, as JSON: `fields` (name, value, meaning, in the
/// order nv_config reports them), `other` (`[word, mask, value]` for bits no
/// field covers), `words` and `report` (text). An ICON's image is 32 bytes
/// (16 words); an ICON2's is 64 (32 words, `icon2nv`) and has `icon2: true`.
#[wasm_bindgen]
pub fn nvram_decode(image: &[u8]) -> Result<String, JsError> {
    let field_json = |fs: &[nvconfig::Field]| -> String {
        fs.iter()
            .map(|f| format!("{{\"name\":{},\"value\":{},\"meaning\":{}}}", json_str(f.name), json_str(&f.value), json_str(&f.meaning)))
            .collect::<Vec<_>>()
            .join(",")
    };
    if image.len() == icon_core::icon2nv::FILE_LEN {
        let w = icon_core::icon2nv::from_bin(image).map_err(|e| JsError::new(&e))?;
        let words: Vec<String> = w.iter().map(|x| x.to_string()).collect();
        return Ok(format!(
            "{{\"icon2\":true,\"fields\":[{}],\"other\":[],\"words\":[{}],\"report\":{}}}",
            field_json(&icon_core::icon2nv::fields(&w)),
            words.join(","),
            json_str(&icon_core::icon2nv::report(&w))
        ));
    }
    let w = nvconfig::from_bin(image).map_err(|e| JsError::new(&e))?;
    let other: Vec<String> = nvconfig::other_bits(&w).iter().map(|(i, m, v)| format!("[{i},{m},{v}]")).collect();
    let words: Vec<String> = w.iter().map(|x| x.to_string()).collect();
    Ok(format!(
        "{{\"icon2\":false,\"fields\":[{}],\"other\":[{}],\"words\":[{}],\"report\":{}}}",
        field_json(&nvconfig::fields(&w)),
        other.join(","),
        words.join(","),
        json_str(&nvconfig::report(&w))
    ))
}

/// Change one NVRAM setting (a field name, `wN` or, for an ICON, `wN.B`) in
/// an ICON (32-byte) or ICON2 (64-byte) image; returns the new image.
#[wasm_bindgen]
pub fn nvram_set(image: &[u8], name: &str, value: &str) -> Result<Vec<u8>, JsError> {
    if image.len() == icon_core::icon2nv::FILE_LEN {
        let mut w = icon_core::icon2nv::from_bin(image).map_err(|e| JsError::new(&e))?;
        icon_core::icon2nv::set(&mut w, name, value).map_err(|e| JsError::new(&format!("{name}: {e}")))?;
        return Ok(icon_core::icon2nv::to_bin(&w));
    }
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

/// Draws a machine's screen as the ICON's monitor shows it (`icon_core::monitor`).
#[wasm_bindgen]
#[derive(Default)]
pub struct Monitor(icon_core::monitor::Monitor);

#[wasm_bindgen]
impl Monitor {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Monitor {
        Monitor::default()
    }

    /// 640x240 RGBA in, 1280x960 RGBA out.
    pub fn draw(&mut self, rgba: &[u8]) -> Vec<u8> {
        self.0.draw(rgba).to_vec()
    }
}

/// Whether /oess/ao.exe is Adventure Ontario with its divide by zero (it hangs on an ICON2).
#[wasm_bindgen]
pub fn adventure_unfixed(image: &[u8], offset: f64) -> bool {
    files::adventure_unfixed(&mut image.to_vec(), offset as u64).unwrap_or(false)
}

/// Fix it (see `icon_core::files::fix_adventure`); returns the changed image.
#[wasm_bindgen]
pub fn fix_adventure(image: Vec<u8>, offset: f64) -> Result<Vec<u8>, JsError> {
    let mut img = image;
    files::fix_adventure(&mut img, offset as u64).map_err(js_err)?;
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

pub use icon_core::network::{FILESERVER, ICON, LEXICON};

/// The ICONET segment, as `icon_core::network::Network` runs it.
#[wasm_bindgen]
#[derive(Default)]
pub struct Network(network::Network, Vec<f32>);

#[wasm_bindgen]
impl Network {
    /// A segment with the fileserver and one ICON workstation, and no ROMs yet.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Network {
        Network(network::Network::new(), Vec::new())
    }

    /// Set the boot ROM for one machine kind ("lexicon", "icon"). Machines
    /// pick it up at their next power-on.
    pub fn set_rom(&mut self, kind: &str, rom: &[u8]) -> Result<(), JsError> {
        self.0.set_rom(kind, rom).map_err(|e| JsError::new(&e))
    }

    /// Memory for machines powered on from now: 512 KB, or 1024 KB (the
    /// CEMCORP 1 MB upgrade card, which needs the Rel 2.11 boot ROM).
    pub fn set_ram_kb(&mut self, kb: u32) {
        self.0.set_ram_kb(kb)
    }

    pub fn has_rom(&self, kind: &str) -> bool {
        self.0.has_rom(kind)
    }

    /// Number of slots (fileserver plus workstations).
    pub fn slots(&self) -> usize {
        self.0.slots()
    }

    /// The machine kind in a slot.
    pub fn kind(&self, slot: usize) -> String {
        self.0.kind(slot)
    }

    /// Add a powered-off node of the given kind; returns its slot number.
    pub fn add_node(&mut self, kind: &str) -> Result<usize, JsError> {
        self.0.add_node(kind).map_err(|e| JsError::new(&e))
    }

    /// Remove the last node if it is off and not the only workstation.
    pub fn remove_last_node(&mut self) -> bool {
        self.0.remove_last_node()
    }

    /// Packets this node has sent or received so far (for its coax light).
    pub fn activity(&self, slot: usize) -> f64 {
        self.0.activity(slot)
    }

    /// Power a machine on. `host_time` is local wall-clock seconds (for the
    /// fileserver's battery clock); disks are attached separately. Fails if
    /// there is no ROM for the slot's kind.
    pub fn power_on(&mut self, slot: usize, host_time: f64) -> Result<(), JsError> {
        self.0.power_on(slot, host_time).map_err(|e| JsError::new(&e))
    }

    pub fn power_off(&mut self, slot: usize) {
        self.0.power_off(slot)
    }

    /// The slot's NVRAM now, as a 32-byte image (words low byte first): the
    /// running machine's chip, else what it will power on with.
    pub fn nvram(&self, slot: usize) -> Vec<u8> {
        self.0.nvram(slot)
    }

    /// The built-in image the slot gets when it has no NVRAM of its own.
    pub fn default_nvram(&self, slot: usize) -> Vec<u8> {
        self.0.default_nvram(slot)
    }

    /// True if the slot has its own NVRAM rather than the built-in image.
    pub fn has_own_nvram(&self, slot: usize) -> bool {
        self.0.has_own_nvram(slot)
    }

    /// Give the slot its own NVRAM (32-byte image), or an empty array to go
    /// back to the built-in image. A running machine's chip changes at once;
    /// the ROM reads it at the next power-on.
    pub fn set_nvram(&mut self, slot: usize, image: &[u8]) -> Result<(), JsError> {
        self.0.set_nvram(slot, image).map_err(|e| JsError::new(&e))
    }

    /// Attach or remove the printer on a slot's parallel port. With none (or
    /// switched off-line) the ICON waits, as for a real printer off-line.
    pub fn set_printer(&mut self, slot: usize, on: bool) {
        self.0.set_printer(slot, on)
    }

    pub fn has_printer(&self, slot: usize) -> bool {
        self.0.has_printer(slot)
    }

    /// A finished print job from the slot's printer (empty if none): the
    /// bytes sent, once the printer has been idle for 3 emulated seconds.
    pub fn take_printout(&mut self, slot: usize) -> Vec<u8> {
        self.0.take_printout(slot)
    }

    /// The job the slot's printer is printing now, so far.
    pub fn printer_job(&self, slot: usize) -> Vec<u8> {
        self.0.printer_job(slot)
    }

    /// The printer received a byte in the last half second.
    pub fn printer_busy(&self, slot: usize) -> bool {
        self.0.printer_busy(slot)
    }

    /// True if the ICON wrote its NVRAM since the last call (then clears the
    /// flag). What it wrote is kept as the slot's own NVRAM, as the real chip
    /// keeps it (see `presets::keep_written`).
    pub fn take_nvram_dirty(&mut self, slot: usize) -> bool {
        self.0.take_nvram_dirty(slot)
    }

    pub fn is_on(&self, slot: usize) -> bool {
        self.0.is_on(slot)
    }

    /// Run every powered machine for one 60 Hz frame.
    pub fn run_frame(&mut self) {
        self.0.run_frame()
    }

    /// The display as 640x240 RGBA (empty when off).
    pub fn screen(&self, slot: usize) -> Vec<u8> {
        self.0.screen(slot)
    }

    /// Math Maze's and iPaint II's corrected colours (on unless turned off).
    pub fn set_recolour(&mut self, on: bool) {
        self.0.set_recolour(on)
    }

    /// Queue a raw ICON key code (key number; bit 7 set = release).
    pub fn key(&mut self, slot: usize, code: u8) {
        self.0.key(slot, code)
    }

    /// Type ASCII text on a machine's keyboard (`\r` = Enter).
    pub fn type_text(&mut self, slot: usize, text: &str) {
        self.0.type_text(slot, text)
    }

    /// Key events still waiting to be sent to a machine's keyboard.
    pub fn keys_pending(&self, slot: usize) -> usize {
        self.0.keys_pending(slot)
    }

    /// Trackball motion in mouse counts (+x right, +y down). The ICON2's
    /// ICON emulator halves host counts; the X chip is select 01, Y is 00.
    pub fn trackball(&mut self, slot: usize, dx: i32, dy: i32) {
        self.0.trackball(slot, dx, dy)
    }

    /// What the host's MIDI keyboard plays, for machine `slot`.
    pub fn midi_in(&mut self, slot: usize, bytes: &[u8]) {
        self.0.midi_in(slot, bytes)
    }

    /// Speaker audio from all machines, mixed, since the last call.
    pub fn audio(&mut self, rate: u32) -> Vec<f32> {
        self.0.audio(rate)
    }

    /// `audio`, keeping machine `slot`'s own part for `recorded_audio`.
    pub fn audio_recording(&mut self, rate: u32, slot: usize) -> Vec<f32> {
        let (mix, own) = self.0.audio_and(rate, Some(slot));
        self.1 = own;
        mix
    }

    /// The recorded machine's part of the last `audio_recording`.
    pub fn recorded_audio(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.1)
    }

    /// Front-panel lights: bits 0 and 4 trouble LED (`Network::lights`), bit 1 hard disk, bit 2 floppy,
    /// bit 3 receiver armed (network ready).
    pub fn lights(&self, slot: usize) -> u8 {
        self.0.lights(slot)
    }

    pub fn status(&self, slot: usize) -> String {
        self.0.status(slot)
    }

    pub fn packets(&self) -> f64 {
        self.0.packets()
    }

    /// Insert a floppy image into the fileserver's drive.
    pub fn insert_floppy(&mut self, data: &[u8]) -> Result<(), JsError> {
        self.0.insert_floppy(data).map_err(|e| JsError::new(&e))
    }

    pub fn eject_floppy(&mut self) {
        self.0.eject_floppy()
    }

    /// Current floppy contents, including what QNX wrote (empty if none).
    pub fn floppy_image(&self) -> Vec<u8> {
        self.0.floppy_image()
    }

    /// Attach the fileserver's hard disk. Geometry comes from a geometry
    /// record in block 1 when present, otherwise 4 heads x 17 sectors.
    pub fn attach_hard_disk(&mut self, data: &[u8]) {
        self.0.attach_hard_disk(data)
    }

    /// Current hard disk contents (empty if none).
    pub fn hard_disk_image(&self) -> Vec<u8> {
        self.0.hard_disk_image()
    }

    /// True if the hard disk changed since the last call (then clears the flag).
    pub fn take_hard_disk_dirty(&mut self) -> bool {
        self.0.take_hard_disk_dirty()
    }
}
