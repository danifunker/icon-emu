//! What the Files window shows: the QNX volumes on the fileserver's hard disk
//! and diskette, one folder's contents, and the text editor. The state and
//! the actions live on [`super::app::AppController`] (`AppAction::Files*`),
//! as the web page's Files panel does it, with the same rules: the hard disk
//! can only be changed while every machine is off (QNX caches it and would
//! write its own view back), the diskette at any time.

/// One file or folder in the open folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRow {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    /// The ICON's date, as QNX shows it.
    pub date: String,
    /// Permissions and owner, as `ls -l` shows them.
    pub attrs: String,
    /// A text file (opens in the editor, exports as UTF-8).
    pub text: bool,
    /// QNX's own (the root's free-space `bitmap`): never deleted.
    pub system: bool,
}

/// One folder in the tree beside the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeRow {
    pub path: String,
    pub name: String,
    /// 0 for the root.
    pub depth: usize,
    /// Its subfolders are shown.
    pub expanded: bool,
    /// It has subfolders (so it can be expanded).
    pub has_children: bool,
    /// It is the open folder.
    pub current: bool,
}

/// Copying a file or folder to another folder, perhaps on another disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyView {
    /// What is being copied, e.g. "/user/root/notes".
    pub what: String,
    /// The volume it goes to (an index into `FilesView::sources`).
    pub dest: usize,
    /// The folder it goes into.
    pub dest_dir: String,
    /// Every folder on the destination volume, for choosing one.
    pub dirs: Vec<String>,
    /// Replace what is there already.
    pub replace: bool,
    /// Why it can't be copied there now, if it can't.
    pub blocked: Option<String>,
}

/// The Files window's contents.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FilesView {
    /// Every volume there is to look at, e.g. "Hard disk, partition 1".
    pub sources: Vec<String>,
    pub source: usize,
    /// The open folder, e.g. "/user/root".
    pub path: String,
    /// Folders first, then files, by name.
    pub entries: Vec<FileRow>,
    pub selected: Option<String>,
    pub free_bytes: u64,
    pub total_bytes: u64,
    /// Why this volume cannot be changed now, if it cannot.
    pub read_only: Option<String>,
    /// Why there is nothing to show, if there is not (no disk, unreadable).
    pub problem: Option<String>,
    /// The folders, as far as they are expanded.
    pub tree: Vec<TreeRow>,
    /// Programs here with a bug Fix can cure (Watcom Pascal's palette,
    /// Adventure Ontario's divide by zero), and what fixing does.
    pub watcom: Option<String>,
    /// A copy being set up.
    pub copy: Option<CopyView>,
    /// The open volume is on a disk image opened in the Files window (it can be closed).
    pub image: bool,
}

impl FilesView {
    pub fn selected_row(&self) -> Option<&FileRow> {
        let name = self.selected.as_ref()?;
        self.entries.iter().find(|e| &e.name == name)
    }
}

/// A text file open in the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextDoc {
    /// "Hard disk, partition 1: /user/root/notes".
    pub title: String,
    pub text: String,
    /// Why it cannot be saved now, if it cannot.
    pub read_only: Option<String>,
    /// How it is saved: an index into [`NEWLINES`] and [`ACCENTS`].
    pub newline: usize,
    pub accents: usize,
    /// Size and conventions, and any warning.
    pub note: String,
    /// The note warns (saving changes bytes that were not edited).
    pub warn: bool,
}

/// Line ends a text file can be saved with.
pub const NEWLINES: &[(icon_core::text::Newline, &str)] = &[
    (icon_core::text::Newline::Rs, "ICON line ends (RS)"),
    (icon_core::text::Newline::Lf, "LF line ends"),
    (icon_core::text::Newline::CrLf, "CR LF line ends"),
];

/// Accents a text file can be saved with.
pub const ACCENTS: &[(icon_core::text::Accents, &str)] = &[
    (icon_core::text::Accents::Telidon, "ICON accents (Telidon)"),
    (icon_core::text::Accents::Cp437, "IBM PC accents (code page 437)"),
];

