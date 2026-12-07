//! The ICON's screen: the 640x240 frame drawn at 4:3 with nearest-neighbour
//! pixels on black, the reminder pill over it, and where the keyboard and
//! the captured mouse go. Also exclusive mode (the pointer locked or
//! grabbed, `capture.rs`; the desktop's shortcuts inhibited so they reach the
//! ICON) and the full-screen window.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk, pango};
use gtk4 as gtk;

use icon_gui_core::controller::app::{AppAction, AppController, SCREEN_H, SCREEN_W};
use icon_gui_core::controller::chrome::fit_4_3;
use icon_gui_core::controller::ids;
use icon_gui_core::controller::keys::Key;

use crate::app;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct ScreenView {
        pub texture: RefCell<Option<gdk::Texture>>,
        /// The texture is drawn at a monitor's size, not as the ICON's dots.
        pub smooth: Cell<bool>,
        /// The reminder pill: (headline, the way out).
        pub hint: RefCell<Option<(String, String)>>,
        /// Takes the keyboard and mouse (the summary's last screen does not).
        pub live: Cell<bool>,
        /// Host keys down (by keycode), so auto-repeats are dropped: the
        /// ICON's keyboard repeats by itself.
        pub held: RefCell<HashSet<u32>>,
        /// Whether the pointer is really held (`capture::set_captured` took).
        pub captured: Cell<bool>,
        /// The desktop's shortcuts are inhibited for this view's window.
        pub inhibited: Cell<bool>,
        /// Its toplevel's shortcuts-inhibited is watched.
        pub watching: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ScreenView {
        const NAME: &'static str = "IconScreenView";
        type Type = super::ScreenView;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for ScreenView {}

    impl WidgetImpl for ScreenView {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let want = if orientation == gtk::Orientation::Horizontal { 320 } else { 240 };
            (if self.live.get() { want } else { 1 }, want, -1, -1)
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();
            let (w, h) = (obj.width() as f32, obj.height() as f32);
            if w <= 0.0 || h <= 0.0 {
                return;
            }
            if self.live.get() {
                snapshot.append_color(&gdk::RGBA::BLACK, &graphene::Rect::new(0.0, 0.0, w, h));
            }
            let (x, y, fw, fh) = fit_4_3(w as f64, h as f64);
            let rect = graphene::Rect::new(x as f32, y as f32, fw as f32, fh as f32);
            // The live screen: square-cornered pixels, each twice as tall as
            // wide (4:3). A picture of one (the summary's) is smoothed, being
            // smaller than the ICON's own pixels.
            let filter = if self.live.get() && !self.smooth.get() { gsk::ScalingFilter::Nearest } else { gsk::ScalingFilter::Linear };
            match self.texture.borrow().as_ref() {
                Some(t) => snapshot.append_scaled_texture(t, filter, &rect),
                None => snapshot.append_color(&gdk::RGBA::BLACK, &rect),
            }
            if let Some((title, detail)) = self.hint.borrow().as_ref() {
                super::pill(&obj, snapshot, &rect, title, detail);
            }
        }
    }
}

