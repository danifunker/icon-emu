//! The application: the one app controller, its windows, the frame timer,
//! and the loop of action -> effects -> refresh, as in the macOS app.
//!
//! The controller lives in a thread-local cell, borrowed only to apply an
//! action or tick and to refresh the views. Effects (modal dialogs) run with
//! no borrow held, so the frame timer keeps the machines running underneath.
//! Every control reports through [`post`]: its action runs from the message
//! loop, never inside the window procedure that reported it (which may be
//! running inside a borrow, or be about to be destroyed by the refresh).

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::time::Instant;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows::Win32::System::Threading::{
    GetCurrentProcess, ProcessPowerThrottling, SetProcessInformation, PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
    PROCESS_POWER_THROTTLING_STATE,
};
use windows::Win32::UI::Controls::{InitCommonControlsEx, ICC_BAR_CLASSES, ICC_LISTVIEW_CLASSES, ICC_STANDARD_CLASSES, ICC_TAB_CLASSES, ICC_TREEVIEW_CLASSES, INITCOMMONCONTROLSEX};
use windows::Win32::UI::WindowsAndMessaging::*;

use icon_gui_core::controller::app::{AppAction, AppController, SCREEN_H, SCREEN_W};
use icon_gui_core::controller::ids::{self, cmd};
use icon_gui_core::controller::keys::STRIP;
use icon_gui_core::controller::pacer::FramePacer;
use icon_gui_core::controller::script::{self, Step};
use icon_gui_core::controller::{Answer, ControlValue, Controller, Effect};

use crate::win::{self, Val};

pub struct Shell {
    pub app: AppController,
    pub main: crate::window::MainWindow,
    /// The controller agreed to quit (disks written): let the window close.
    may_quit: bool,
    files: Option<crate::files::FilesWindow>,
    editor: Option<crate::files::EditorWindow>,
    printer: Option<crate::printer::PrinterWindow>,
    props: Option<crate::panels::PropsWindow>,
    nvram: Option<crate::nvram::NvramWindow>,
    newnet: Option<crate::panels::NewNetworkWindow>,
    typing: Option<crate::panels::TypingWindow>,
    full: Option<crate::display::FullScreen>,
    frames: u64,
}

thread_local! {
    static SHELL: RefCell<Option<Shell>> = const { RefCell::new(None) };
    static QUEUE: RefCell<VecDeque<Box<dyn FnOnce()>>> = RefCell::default();
    /// Effects held back while a modal dialog is up.
    static HELD: RefCell<VecDeque<Effect>> = RefCell::default();
    /// Modal dialogs open (an effect's), during which the queue waits.
    static MODAL: Cell<u32> = const { Cell::new(0) };
    static MAIN: Cell<Option<HWND>> = const { Cell::new(None) };
    /// When the next frame is due.
    static PACER: RefCell<FramePacer> = RefCell::new(FramePacer::new());
    /// Test hook: the steps of `ICON_WIN32_SCRIPT` (`controller::script`).
    static SCRIPT: RefCell<script::Runner> = RefCell::default();
    static EXIT_CODE: Cell<i32> = const { Cell::new(0) };
}

/// The frame timer's id and period (it fires more often than frames are
/// due, and each firing runs the frames that are).
pub const TIMER_FRAME: usize = 1;
const TIMER_MS: u32 = 5;

pub fn main_hwnd() -> Option<HWND> {
    MAIN.with(|m| m.get())
}

