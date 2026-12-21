//! The Files window's actions on [`AppController`] (see `controller::files`).

use std::collections::BTreeSet;
use std::path::PathBuf;

use icon_core::devices::rtc::icon_time;
use icon_core::devices::wd1002::Disk;
use icon_core::files::{self as qfiles, qnx2fs};
use icon_core::network::FILESERVER;
use icon_core::text;

use super::{alert, local_now, AppAction, AppController};
use crate::controller::files::{self, CopyView, FileRow, FilesView, TextDoc, TreeRow, ACCENTS, NEWLINES};
use crate::model::disks::DiskFile;
use crate::controller::{Answer, ConfirmSpec, Effect, PickSpec, TextSpec};

pub(super) const PICK_EXPORT: &str = "files-export";
pub(super) const PICK_IMPORT: &str = "files-import";
pub(super) const ASK_FOLDER: &str = "files-new-folder";
pub(super) const CONFIRM_DELETE: &str = "files-delete";
pub(super) const CONFIRM_REPLACE: &str = "files-replace";
pub(super) const CONFIRM_DISCARD: &str = "files-discard";
pub(super) const PICK_IMAGE: &str = "files-open-image";

/// A volume offset that marks an image with no QNX volume (listed so it can be closed).
const NO_VOLUME: u64 = u64::MAX;

/// Which disk a volume is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DiskKind {
    Hard,
    Floppy,
    /// A disk image opened in the Files window (`AppController::images`).
    Image(usize),
}

#[derive(Debug, Clone)]
pub(super) struct Source {
    kind: DiskKind,
    offset: u64,
    label: String,
}

/// The Files window's state, kept between actions.
#[derive(Debug, Clone, Default)]
pub(super) struct FilesState {
    source: usize,
    path: String,
    selected: Option<String>,
    view: FilesView,
    /// Host files waiting for the answer to "replace these?".
    pending_import: Vec<PathBuf>,
    /// Folders opened in the tree, and closed even on the way to the open folder.
    expanded: BTreeSet<String>,
    collapsed: BTreeSet<String>,
    copy: Option<CopyState>,
}

/// A copy being set up: what, from where, and to where.
#[derive(Debug, Clone)]
struct CopyState {
    from: Source,
    path: String,
    dest: usize,
    dest_dir: String,
    replace: bool,
}

/// The editor's file, and where it lives.
#[derive(Debug, Clone)]
pub(super) struct EditorState {
    kind: DiskKind,
    offset: u64,
    path: String,
    doc: TextDoc,
    size: usize,
    exact: bool,
}

impl EditorState {
    fn format(&self) -> text::Format {
        text::Format { newline: NEWLINES[self.doc.newline].0, accents: ACCENTS[self.doc.accents].0 }
    }

    /// The note under the text: size, conventions, warnings.
    fn renote(&mut self) {
        let mut note = format!("{} bytes · {} · {}.", self.size, NEWLINES[self.doc.newline].1, ACCENTS[self.doc.accents].1);
        if !self.exact {
            note += " Careful: this file mixes conventions (for example two kinds of line end), so saving it changes bytes you didn't edit.";
        }
        if let Some(why) = &self.doc.read_only {
            note += &format!(" Read-only: {why}");
        }
        self.doc.warn = !self.exact;
        self.doc.note = note;
    }
}

fn qerr(e: qnx2fs::Error) -> String {
    e.to_string()
}

fn now() -> i64 {
    icon_time(local_now() as i64)
}

impl AppController {
    // ---- Read accessors -------------------------------------------------------

    /// The Files window's contents, while it is open.
    pub fn files(&self) -> Option<&FilesView> {
        self.files.as_ref().map(|f| &f.view)
    }

    /// The text editor's file, while one is open.
    pub fn editor(&self) -> Option<&TextDoc> {
        self.editor.as_ref().map(|e| &e.doc)
    }

    // ---- Disks ----------------------------------------------------------------

