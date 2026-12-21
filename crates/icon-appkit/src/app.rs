//! The application: `NSApplication` and its delegate, the one app
//! controller, and the loop of action -> effects -> refresh, as in IRIS.
//!
//! The controller lives in a thread-local cell. It is borrowed only to apply
//! an action or tick and to refresh views; effects (modal panels) run with no
//! borrow held, so the frame timer keeps the machines running underneath.

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSApplicationTerminateReply};
use objc2_foundation::{NSNotification, NSRunLoop, NSRunLoopCommonModes, NSTimer};

use icon_gui_core::controller::app::{AppAction, AppController};
use icon_gui_core::controller::keys::STRIP;
use icon_gui_core::controller::pacer::FramePacer;
use icon_gui_core::controller::script::{self, Step};
use icon_gui_core::controller::{Answer, Controller, Effect};

use crate::ui::Target;
use crate::window::MainWindow;

struct Shell {
    app: AppController,
    win: MainWindow,
    /// The controller agreed to quit (disks written): let terminate through.
    may_quit: bool,
    /// Held while a machine runs: without it App Nap slows the frame timer
    /// to a crawl once the app is in the background (as in IRIS).
    busy: Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
    /// The Files window and the editor, shown while the controller has them.
    files: Option<crate::files_window::FilesWindow>,
    editor: Option<crate::files_window::EditorWindow>,
    printer: Option<crate::printer_window::PrinterWindow>,
    props: Option<crate::props_window::PropertiesWindow>,
    nvram: Option<crate::panels::NvramWindow>,
    newnet: Option<crate::panels::NewNetworkWindow>,
    typing: Option<crate::panels::TypingWindow>,
    full: Option<crate::panels::FullScreen>,
}

thread_local! {
    static SHELL: RefCell<Option<Shell>> = const { RefCell::new(None) };
    static DELEGATE: RefCell<Option<Retained<Delegate>>> = const { RefCell::new(None) };
    static TARGET: RefCell<Option<Retained<Target>>> = const { RefCell::new(None) };
    static TIMER: RefCell<Option<Retained<NSTimer>>> = const { RefCell::new(None) };
    /// When the next frame is due.
    static PACER: RefCell<FramePacer> = RefCell::new(FramePacer::new());
    /// Frames run, to do some things only every so often.
    static FRAMES: Cell<u64> = const { Cell::new(0) };
    /// Test hook: the steps of `ICON_APPKIT_SCRIPT` (`controller::script`).
    static SCRIPT: RefCell<script::Runner> = RefCell::default();
}

fn mtm() -> MainThreadMarker {
    MainThreadMarker::new().expect("the shell runs on the main thread")
}

/// Run `f` with the shell borrowed; `None` when it is busy or not built yet.
fn with<R>(f: impl FnOnce(&mut Shell) -> R) -> Option<R> {
    SHELL.with(|s| s.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ICONAppDelegate"]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _note: &NSNotification) {
            start(self.mtm());
        }

        /// Cmd+Q, the app menu's Quit and closing the window: the controller
        /// writes the disks back first.
        #[unsafe(method(applicationShouldTerminate:))]
        fn should_terminate(&self, _app: &NSApplication) -> NSApplicationTerminateReply {
            if with(|s| s.may_quit).unwrap_or(true) {
                return NSApplicationTerminateReply::TerminateNow;
            }
            let fx = with(|s| s.app.apply(AppAction::RequestQuit)).unwrap_or_default();
            for e in fx {
                if e != Effect::Quit {
                    crate::effects::run(mtm(), e);
                }
            }
            allow_quit();
            NSApplicationTerminateReply::TerminateNow
        }

        #[unsafe(method(applicationWillTerminate:))]
        fn will_terminate(&self, _note: &NSNotification) {
            with(|s| s.app.shutdown());
        }

        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn quit_after_last_window(&self, _app: &NSApplication) -> bool {
            true
        }
    }
);

impl Delegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

pub fn run() {
    let mtm = mtm();
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let delegate = Delegate::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    DELEGATE.with(|d| *d.borrow_mut() = Some(delegate));
    app.run();
}

