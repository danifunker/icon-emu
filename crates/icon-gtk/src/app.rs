//! The application: `AdwApplication`, its one app controller, its windows,
//! the frame timer, and the loop of action -> effects -> refresh, as in the
//! macOS and Windows apps.
//!
//! The controller lives in a thread-local cell, borrowed only to apply an
//! action or tick and to refresh the views. Effects (dialogs) run with no
//! borrow held, and GTK's dialogs are asynchronous: a question's answer
//! comes back later as another action. Every control reports through
//! [`later`] when GTK may call it from inside a refresh, so its action runs
//! from the main loop, never inside the borrow.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::glib;
use gtk4 as gtk;
use libadwaita as adw;

use icon_gui_core::controller::app::{AppAction, AppController, SCREEN_H, SCREEN_W};
use icon_gui_core::controller::chrome::app_menu;
use icon_gui_core::controller::ids::{self, cmd};
use icon_gui_core::controller::keys::{Key, ModifierGate, STRIP};
use icon_gui_core::controller::pacer::FramePacer;
use icon_gui_core::controller::script::{self, Step};
use icon_gui_core::controller::{Answer, ControlValue, Controller, Effect};

/// The application id: GApplication's uniqueness hangs off it, and it is the
/// Wayland app id the desktop file's StartupWMClass names.
pub const APP_ID: &str = "io.github.danifunker.icon-emu";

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
    /// Host modifiers on their way to the ICON (`keys::ModifierGate`).
    gate: ModifierGate,
    frames: u64,
}

thread_local! {
    static SHELL: RefCell<Option<Shell>> = const { RefCell::new(None) };
    static APP: RefCell<Option<adw::Application>> = const { RefCell::new(None) };
    /// The shell has been built (a second launch only presents the window).
    static STARTED: Cell<bool> = const { Cell::new(false) };
    /// When the next frame is due.
    static PACER: RefCell<FramePacer> = RefCell::new(FramePacer::new());
    /// Test hook: the steps of `ICON_GTK_SCRIPT` (`controller::script`).
    static SCRIPT: RefCell<script::Runner> = RefCell::default();
}