/// Underlined text in the editor sits between these (the ICON's underline codes).
pub const UNDERLINE_ON: char = icon_core::text::UNDERLINE_ON;
pub const UNDERLINE_OFF: char = icon_core::text::UNDERLINE_OFF;

/// Join a folder and a name the QNX way.
pub fn join(dir: &str, name: &str) -> String {
    if dir == "/" {
        format!("/{name}")
    } else {
        format!("{dir}/{name}")
    }
}

/// The folder above `path` ("/" stays "/").
pub fn parent(path: &str) -> String {
    match path.trim_end_matches('/').rsplit_once('/') {
        Some(("", _)) | None => "/".into(),
        Some((p, _)) => p.into(),
    }
}

/// A size as the Files window shows it: "12 bytes", "3.4 KB", "1.2 MB".
pub fn human_size(bytes: u64) -> String {
    if bytes >= 1 << 20 {
        format!("{:.1} MB", bytes as f64 / 1048576.0)
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} bytes")
    }
}

impl FilesView {
    /// The line under the list: what is wrong, or the free space (and why
    /// the volume is read-only, if it is).
    pub fn info_line(&self) -> String {
        if let Some(p) = &self.problem {
            return p.clone();
        }
        let space = format!("{} free of {}", human_size(self.free_bytes), human_size(self.total_bytes));
        match &self.read_only {
            Some(why) => format!("{space} · read-only: {why}"),
            None => space,
        }
    }
}

impl FileRow {
    /// The list's columns: name (a folder ends in /), size, date, attributes.
    pub fn columns(&self) -> [String; 4] {
        [
            if self.is_dir { format!("{}/", self.name) } else { self.name.clone() },
            if self.is_dir { String::new() } else { human_size(self.size) },
            self.date.clone(),
            self.attrs.clone(),
        ]
    }
}

/// The Files window's buttons: (label, widget id). Over the list: the
/// volumes' own; above it: what is done to the selection or the folder.
pub const VOLUME_BUTTONS: &[(&str, &str)] = &[("Open Image…", super::ids::cmd::FILES_OPEN_IMAGE), ("Close Image", super::ids::cmd::FILES_CLOSE_IMAGE), ("Refresh", super::ids::cmd::FILES_REFRESH)];
pub const FOLDER_BUTTONS: &[(&str, &str)] = &[
    ("Up", super::ids::cmd::FILES_UP),
    ("Open in Editor", super::ids::cmd::FILES_EDIT),
    ("Export…", super::ids::cmd::FILES_EXPORT),
    ("Import…", super::ids::cmd::FILES_IMPORT),
    ("Copy To…", super::ids::cmd::FILES_COPY),
    ("New Folder…", super::ids::cmd::FILES_NEW_FOLDER),
    ("Delete…", super::ids::cmd::FILES_DELETE),
];
/// The list's column titles.
pub const COLUMNS: [&str; 4] = ["Name", "Size", "Modified", "Permissions and owner"];
/// The hint under the list.
pub const HINT: &str = "Double-click a folder to open it, a text file to edit it. Drop files on the list to import them.";
/// The folder tree's name for the top folder.
pub const TOP_FOLDER: &str = "/ (top)";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_the_info_line_read_as_the_window_shows_them() {
        assert_eq!(human_size(12), "12 bytes");
        assert_eq!(human_size(3 * 1024 + 512), "3.5 KB");
        assert_eq!(human_size(3 << 20), "3.0 MB");
        let mut v = FilesView { free_bytes: 2048, total_bytes: 1 << 20, ..Default::default() };
        assert_eq!(v.info_line(), "2.0 KB free of 1.0 MB");
        v.read_only = Some("a machine is on".into());
        assert_eq!(v.info_line(), "2.0 KB free of 1.0 MB · read-only: a machine is on");
        v.problem = Some("No hard disk".into());
        assert_eq!(v.info_line(), "No hard disk");
        let r = FileRow { name: "bin".into(), is_dir: true, size: 0, date: "d".into(), attrs: "a".into(), text: false, system: false };
        assert_eq!(r.columns()[0], "bin/");
        assert_eq!(r.columns()[1], "");
    }
}