fn start(mtm: MainThreadMarker) {
    let target = Target::new(mtm);
    TARGET.with(|t| *t.borrow_mut() = Some(target.clone()));
    crate::menu::install(mtm, &target);
    let (app, fx) = AppController::new();
    let win = MainWindow::new(mtm, target.clone(), &app);
    SHELL.with(|s| *s.borrow_mut() = Some(Shell { app, win, may_quit: false, busy: None, files: None, editor: None, printer: None, props: None, nvram: None, newnet: None, typing: None, full: None }));
    // Fires twice a frame (`tick` runs the frames that are due), in every
    // run-loop mode, so the machines keep running while a menu is open or a
    // panel is up.
    let timer = unsafe { NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(1.0 / 120.0, &target, sel!(frame:), None, true) };
    unsafe { NSRunLoop::currentRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
    TIMER.with(|t| *t.borrow_mut() = Some(timer));
    set_icon(mtm);
    #[allow(deprecated)]
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    SCRIPT.with(|s| *s.borrow_mut() = script::Runner::from_env("ICON_APPKIT_SCRIPT"));
    with(sync_windows); // the first launch's wizard
    run_effects(fx);
}

/// The scripted answer to a question, if the script queued one (`answer:`).
pub fn scripted_answer(effect: &Effect) -> Option<Answer> {
    SCRIPT.with(|s| s.borrow_mut().reply(effect))
}

/// Test hook, one step per frame from `ICON_APPKIT_SCRIPT`, in the
/// mini-language every shell shares (`icon_gui_core::controller::script`).
fn script_step() {
    let Some(step) = SCRIPT.with(|s| s.borrow_mut().due()) else { return };
    match step {
        // The runner deals with these itself.
        Step::Wait(_) | Step::Answer(_) => {}
        Step::Bad(why) => eprintln!("script: {why}"),
        Step::Dump(path) => {
            with(|s| {
                let rgba = s.app.screen(s.app.selected());
                let ppm = script::ppm(&rgba, icon_gui_core::controller::app::SCREEN_W, icon_gui_core::controller::app::SCREEN_H);
                if let Err(e) = std::fs::write(&path, ppm) {
                    eprintln!("script: {}: {e}", path.display());
                }
                eprintln!("script: {}", s.app.status_line());
            });
        }
        Step::Shot { window, path } => {
            let r = with(|s| {
                let picture = s.app.picture();
                match window.as_deref() {
                    None => s.win.shot(&picture, &path),
                    Some("fullscreen.window") => match &s.full {
                        Some(f) => crate::shot::save(&f.window, Some(crate::shot::Screen { view: &f.display, picture: &picture, pill: Some(f.hint.view()) }), &[], &path),
                        None => Err("full screen is not up".into()),
                    },
                    Some(id) => {
                        // Every other window by its identifier (files.window, printer.window...).
                        use objc2_app_kit::NSUserInterfaceItemIdentification;
                        let windows = NSApplication::sharedApplication(mtm()).windows();
                        match windows.iter().find(|w| w.identifier().is_some_and(|i| i.to_string() == id)) {
                            Some(w) => crate::shot::save(&w, None, &[], &path),
                            None => Err(format!("no window {id}")),
                        }
                    }
                }
            });
            match r {
                Some(Ok(())) => eprintln!("script: saved {}", path.display()),
                Some(Err(e)) => eprintln!("script: {}: {e}", path.display()),
                None => eprintln!("script: {}: busy", path.display()),
            }
        }
        Step::Size(w, h) => {
            if let Some(got) = with(|s| s.win.resize(w as f64, h as f64)) {
                eprintln!("script: {got}");
            }
        }
        Step::Lines(text) => send(AppAction::TypeLines(text)),
        Step::Type(text) => send(AppAction::TypeText(text)),
        Step::Open(name) => send(AppAction::FilesOpen(name)),
        Step::Select(name) => send(AppAction::FilesSelect(Some(name))),
        // What dropping the file on the Files window's list does.
        Step::Drop(path) => send(AppAction::FilesImportPaths(vec![path])),
        Step::Set { id, value: v } => value(&id, v),
        Step::Menu(id) => {
            let m = with(|s| match id.as_str() {
                "screen" => Some(s.app.screen_menu()),
                "files" => Some(s.app.files_menu()),
                _ => match (id.strip_prefix("machine.").and_then(|n| n.parse().ok()), id.strip_prefix("network.")) {
                    (Some(n), _) => Some(s.app.machine_menu(n)),
                    (_, Some(n)) => Some(s.app.network_menu(n)),
                    _ => None,
                },
            })
            .flatten();
            match m {
                Some(m) => eprintln!("script: menu {id}: {m:?}"),
                None => eprintln!("script: menu: no menu for {id}"),
            }
        }
        Step::Keys(keys) => {
            for k in &keys {
                send(AppAction::KeyDown(*k));
            }
            for k in keys.iter().rev() {
                send(AppAction::KeyUp(*k));
            }
        }
        Step::Quit => NSApplication::sharedApplication(mtm()).terminate(None),
        Step::Widget(id) => command(&id),
    }
}

/// The Dock icon: the web page's red ICON tile (assets/make-icon.sh), so a
/// build run outside its app bundle shows it too.
fn set_icon(mtm: MainThreadMarker) {
    const PNG: &[u8] = include_bytes!("../assets/AppIcon.png");
    let data = objc2_foundation::NSData::with_bytes(PNG);
    if let Some(image) = objc2_app_kit::NSImage::initWithData(mtm.alloc(), &data) {
        unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image)) };
    }
}

