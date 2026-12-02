//! The Files window (the disk browser) and the text editor: views of
//! `AppController::files()` and `editor()`, shown exactly while the
//! controller has them. Host files dropped on the list are imported.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Shell::{DefSubclassProc, DragAcceptFiles, DragFinish, DragQueryFileW, SetWindowSubclass, HDROP};
use windows::Win32::UI::WindowsAndMessaging::*;

use icon_gui_core::controller::app::{AppAction, AppController};
use icon_gui_core::controller::files::{FilesView, ACCENTS, NEWLINES, UNDERLINE_OFF, UNDERLINE_ON};
use icon_gui_core::controller::ids::{self, cmd};

use crate::app;
use crate::win::{self, wide, Kind, Tone, F};

fn human(bytes: u64) -> String {
    if bytes >= 1 << 20 {
        format!("{:.1} MB", bytes as f64 / 1048576.0)
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} bytes")
    }
}

struct Ui {
    hwnd: HWND,
    source: HWND,
    top_buttons: Vec<HWND>,
    action_buttons: Vec<HWND>,
    path: HWND,
    watcom_text: HWND,
    fix: HWND,
    /// The copy bar's controls (made while a copy is set up).
    copy: RefCell<Vec<HWND>>,
    tree: HWND,
    list: HWND,
    info: HWND,
    hint: HWND,
    syncing: Cell<bool>,
    /// The file list's names, by row; the tree's paths, by lParam.
    names: RefCell<Vec<String>>,
    paths: RefCell<Vec<String>>,
}

pub struct FilesWindow {
    ui: Rc<Ui>,
    /// Every button, for enabling from the controller.
    buttons: Vec<(String, HWND)>,
    shown: Option<FilesView>,
}

const TOP: [(&str, &str); 3] = [("Open Image…", cmd::FILES_OPEN_IMAGE), ("Close Image", cmd::FILES_CLOSE_IMAGE), ("Refresh", cmd::FILES_REFRESH)];
const ACTIONS: [(&str, &str); 7] = [
    ("Up", cmd::FILES_UP),
    ("Open in Editor", cmd::FILES_EDIT),
    ("Export…", cmd::FILES_EXPORT),
    ("Import…", cmd::FILES_IMPORT),
    ("Copy To…", cmd::FILES_COPY),
    ("New Folder…", cmd::FILES_NEW_FOLDER),
    ("Delete…", cmd::FILES_DELETE),
];

fn layout(ui: &Ui, w: i32, h: i32) {
    let d = win::dpi(ui.hwnd);
    let s = |v| win::sc(d, v);
    let bh = s(28);
    let pad = s(12);
    let mut y = pad;
    // The volume and the image buttons.
    win::place(ui.source, pad, y + s(1), s(320), s(300));
    let mut x = pad + s(330);
    for b in &ui.top_buttons {
        let bw = win::button_width(d, &win::get_text(*b));
        win::place(*b, x, y, bw, bh);
        x += bw + s(6);
    }
    y += bh + s(8);
    let mut x = pad;
    for b in &ui.action_buttons {
        let bw = win::button_width(d, &win::get_text(*b));
        win::place(*b, x, y, bw, bh);
        x += bw + s(6);
    }
    y += bh + s(8);
    win::place(ui.path, pad, y, w - 2 * pad, s(20));
    y += s(24);
    // The Watcom notice and its Fix button.
    if unsafe { IsWindowVisible(ui.fix).as_bool() } {
        let fw = s(60);
        let (_, th) = win::measure(d, F::Small, &win::get_text(ui.watcom_text), Some(w - 2 * pad - fw - s(10)));
        win::place(ui.watcom_text, pad, y, w - 2 * pad - fw - s(10), th);
        win::place(ui.fix, w - pad - fw, y, fw, bh);
        y += th.max(bh) + s(8);
    }
    // The copy bar, and why the copy cannot go there now (wrapping, under it).
    let copy = ui.copy.borrow();
    if !copy.is_empty() {
        let mut x = pad;
        for (i, c) in copy.iter().enumerate().take(6) {
            let text = win::get_text(*c);
            let cw = match i {
                0 => win::measure(d, F::Body, &text, None).0 + s(6),
                1 | 2 => s(220),
                3 => win::measure(d, F::Body, &text, None).0 + s(28),
                _ => win::button_width(d, &text),
            };
            let (yy, hh) = match i {
                0 => (y + s(5), s(20)),
                1 | 2 => (y + s(1), s(300)),
                3 => (y + s(4), s(20)),
                _ => (y, bh),
            };
            win::place(*c, x, yy, cw, hh);
            x += cw + s(8);
        }
        y += bh + s(6);
        if let Some(why) = copy.get(6) {
            let (_, th) = win::measure(d, F::Small, &win::get_text(*why), Some(w - 2 * pad));
            win::place(*why, pad, y, w - 2 * pad, th);
            y += th + s(6);
        }
        y += s(2);
    }
    drop(copy);
    let bottom = h - pad - s(18) * 2 - s(6);
    let tree_w = s(240);
    win::place(ui.tree, pad, y, tree_w, bottom - y);
    win::place(ui.list, pad + tree_w + s(8), y, w - 2 * pad - tree_w - s(8), bottom - y);
    win::place(ui.info, pad, bottom + s(6), w - 2 * pad, s(18));
    win::place(ui.hint, pad, bottom + s(6) + s(18), w - 2 * pad, s(18));
}

