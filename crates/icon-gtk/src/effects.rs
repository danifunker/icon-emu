//! Carrying out the controller's effects: file choosers, questions, the
//! one-line prompt, alerts, toasts, capture and quitting.
//!
//! GTK's dialogs are asynchronous, unlike the Mac's and Windows' modal ones:
//! [`run`] shows a question and returns, and its answer reaches the
//! controller later through `app::answer`, tagged with the purpose the
//! controller gave. A dialog cannot be used while the ICON has the mouse, so
//! one that asks something lets go of it first.

use std::path::PathBuf;

use adw::prelude::*;
use gtk::{gio, glib};
use gtk4 as gtk;
use libadwaita as adw;

use icon_gui_core::controller::app::AppAction;
use icon_gui_core::controller::{Answer, ConfirmSpec, Effect, PickSpec, Severity, TextSpec};

use crate::app;

/// Carry out one effect.
pub fn run(effect: Effect) {
    match effect {
        Effect::PickFile(spec) => {
            release_for_dialog();
            pick(spec);
        }
        Effect::Confirm(spec) => {
            release_for_dialog();
            confirm(spec);
        }
        Effect::AskText(spec) => {
            release_for_dialog();
            ask(spec);
        }
        Effect::Toast(text) => app::toast(&text),
        Effect::Alert { severity, title, message } => {
            release_for_dialog();
            alert(severity, &title, &message);
        }
        Effect::CaptureMouse(on) => {
            crate::display::capture(on);
            app::refresh_all();
        }
        Effect::Reveal(path) => {
            if let Err(e) = icon_gui_core::model::paths::reveal(&path) {
                app::toast(&format!("Can't show {}: {e}", path.display()));
            }
        }
        Effect::CopyImage(shot) => {
            let copied = gtk::gdk::Texture::from_bytes(&glib::Bytes::from_owned(shot.png)).ok().zip(gtk::gdk::Display::default()).map(|(t, d)| d.clipboard().set_texture(&t));
            app::toast(if copied.is_some() { "Screenshot copied" } else { "The screenshot could not be copied" });
        }
        Effect::Quit => {
            app::allow_quit();
            app::quit_now();
        }
    }
}

/// The ICON lets go of the mouse and keyboard before a dialog shows.
fn release_for_dialog() {
    if app::captured() {
        app::later(|| app::send(AppAction::Release));
    }
}

/// Show `dialog` over the window in front; `then` gets the response id.
fn present(dialog: &adw::AlertDialog, then: impl Fn(String) + 'static) {
    let parent = app::window();
    glib::spawn_future_local(glib::clone!(
        #[strong]
        dialog,
        async move {
            let response = dialog.clone().choose_future(parent.as_ref()).await;
            then(response.to_string());
        }
    ));
}

fn alert(severity: Severity, title: &str, message: &str) {
    let dialog = adw::AlertDialog::new(Some(title), Some(message));
    dialog.add_response("ok", "OK");
    dialog.set_default_response(Some("ok"));
    dialog.set_close_response("ok");
    match severity {
        Severity::Error => dialog.set_response_appearance("ok", adw::ResponseAppearance::Destructive),
        Severity::Warning | Severity::Info => {}
    }
    dialog.set_widget_name("alert.window");
    present(&dialog, |_| {});
}

fn confirm(spec: ConfirmSpec) {
    let dialog = adw::AlertDialog::new(Some(&spec.title), Some(&spec.message));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("ok", &spec.yes);
    dialog.set_response_appearance("ok", if spec.destructive { adw::ResponseAppearance::Destructive } else { adw::ResponseAppearance::Suggested });
    // A destructive yes is never the default: Enter cancels.
    dialog.set_default_response(Some(if spec.destructive { "cancel" } else { "ok" }));
    dialog.set_close_response("cancel");
    dialog.set_widget_name("confirm.window");
    let purpose = spec.purpose;
    present(&dialog, move |r| app::answer(Answer::Confirmed { purpose, yes: r == "ok" }));
}

/// A one-line prompt: the message, a field, and OK / Cancel.
fn ask(spec: TextSpec) {
    let dialog = adw::AlertDialog::new(Some(&spec.title), Some(&spec.message));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("ok", &spec.ok);
    dialog.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("ok"));
    dialog.set_close_response("cancel");
    dialog.set_widget_name("ask.window");
    let entry = gtk::Entry::new();
    entry.set_text(&spec.initial);
    entry.set_activates_default(true);
    entry.set_widget_name("ask.text");
    dialog.set_extra_child(Some(&entry));
    let purpose = spec.purpose;
    present(&dialog, move |r| {
        let text = (r == "ok").then(|| entry.text().to_string());
        app::answer(Answer::Text { purpose, text });
    });
}

/// A file chooser (through the desktop's portal where there is one).
fn pick(spec: PickSpec) {
    let dialog = gtk::FileDialog::builder().title(&spec.title).modal(true).build();
    if !spec.file_name.is_empty() {
        dialog.set_initial_name(Some(&spec.file_name));
    }
    // Each named kind, then any file (disk images have no fixed extension).
    if !spec.filters.is_empty() {
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        for (name, exts) in &spec.filters {
            let f = gtk::FileFilter::new();
            f.set_name(Some(&format!("{name} ({})", exts.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(", "))));
            for e in exts {
                f.add_suffix(e);
            }
            filters.append(&f);
        }
        let any = gtk::FileFilter::new();
        any.set_name(Some("All files"));
        any.add_pattern("*");
        filters.append(&any);
        dialog.set_filters(Some(&filters));
    }
    let parent = app::window();
    let (purpose, save, multiple) = (spec.purpose, spec.save, spec.multiple);
    glib::spawn_future_local(async move {
        let parent = parent.as_ref();
        let paths = if save {
            one(dialog.save_future(parent).await)
        } else if multiple {
            match dialog.open_multiple_future(parent).await {
                Ok(list) => (0..list.n_items()).filter_map(|i| list.item(i).and_downcast::<gio::File>()).filter_map(|f| f.path()).collect(),
                Err(e) => {
                    dismissed(&e);
                    Vec::new()
                }
            }
        } else {
            one(dialog.open_future(parent).await)
        };
        app::answer(Answer::Picked { purpose, paths });
    });
}

fn one(r: Result<gio::File, glib::Error>) -> Vec<PathBuf> {
    match r {
        Ok(f) => f.path().into_iter().collect(),
        Err(e) => {
            dismissed(&e);
            Vec::new()
        }
    }
}

/// A cancelled chooser is an answer, not a fault; anything else is worth a line.
fn dismissed(e: &glib::Error) {
    if !e.matches(gtk::DialogError::Dismissed) {
        eprintln!("icon-gtk: the file chooser failed: {e}");
    }
}

/// Help > About.
pub fn about() {
    let about = adw::AboutDialog::builder()
        .application_name("ICON Emulator")
        .application_icon("icon-gtk")
        .version(env!("APP_VERSION"))
        .developer_name("Dani Sarfati")
        .comments(icon_gui_core::controller::chrome::about_text(env!("APP_VERSION")))
        .website("https://github.com/danifunker/icon-emu")
        .license_type(gtk::License::Custom)
        .license("MIT and BSD-3-Clause. The Rel 2.11 boot ROM is copyright CEMCORP/Burroughs/Unisys, shared for preservation and emulation; these licenses do not cover it.")
        .build();
    about.present(app::window().as_ref());
}