fn run_effects(fx: Vec<Effect>) {
    for e in fx {
        if let Some(answer) = crate::effects::run(mtm(), e) {
            send(answer);
        }
    }
}

/// Open, refresh or close the Files window and the editor to match the controller.
fn sync_windows(s: &mut Shell) {
    let mtm = mtm();
    match (s.app.files().is_some(), s.files.is_some()) {
        (true, false) => {
            let target = TARGET.with(|t| t.borrow().clone()).expect("target");
            let mut w = crate::files_window::FilesWindow::new(mtm, &target);
            w.refresh(&s.app);
            s.files = Some(w);
        }
        (true, true) => s.files.as_mut().unwrap().refresh(&s.app),
        (false, true) => s.files.take().unwrap().window.close(),
        (false, false) => {}
    }
    if s.editor.as_ref().is_some_and(|e| !e.shows(&s.app)) {
        s.editor.take().unwrap().window.close();
    }
    match (s.app.editor().is_some(), s.editor.is_some()) {
        (true, false) => {
            let target = TARGET.with(|t| t.borrow().clone()).expect("target");
            s.editor = crate::files_window::EditorWindow::new(mtm, &s.app, &target);
        }
        (true, true) => s.editor.as_mut().unwrap().refresh(&s.app),
        _ => {}
    }
    match (s.app.printer().is_some(), s.printer.is_some()) {
        (true, false) => {
            let target = TARGET.with(|t| t.borrow().clone()).expect("target");
            let mut w = crate::printer_window::PrinterWindow::new(mtm, &target);
            w.refresh(&s.app);
            s.printer = Some(w);
        }
        (true, true) => s.printer.as_mut().unwrap().refresh(&s.app),
        (false, true) => s.printer.take().unwrap().window.close(),
        (false, false) => {}
    }
    let target = || TARGET.with(|t| t.borrow().clone()).expect("target");
    // Closed, or another machine's: a new window.
    let props_slot = s.app.properties().map(|p| p.slot);
    if s.props.as_ref().is_some_and(|w| props_slot.is_none_or(|slot| !w.shows(slot))) {
        s.props.take().unwrap().window.close();
    }
    if props_slot.is_some() {
        s.props.get_or_insert_with(|| crate::props_window::PropertiesWindow::new(mtm, &target())).refresh(&s.app);
    }
    let nvram_slot = s.app.nvram().map(|v| v.slot);
    if s.nvram.as_ref().is_some_and(|w| nvram_slot.is_none_or(|slot| !w.shows(slot))) {
        s.nvram.take().unwrap().window.close();
    }
    if nvram_slot.is_some() {
        s.nvram.get_or_insert_with(|| crate::panels::NvramWindow::new(mtm, &target())).refresh(&s.app);
    }
    match (s.app.new_network().is_some(), s.newnet.is_some()) {
        (true, false) => s.newnet = Some(crate::panels::NewNetworkWindow::new(mtm, &target())),
        (false, true) => s.newnet.take().unwrap().window.close(),
        _ => {}
    }
    if let Some(w) = &mut s.newnet {
        w.refresh(&s.app);
    }
    match (s.app.typing().is_some(), s.typing.is_some()) {
        (true, false) => s.typing = Some(crate::panels::TypingWindow::new(mtm, &target())),
        (false, true) => s.typing.take().unwrap().window.close(),
        _ => {}
    }
    if let Some(t) = &mut s.typing {
        t.refresh(&s.app);
    }
    match (s.app.full_screen(), s.full.is_some()) {
        (true, false) => s.full = Some(crate::panels::FullScreen::new(mtm)),
        (false, true) => {
            s.full.take().unwrap().close();
            s.win.window.makeKeyAndOrderFront(None);
            s.win.focus_display();
        }
        _ => {}
    }
}