glib::wrapper! {
    /// The ICON's screen.
    pub struct ScreenView(ObjectSubclass<imp::ScreenView>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

/// The reminder over the screen: a dark rounded box top centre, a bold
/// headline over the way out.
fn pill(view: &ScreenView, snapshot: &gtk::Snapshot, over: &graphene::Rect, title: &str, detail: &str) {
    let layout = |text: &str, bold: bool| {
        let l = view.create_pango_layout(Some(text));
        let mut desc = view.pango_context().font_description().unwrap_or_default();
        if bold {
            desc.set_weight(pango::Weight::Bold);
        }
        l.set_font_description(Some(&desc));
        l
    };
    let (t, d) = (layout(title, true), layout(detail, false));
    let (tw, th) = t.pixel_size();
    let (dw, dh) = d.pixel_size();
    let pw = tw.max(dw) as f32 + 32.0;
    let ph = (th + dh) as f32 + 18.0;
    let x0 = over.x() + (over.width() - pw) / 2.0;
    let y0 = over.y() + 14.0;
    let bounds = graphene::Rect::new(x0, y0, pw, ph);
    let rounded = gsk::RoundedRect::from_rect(bounds, 10.0);
    snapshot.push_rounded_clip(&rounded);
    snapshot.append_color(&gdk::RGBA::new(0.0, 0.0, 0.0, 0.72), &bounds);
    snapshot.pop();
    let white = gdk::RGBA::WHITE;
    snapshot.save();
    snapshot.translate(&graphene::Point::new(x0 + (pw - tw as f32) / 2.0, y0 + 8.0));
    snapshot.append_layout(&t, &white);
    snapshot.restore();
    snapshot.save();
    snapshot.translate(&graphene::Point::new(x0 + (pw - dw as f32) / 2.0, y0 + 10.0 + th as f32));
    snapshot.append_layout(&d, &white);
    snapshot.restore();
}

/// RGBA in, a texture out.
pub fn texture(rgba: &[u8], w: usize, h: usize) -> gdk::Texture {
    let bytes = glib::Bytes::from(rgba);
    gdk::MemoryTexture::new(w as i32, h as i32, gdk::MemoryFormat::R8g8b8a8, &bytes, w * 4).upcast()
}

impl ScreenView {
    /// The screen that takes the keyboard and mouse.
    pub fn live() -> Self {
        let v: Self = glib::Object::new();
        v.imp().live.set(true);
        v.set_focusable(true);
        v.set_can_focus(true);
        v.set_hexpand(true);
        v.set_vexpand(true);
        v.add_css_class("icon-screen");
        v.set_widget_name(ids::DISPLAY);
        v.update_property(&[gtk::accessible::Property::Label("The ICON's screen")]);
        v.wire_input();
        v
    }

    /// A picture of a screen (the summary's last screen): no input.
    pub fn picture(rgba: &[u8], width: i32) -> Self {
        let v: Self = glib::Object::new();
        v.set_size_request(width, width * 3 / 4);
        v.set_halign(gtk::Align::Center);
        *v.imp().texture.borrow_mut() = (rgba.len() == SCREEN_W * SCREEN_H * 4).then(|| texture(rgba, SCREEN_W, SCREEN_H));
        v
    }

    /// Show one frame.
    pub fn set_frame(&self, p: &icon_gui_core::controller::app::Picture) {
        *self.imp().texture.borrow_mut() = Some(texture(&p.rgba, p.width, p.height));
        self.imp().smooth.set(p.smooth);
        self.queue_draw();
    }

    pub fn set_hint(&self, hint: Option<(String, String)>) {
        if *self.imp().hint.borrow() != hint {
            *self.imp().hint.borrow_mut() = hint;
            self.queue_draw();
        }
    }

    fn wire_input(&self) {
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = view)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, _, code, _| view.key(code, true)
        ));
        keys.connect_key_released(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_, _, code, _| {
                view.key(code, false);
            }
        ));
        self.add_controller(keys);

        // Exclusive mode: motion is a delta from the server below GTK.
        let motion = gtk::EventControllerMotion::new();
        motion.connect_motion(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_, x, y| {
                if view.imp().captured.get() {
                    if let Some((dx, dy)) = crate::capture::motion(&view, x, y) {
                        app::mouse_moved(dx as f64, dy as f64);
                    }
                }
            }
        ));
        self.add_controller(motion);

        let click = gtk::GestureClick::new();
        click.set_button(0);
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |g, _, x, y| {
                view.grab_focus();
                let right = g.current_button() == gdk::BUTTON_SECONDARY;
                if app::captured() {
                    app::button(right, true);
                } else if right {
                    let at = (x, y);
                    app::later(glib::clone!(
                        #[weak]
                        view,
                        move || {
                            if let Some(m) = app::context_menu(app::ContextMenu::Screen) {
                                crate::menu::popup(&view, &m, at.0, at.1);
                            }
                        }
                    ));
                } else if app::is_on() {
                    // A click on the screen of a running machine asks for exclusive mode.
                    app::later(|| app::send(AppAction::Capture));
                }
            }
        ));
        click.connect_released(|g, _, _, _| {
            if app::captured() {
                app::button(g.current_button() == gdk::BUTTON_SECONDARY, false);
            }
        });
        self.add_controller(click);

        let focus = gtk::EventControllerFocus::new();
        focus.connect_enter(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_| view.imp().held.borrow_mut().clear()
        ));
        focus.connect_leave(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_| {
                view.imp().held.borrow_mut().clear();
                app::later(app::screen_focus_lost);
            }
        ));
        self.add_controller(focus);
    }

    /// A key over the screen, by GDK hardware keycode.
    fn key(&self, code: u32, down: bool) -> glib::Propagation {
        let Some(k) = crate::keys::key(code) else { return glib::Propagation::Proceed };
        let mut held = self.imp().held.borrow_mut();
        if down && !held.insert(code) {
            // Auto-repeat: the ICON's keyboard repeats by itself.
            return glib::Propagation::Stop;
        }
        if !down && !held.remove(&code) {
            return glib::Propagation::Stop;
        }
        drop(held);
        app::key(k, down);
        glib::Propagation::Stop
    }

    /// Hold the pointer and the keyboard for the ICON, or give them back.
    /// Says whether the pointer is held.
    fn set_captured(&self, on: bool) -> bool {
        let imp = self.imp();
        if on {
            self.grab_focus();
        }
        // The desktop's own shortcuts (Super, Alt+Tab) go to the ICON while
        // it has the keyboard: keyboard-shortcuts-inhibit on Wayland, a
        // keyboard grab on X11 (GDK does either).
        if let Some(top) = self.native().and_then(|n| n.surface()).and_then(|s| s.downcast::<gdk::Toplevel>().ok()) {
            if on && !imp.inhibited.get() {
                if !imp.watching.replace(true) {
                    // Granted (at once, or once the desktop's prompt is answered).
                    top.connect_shortcuts_inhibited_notify(|t| {
                        if t.is_shortcuts_inhibited() {
                            ASKING.set(false);
                        }
                    });
                }
                top.inhibit_system_shortcuts(None::<&gdk::Event>);
                // Not granted yet: the desktop may be asking the user (GNOME
                // does, the first time, in a dialog that takes the focus).
                ASKING.set(!top.is_shortcuts_inhibited());
                imp.inhibited.set(true);
            } else if !on && imp.inhibited.get() {
                top.restore_system_shortcuts();
                imp.inhibited.set(false);
                ASKING.set(false);
            }
        }
        if imp.captured.get() == on {
            return on;
        }
        // A desktop that cannot lock or grab a pointer keeps it.
        let took = (!on || crate::capture::available(&self.display())) && crate::capture::set_captured(self, on);
        imp.captured.set(on && took);
        took
    }
}