/// Run `f` with the shell borrowed; `None` when it is busy or not built yet.
pub fn with<R>(f: impl FnOnce(&mut Shell) -> R) -> Option<R> {
    SHELL.with(|s| s.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

/// The shell is borrowed: a control reporting now was changed by a refresh,
/// not by the user.
pub fn busy() -> bool {
    SHELL.with(|s| s.try_borrow_mut().is_err())
}

/// Do `f` from the main loop, once the handler on the stack has returned.
/// At the frame timer's priority (input's too), not below it as an idle
/// callback would be: under load (slow software rendering) frames and
/// redraws fill the loop, and a click must still take effect.
pub fn later(f: impl FnOnce() + 'static) {
    let mut f = Some(f);
    glib::idle_add_local_full(glib::Priority::DEFAULT, move || {
        if let Some(f) = f.take() {
            f();
        }
        glib::ControlFlow::Break
    });
}

pub fn application() -> Option<adw::Application> {
    APP.with(|a| a.borrow().clone())
}

/// The window dialogs belong to: the one in front if it is ours, else the main one.
pub fn window() -> Option<gtk::Window> {
    let app = application()?;
    app.active_window().or_else(|| with(|s| s.main.window.clone().upcast()))
}

pub fn main_window() -> Option<gtk::Window> {
    with(|s| s.main.window.clone().upcast()).or_else(|| crate::window::registered(ids::WINDOW).and_then(|w| w.downcast().ok()))
}

// ---- Actions in --------------------------------------------------------------------

/// A button or menu item, by its widget id.
pub fn command(id: &str) {
    if busy() {
        let id = id.to_string();
        return later(move || command(&id));
    }
    if id.starts_with("key.") {
        return strip(id);
    }
    match id {
        cmd::PASTE => return paste(),
        ids::TYPING_GO => return type_go(),
        ids::EDITOR_SAVE => return editor_save(),
        ids::EDITOR_UNDERLINE => {
            with(|s| s.editor.as_ref().map(|e| e.underline()));
            return;
        }
        app_menu::ABOUT => return crate::effects::about(),
        app_menu::QUIT => return request_quit(),
        app_menu::CLOSE_WINDOW => return close_front_window(),
        app_menu::SIDEBAR => {
            with(|s| s.main.toggle_sidebar());
            return;
        }
        app_menu::CUT | app_menu::COPY | app_menu::SELECT_ALL => return crate::menu::edit(id),
        _ => {}
    }
    match with(|s| s.app.action_for(id)).flatten() {
        Some(a) => send(a),
        None => eprintln!("icon-gtk: nothing does {id}"),
    }
}

/// A menu shortcut or menu item: as `command`, and if the screen had the
/// keyboard, the keys held for the shortcut stay away from the ICON.
pub fn menu_command(id: &str) {
    if crate::display::screen_focused() {
        let fx = with(|s| s.gate.shortcut_taken()).unwrap_or_default();
        for a in fx {
            send_input(a);
        }
    }
    command(id);
}

/// A value-carrying control changed.
pub fn value(id: &str, v: ControlValue) {
    if busy() {
        let id = id.to_string();
        return later(move || value(&id, v));
    }
    if let Some(a) = with(|s| s.app.value_action(id, v)).flatten() {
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

/// Apply an action, refresh, then carry out its effects.
pub fn send(action: AppAction) {
    let focus = matches!(action, AppAction::Select(_) | AppAction::Power(_));
    let a = action.clone();
    let fx = with(|s| {
        let fx = s.app.apply(action);
        refresh(s);
        if focus {
            s.main.focus_screen();
        }
        fx
    });
    match fx {
        Some(fx) => run_effects(fx),
        None => later(move || send(a)),
    }
}

/// An input event (keys, the trackball): applied at once; the views catch
/// up on the next frame.
pub fn send_input(action: AppAction) {
    if std::env::var_os("ICON_GTK_KEYLOG").is_some() && matches!(action, AppAction::KeyDown(_) | AppAction::KeyUp(_) | AppAction::MouseButton { .. } | AppAction::FocusLost) {
        eprintln!("input: {action:?}");
    }
    let a = action.clone();
    match with(|s| s.app.apply(action)) {
        Some(fx) => run_effects(fx),
        None => later(move || send_input(a)),
    }
}

/// A host key went down or up over a screen (auto-repeats already dropped).
pub fn key(k: Key, down: bool) {
    let acts = with(|s| {
        let (captured, full) = (s.app.captured().is_some(), s.app.full_screen());
        if down {
            s.gate.down(k, captured, full)
        } else {
            s.gate.up(k)
        }
    });
    match acts {
        Some(acts) => acts.into_iter().for_each(send_input),
        None => later(move || key(k, down)),
    }
}

/// A mouse button over a screen while captured: the ICON's ACTION keys.
pub fn button(right: bool, down: bool) {
    let mut acts = if down { with(|s| s.gate.button()).unwrap_or_default() } else { Vec::new() };
    acts.push(AppAction::MouseButton { right, down });
    acts.into_iter().for_each(send_input);
}

/// The trackball moved (exclusive mode).
pub fn mouse_moved(dx: f64, dy: f64) {
    send_input(AppAction::MouseMoved { dx, dy });
}

/// The screen lost the keyboard.
pub fn screen_focus_lost() {
    let acts = with(|s| s.gate.focus_lost()).unwrap_or_else(|| vec![AppAction::FocusLost]);
    acts.into_iter().for_each(send_input);
}

/// Whether one of the app's windows is in front.
fn app_active() -> bool {
    application().is_some_and(|a| a.windows().iter().any(|w| w.is_active()))
}

/// A window of ours went inactive. If none of ours is active (the app is no
/// longer in front, not just another of its windows), every key is let go
/// at once, and exclusive mode after a moment. Not while the desktop asks
/// whether the app may have its shortcuts (GNOME, the first time): that
/// prompt takes the focus for as long as the user takes to answer, and
/// answering it must not cost the capture that asked.
pub fn window_inactive() {
    later(|| {
        if app_active() {
            return;
        }
        screen_focus_lost();
        fn check() {
            if app_active() {
                return;
            }
            if crate::display::asking_for_shortcuts() {
                glib::timeout_add_local_once(Duration::from_millis(500), check);
                return;
            }
            lost_app();
        }
        glib::timeout_add_local_once(Duration::from_secs(3), check);
    });
}

/// A window of ours is in front again.
pub fn window_active() {
    crate::display::prompt_answered();
}

/// The app is no longer in front: let go of every key, and of the mouse.
pub fn lost_app() {
    screen_focus_lost();
    if captured() {
        send(AppAction::Release);
    }
}

/// The display server took the pointer back.
pub fn capture_lost() {
    if captured() {
        later(|| send(AppAction::Release));
    }
}

pub fn captured() -> bool {
    with(|s| s.app.captured().is_some()).unwrap_or(false)
}

pub fn is_on() -> bool {
    with(|s| s.app.is_on(s.app.selected())).unwrap_or(false)
}

/// Exclusive mode began or ended: held-back modifiers go now, and the
/// application's shortcuts are off while the ICON has the keyboard.
pub fn capture_changed(on: bool) {
    if on {
        let acts = with(|s| s.gate.captured()).unwrap_or_default();
        acts.into_iter().for_each(send_input);
    }
    crate::menu::shortcuts(!on);
}

pub fn toast(text: &str) {
    let text = text.to_string();
    if with(|s| s.main.toast(&text)).is_none() {
        later(move || toast(&text));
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

/// A right-click menu by id, as the test hook's `menu:` names it.
pub fn context_menu_for(id: &str) -> Option<ContextMenu> {
    Some(match id {
        "screen" => ContextMenu::Screen,
        "files" => ContextMenu::Files,
        _ => {
            if let Some(n) = id.strip_prefix("machine.") {
                ContextMenu::Machine(n.parse().ok()?)
            } else if let Some(n) = id.strip_prefix("network.") {
                ContextMenu::Network(n.to_string())
            } else if let Some((net, slot)) = id.strip_prefix("netmachine.").and_then(|r| r.rsplit_once('.')) {
                let open = with(|s| s.app.network_id() == net).unwrap_or(false);
                if open {
                    ContextMenu::Machine(slot.parse().ok()?)
                } else {
                    ContextMenu::Network(net.to_string())
                }
            } else {
                return None;
            }
        }
    })
}

// ---- Effects out ---------------------------------------------------------------------

pub fn run_effects(fx: Vec<Effect>) {
    for e in fx {
        // A test script answers a question itself (`answer:`).
        if let Some(a) = SCRIPT.with(|s| s.borrow_mut().reply(&e)) {
            later(move || send(AppAction::Answer(a)));
            continue;
        }
        crate::effects::run(e);
    }
}

/// A question's answer, from a dialog.
pub fn answer(a: Answer) {
    later(move || send(AppAction::Answer(a)));
}

// ---- Views ---------------------------------------------------------------------------

/// Every view again.
pub fn refresh_all() {
    with(refresh);
}

fn refresh(s: &mut Shell) {
    s.main.refresh(&s.app);
    sync_windows(s);
    crate::menu::refresh(&s.app);
}

/// Open, refresh or close each window to match the controller.
fn sync_windows(s: &mut Shell) {
    match (s.app.files().is_some(), s.files.is_some()) {
        (true, false) => s.files = Some(crate::files::FilesWindow::new(&s.app)),
        (true, true) => s.files.as_mut().unwrap().refresh(&s.app),
        (false, true) => s.files.take().unwrap().close(),
        (false, false) => {}
    }
    if s.editor.as_ref().is_some_and(|e| !e.shows(&s.app)) {
        s.editor.take().unwrap().close();
    }
    match (s.app.editor().is_some(), s.editor.is_some()) {
        (true, false) => s.editor = crate::files::EditorWindow::new(&s.app),
        (true, true) => s.editor.as_mut().unwrap().refresh(&s.app),
        _ => {}
    }
    match (s.app.printer().is_some(), s.printer.is_some()) {
        (true, false) => s.printer = Some(crate::printer::PrinterWindow::new(&s.app)),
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
            s.props = Some(crate::panels::PropsWindow::new(slot));
        }
        s.props.as_mut().unwrap().refresh(&s.app);
    }
    let nvram_slot = s.app.nvram().map(|v| v.slot);
    if s.nvram.as_ref().is_some_and(|w| nvram_slot != Some(w.slot)) {
        s.nvram.take().unwrap().close();
    }
    if let Some(slot) = nvram_slot {
        if s.nvram.is_none() {
            s.nvram = Some(crate::nvram::NvramWindow::new(slot));
        }
        s.nvram.as_mut().unwrap().refresh(&s.app);
    }
    match (s.app.new_network().is_some(), s.newnet.is_some()) {
        (true, false) => s.newnet = Some(crate::panels::NewNetworkWindow::new()),
        (false, true) => s.newnet.take().unwrap().close(),
        _ => {}
    }
    if let Some(w) = &mut s.newnet {
        w.refresh(&s.app);
    }
    match (s.app.typing().is_some(), s.typing.is_some()) {
        (true, false) => s.typing = Some(crate::panels::TypingWindow::new()),
        (false, true) => s.typing.take().unwrap().close(),
        _ => {}
    }
    if let Some(t) = &mut s.typing {
        t.refresh(&s.app);
    }
    match (s.app.full_screen(), s.full.is_some()) {
        (true, false) => {
            s.full = Some(crate::display::FullScreen::new(&s.main.window));
            // Exclusive mode moves to the full-screen window.
            if s.app.captured().is_some() {
                later(|| crate::display::capture(true));
            }
        }
        (false, true) => {
            s.full.take().unwrap().close();
            s.main.activate();
            if s.app.captured().is_some() {
                later(|| crate::display::capture(true));
            }
        }
        _ => {}
    }
}

/// The screen that has (or would get) the ICON's keyboard and mouse: full
/// screen's while it is up, else the main window's.
pub fn active_screen() -> Option<crate::display::ScreenView> {
    with(|s| match &s.full {
        Some(f) => f.view.clone(),
        None => s.main.screen.clone(),
    })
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

/// Edit > Paste: into the text field with the keyboard, or typed into the
/// ICON from the clipboard.
fn paste() {
    if crate::menu::edit_paste() {
        return;
    }
    let Some(display) = gtk::gdk::Display::default() else { return };
    display.clipboard().read_text_async(gtk::gio::Cancellable::NONE, |r| {
        if let Ok(Some(text)) = r {
            send(AppAction::Paste(text.to_string()));
        }
    });
}

/// Ctrl+W: close the window in front (a panel says so to the controller
/// through its close-request handler); the main window asks to quit.
fn close_front_window() {
    if let Some(w) = application().and_then(|a| a.active_window()) {
        w.close();
    }
}

/// The main window's close box or Quit: the controller writes the disks
/// back, then says Quit.
pub fn request_quit() {
    if with(|s| s.may_quit).unwrap_or(true) {
        return quit_now();
    }
    send(AppAction::RequestQuit);
}

/// The test hook's `quit`: once the shots asked for are saved (at most a
/// few seconds' wait), as the close box.
fn quit_after_shots() {
    fn attempt(left: u32) {
        if crate::window::shots_pending() && left > 0 {
            glib::timeout_add_local_once(Duration::from_millis(50), move || attempt(left - 1));
        } else {
            request_quit();
        }
    }
    attempt(100);
}

/// `Effect::Quit`: every guard passed.
pub fn allow_quit() {
    with(|s| s.may_quit = true);
}

pub fn quit_now() {
    if let Some(app) = application() {
        app.quit();
    }
}

/// The main window's close-request: closes only once the controller says so.
pub fn close_requested() -> glib::Propagation {
    if with(|s| s.may_quit).unwrap_or(true) {
        return glib::Propagation::Proceed;
    }
    later(|| send(AppAction::RequestQuit));
    glib::Propagation::Stop
}

// ---- The frame timer ---------------------------------------------------------------

/// The frame timer: it fires more often than frames are due, and each
/// firing runs the frames that are. At the default priority, with input and
/// `later`, so the machines keep their pace however slowly the window draws.
/// Each firing arms the next only when it is done: a repeating timeout
/// counts from the start of its firing, so one that takes longer than its
/// period would fire back to back and the window would never draw. This
/// way there is always a gap for drawing and the rest.
fn frame_timer() {
    glib::timeout_add_local_once(Duration::from_millis(4), || {
        on_timer();
        frame_timer();
    });
}

/// The frame timer fired: run the frames that are due, so the machines keep
/// real time however seldom the timer gets to fire
/// (`icon_gui_core::controller::pacer`), then draw once.
fn on_timer() {
    let now = Instant::now();
    let frames = PACER.with(|p| p.borrow_mut().due(now));
    if frames == 0 {
        return;
    }
    for _ in 0..frames {
        tick();
    }
    draw();
    perf(frames, now.elapsed());
}

/// `ICON_GTK_FPS=1`: once a second, how many frames ran and how long the
/// timer's work took (the machines run at 60).
fn perf(frames: u32, spent: Duration) {
    thread_local! {
        static P: Cell<(Instant, u32, u32, Duration)> = Cell::new((Instant::now(), 0, 0, Duration::ZERO));
    }
    if std::env::var_os("ICON_GTK_FPS").is_none() {
        return;
    }
    P.with(|p| {
        let (start, n, firings, busy) = p.get();
        let (n, firings, busy) = (n + frames, firings + 1, busy + spent);
        if start.elapsed() >= Duration::from_secs(1) {
            eprintln!("fps: {n} frames in {firings} firings, {} ms busy", busy.as_millis());
            p.set((Instant::now(), 0, 0, Duration::ZERO));
        } else {
            p.set((start, n, firings, busy));
        }
    });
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
        // Full screen ends from the controller too (Ctrl+Alt, power off);
        // exclusive mode ends with Ctrl+Alt.
        if s.full.is_some() != s.app.full_screen() {
            sync_windows(s);
        }
        if every {
            crate::menu::refresh(&s.app);
            // What changes on its own: a shared network's status (who
            // joined, the link to the hub), the networks found nearby.
            if let Some(p) = &mut s.props {
                p.refresh_idle(&s.app);
            }
            if let Some(w) = &mut s.newnet {
                w.refresh_idle(&s.app);
            }
        }
    });
}

// ---- The test hook -------------------------------------------------------------------

/// One step per frame from `ICON_GTK_SCRIPT`, in the mini-language every
/// shell shares (`icon_gui_core::controller::script`).
fn script_step() {
    // A shot waits for the next paint: what follows waits for the shot, or
    // the picture would show the step after it.
    if crate::window::shots_pending() {
        return;
    }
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
            // After the views caught up with the last step and drew.
            later(move || {
                let target = match &window {
                    Some(id) => crate::window::registered(id),
                    None => {
                        if let Some(sizes) = with(|s| s.main.sizes()) {
                            eprintln!("script: {sizes}");
                        }
                        main_window().map(|w| w.upcast())
                    }
                };
                match target {
                    Some(w) => crate::window::shoot_after_paint(w, path),
                    None => eprintln!("script: shot: no window {}", window.as_deref().unwrap_or(ids::WINDOW)),
                }
            });
        }
        Step::Lines(text) => later(move || send(AppAction::TypeLines(text))),
        Step::Type(text) => later(move || send(AppAction::TypeText(text))),
        Step::Open(name) => later(move || send(AppAction::FilesOpen(name))),
        Step::Select(name) => later(move || send(AppAction::FilesSelect(Some(name)))),
        // A host file dropped on the Files window's list, through the same
        // handler as a real drop.
        Step::Drop(path) => later(move || {
            if !crate::files::dropped(vec![path]) {
                eprintln!("script: drop: the Files window is not open");
            }
        }),
        Step::Set { id, value: v } => later(move || value(&id, v)),
        Step::Menu(id) => later(move || match context_menu_for(&id) {
            Some(which) => {
                let model = context_menu(which);
                eprintln!("script: menu {id}: {model:?}");
                if let Some(m) = model {
                    with(|s| s.main.popup_menu_for(&id, &m));
                }
            }
            None => eprintln!("script: menu: no menu for {id}"),
        }),
        Step::Keys(keys) => later(move || {
            // Through the real input path, as the keyboard does.
            for k in &keys {
                crate::display::script_key(*k, true);
            }
            for k in keys.iter().rev() {
                crate::display::script_key(*k, false);
            }
        }),
        Step::Size(w, h) => {
            with(|s| s.main.window.set_default_size(w, h));
        }
        Step::Quit => later(quit_after_shots),
        Step::Widget(id) => later(move || {
            // What its control does. One the controller has no action for (a
            // window's own: the NVRAM tabs, a prompt's button) is clicked
            // where it is.
            let known = id.starts_with("key.") || with(|s| s.app.action_for(&id).is_some()).unwrap_or(false) || is_shell_command(&id);
            if known || !crate::window::click_by_id(&id) {
                menu_command(&id);
            }
        }),
    }
}

fn is_shell_command(id: &str) -> bool {
    matches!(
        id,
        cmd::PASTE | ids::TYPING_GO | ids::EDITOR_SAVE | ids::EDITOR_UNDERLINE | app_menu::ABOUT | app_menu::QUIT | app_menu::CLOSE_WINDOW | app_menu::SIDEBAR | app_menu::CUT | app_menu::COPY | app_menu::SELECT_ALL
    )
}

// ---- Start ---------------------------------------------------------------------------

/// Before GTK starts: with no GPU device at all (a virtual machine, a
/// container), GTK would draw with OpenGL or Vulkan in software, which in
/// a slimmed-down Mesa (the AppImage's) takes half a second a frame; Cairo
/// draws this window at full speed. A GSK_RENDERER the user set wins.
fn pick_renderer() {
    if std::env::var_os("GSK_RENDERER").is_some() {
        return;
    }
    let gpu = std::fs::read_dir("/dev/dri").map(|d| d.flatten().any(|e| e.file_name().to_string_lossy().starts_with("renderD"))).unwrap_or(false);
    if !gpu {
        std::env::set_var("GSK_RENDERER", "cairo");
    }
}

pub fn run() -> glib::ExitCode {
    pick_renderer();
    let app = adw::Application::builder().application_id(APP_ID).build();
    APP.with(|a| *a.borrow_mut() = Some(app.clone()));
    app.connect_activate(|app| {
        // A second launch handed its activation to us: show the window.
        if STARTED.with(|f| f.get()) {
            if let Some(w) = main_window() {
                w.present();
            }
            return;
        }
        start(app);
    });
    app.connect_shutdown(|_| {
        crate::display::capture(false);
        SHELL.with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                if let Some(mut sh) = s.take() {
                    sh.app.shutdown();
                }
            }
        });
    });
    // GApplication's own options would take the test hook's arguments.
    app.run_with_args::<&str>(&[])
}

fn start(app: &adw::Application) {
    crate::style::load();
    crate::menu::install(app);
    let (ctl, fx) = AppController::new();
    let main = crate::window::MainWindow::new(app, &ctl);
    SHELL.with(|s| {
        *s.borrow_mut() = Some(Shell {
            app: ctl,
            main,
            may_quit: false,
            files: None,
            editor: None,
            printer: None,
            props: None,
            nvram: None,
            newnet: None,
            typing: None,
            full: None,
            gate: ModifierGate::default(),
            frames: 0,
        })
    });
    STARTED.with(|f| f.set(true));
    SCRIPT.with(|s| *s.borrow_mut() = script::Runner::from_env("ICON_GTK_SCRIPT"));
    with(|s| {
        s.main.show(&s.app);
        refresh(s);
    });
    frame_timer();
    run_effects(fx);
}