    /// The disk's bytes as they are now: the running fileserver's view, else
    /// the image file's (a hard disk laid out as the emulator uses it).
    fn disk_bytes(&self, kind: DiskKind) -> Option<Vec<u8>> {
        let fs_on = self.net.is_on(FILESERVER);
        match kind {
            DiskKind::Hard => {
                let d = self.hard_disk.as_ref()?;
                Some(if fs_on { self.net.hard_disk_image() } else { Disk::hard_auto(d.data.clone()).data })
            }
            DiskKind::Floppy => {
                let d = self.floppy.as_ref()?;
                let live = if fs_on { self.net.floppy_image() } else { Vec::new() };
                Some(if live.is_empty() { d.data.clone() } else { live })
            }
            DiskKind::Image(i) => self.images.get(i).map(|d| d.data.clone()),
        }
    }

    /// Why a disk cannot be changed now.
    fn read_only(&self, kind: DiskKind) -> Option<String> {
        match kind {
            DiskKind::Floppy if self.floppy.as_ref().is_some_and(|d| d.write_protected) => {
                Some("This diskette is write-protected.".into())
            }
            DiskKind::Hard if (0..self.slots()).any(|s| self.is_on(s)) => {
                Some("The hard disk can only be changed while every machine is off (QNX keeps its own copy of it in memory).".into())
            }
            _ => None,
        }
    }

    /// Store a changed disk: written to its image file, and a diskette put
    /// back into the running fileserver's drive.
    fn write_disk(&mut self, kind: DiskKind, data: Vec<u8>) -> Result<(), String> {
        match kind {
            DiskKind::Hard => self.hard_disk.as_mut().ok_or("no hard disk")?.write(data),
            DiskKind::Floppy => {
                if let Some(reason) = self.read_only(kind) { return Err(reason); }
                if self.net.is_on(FILESERVER) {
                    self.net.insert_floppy(&data)?;
                    self.net.take_floppy_dirty();
                }
                self.floppy.as_mut().ok_or("no diskette")?.write(data)
            }
            DiskKind::Image(i) => self.images.get_mut(i).ok_or("the image was closed")?.write(data),
        }
    }

    fn sources(&self) -> Vec<Source> {
        let mut out = Vec::new();
        if let Some(img) = self.disk_bytes(DiskKind::Hard) {
            for v in qfiles::volumes(&img) {
                let label = if v.label == "whole disk" { "Hard disk".to_string() } else { format!("Hard disk, {}", v.label) };
                out.push(Source { kind: DiskKind::Hard, offset: v.offset, label });
            }
        }
        if let Some(img) = self.disk_bytes(DiskKind::Floppy) {
            for v in qfiles::volumes(&img) {
                out.push(Source { kind: DiskKind::Floppy, offset: v.offset, label: format!("Diskette ({})", self.floppy().unwrap_or_default()) });
            }
        }
        for (i, d) in self.images.iter().enumerate() {
            let vols = qfiles::volumes(&d.data);
            if vols.is_empty() {
                out.push(Source { kind: DiskKind::Image(i), offset: NO_VOLUME, label: format!("{} (no ICON files)", d.name()) });
            }
            for v in vols {
                let label = if v.label == "whole disk" { d.name() } else { format!("{}, {}", d.name(), v.label) };
                out.push(Source { kind: DiskKind::Image(i), offset: v.offset, label });
            }
        }
        out
    }

    /// Every folder on a volume (breadth first, at most 500), for choosing a
    /// copy's destination.
    fn all_dirs(&self, src: &Source) -> Vec<String> {
        let Some(mut img) = self.disk_bytes(src.kind) else { return Vec::new() };
        let Ok(mut vol) = qfiles::open(&mut img, src.offset) else { return Vec::new() };
        let mut out = vec!["/".to_string()];
        let mut i = 0;
        while i < out.len() && out.len() < 500 {
            let dir = out[i].clone();
            if let Ok(mut list) = vol.list(&dir) {
                list.sort_by_key(|e| e.name.to_lowercase());
                out.extend(list.iter().filter(|e| e.is_dir).map(|e| files::join(&dir, &e.name)));
            }
            i += 1;
        }
        out.sort();
        out
    }

    fn current_source(&self) -> Option<Source> {
        let f = self.files.as_ref()?;
        self.sources().get(f.source).cloned()
    }