impl FilesWindow {
    pub fn new(main: HWND, app: &AppController) -> Self {
        let cell: Rc<RefCell<Option<Rc<Ui>>>> = Rc::default();
        let (c1, c2) = (cell.clone(), cell.clone());
        let handlers = win::Handlers {
            size: Some(Box::new(move |_, w, h| {
                if let Some(ui) = c1.borrow().as_ref() {
                    layout(ui, w, h);
                }
            })),
            close: Some(Box::new(|| app::post(|| app::send(AppAction::CloseFiles)))),
            msg: Some(Box::new(move |_, msg, _wp, lp| {
                if msg != WM_NOTIFY {
                    return None;
                }
                let ui = c2.borrow().clone()?;
                notify(&ui, lp)
            })),
            ..Default::default()
        };
        let hwnd = win::top_panel(Some(main), "Files", ids::FILES_WINDOW, 1100, 660, handlers);
        let source = win::control(hwnd, Kind::Combo, "", ids::FILES_SOURCE);
        let top_buttons: Vec<HWND> = TOP.iter().map(|(t, id)| win::control(hwnd, Kind::Button, t, id)).collect();
        let action_buttons: Vec<HWND> = ACTIONS.iter().map(|(t, id)| win::control(hwnd, Kind::Button, t, id)).collect();
        let path = win::control(hwnd, Kind::Label(Tone::Text), "/", "files.path");
        win::set_font(path, F::Mono);
        let watcom_text = win::control(hwnd, Kind::Label(Tone::Warn), "", "files.watcom");
        win::set_font(watcom_text, F::Small);
        let fix = win::control(hwnd, Kind::Button, "Fix", cmd::FILES_FIX_WATCOM);
        win::show(watcom_text, false);
        win::show(fix, false);
        let tree = win::control(hwnd, Kind::Tree, "Folders", ids::FILES_TREE);
        let list = win::control(hwnd, Kind::List, "Files", ids::FILES_TABLE);
        for (i, (title, width)) in [("Name", 240), ("Size", 90), ("Modified", 150), ("Permissions and owner", 220)].iter().enumerate() {
            let mut t = wide(title);
            let col = LVCOLUMNW {
                mask: LVCF_TEXT | LVCF_WIDTH | LVCF_FMT,
                fmt: if i == 1 { LVCFMT_RIGHT } else { LVCFMT_LEFT },
                cx: win::px(hwnd, *width),
                pszText: windows::core::PWSTR(t.as_mut_ptr()),
                ..Default::default()
            };
            win::send(list, LVM_INSERTCOLUMNW, i, &col as *const _ as isize);
        }
        // Host files dropped on the list are imported into the open folder.
        unsafe {
            DragAcceptFiles(list, true);
            let _ = SetWindowSubclass(list, Some(drop_proc), 7, 0);
        }
        let info = win::control(hwnd, Kind::Label(Tone::Dim), "", "files.info");
        win::set_font(info, F::Small);
        let hint = win::control(hwnd, Kind::Label(Tone::Dim), "Double-click a folder to open it, a text file to edit it. Drop files from Explorer on the list to import them.", "");
        win::set_font(hint, F::Small);
        let ui = Rc::new(Ui {
            hwnd,
            source,
            top_buttons: top_buttons.clone(),
            action_buttons: action_buttons.clone(),
            path,
            watcom_text,
            fix,
            copy: RefCell::default(),
            tree,
            list,
            info,
            hint,
            syncing: Cell::new(false),
            names: RefCell::default(),
            paths: RefCell::default(),
        });
        *cell.borrow_mut() = Some(ui.clone());
        let mut buttons: Vec<(String, HWND)> = TOP.iter().map(|(_, id)| id.to_string()).zip(top_buttons).collect();
        buttons.extend(ACTIONS.iter().map(|(_, id)| id.to_string()).zip(action_buttons));
        buttons.push((cmd::FILES_FIX_WATCOM.to_string(), fix));
        let mut w = Self { ui, buttons, shown: None };
        w.refresh(app);
        w
    }