/// A value-carrying control changed (see `ui::Target::value`).
pub fn value(id: &str, v: icon_gui_core::controller::ControlValue) {
    if let Some(a) = with(|s| s.app.value_action(id, v)).flatten() {
        send(a);
    }
}

/// The Type Text window's Type button: type its text.
/// ICON Emulator > About: AppKit's standard panel (name, icon, version and
/// copyright from the bundle), with the shared About text as its Credits.
pub fn about() {
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSDictionary, NSMutableAttributedString, NSRange, NSString, NSURL};
    let Some(mtm) = MainThreadMarker::new() else { return };
    let body = icon_gui_core::controller::chrome::about_body();
    let credits = NSMutableAttributedString::from_nsstring(&NSString::from_str(&body));
    // The project's address as a link the reader can click.
    let url = icon_gui_core::controller::chrome::PROJECT_URL;
    if let (Some(at), Some(link)) = (body.find(url), NSURL::URLWithString(&NSString::from_str(url))) {
        let range = NSRange::new(body[..at].encode_utf16().count(), url.encode_utf16().count());
        let name = NSString::from_str("NSLink");
        let _: () = unsafe { msg_send![&credits, addAttribute: &*name, value: &*link, range: range] };
    }
    let key = NSString::from_str("Credits");
    let value: &AnyObject = &credits;
    let options = NSDictionary::<NSString, AnyObject>::from_slices(&[&*key], &[value]);
    let app = NSApplication::sharedApplication(mtm);
    let _: () = unsafe { msg_send![&app, orderFrontStandardAboutPanelWithOptions: &*options] };
}

pub fn type_go() {
    if let Some(text) = with(|s| s.typing.as_ref().map(|t| t.text())).flatten() {
        send(AppAction::TypeLines(text));
    }
}

/// The editor's Underline button: mark the selection as underlined.
pub fn editor_underline() {
    with(|s| {
        if let Some(e) = &s.editor {
            e.underline();
        }
    });
}

/// The editor's close button: the controller asks about unsaved changes.
pub fn editor_request_close() {
    if let Some(dirty) = with(|s| s.editor.as_ref().map(|e| e.dirty())).flatten() {
        send(AppAction::EditorRequestClose { dirty });
    }
}

/// A right-click menu's model, built now (the shell borrowed only briefly).
pub fn context_menu(which: ContextMenu) -> Option<icon_gui_core::controller::properties::Menu> {
    with(|s| match which {
        ContextMenu::Machine(slot) => s.app.machine_menu(slot),
        ContextMenu::Screen => s.app.screen_menu(),
        ContextMenu::Files => s.app.files_menu(),
        ContextMenu::Network(id) => s.app.network_menu(&id),
    })
}

/// The open network's id.
pub fn open_network() -> Option<String> {
    with(|s| s.app.network_id().to_string())
}

pub fn target() -> Retained<Target> {
    TARGET.with(|t| t.borrow().clone()).expect("target")
}

/// Which right-click menu.
pub enum ContextMenu {
    Machine(usize),
    Screen,
    Files,
    Network(String),
}

/// Edit > Paste on the screen: type the clipboard into the ICON.
pub fn paste_clipboard() {
    let pb = objc2_app_kit::NSPasteboard::generalPasteboard();
    if let Some(text) = pb.stringForType(unsafe { objc2_app_kit::NSPasteboardTypeString }) {
        send(AppAction::Paste(text.to_string()));
    }
}

/// The editor's Save: send its text.
pub fn editor_save() {
    if let Some(text) = with(|s| s.editor.as_ref().map(|e| e.text())).flatten() {
        send(AppAction::EditorSave(text));
    }
}

/// Apply an action, refresh, then carry out its effects.
pub fn send(action: AppAction) {
    let select = matches!(action, AppAction::Select(_) | AppAction::Power(_));
    // Keys and the trackball come many times a frame and change nothing the
    // windows show (the frame timer draws the screen), unless they end
    // exclusive mode or full screen.
    let input = matches!(action, AppAction::KeyDown(_) | AppAction::KeyUp(_) | AppAction::MouseMoved { .. } | AppAction::MouseButton { .. });
    let fx = with(|s| {
        let mode = (s.app.captured(), s.app.full_screen());
        let fx = s.app.apply(action);
        if input && mode == (s.app.captured(), s.app.full_screen()) {
            return fx;
        }
        s.win.refresh(&s.app);
        sync_windows(s);
        if select {
            s.win.focus_display();
        }
        fx
    });
    validate_toolbar();
    run_effects(fx.unwrap_or_default());
}