    /// Re-read the open folder into the view.
    pub(super) fn refresh_files(&mut self) {
        let sources = self.sources();
        let Some(mut f) = self.files.take() else { return };
        if f.source >= sources.len() {
            f.source = 0;
            f.path = "/".into();
        }
        let mut view = FilesView { sources: sources.iter().map(|s| s.label.clone()).collect(), source: f.source, ..Default::default() };
        match sources.get(f.source) {
            None => view.problem = Some("No disk with ICON files: open a hard disk image or insert a diskette (File menu).".into()),
            Some(src) if src.offset == NO_VOLUME => view.problem = Some("This image has no ICON (QNX 2) files. Close it with Close Image.".into()),
            Some(src) => {
                let mut img = self.disk_bytes(src.kind).unwrap_or_default();
                match qfiles::open(&mut img, src.offset) {
                    Err(e) => view.problem = Some(qerr(e)),
                    Ok(mut vol) => {
                        let list = vol.list(&f.path).or_else(|_| {
                            f.path = "/".into();
                            vol.list("/")
                        });
                        match list {
                            Err(e) => view.problem = Some(qerr(e)),
                            Ok(mut list) => {
                                list.sort_by_key(|e| (!e.is_dir, e.name.to_lowercase()));
                                for e in &list {
                                    let text = !e.is_dir && vol.read_file(e, 4096).is_ok_and(|head| text::is_text(&head));
                                    view.entries.push(FileRow {
                                        name: e.name.clone(),
                                        is_dir: e.is_dir,
                                        size: e.size,
                                        date: e.modified().map(qnx2fs::format_date).unwrap_or_default(),
                                        attrs: e.describe(),
                                        text,
                                        system: f.path == "/" && e.name == "bitmap",
                                    });
                                }
                                view.free_bytes = vol.free_blocks() * 512;
                                view.total_bytes = vol.total_blocks() * 512;
                                // The tree: the root, the open folder's ancestors and itself, and
                                // whatever was expanded, less what was collapsed.
                                let open = |p: &str| {
                                    p == "/" || ((f.expanded.contains(p) || f.path == p || f.path.starts_with(&format!("{p}/"))) && !f.collapsed.contains(p))
                                };
                                let mut stack = vec![("/".to_string(), "/".to_string(), 0usize)];
                                while let Some((path, name, depth)) = stack.pop() {
                                    let subs: Vec<String> = vol
                                        .list(&path)
                                        .map(|l| {
                                            let mut d: Vec<String> = l.iter().filter(|e| e.is_dir).map(|e| e.name.clone()).collect();
                                            d.sort_by_key(|n| n.to_lowercase());
                                            d
                                        })
                                        .unwrap_or_default();
                                    let expanded = open(&path) && !subs.is_empty();
                                    view.tree.push(TreeRow { current: path == f.path, path: path.clone(), name, depth, expanded, has_children: !subs.is_empty() });
                                    if expanded {
                                        for n in subs.iter().rev() {
                                            stack.push((files::join(&path, n), n.clone(), depth + 1));
                                        }
                                    }
                                    if view.tree.len() > 2000 {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
                view.read_only = self.read_only(src.kind);
                view.image = matches!(src.kind, DiskKind::Image(_));
                if f.path == "/util" && view.problem.is_none() {
                    let mut img = self.disk_bytes(src.kind).unwrap_or_default();
                    let broken = qfiles::watcom_unfixed(&mut img, src.offset).unwrap_or_default();
                    if !broken.is_empty() {
                        let names: Vec<&str> = broken.iter().map(|p| p.rsplit('/').next().unwrap_or(p)).collect();
                        view.watcom = Some(format!(
                            "{} (Watcom Pascal 3.00, 1987) {} a blank blue screen on ICON system 4.10, whose kernel stores the screen colours differently. Fix changes one byte, keeping permissions and dates.",
                            names.join(" and "),
                            if broken.len() == 1 { "shows" } else { "show" }
                        ));
                    }
                }
                if f.path == "/oess" && view.problem.is_none() {
                    let mut img = self.disk_bytes(src.kind).unwrap_or_default();
                    if qfiles::adventure_unfixed(&mut img, src.offset).unwrap_or(false) {
                        view.watcom = Some("ao.exe (Adventure Ontario, 1991) stops at an empty box on an ICON2 when you answer a question: it divides by zero, which only the original ICON's system lets pass. Fix changes 9 bytes, keeping permissions and dates.".into());
                    }
                }
            }
        }
        if let Some(c) = &f.copy {
            let dest = sources.get(c.dest).cloned();
            let blocked = match &dest {
                None => Some("Choose where to copy it".to_string()),
                Some(d) if d.offset == NO_VOLUME => Some("That image has no ICON files".to_string()),
                Some(d) => self.read_only(d.kind),
            };
            view.copy = Some(CopyView {
                what: c.path.clone(),
                dest: c.dest,
                dest_dir: c.dest_dir.clone(),
                dirs: dest.as_ref().map(|d| self.all_dirs(d)).unwrap_or_default(),
                replace: c.replace,
                blocked,
            });
        }
        if f.selected.as_ref().is_some_and(|n| !view.entries.iter().any(|e| &e.name == n)) {
            f.selected = None;
        }
        view.path = f.path.clone();
        view.selected = f.selected.clone();
        f.view = view;
        self.files = Some(f);
    }

    /// Apply a change to the open volume: `edit(image, offset)`, then store it.
    fn edit_volume(&mut self, fx: &mut Vec<Effect>, what: &str, edit: impl FnOnce(&mut Vec<u8>, u64) -> Result<(), String>) -> bool {
        let Some(src) = self.current_source() else { return false };
        if let Some(why) = self.read_only(src.kind) {
            fx.push(alert(format!("Can't {what}"), why));
            return false;
        }
        let Some(mut img) = self.disk_bytes(src.kind) else { return false };
        if let Err(e) = edit(&mut img, src.offset) {
            fx.push(alert(format!("Can't {what}"), e));
            return false;
        }
        if let Err(e) = self.write_disk(src.kind, img) {
            fx.push(alert("The disk image could not be saved", e));
            return false;
        }
        self.refresh_files();
        true
    }

    // ---- Actions ----------------------------------------------------------------

    pub(super) fn files_action(&mut self, action: AppAction, fx: &mut Vec<Effect>) {
        match action {
            AppAction::OpenFiles => {
                if self.files.is_none() {
                    self.files = Some(FilesState { path: "/".into(), ..Default::default() });
                }
                self.refresh_files();
            }
            AppAction::CloseFiles => self.files = None,
            AppAction::FilesRefresh => self.refresh_files(),
            AppAction::FilesSource(i) => {
                if let Some(f) = &mut self.files {
                    if f.source != i {
                        f.source = i;
                        f.path = "/".into();
                        f.selected = None;
                    }
                }
                self.refresh_files();
            }
            AppAction::FilesSelect(name) => {
                if let Some(f) = &mut self.files {
                    f.selected = name.clone();
                    f.view.selected = name;
                }
            }
            AppAction::FilesUp => {
                if let Some(f) = &mut self.files {
                    f.selected = f.path.rsplit('/').next().filter(|n| !n.is_empty()).map(str::to_string);
                    f.path = files::parent(&f.path);
                }
                self.refresh_files();
            }
            AppAction::FilesOpen(name) => {
                let Some(row) = self.files.as_ref().and_then(|f| f.view.entries.iter().find(|e| e.name == name).cloned()) else { return };
                if row.is_dir {
                    if let Some(f) = &mut self.files {
                        f.path = files::join(&f.path, &name);
                        f.selected = None;
                    }
                    self.refresh_files();
                } else {
                    if let Some(f) = &mut self.files {
                        f.selected = Some(name);
                    }
                    if row.text {
                        self.open_editor(fx);
                    } else {
                        self.files_action(AppAction::FilesExport, fx);
                    }
                }
            }
            AppAction::FilesEdit => self.open_editor(fx),
            AppAction::FilesExport => {
                let Some(row) = self.files.as_ref().and_then(|f| f.view.selected_row().cloned()) else { return };
                if row.is_dir {
                    fx.push(alert("Can't export a folder", "Choose a file. (To copy a whole folder out, use `icon-cli disk get`.)"));
                    return;
                }
                let name = if row.text { format!("{}.txt", row.name) } else { row.name.clone() };
                fx.push(Effect::PickFile(PickSpec::save(PICK_EXPORT, format!("Export {}", row.name), name)));
            }
            AppAction::FilesImport => {
                let mut spec = PickSpec::open(PICK_IMPORT, "Import Files into This Folder");
                spec.multiple = true;
                fx.push(Effect::PickFile(spec));
            }
            AppAction::FilesImportPaths(paths) => {
                self.files_answer(&Answer::Picked { purpose: PICK_IMPORT, paths }, fx);
            }
            AppAction::FilesNewFolder => fx.push(Effect::AskText(TextSpec {
                purpose: ASK_FOLDER,
                title: "New Folder".into(),
                message: "Name (1 to 16 of A–Z, a–z, 0–9, _ . $):".into(),
                initial: String::new(),
                ok: "Create".into(),
            })),
            AppAction::FilesDelete => {
                let Some(row) = self.files.as_ref().and_then(|f| f.view.selected_row().cloned()) else { return };
                let message = if row.is_dir {
                    let path = files::join(&self.files.as_ref().unwrap().path, &row.name);
                    let counts = self.current_source().and_then(|src| {
                        let mut img = self.disk_bytes(src.kind)?;
                        let mut vol = qfiles::open(&mut img, src.offset).ok()?;
                        qfiles::count_tree(&mut vol, &path).ok()
                    });
                    match counts {
                        Some((f, d)) => format!("The folder and everything in it ({f} files, {d} folders) is deleted from the disk image. This can't be undone."),
                        None => "The folder and everything in it is deleted from the disk image. This can't be undone.".into(),
                    }
                } else {
                    "The file is deleted from the disk image. This can't be undone.".into()
                };
                fx.push(Effect::Confirm(ConfirmSpec { purpose: CONFIRM_DELETE, title: format!("Delete {}?", row.name), message, yes: "Delete".into(), destructive: true }));
            }
            AppAction::FilesOpenImage => {
                let mut spec = PickSpec::open(PICK_IMAGE, "Open Disk Images in Files (they are changed in place)");
                spec.multiple = true;
                fx.push(Effect::PickFile(spec));
            }
            AppAction::FilesCloseImage => {
                let Some(DiskKind::Image(i)) = self.current_source().map(|s| s.kind) else { return };
                if self.editor.as_ref().is_some_and(|e| e.kind == DiskKind::Image(i)) {
                    self.editor = None;
                }
                self.images.remove(i);
                if let Some(f) = &mut self.files {
                    f.source = 0;
                    f.path = "/".into();
                    f.selected = None;
                    f.copy = None;
                }
                self.refresh_files();
            }
            AppAction::FilesGo(path) => {
                if let Some(f) = &mut self.files {
                    let mut p = path.clone();
                    while p != "/" {
                        f.collapsed.remove(&p);
                        p = files::parent(&p);
                    }
                    f.path = path;
                    f.selected = None;
                }
                self.refresh_files();
            }
            AppAction::FilesToggleFolder(path) => {
                let open = self.files().and_then(|v| v.tree.iter().find(|t| t.path == path)).is_some_and(|t| t.expanded);
                if let Some(f) = &mut self.files {
                    if open {
                        f.expanded.remove(&path);
                        f.collapsed.insert(path);
                    } else {
                        f.collapsed.remove(&path);
                        f.expanded.insert(path);
                    }
                }
                self.refresh_files();
            }
            AppAction::FilesFixWatcom => {
                // The notice is about the folder shown: /oess or /util.
                let oess = self.files.as_ref().is_some_and(|f| f.path == "/oess");
                let mut fixed = Vec::new();
                if self.edit_volume(fx, "fix the programs", |img, offset| {
                    fixed = if oess { qfiles::fix_adventure(img, offset).map_err(qerr)?.into_iter().collect() } else { qfiles::fix_watcom(img, offset).map_err(qerr)? };
                    Ok(())
                }) {
                    let now = if oess { "Adventure Ontario works on an ICON2 too" } else { "the screen shows again" };
                    fx.push(Effect::Toast(format!("Fixed {}: {now}.", fixed.join(", "))));
                }
            }
            AppAction::FilesCopyStart => {
                let Some(src) = self.current_source() else { return };
                let Some((dir, name)) = self.files.as_ref().and_then(|f| Some((f.path.clone(), f.view.selected.clone()?))) else { return };
                if let Some(f) = &mut self.files {
                    f.copy = Some(CopyState { from: src, path: files::join(&dir, &name), dest: f.source, dest_dir: dir, replace: false });
                }
                self.refresh_files();
            }
            AppAction::CopyDest(i) => {
                if let Some(c) = self.files.as_mut().and_then(|f| f.copy.as_mut()) {
                    if c.dest != i {
                        c.dest = i;
                        c.dest_dir = "/".into();
                    }
                }
                self.refresh_files();
            }
            AppAction::CopyDir(dir) => {
                if let Some(c) = self.files.as_mut().and_then(|f| f.copy.as_mut()) {
                    c.dest_dir = dir;
                }
                self.refresh_files();
            }
            AppAction::CopyReplace(on) => {
                if let Some(c) = self.files.as_mut().and_then(|f| f.copy.as_mut()) {
                    c.replace = on;
                }
                self.refresh_files();
            }
            AppAction::CopyCancel => {
                if let Some(f) = &mut self.files {
                    f.copy = None;
                }
                self.refresh_files();
            }
            AppAction::CopyGo => {
                let Some(c) = self.files.as_ref().and_then(|f| f.copy.clone()) else { return };
                let Some(dest) = self.sources().get(c.dest).cloned() else { return };
                if let Some(why) = self.read_only(dest.kind) {
                    fx.push(alert("Can't copy there", why));
                    return;
                }
                let (Some(src_img), Some(mut dst_img)) = (self.disk_bytes(c.from.kind), self.disk_bytes(dest.kind)) else { return };
                if let Err(e) = qfiles::copy(&src_img, c.from.offset, &c.path, &mut dst_img, dest.offset, &c.dest_dir, c.replace, now()) {
                    fx.push(alert("Can't copy", qerr(e)));
                    return;
                }
                if let Err(e) = self.write_disk(dest.kind, dst_img) {
                    fx.push(alert("The disk image could not be saved", e));
                    return;
                }
                fx.push(Effect::Toast(format!("Copied {} to {}: {}", c.path, dest.label, c.dest_dir)));
                if let Some(f) = &mut self.files {
                    f.copy = None;
                }
                self.refresh_files();
            }
            AppAction::EditorSetNewline(i) => {
                if let Some(e) = self.editor.as_mut().filter(|_| i < NEWLINES.len()) {
                    e.doc.newline = i;
                    e.renote();
                }
            }
            AppAction::EditorSetAccents(i) => {
                if let Some(e) = self.editor.as_mut().filter(|_| i < ACCENTS.len()) {
                    e.doc.accents = i;
                    e.renote();
                }
            }
            AppAction::EditorRequestClose { dirty } => {
                if dirty {
                    let path = self.editor.as_ref().map(|e| e.path.clone()).unwrap_or_default();
                    fx.push(Effect::Confirm(ConfirmSpec {
                        purpose: CONFIRM_DISCARD,
                        title: format!("Discard your changes to {path}?"),
                        message: "They have not been saved to the disk.".into(),
                        yes: "Discard".into(),
                        destructive: true,
                    }));
                } else {
                    self.editor = None;
                }
            }
            AppAction::EditorSave(body) => {
                let Some(ed) = self.editor.clone() else { return };
                let bytes = match text::encode(&body.replace("\r\n", "\n"), ed.format()) {
                    Ok(b) => b,
                    Err(bad) => {
                        fx.push(alert("Can't save", qerr(qfiles::unstorable(&bad))));
                        return;
                    }
                };
                if let Some(why) = self.read_only(ed.kind) {
                    fx.push(alert("Can't save", why));
                    return;
                }
                let Some(mut img) = self.disk_bytes(ed.kind) else { return };
                if let Err(e) = qfiles::write_file(&mut img, ed.offset, &ed.path, &bytes, false, true, now()) {
                    fx.push(alert("Can't save", qerr(e)));
                    return;
                }
                match self.write_disk(ed.kind, img) {
                    Ok(()) => {
                        if let Some(e) = &mut self.editor {
                            e.doc.text = body;
                            e.size = bytes.len();
                            e.exact = true;
                            e.renote();
                        }
                        fx.push(Effect::Toast(format!("Saved {}", ed.path)));
                        self.refresh_files();
                    }
                    Err(e) => fx.push(alert("The disk image could not be saved", e)),
                }
            }
            AppAction::EditorClose => self.editor = None,
            _ => {}
        }
    }

    fn open_editor(&mut self, fx: &mut Vec<Effect>) {
        let Some(src) = self.current_source() else { return };
        let Some(f) = &self.files else { return };
        let Some(row) = f.view.selected_row() else { return };
        if row.is_dir {
            return;
        }
        let path = files::join(&f.path, &row.name);
        let Some(mut img) = self.disk_bytes(src.kind) else { return };
        let data = match qfiles::read_file(&mut img, src.offset, &path, false) {
            Ok(d) => d,
            Err(e) => {
                fx.push(alert("Can't open the file", qerr(e)));
                return;
            }
        };
        let Some(decoded) = text::decode(&data) else {
            fx.push(alert("Not a text file", format!("{path} is not text. Use Export to copy it out.")));
            return;
        };
        let newline = NEWLINES.iter().position(|(n, _)| *n == decoded.format.newline).unwrap_or(0);
        let accents = ACCENTS.iter().position(|(a, _)| *a == decoded.format.accents).unwrap_or(0);
        let mut ed = EditorState {
            kind: src.kind,
            offset: src.offset,
            path: path.clone(),
            size: data.len(),
            exact: decoded.exact,
            doc: TextDoc {
                title: format!("{}: {path}", src.label),
                text: decoded.text,
                read_only: self.read_only(src.kind),
                newline,
                accents,
                note: String::new(),
                warn: false,
            },
        };
        ed.renote();
        self.editor = Some(ed);
    }

    fn import(&mut self, paths: Vec<PathBuf>, replace: bool, fx: &mut Vec<Effect>) {
        let Some(dir) = self.files.as_ref().map(|f| f.path.clone()) else { return };
        let mut done = Vec::new();
        let mut errors = Vec::new();
        let ok = self.edit_volume(fx, "import", |img, offset| {
            for p in &paths {
                let name = qnx2fs::sanitize_name(&p.file_name().unwrap_or_default().to_string_lossy());
                let data = match std::fs::read(p) {
                    Ok(d) => d,
                    Err(e) => {
                        errors.push(format!("{}: {e}", p.display()));
                        continue;
                    }
                };
                match qfiles::write_file(img, offset, &files::join(&dir, &name), &data, true, replace, now()) {
                    Ok(_) => done.push(name),
                    Err(e) => errors.push(format!("{}: {}", p.display(), qerr(e))),
                }
            }
            Ok(())
        });
        if ok && !done.is_empty() {
            fx.push(Effect::Toast(format!("Imported {}", done.join(", "))));
        }
        if !errors.is_empty() {
            fx.push(alert("Some files were not imported", errors.join("\n")));
        }
    }

    /// Answers to the Files window's questions; `false` if not ours.
    pub(super) fn files_answer(&mut self, answer: &Answer, fx: &mut Vec<Effect>) -> bool {
        match answer {
            Answer::Picked { purpose: PICK_EXPORT, paths } => {
                let Some(dest) = paths.first() else { return true };
                let (Some(src), Some(f)) = (self.current_source(), self.files.as_ref()) else { return true };
                let Some(row) = f.view.selected_row().cloned() else { return true };
                let path = files::join(&f.path, &row.name);
                let Some(mut img) = self.disk_bytes(src.kind) else { return true };
                match qfiles::read_file(&mut img, src.offset, &path, row.text) {
                    Ok(data) => match std::fs::write(dest, data) {
                        Ok(()) => fx.push(Effect::Toast(format!("Exported {} to {}", row.name, dest.display()))),
                        Err(e) => fx.push(alert("Can't export", format!("{}: {e}", dest.display()))),
                    },
                    Err(e) => fx.push(alert("Can't export", qerr(e))),
                }
                true
            }
            Answer::Picked { purpose: PICK_IMPORT, paths } => {
                if paths.is_empty() {
                    return true;
                }
                let existing: Vec<String> = self.files.as_ref().map(|f| f.view.entries.iter().map(|e| e.name.clone()).collect()).unwrap_or_default();
                let clashes: Vec<String> = paths
                    .iter()
                    .map(|p| qnx2fs::sanitize_name(&p.file_name().unwrap_or_default().to_string_lossy()))
                    .filter(|n| existing.contains(n))
                    .collect();
                if clashes.is_empty() {
                    self.import(paths.clone(), false, fx);
                } else {
                    if let Some(f) = &mut self.files {
                        f.pending_import = paths.clone();
                    }
                    fx.push(Effect::Confirm(ConfirmSpec {
                        purpose: CONFIRM_REPLACE,
                        title: "Replace existing files?".into(),
                        message: format!("This folder already has {}. Replacing keeps each file's permissions and owner.", clashes.join(", ")),
                        yes: "Replace".into(),
                        destructive: true,
                    }));
                }
                true
            }
            Answer::Confirmed { purpose: CONFIRM_REPLACE, yes } => {
                let paths = self.files.as_mut().map(|f| std::mem::take(&mut f.pending_import)).unwrap_or_default();
                if *yes {
                    self.import(paths, true, fx);
                }
                true
            }
            Answer::Text { purpose: ASK_FOLDER, text } => {
                let Some(name) = text.as_deref().map(str::trim).filter(|t| !t.is_empty()) else { return true };
                let name = qnx2fs::sanitize_name(name);
                let Some(dir) = self.files.as_ref().map(|f| f.path.clone()) else { return true };
                let path = files::join(&dir, &name);
                if self.edit_volume(fx, "create the folder", |img, offset| {
                    let mut vol = qfiles::open(img, offset).map_err(qerr)?;
                    vol.set_clock(now());
                    vol.mkdir(&path, &qnx2fs::NewEntry::default()).map(|_| ()).map_err(qerr)
                }) {
                    if let Some(f) = &mut self.files {
                        f.selected = Some(name);
                    }
                    self.refresh_files();
                }
                true
            }
            Answer::Confirmed { purpose: CONFIRM_DELETE, yes } => {
                if !*yes {
                    return true;
                }
                let Some((dir, name)) = self.files.as_ref().and_then(|f| Some((f.path.clone(), f.view.selected.clone()?))) else { return true };
                let path = files::join(&dir, &name);
                if self.edit_volume(fx, "delete", |img, offset| {
                    let mut vol = qfiles::open(img, offset).map_err(qerr)?;
                    vol.set_clock(now());
                    qfiles::remove_tree(&mut vol, &path).map(|_| ()).map_err(qerr)
                }) {
                    if self.editor.as_ref().is_some_and(|e| e.path == path || e.path.starts_with(&format!("{path}/"))) {
                        self.editor = None;
                    }
                    fx.push(Effect::Toast(format!("Deleted {path}")));
                }
                true
            }
            Answer::Confirmed { purpose: CONFIRM_DISCARD, yes } => {
                if *yes {
                    self.editor = None;
                }
                true
            }
            Answer::Picked { purpose: PICK_IMAGE, paths } => {
                let mut errors = Vec::new();
                let first_new = self.images.len();
                for p in paths {
                    if self.images.iter().any(|d| &d.path == p) {
                        continue;
                    }
                    match DiskFile::read(p) {
                        Ok(d) => self.images.push(d),
                        Err(e) => errors.push(e),
                    }
                }
                if self.images.len() > first_new {
                    let at = self.sources().iter().position(|s| s.kind == DiskKind::Image(first_new));
                    if let (Some(f), Some(at)) = (&mut self.files, at) {
                        f.source = at;
                        f.path = "/".into();
                        f.selected = None;
                    }
                    self.refresh_files();
                }
                if !errors.is_empty() {
                    fx.push(alert("Some images could not be opened", errors.join("\n")));
                }
                true
            }
            _ => false,
        }
    }
}