thread_local! {
    /// Shortcuts were asked for and not granted yet: the desktop may be
    /// showing its own prompt, which takes the focus.
    static ASKING: Cell<bool> = const { Cell::new(false) };
    /// The view that holds exclusive mode now.
    static HOLDER: RefCell<Option<ScreenView>> = const { RefCell::new(None) };
    /// Said once per run when the pointer cannot be held here.
    static SAID_NO_LOCK: Cell<bool> = const { Cell::new(false) };
    /// Said once per run when the desktop keeps its shortcuts.
    static SAID_NO_SHORTCUTS: Cell<bool> = const { Cell::new(false) };
}

/// `Effect::CaptureMouse`: take the pointer and keyboard as the trackball
/// and keys (on the screen that is up: full screen's, else the main
/// window's), or give them back.
pub fn capture(on: bool) {
    let target = if on { app::active_screen() } else { None };
    if let Some(old) = HOLDER.with(|h| h.borrow_mut().take()) {
        if target.as_ref() != Some(&old) {
            old.set_captured(false);
        }
    }
    if let Some(view) = target {
        let took = view.set_captured(true);
        if !took && !SAID_NO_LOCK.replace(true) {
            app::toast("This desktop cannot hold the pointer: the keyboard goes to the ICON, the mouse stays yours");
        }
        HOLDER.with(|h| *h.borrow_mut() = Some(view));
    }
    app::capture_changed(on);
}

/// The desktop is (or may be) asking whether the app may have its
/// shortcuts; leaving the app for that prompt is not leaving it.
pub fn asking_for_shortcuts() -> bool {
    ASKING.get()
}

/// One of the app's windows is in front again: whatever the desktop asked
/// has been answered. Said once if the answer was no.
pub fn prompt_answered() {
    if ASKING.replace(false) && app::captured() && !SAID_NO_SHORTCUTS.replace(true) {
        app::toast("The desktop keeps its own shortcuts (Super, Alt+Tab); everything else goes to the ICON");
    }
}

/// A screen has the keyboard.
pub fn screen_focused() -> bool {
    let Some(app) = app::application() else { return false };
    app.active_window().and_then(|w| gtk::prelude::GtkWindowExt::focus(&w)).is_some_and(|f| f.is::<ScreenView>())
}

/// The test hook's `key:` step: a host key through the same path as the keyboard.
pub fn script_key(k: Key, down: bool) {
    let Some(view) = app::active_screen() else { return };
    let Some(code) = crate::keys::code(k) else { return };
    if down {
        view.grab_focus();
    }
    view.key(code, down);
}

// ---- Full screen ---------------------------------------------------------------------

/// The selected machine's screen over the whole monitor, on black, at 4:3,
/// with the reminder pill.
pub struct FullScreen {
    window: gtk::Window,
    pub view: ScreenView,
}

impl FullScreen {
    pub fn new(main: &impl IsA<gtk::Window>) -> Self {
        let view = ScreenView::live();
        let window = gtk::Window::builder().title("ICON Emulator — Full Screen").transient_for(main).child(&view).build();
        window.set_widget_name("fullscreen.window");
        window.add_css_class("icon-screen");
        crate::window::register("fullscreen.window", &window);
        window.connect_close_request(|_| {
            app::later(|| app::send(AppAction::SetFullScreen(false)));
            glib::Propagation::Stop
        });
        window.connect_is_active_notify(|w| {
            if w.is_active() {
                app::window_active();
            } else {
                app::window_inactive();
            }
        });
        window.fullscreen();
        window.present();
        view.grab_focus();
        Self { window, view }
    }

    pub fn draw(&mut self, app: &AppController) {
        self.view.set_frame(&app.picture());
        self.view.set_hint(app.capture_hint());
    }

    pub fn close(self) {
        if self.view.imp().captured.get() || self.view.imp().inhibited.get() {
            self.view.set_captured(false);
        }
        crate::window::unregister("fullscreen.window");
        self.window.destroy();
    }
}