    pub fn close(self) {
        win::destroy(self.ui.hwnd);
    }

    pub fn refresh(&mut self, app: &AppController) {
        let Some(view) = app.files() else { return };
        for (id, b) in &self.buttons {
            if let Some(a) = app.action_for(id) {
                win::set_enabled(*b, &app.enabled(&a), None);
            }
        }
        if self.shown.as_ref() == Some(view) {
            return;
        }
        let ui = self.ui.clone();
        ui.syncing.set(true);
        let old = self.shown.take();
        win::set_combo(ui.source, &view.sources, (!view.sources.is_empty()).then_some(view.source));
        win::set_text(ui.path, &view.path);
        // The tree.
        if old.as_ref().is_none_or(|o| o.tree != view.tree) {
            fill_tree(&ui, view);
        }
        // The Watcom notice.
        let watcom = view.watcom.is_some();
        win::set_text(ui.watcom_text, view.watcom.as_deref().unwrap_or(""));
        win::show(ui.watcom_text, watcom);
        win::show(ui.fix, watcom);
        // The copy bar.
        if old.as_ref().is_none_or(|o| o.copy != view.copy || o.sources != view.sources) {
            build_copy_bar(&ui, app, view);
        }
        // The list.
        if old.as_ref().is_none_or(|o| o.entries != view.entries || o.path != view.path || o.source != view.source) {
            win::send(ui.list, WM_SETREDRAW, 0, 0);
            win::send(ui.list, LVM_DELETEALLITEMS, 0, 0);
            for (i, e) in view.entries.iter().enumerate() {
                let cols = [
                    if e.is_dir { format!("{}/", e.name) } else { e.name.clone() },
                    if e.is_dir { String::new() } else { human(e.size) },
                    e.date.clone(),
                    e.attrs.clone(),
                ];
                for (c, text) in cols.iter().enumerate() {
                    let mut t = wide(text);
                    let item = LVITEMW { mask: LVIF_TEXT, iItem: i as i32, iSubItem: c as i32, pszText: windows::core::PWSTR(t.as_mut_ptr()), ..Default::default() };
                    if c == 0 {
                        win::send(ui.list, LVM_INSERTITEMW, 0, &item as *const _ as isize);
                    } else {
                        win::send(ui.list, LVM_SETITEMTEXTW, i, &item as *const _ as isize);
                    }
                }
            }
            *ui.names.borrow_mut() = view.entries.iter().map(|e| e.name.clone()).collect();
            win::send(ui.list, WM_SETREDRAW, 1, 0);
        }
        let want = view.selected.as_ref().and_then(|n| view.entries.iter().position(|e| &e.name == n));
        let current = win::send(ui.list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize);
        if want.map(|w| w as isize).unwrap_or(-1) != current {
            let clear = LVITEMW { stateMask: LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0), state: LIST_VIEW_ITEM_STATE_FLAGS(0), ..Default::default() };
            win::send(ui.list, LVM_SETITEMSTATE, usize::MAX, &clear as *const _ as isize);
            if let Some(i) = want {
                let set = LVITEMW { stateMask: LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0), state: LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0), ..Default::default() };
                win::send(ui.list, LVM_SETITEMSTATE, i, &set as *const _ as isize);
                win::send(ui.list, LVM_ENSUREVISIBLE, i, 0);
            }
        }
        let info = match (&view.problem, &view.read_only) {
            (Some(p), _) => p.clone(),
            (None, ro) => {
                let space = format!("{} free of {}", human(view.free_bytes), human(view.total_bytes));
                match ro {
                    Some(why) => format!("{space} · read-only: {why}"),
                    None => space,
                }
            }
        };
        win::set_text(ui.info, &info);
        ui.syncing.set(false);
        let (w, h) = win::client_size(ui.hwnd);
        layout(&ui, w, h);
        self.shown = Some(view.clone());
    }
}