/// Run `f` with the shell borrowed; `None` when it is busy or not built yet.
pub fn with<R>(f: impl FnOnce(&mut Shell) -> R) -> Option<R> {
    SHELL.with(|s| s.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

/// Do `f` from the message loop, after the current message.
pub fn post(f: impl FnOnce() + 'static) {
    QUEUE.with(|q| q.borrow_mut().push_back(Box::new(f)));
    if let Some(h) = main_hwnd() {
        unsafe {
            let _ = PostMessageW(Some(h), win::WM_APP_PUMP, WPARAM(0), LPARAM(0));
        }
    }
}

/// Run what was posted (not while a modal dialog of an effect is up: it
/// runs when that closes).
pub fn pump() {
    loop {
        if MODAL.with(|m| m.get()) > 0 || SHELL.with(|s| s.try_borrow_mut().is_err()) {
            return;
        }
        let Some(f) = QUEUE.with(|q| q.borrow_mut().pop_front()) else { return };
        f();
    }
}

/// A control reported (see `win::route`).
pub fn control(id: &str, val: Val) {
    let id = id.to_string();
    post(move || match val.control_value() {
        None => command(&id),
        Some(v) => value(&id, v),
    });
}

/// A value-carrying control changed.
pub fn value(id: &str, v: ControlValue) {
    if let Some(a) = with(|s| s.app.value_action(id, v)).flatten() {
        send(a);
    }
}

/// A button or menu item, by its widget id.
pub fn command(id: &str) {
    if id.starts_with("key.") {
        return strip(id);
    }
    match id {
        cmd::PASTE => return paste_clipboard(),
        ids::TYPING_GO => return type_go(),
        ids::EDITOR_SAVE => return editor_save(),
        ids::EDITOR_UNDERLINE => {
            with(|s| s.editor.as_ref().map(|e| e.underline()));
            return;
        }
        ids::toolbar::KEYS | ids::toolbar::DISKETTE | ids::toolbar::DISPLAY => {
            with(|s| s.main.drop_down(id));
            return;
        }
        crate::menu::ABOUT => return crate::effects::about(),
        crate::menu::EXIT => return request_quit(),
        crate::window::SIDEBAR => {
            with(|s| s.main.toggle_sidebar());
            return;
        }
        _ => {}
    }
    if let Some(a) = with(|s| s.app.action_for(id)).flatten() {
        send(a);
    }
}

/// A key-strip button or menu item: press and release the ICON key.
pub fn strip(id: &str) {
    if let Some(k) = STRIP.iter().find(|k| k.id == id) {
        send(AppAction::StripKey { code: k.code, down: true });
        send(AppAction::StripKey { code: k.code, down: false });
        with(|s| s.main.focus_screen());
    }
}

/// Whether a menu item is enabled (and why not), and whether it is checked.
pub fn state_of(id: &str) -> (icon_gui_core::controller::Enabled, bool) {
    with(|s| match s.app.action_for(id) {
        Some(a) => (s.app.enabled(&a), s.app.checked(id)),
        None => (icon_gui_core::controller::Enabled::Yes, s.app.checked(id)),
    })
    .unwrap_or((icon_gui_core::controller::Enabled::No("Busy".into()), false))
}

/// Apply an action, refresh, then carry out its effects.
pub fn send(action: AppAction) {
    let focus = matches!(action, AppAction::Select(_) | AppAction::Power(_));
    let fx = with(|s| {
        let fx = s.app.apply(action);
        refresh(s);
        if focus {
            s.main.focus_screen();
        }
        fx
    });
    run_effects(fx.unwrap_or_default());
}

/// An input event (keys, the trackball): applied at once; the views catch
/// up on the next frame.
pub fn send_input(action: AppAction) {
    // ICON_WIN32_KEYLOG: each key and button as it goes to the controller.
    if matches!(action, AppAction::KeyDown(_) | AppAction::KeyUp(_) | AppAction::MouseButton { .. } | AppAction::FocusLost) && std::env::var_os("ICON_WIN32_KEYLOG").is_some() {
        eprintln!("input: {action:?}");
    }
    let fx = with(|s| {
        // The modifiers held for this key or button go first.
        let mut fx = match action {
            AppAction::KeyDown(_) | AppAction::MouseButton { down: true, .. } => crate::display::flush_pending(&mut s.app),
            _ => Vec::new(),
        };
        fx.extend(s.app.apply(action));
        fx
    });
    run_effects(fx.unwrap_or_default());
}

/// Every view again (after a DPI change rebuilt nothing yet).
pub fn refresh_all() {
    with(refresh);
}

fn refresh(s: &mut Shell) {
    s.main.refresh(&s.app);
    sync_windows(s);
}

pub fn run_effects(fx: Vec<Effect>) {
    for e in fx {
        if MODAL.with(|m| m.get()) > 0 && !matches!(e, Effect::Toast(_) | Effect::CaptureMouse(_)) {
            HELD.with(|h| h.borrow_mut().push_back(e));
            continue;
        }
        if let Some(answer) = crate::effects::run(e) {
            send(answer);
        }
    }
}

/// A modal dialog of an effect opens or closes; when the last closes, what
/// waited runs.
pub fn modal(open: bool) {
    MODAL.with(|m| m.set(if open { m.get() + 1 } else { m.get().saturating_sub(1) }));
    if !open && MODAL.with(|m| m.get()) == 0 {
        let held: Vec<Effect> = HELD.with(|h| h.borrow_mut().drain(..).collect());
        run_effects(held);
        if let Some(h) = main_hwnd() {
            unsafe {
                let _ = PostMessageW(Some(h), win::WM_APP_PUMP, WPARAM(0), LPARAM(0));
            }
        }
    }
}

pub fn in_modal() -> bool {
    MODAL.with(|m| m.get()) > 0
}

pub fn toast(text: &str) {
    with(|s| s.main.toast(text));
}

/// Open, refresh or close each window to match the controller.
fn sync_windows(s: &mut Shell) {
    let main = s.main.hwnd;
    match (s.app.files().is_some(), s.files.is_some()) {
        (true, false) => s.files = Some(crate::files::FilesWindow::new(main, &s.app)),
        (true, true) => s.files.as_mut().unwrap().refresh(&s.app),
        (false, true) => s.files.take().unwrap().close(),
        (false, false) => {}
    }
    if s.editor.as_ref().is_some_and(|e| !e.shows(&s.app)) {
        s.editor.take().unwrap().close();
    }
    match (s.app.editor().is_some(), s.editor.is_some()) {
        (true, false) => s.editor = crate::files::EditorWindow::new(main, &s.app),
        (true, true) => s.editor.as_mut().unwrap().refresh(&s.app),
        _ => {}
    }
    match (s.app.printer().is_some(), s.printer.is_some()) {
        (true, false) => s.printer = Some(crate::printer::PrinterWindow::new(main, &s.app)),
        (true, true) => s.printer.as_mut().unwrap().refresh(&s.app),
        (false, true) => s.printer.take().unwrap().close(),
        (false, false) => {}
    }
    // Closed, or another machine's: a new window.
    let props_slot = s.app.properties().map(|p| p.slot);
    if s.props.as_ref().is_some_and(|w| props_slot != Some(w.slot)) {
        s.props.take().unwrap().close();
    }
    if let Some(slot) = props_slot {
        if s.props.is_none() {
            s.props = Some(crate::panels::PropsWindow::new(main, slot));
        }
        s.props.as_mut().unwrap().refresh(&s.app);
    }
    let nvram_slot = s.app.nvram().map(|v| v.slot);
    if s.nvram.as_ref().is_some_and(|w| nvram_slot != Some(w.slot)) {
        s.nvram.take().unwrap().close();
    }
    if let Some(slot) = nvram_slot {
        if s.nvram.is_none() {
            s.nvram = Some(crate::nvram::NvramWindow::new(main, slot));
        }
        s.nvram.as_mut().unwrap().refresh(&s.app);
    }
    match (s.app.new_network().is_some(), s.newnet.is_some()) {
        (true, false) => s.newnet = Some(crate::panels::NewNetworkWindow::new(main)),
        (false, true) => s.newnet.take().unwrap().close(),
        _ => {}
    }
    if let Some(w) = &mut s.newnet {
        w.refresh(&s.app);
    }
    match (s.app.typing().is_some(), s.typing.is_some()) {
        (true, false) => s.typing = Some(crate::panels::TypingWindow::new(main)),
        (false, true) => s.typing.take().unwrap().close(),
        _ => {}
    }
    if let Some(t) = &mut s.typing {
        t.refresh(&s.app);
    }
    match (s.app.full_screen(), s.full.is_some()) {
        (true, false) => s.full = Some(crate::display::FullScreen::new(main)),
        (false, true) => {
            s.full.take().unwrap().close();
            s.main.activate();
        }
        _ => {}
    }
}

/// The Type Text window's Type button: type its text.
fn type_go() {
    if let Some(text) = with(|s| s.typing.as_ref().map(|t| t.text())).flatten() {
        send(AppAction::TypeLines(text));
    }
}

/// The editor's Save: send its text.
fn editor_save() {
    if let Some(text) = with(|s| s.editor.as_ref().map(|e| e.text())).flatten() {
        send(AppAction::EditorSave(text));
    }
}

/// The editor's close box: the controller asks about unsaved changes.
pub fn editor_request_close() {
    if let Some(dirty) = with(|s| s.editor.as_ref().map(|e| e.dirty())).flatten() {
        send(AppAction::EditorRequestClose { dirty });
    }
}

/// Edit > Paste on the screen: type the clipboard into the ICON.
pub fn paste_clipboard() {
    if let Some(text) = crate::effects::clipboard_text() {
        send(AppAction::Paste(text));
    }
}

/// Which right-click menu.
pub enum ContextMenu {
    Machine(usize),
    Screen,
    Files,
    Network(String),
}

/// A right-click menu's model, built now.
pub fn context_menu(which: ContextMenu) -> Option<icon_gui_core::controller::properties::Menu> {
    with(|s| match which {
        ContextMenu::Machine(slot) => s.app.machine_menu(slot),
        ContextMenu::Screen => s.app.screen_menu(),
        ContextMenu::Files => s.app.files_menu(),
        ContextMenu::Network(id) => s.app.network_menu(&id),
    })
}

pub fn captured() -> bool {
    with(|s| s.app.captured().is_some()).unwrap_or(false)
}

pub fn full_screen() -> bool {
    with(|s| s.app.full_screen()).unwrap_or(false)
}

/// The main window's close box, Alt+F4 or File > Exit: the controller
/// writes the disks back, then says Quit.
pub fn request_quit() {
    if with(|s| s.may_quit).unwrap_or(true) {
        return quit_now();
    }
    send(AppAction::RequestQuit);
}

pub fn allow_quit() {
    with(|s| s.may_quit = true);
}

pub fn quit_now() {
    if let Some(h) = main_hwnd() {
        win::destroy(h);
    }
}

/// The system's appearance or settings changed.
pub fn settings_changed() {
    post(|| {
        win::theme_changed();
        with(|s| {
            s.main.restyle();
            s.main.refresh(&s.app);
        });
    });
}

// ---- The frame timer -------------------------------------------------------------

/// The frame timer fired: run the frames that are due, so the machines keep
/// real time however seldom the timer gets to fire
/// (`icon_gui_core::controller::pacer`), then draw once.
pub fn on_timer() {
    let frames = PACER.with(|p| p.borrow_mut().due(Instant::now()));
    if frames == 0 {
        return;
    }
    for _ in 0..frames {
        tick();
    }
    draw();
}

/// One frame: the script, the machines, the periodic work.
fn tick() {
    script_step();
    let fx = with(|s| {
        s.frames += 1;
        s.app.tick()
    });
    run_effects(fx.unwrap_or_default());
}

/// Draw the screen and the status bar, and keep the windows in step.
fn draw() {
    with(|s| {
        crate::display::sync_modifiers(&mut s.app);
        crate::display::keep_clip();
        let every = s.frames % 30 == 0;
        s.main.draw(&s.app, every);
        if let Some(f) = &mut s.full {
            f.draw(&s.app);
        }
        if let Some(p) = &mut s.printer {
            p.refresh(&s.app);
        }
        if let Some(t) = &mut s.typing {
            t.refresh(&s.app);
        }
        // What changes on its own: a shared network's status (who joined,
        // the link to the hub) and the networks found on the local network.
        if every {
            if let Some(p) = &mut s.props {
                p.refresh_idle(&s.app);
            }
            if let Some(w) = &mut s.newnet {
                w.refresh_idle(&s.app);
            }
        }
        // Full screen ends from the controller too (Ctrl+Alt, power off).
        if s.full.is_some() != s.app.full_screen() {
            sync_windows(s);
        }
    });
    win::tips_tick();
}

// ---- The test hook -------------------------------------------------------------

/// The scripted answer to a question, if the script queued one (`answer:`).
pub fn scripted_answer(effect: &Effect) -> Option<Answer> {
    SCRIPT.with(|s| s.borrow_mut().reply(effect))
}

/// One step per frame from `ICON_WIN32_SCRIPT`, in the mini-language every
/// shell shares (`icon_gui_core::controller::script`).
fn script_step() {
    let Some(step) = SCRIPT.with(|s| s.borrow_mut().due()) else { return };
    match step {
        // The runner deals with these itself.
        Step::Wait(_) | Step::Answer(_) => {}
        Step::Bad(why) => eprintln!("script: {why}"),
        Step::Dump(path) => {
            with(|s| {
                let rgba = s.app.screen(s.app.selected());
                if let Err(e) = std::fs::write(&path, script::ppm(&rgba, SCREEN_W, SCREEN_H)) {
                    eprintln!("script: {}: {e}", path.display());
                }
                eprintln!("script: {} · {} frames", s.app.status_line(), s.frames);
            });
        }
        Step::Shot { window, path } => {
            // After the views caught up with the last step.
            post(move || {
                let target = match &window {
                    Some(id) => win::window_by_id(id),
                    None => main_hwnd(),
                };
                match target {
                    Some(h) => {
                        if let Err(e) = crate::shot::save(h, &path) {
                            eprintln!("script: {}: {e}", path.display());
                        }
                    }
                    None => eprintln!("script: shot: no window {}", window.as_deref().unwrap_or("main")),
                }
            });
        }
        Step::Lines(text) => post(move || send(AppAction::TypeLines(text))),
        Step::Type(text) => post(move || send(AppAction::TypeText(text))),
        Step::Open(name) => post(move || send(AppAction::FilesOpen(name))),
        Step::Select(name) => post(move || send(AppAction::FilesSelect(Some(name)))),
        Step::Drop(path) => {
            // A host file dropped on the Files window's list.
            if !crate::files::simulate_drop(&path.to_string_lossy()) {
                eprintln!("script: drop: the Files window is not open");
            }
        }
        Step::Set { id, value: v } => post(move || value(&id, v)),
        Step::Menu(id) => post(move || {
            let which = match id.as_str() {
                "screen" => Some(ContextMenu::Screen),
                "files" => Some(ContextMenu::Files),
                _ => match (id.strip_prefix("machine."), id.strip_prefix("network.")) {
                    (Some(n), _) => n.parse().ok().map(ContextMenu::Machine),
                    (_, Some(n)) => Some(ContextMenu::Network(n.to_string())),
                    _ => None,
                },
            };
            match which.and_then(context_menu) {
                Some(m) => eprintln!("script: menu {id}: {m:?}"),
                None => eprintln!("script: menu: no menu for {id}"),
            }
        }),
        Step::Keys(keys) => post(move || {
            for k in &keys {
                send_input(AppAction::KeyDown(*k));
            }
            for k in keys.iter().rev() {
                send_input(AppAction::KeyUp(*k));
            }
        }),
        Step::Size(w, h) => {
            if let Some(hwnd) = main_hwnd() {
                unsafe {
                    let _ = SetWindowPos(hwnd, None, 0, 0, w, h, SWP_NOMOVE | SWP_NOZORDER);
                }
            }
        }
        Step::Quit => post(request_quit),
        Step::Widget(step) => {
            // What its control does. One the controller has no action for (a
            // window's own: the NVRAM tabs, a prompt's OK) is clicked where it is.
            post(move || {
                let known = step.starts_with("key.") || with(|s| s.app.action_for(&step).is_some()).unwrap_or(false);
                if known || !win::click_by_id(&step) {
                    command(&step);
                }
            });
        }
    }
}

// ---- Start and the message loop ---------------------------------------------------

/// Never let Windows slow the frame timer down while the app is in the
/// background or minimised (efficiency mode, timer coalescing): the ICONs
/// keep running, as the macOS app holds off App Nap.
fn no_throttling() {
    unsafe {
        // EXECUTION_SPEED | IGNORE_TIMER_RESOLUTION, both turned off.
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED | 0x4,
            StateMask: 0,
        };
        let _ = SetProcessInformation(
            GetCurrentProcess(),
            ProcessPowerThrottling,
            &state as *const _ as *const _,
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        );
    }
}

pub fn run() -> i32 {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES | ICC_LISTVIEW_CLASSES | ICC_TREEVIEW_CLASSES | ICC_BAR_CLASSES | ICC_TAB_CLASSES,
        };
        let _ = InitCommonControlsEx(&icc);
        timeBeginPeriod(1);
    }
    no_throttling();
    win::set_app_dark(win::theme().dark);
    win::register_classes();
    crate::window::register();
    crate::display::register();

    let (app, fx) = AppController::new();
    let main = crate::window::MainWindow::new(&app);
    MAIN.with(|m| m.set(Some(main.hwnd)));
    SHELL.with(|s| {
        *s.borrow_mut() = Some(Shell { app, main, may_quit: false, files: None, editor: None, printer: None, props: None, nvram: None, newnet: None, typing: None, full: None, frames: 0 })
    });
    SCRIPT.with(|s| *s.borrow_mut() = script::Runner::from_env("ICON_WIN32_SCRIPT"));
    with(|s| {
        s.main.show();
        refresh(s); // the first launch's wizard too
    });
    unsafe {
        SetTimer(main_hwnd(), TIMER_FRAME, TIMER_MS, None);
    }
    run_effects(fx);

    unsafe {
        let mut msg = MSG::default();
        loop {
            let r = GetMessageW(&mut msg, None, 0, 0);
            if r.0 <= 0 {
                break;
            }
            if pretranslate(&msg) {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        timeEndPeriod(1);
    }
    crate::display::capture(false);
    SHELL.with(|s| {
        if let Some(mut sh) = s.borrow_mut().take() {
            sh.app.shutdown();
        }
    });
    EXIT_CODE.with(|c| c.get())
}

/// Before a message is dispatched: the menu shortcuts, the keys of the
/// screen, and Tab, Enter and Esc in the other windows.
pub fn pretranslate(msg: &MSG) -> bool {
    if crate::menu::shortcut(msg) {
        return true;
    }
    if crate::display::owns_keyboard(msg.hwnd) {
        return false;
    }
    let top = win::top_of(msg.hwnd);
    if top.0.is_null() || Some(top) == main_hwnd() {
        return false;
    }
    let ours = win::frames().contains(&top);
    ours && unsafe { IsDialogMessageW(top, msg).as_bool() }
}