/// Validate the toolbar after a refresh, with the shell not borrowed.
fn validate_toolbar() {
    if let Some(tb) = with(|s| s.win.take_validate()).flatten() {
        tb.validateVisibleItems();
    }
}

/// A button or menu item, by its widget id.
pub fn command(id: &str) {
    if id == icon_gui_core::controller::ids::cmd::PASTE {
        return paste_clipboard();
    }
    if let Some(a) = with(|s| s.app.action_for(id)).flatten() {
        send(a);
    }
}

/// A key-strip button: press and release the ICON key.
pub fn strip(id: &str) {
    if let Some(k) = STRIP.iter().find(|k| k.id == id) {
        send(AppAction::StripKey { code: k.code, down: true });
        send(AppAction::StripKey { code: k.code, down: false });
        with(|s| s.win.focus_display());
    }
}

/// What a menu item that does one thing or the other says now.
pub fn menu_label(id: &str) -> Option<&'static str> {
    with(|s| s.app.menu_label(id)).flatten()
}

/// Whether a menu item is enabled, and whether it shows a checkmark.
pub fn state_of(id: &str) -> (bool, bool) {
    with(|s| match s.app.action_for(id) {
        Some(a) => (s.app.enabled(&a).is_yes(), s.app.checked(id)),
        None => (true, s.app.checked(id)),
    })
    .unwrap_or((false, false))
}

pub fn captured() -> bool {
    with(|s| s.app.captured().is_some()).unwrap_or(false)
}

pub fn toast(text: &str) {
    with(|s| s.win.toast(text));
}

pub fn allow_quit() {
    with(|s| s.may_quit = true);
}

/// Hold or let go of the App Nap exemption as machines go on and off.
fn keep_awake(s: &mut Shell) {
    let running = (0..s.app.slots()).any(|slot| s.app.is_on(slot));
    let info = objc2_foundation::NSProcessInfo::processInfo();
    match (running, s.busy.take()) {
        (true, None) => {
            let options = objc2_foundation::NSActivityOptions::UserInitiatedAllowingIdleSystemSleep;
            s.busy = Some(info.beginActivityWithOptions_reason(options, &crate::ui::ns("Running ICON machines")));
        }
        (true, Some(a)) => s.busy = Some(a),
        // SAFETY: the token beginActivity gave back, ended once.
        (false, Some(a)) => unsafe { info.endActivity(&a) },
        (false, None) => {}
    }
}

/// The frame timer: run the frames that are due, so the machines keep real
/// time however late it fires (`icon_gui_core::controller::pacer`), then
/// redraw once.
pub fn tick() {
    let frames = PACER.with(|p| p.borrow_mut().due(std::time::Instant::now()));
    if frames == 0 {
        return;
    }
    for _ in 0..frames {
        script_step();
        let fx = with(|s| {
            let loading = s.app.loading_floppy();
            let fx = s.app.tick();
            if loading && !s.app.loading_floppy() {
                s.win.refresh(&s.app);
                sync_windows(s);
            }
            fx
        });
        run_effects(fx.unwrap_or_default());
    }
    // Twice a second: what changes on its own (a shared network's status,
    // the networks found on the local network).
    let every = FRAMES.with(|f| {
        let n = f.get();
        f.set(n + frames as u64);
        n / 30 != (n + frames as u64) / 30
    });
    with(|s| {
        keep_awake(s);
        s.win.draw(&s.app);
        if let Some(f) = &s.full {
            f.display.show(&s.app.picture());
            f.hint.show(s.app.capture_hint());
        }
        if let Some(p) = &mut s.printer {
            p.refresh(&s.app);
        }
        if let Some(t) = &mut s.typing {
            t.refresh(&s.app);
        }
        if every {
            if let Some(p) = &mut s.props {
                p.refresh_idle(&s.app);
            }
            if let Some(w) = &mut s.newnet {
                w.refresh_idle(&s.app);
            }
        }
        // Full screen ends from the controller too (Ctrl+Option, power off).
        if s.full.is_some() != s.app.full_screen() {
            sync_windows(s);
        }
    });
    validate_toolbar();
}