/// The folder tree from the controller's flat list (depth-first, as far as
/// it is expanded): click a folder to open it, its button to fold it.
fn fill_tree(ui: &Ui, view: &FilesView) {
    win::send(ui.tree, WM_SETREDRAW, 0, 0);
    win::send(ui.tree, TVM_DELETEITEM, 0, TVI_ROOT.0);
    let mut parents: Vec<HTREEITEM> = Vec::new();
    let mut expand = Vec::new();
    let mut current = None;
    for (i, t) in view.tree.iter().enumerate() {
        parents.truncate(t.depth);
        let parent = parents.last().copied().unwrap_or(TVI_ROOT);
        let name = if t.path == "/" { "/ (top)".to_string() } else { t.name.clone() };
        let mut w = wide(&name);
        let ins = TVINSERTSTRUCTW {
            hParent: parent,
            hInsertAfter: TVI_LAST,
            Anonymous: TVINSERTSTRUCTW_0 {
                item: TVITEMW {
                    mask: TVIF_TEXT | TVIF_PARAM | TVIF_CHILDREN,
                    pszText: windows::core::PWSTR(w.as_mut_ptr()),
                    lParam: LPARAM(i as isize),
                    cChildren: TVITEMEXW_CHILDREN(t.has_children as i32),
                    ..Default::default()
                },
            },
        };
        let h = HTREEITEM(win::send(ui.tree, TVM_INSERTITEMW, 0, &ins as *const _ as isize));
        parents.push(h);
        if t.expanded {
            expand.push(h);
        }
        if t.current {
            current = Some(h);
        }
    }
    *ui.paths.borrow_mut() = view.tree.iter().map(|t| t.path.clone()).collect();
    for h in expand {
        win::send(ui.tree, TVM_EXPAND, TVE_EXPAND.0 as usize, h.0);
    }
    if let Some(h) = current {
        win::send(ui.tree, TVM_SELECTITEM, TVGN_CARET as usize, h.0);
        win::send(ui.tree, TVM_ENSUREVISIBLE, 0, h.0);
    }
    win::send(ui.tree, WM_SETREDRAW, 1, 0);
}

fn build_copy_bar(ui: &Ui, app: &AppController, view: &FilesView) {
    for c in ui.copy.borrow_mut().drain(..) {
        win::destroy(c);
    }
    let Some(c) = &view.copy else { return };
    let h = ui.hwnd;
    let mut v = Vec::new();
    v.push(win::control(h, Kind::Label(Tone::Text), &format!("Copy {} to", c.what), ""));
    let dest = win::control(h, Kind::Combo, "", ids::COPY_DEST);
    win::set_combo(dest, &view.sources, Some(c.dest));
    v.push(dest);
    let dir = win::control(h, Kind::Combo, "", ids::COPY_DIR);
    win::set_combo(dir, &c.dirs, c.dirs.iter().position(|d| *d == c.dest_dir));
    v.push(dir);
    let replace = win::control(h, Kind::Check, "Replace", cmd::COPY_REPLACE);
    win::set_check(replace, c.replace);
    v.push(replace);
    let go = win::control(h, Kind::Button, "Copy", cmd::COPY_GO);
    win::set_enabled(go, &app.enabled(&AppAction::CopyGo), None);
    v.push(go);
    v.push(win::control(h, Kind::Button, "Cancel", cmd::COPY_CANCEL));
    if let Some(why) = &c.blocked {
        let l = win::control(h, Kind::Label(Tone::Warn), why, "copy.blocked");
        win::set_font(l, F::Small);
        v.push(l);
    }
    *ui.copy.borrow_mut() = v;
}

