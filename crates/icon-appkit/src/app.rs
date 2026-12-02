//! The application: `NSApplication` and its delegate, the one app
//! controller, and the loop of action -> effects -> refresh, as in IRIS.
//!
//! The controller lives in a thread-local cell. It is borrowed only to apply
//! an action or tick and to refresh views; effects (modal panels) run with no
//! borrow held, so the frame timer keeps the machines running underneath.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSApplicationTerminateReply};
use objc2_foundation::{NSNotification, NSRunLoop, NSRunLoopCommonModes, NSTimer};

use icon_gui_core::controller::app::{AppAction, AppController};
use icon_gui_core::controller::keys::STRIP;
use icon_gui_core::controller::{Controller, Effect};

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
}

thread_local! {
    static SHELL: RefCell<Option<Shell>> = const { RefCell::new(None) };
    static DELEGATE: RefCell<Option<Retained<Delegate>>> = const { RefCell::new(None) };
    static TARGET: RefCell<Option<Retained<Target>>> = const { RefCell::new(None) };
    static TIMER: RefCell<Option<Retained<NSTimer>>> = const { RefCell::new(None) };
    /// Test hook: steps from `ICON_APPKIT_SCRIPT` and when the next is due.
    static SCRIPT: RefCell<(std::collections::VecDeque<String>, Option<std::time::Instant>)> = RefCell::default();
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
    SHELL.with(|s| *s.borrow_mut() = Some(Shell { app, win, may_quit: false, busy: None }));
    // 60 frames a second, in every run-loop mode, so the machines keep
    // running while a menu is open or a panel is up.
    let timer = unsafe { NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(1.0 / 60.0, &target, sel!(frame:), None, true) };
    unsafe { NSRunLoop::currentRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
    TIMER.with(|t| *t.borrow_mut() = Some(timer));
    set_icon(mtm);
    #[allow(deprecated)]
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    if let Ok(script) = std::env::var("ICON_APPKIT_SCRIPT") {
        SCRIPT.with(|s| s.borrow_mut().0 = script.split(';').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect());
    }
    run_effects(fx);
}

/// Test hook, one step per frame (`ICON_APPKIT_SCRIPT`, steps separated by
/// `;`): `wait:SECONDS`, a widget id (as if its button were clicked),
/// `dump:FILE.ppm` (the selected machine's screen), `quit`.
fn script_step() {
    let step = SCRIPT.with(|s| {
        let mut s = s.borrow_mut();
        if s.1.is_some_and(|t| std::time::Instant::now() < t) {
            return None;
        }
        s.1 = None;
        s.0.pop_front()
    });
    let Some(step) = step else { return };
    eprintln!("script: {step}");
    if let Some(secs) = step.strip_prefix("wait:") {
        let d = std::time::Duration::from_secs_f64(secs.parse().unwrap_or(1.0));
        SCRIPT.with(|s| s.borrow_mut().1 = Some(std::time::Instant::now() + d));
    } else if let Some(path) = step.strip_prefix("dump:") {
        with(|s| {
            let rgba = s.app.screen(s.app.selected());
            let mut ppm = format!("P6\n{} {}\n255\n", icon_gui_core::controller::app::SCREEN_W, icon_gui_core::controller::app::SCREEN_H).into_bytes();
            rgba.chunks(4).for_each(|p| ppm.extend_from_slice(&p[..3]));
            let _ = std::fs::write(path, ppm);
            eprintln!("script: {}", s.app.status_line());
        });
    } else if step == "quit" {
        NSApplication::sharedApplication(mtm()).terminate(None);
    } else {
        command(&step);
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

/// Apply an action, refresh, then carry out its effects.
pub fn send(action: AppAction) {
    let select = matches!(action, AppAction::Select(_) | AppAction::Power(_));
    let fx = with(|s| {
        let fx = s.app.apply(action);
        s.win.refresh(&s.app);
        if select {
            s.win.focus_display();
        }
        fx
    });
    run_effects(fx.unwrap_or_default());
}

/// A button or menu item, by its widget id.
pub fn command(id: &str) {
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

/// The frame timer: run the machines one frame and redraw.
pub fn tick() {
    script_step();
    let fx = with(|s| {
        keep_awake(s);
        let fx = s.app.tick();
        s.win.draw(&s.app);
        fx
    });
    run_effects(fx.unwrap_or_default());
}