fn list_row_at_cursor(ui: &Ui) -> Option<(usize, POINT)> {
    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    let screen = pt;
    let mut cp = pt;
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::ScreenToClient(ui.list, &mut cp);
    }
    let mut hit = LVHITTESTINFO { pt: cp, ..Default::default() };
    let i = win::send(ui.list, LVM_HITTEST, 0, &mut hit as *mut _ as isize);
    Some(((i >= 0).then_some(i as usize)?, screen))
}

/// The list's and the tree's notifications.
fn notify(ui: &Rc<Ui>, lp: LPARAM) -> Option<LRESULT> {
    let nm = unsafe { &*(lp.0 as *const NMHDR) };
    if nm.hwndFrom == ui.list {
        match nm.code {
            LVN_ITEMCHANGED => {
                if ui.syncing.get() {
                    return Some(LRESULT(0));
                }
                let n = unsafe { &*(lp.0 as *const NMLISTVIEW) };
                if n.uChanged.0 & LVIF_STATE.0 != 0 && (n.uNewState ^ n.uOldState) & LVIS_SELECTED.0 != 0 {
                    let sel = win::send(ui.list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize);
                    let name = (sel >= 0).then(|| ui.names.borrow().get(sel as usize).cloned()).flatten();
                    app::post(move || {
                        // Only a real change (not the refresh's own).
                        let same = app::with(|s| s.app.files().map(|f| f.selected.clone()) == Some(name.clone())).unwrap_or(true);
                        if !same {
                            app::send(AppAction::FilesSelect(name));
                        }
                    });
                }
                Some(LRESULT(0))
            }
            NM_DBLCLK => {
                if let Some((row, _)) = list_row_at_cursor(ui) {
                    if let Some(name) = ui.names.borrow().get(row).cloned() {
                        app::post(move || app::send(AppAction::FilesOpen(name)));
                    }
                }
                Some(LRESULT(0))
            }
            NM_RCLICK => {
                let hit = list_row_at_cursor(ui);
                let mut pt = POINT::default();
                unsafe {
                    let _ = GetCursorPos(&mut pt);
                }
                let name = hit.and_then(|(r, _)| ui.names.borrow().get(r).cloned());
                let owner = ui.hwnd;
                app::post(move || {
                    // Select the row clicked first, then the controller's menu.
                    if let Some(n) = name {
                        app::send(AppAction::FilesSelect(Some(n)));
                    }
                    if let Some(model) = app::context_menu(app::ContextMenu::Files) {
                        crate::menu::popup(&model, pt, owner);
                    }
                });
                Some(LRESULT(1))
            }
            NM_CUSTOMDRAW => {
                // The header's text in the theme's colour (dark mode).
                None
            }
            _ => None,
        }
    } else if nm.hwndFrom == ui.tree {
        let row_path = |lparam: isize| ui.paths.borrow().get(lparam as usize).cloned();
        match nm.code {
            TVN_SELCHANGEDW => {
                let n = unsafe { &*(lp.0 as *const NMTREEVIEWW) };
                if !ui.syncing.get() && (n.action == TVC_BYMOUSE || n.action == TVC_BYKEYBOARD) {
                    if let Some(p) = row_path(n.itemNew.lParam.0) {
                        app::post(move || app::send(AppAction::FilesGo(p)));
                    }
                }
                Some(LRESULT(0))
            }
            TVN_ITEMEXPANDINGW => {
                if ui.syncing.get() {
                    return Some(LRESULT(0));
                }
                let n = unsafe { &*(lp.0 as *const NMTREEVIEWW) };
                if let Some(p) = row_path(n.itemNew.lParam.0) {
                    app::post(move || app::send(AppAction::FilesToggleFolder(p)));
                }
                Some(LRESULT(1))
            }
            _ => None,
        }
    } else {
        None
    }
}

/// The test hook's `drop:PATH`: the Files window's list gets the
/// WM_DROPFILES that dropping `path` from Explorer sends.
pub fn simulate_drop(path: &str) -> bool {
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT};
    let Some(top) = win::window_by_id(ids::FILES_WINDOW) else { return false };
    let Some(list) = win::find(top, ids::FILES_TABLE) else { return false };
    // DROPFILES: pFiles, pt, fNC, fWide; then the names, wide, double-null.
    let names: Vec<u16> = path.encode_utf16().chain([0, 0]).collect();
    let header = 20usize;
    unsafe {
        let Ok(h) = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, header + names.len() * 2) else { return false };
        let p = GlobalLock(h) as *mut u8;
        if p.is_null() {
            return false;
        }
        *(p as *mut u32) = header as u32;
        *(p.add(16) as *mut u32) = 1;
        std::ptr::copy_nonoverlapping(names.as_ptr() as *const u8, p.add(header), names.len() * 2);
        let _ = GlobalUnlock(h);
        let _ = PostMessageW(Some(list), WM_DROPFILES, WPARAM(h.0 as usize), LPARAM(0));
    }
    true
}

/// Files dropped on the list from Explorer: imported into the open folder.
unsafe extern "system" fn drop_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    if msg == WM_DROPFILES {
        let drop = HDROP(wp.0 as *mut _);
        let n = DragQueryFileW(drop, u32::MAX, None);
        let mut paths = Vec::new();
        for i in 0..n {
            let len = DragQueryFileW(drop, i, None) as usize;
            let mut buf = vec![0u16; len + 1];
            DragQueryFileW(drop, i, Some(&mut buf));
            let p = std::path::PathBuf::from(String::from_utf16_lossy(&buf[..len]));
            if p.is_file() {
                paths.push(p);
            }
        }
        DragFinish(drop);
        if !paths.is_empty() {
            app::post(move || app::send(AppAction::FilesImportPaths(paths)));
        }
        return LRESULT(0);
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

// ---- The editor ------------------------------------------------------------------------

pub struct EditorWindow {
    hwnd: HWND,
    text: HWND,
    save: HWND,
    note: HWND,
    newline: HWND,
    accents: HWND,
    title: String,
    /// The text as the controller last gave it (saved).
    clean: RefCell<String>,
}

thread_local! {
    /// Set while the editor's text is replaced by the program, not typed.
    static SETTING: Cell<bool> = const { Cell::new(false) };
}

impl EditorWindow {
    pub fn new(main: HWND, app: &AppController) -> Option<Self> {
        let doc = app.editor()?;
        let cell: Rc<RefCell<Vec<HWND>>> = Rc::default();
        let c1 = cell.clone();
        let handlers = win::Handlers {
            size: Some(Box::new(move |hwnd, w, h| {
                let v = c1.borrow();
                if v.len() < 6 {
                    return;
                }
                let s = |d| win::px(hwnd, d);
                let d = win::dpi(hwnd);
                let note_h = win::measure(d, F::Small, &win::get_text(v[5]), Some(w - s(24))).1.max(s(16));
                let by = h - s(12) - note_h - s(6) - s(28);
                win::place(v[0], s(12), s(12), w - s(24), by - s(20));
                let mut x = s(12);
                let save_w = win::button_width(d, "Save to Disk");
                win::place(v[1], x, by, save_w, s(28));
                x += save_w + s(8);
                win::place(v[2], x, by + s(1), s(200), s(200));
                x += s(208);
                win::place(v[3], x, by + s(1), s(250), s(200));
                x += s(258);
                win::place(v[4], x, by, win::button_width(d, "Underline"), s(28));
                win::place(v[5], s(12), by + s(34), w - s(24), note_h);
            })),
            close: Some(Box::new(|| app::post(app::editor_request_close))),
            ..Default::default()
        };
        let hwnd = win::top_panel(Some(main), &doc.title, ids::EDITOR_WINDOW, 760, 580, handlers);
        let text = win::control(hwnd, Kind::Text, "", "editor.text");
        SETTING.with(|s| s.set(true));
        win::set_text(text, &win::to_edit(&doc.text));
        SETTING.with(|s| s.set(false));
        let save = win::control(hwnd, Kind::Button, "Save to Disk", ids::EDITOR_SAVE);
        win::tip(save, "Save the text to the disk (Ctrl+S)");
        let newline = win::control(hwnd, Kind::Combo, "", ids::EDITOR_NEWLINE);
        win::set_combo(newline, &NEWLINES.iter().map(|(_, l)| l.to_string()).collect::<Vec<_>>(), Some(doc.newline));
        let accents = win::control(hwnd, Kind::Combo, "", ids::EDITOR_ACCENTS);
        win::set_combo(accents, &ACCENTS.iter().map(|(_, l)| l.to_string()).collect::<Vec<_>>(), Some(doc.accents));
        let underline = win::control(hwnd, Kind::Button, "Underline", ids::EDITOR_UNDERLINE);
        win::tip(underline, "Mark the selection as underlined (the ICON's underline codes, shown as ⟦ ⟧)");
        let note = win::control(hwnd, Kind::Label(Tone::Dim), "", "editor.note");
        win::set_font(note, F::Small);
        *cell.borrow_mut() = vec![text, save, newline, accents, underline, note];
        unsafe {
            let _ = SetWindowSubclass(text, Some(editor_keys), 9, 0);
        }
        let mut w = Self { hwnd, text, save, note, newline, accents, title: doc.title.clone(), clean: RefCell::new(doc.text.clone()) };
        w.refresh(app);
        let (cw, ch) = win::client_size(hwnd);
        win::send(hwnd, WM_SIZE, 0, ((ch as isize) << 16) | (cw as isize & 0xffff));
        win::focus(text);
        Some(w)
    }

    /// Same file still open?
    pub fn shows(&self, app: &AppController) -> bool {
        app.editor().is_some_and(|d| d.title == self.title)
    }

    pub fn refresh(&mut self, app: &AppController) {
        let Some(doc) = app.editor() else { return };
        let save = app.enabled(&AppAction::EditorSave(String::new()));
        win::set_enabled(self.save, &save, Some("Save the text to the disk (Ctrl+S)"));
        win::send(self.text, 0x00CF /* EM_SETREADONLY */, doc.read_only.is_some() as usize, 0);
        win::set_combo(self.newline, &NEWLINES.iter().map(|(_, l)| l.to_string()).collect::<Vec<_>>(), Some(doc.newline));
        win::set_combo(self.accents, &ACCENTS.iter().map(|(_, l)| l.to_string()).collect::<Vec<_>>(), Some(doc.accents));
        let note = match &doc.read_only {
            Some(why) => format!("{} · read-only: {why}", doc.note),
            None => doc.note.clone(),
        };
        win::set_text(self.note, &note);
        crate::win::set_tone(self.note, if doc.warn { Tone::Warn } else { Tone::Dim });
        *self.clean.borrow_mut() = doc.text.clone();
    }

    /// Unsaved changes in the text.
    pub fn dirty(&self) -> bool {
        self.text() != *self.clean.borrow()
    }

    /// Wrap the selection in the underline marks.
    pub fn underline(&self) {
        // ES_READONLY: the controller said the file cannot be saved.
        if win::get_long(self.text, GWL_STYLE) as u32 & 0x0800 != 0 {
            return;
        }
        let mut start = 0u32;
        let mut end = 0u32;
        win::send(self.text, 0x00B0 /* EM_GETSEL */, &mut start as *mut u32 as usize, &mut end as *mut u32 as isize);
        let all: Vec<u16> = win::get_text(self.text).encode_utf16().collect();
        let (a, b) = (start.min(all.len() as u32) as usize, end.min(all.len() as u32) as usize);
        let inner = String::from_utf16_lossy(&all[a..b]);
        let marked = format!("{UNDERLINE_ON}{inner}{UNDERLINE_OFF}");
        let w = wide(&marked);
        win::send(self.text, 0x00C2 /* EM_REPLACESEL */, 1, w.as_ptr() as isize);
        win::focus(self.text);
    }

    pub fn text(&self) -> String {
        win::from_edit(&win::get_text(self.text))
    }

    pub fn close(self) {
        win::destroy(self.hwnd);
    }
}

/// Ctrl+S in the editor saves.
unsafe extern "system" fn editor_keys(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL};
    if msg == WM_KEYDOWN && wp.0 == b'S' as usize && GetKeyState(VK_CONTROL.0 as i32) < 0 {
        app::post(|| app::command(ids::EDITOR_SAVE));
        return LRESULT(0);
    }
    if msg == WM_CHAR && wp.0 == 0x13 {
        return LRESULT(0);
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}
