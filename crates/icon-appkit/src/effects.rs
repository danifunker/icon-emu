//! Carrying out the controller's effects: file panels, alerts, capture.
//! Runs with no borrow of the shell held, so a modal panel's run loop may
//! tick the machines underneath.

use objc2::MainThreadMarker;
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSApplication, NSModalResponseOK, NSOpenPanel, NSPasteboard, NSPasteboardTypePNG, NSSavePanel};
use objc2_foundation::{NSArray, NSData, NSString};

use icon_gui_core::controller::app::AppAction;
use icon_gui_core::controller::{Answer, Effect, Severity};

use crate::ui::ns;

/// Carry out one effect; the action that answers it, if any.
pub fn run(mtm: MainThreadMarker, effect: Effect) -> Option<AppAction> {
    // A test script answers a question itself (`answer:`).
    if let Some(a) = crate::app::scripted_answer(&effect) {
        return Some(AppAction::Answer(a));
    }
    match effect {
        Effect::PickFile(spec) => {
            let paths = if spec.save {
                let panel = NSSavePanel::savePanel(mtm);
                panel.setTitle(Some(&ns(&spec.title)));
                panel.setMessage(Some(&ns(&spec.title)));
                panel.setNameFieldStringValue(&ns(&spec.file_name));
                panel.setCanCreateDirectories(true);
                if panel.runModal() == NSModalResponseOK {
                    panel.URL().and_then(|u| u.path()).map(|p| vec![p.to_string().into()]).unwrap_or_default()
                } else {
                    Vec::new()
                }
            } else {
                let panel = NSOpenPanel::openPanel(mtm);
                panel.setTitle(Some(&ns(&spec.title)));
                panel.setMessage(Some(&ns(&spec.title)));
                panel.setCanChooseFiles(true);
                panel.setCanChooseDirectories(false);
                panel.setAllowsMultipleSelection(spec.multiple);
                if !spec.filters.is_empty() {
                    // Disk images have no fixed extension: allow any file, but
                    // say which kinds are expected.
                    let kinds: Vec<String> = spec.filters.iter().map(|(n, e)| format!("{n} (.{})", e.join(", ."))).collect();
                    panel.setMessage(Some(&ns(&format!("{} — {}", spec.title, kinds.join("; ")))));
                }
                if panel.runModal() == NSModalResponseOK {
                    panel.URLs().iter().filter_map(|u| u.path()).map(|p| p.to_string().into()).collect()
                } else {
                    Vec::new()
                }
            };
            Some(AppAction::Answer(Answer::Picked { purpose: spec.purpose, paths }))
        }
        Effect::Confirm(spec) => {
            let alert = NSAlert::new(mtm);
            alert.setMessageText(&ns(&spec.title));
            alert.setInformativeText(&ns(&spec.message));
            let yes = alert.addButtonWithTitle(&ns(&spec.yes));
            yes.setHasDestructiveAction(spec.destructive);
            alert.addButtonWithTitle(&ns("Cancel"));
            let yes = alert.runModal() == NSAlertFirstButtonReturn;
            Some(AppAction::Answer(Answer::Confirmed { purpose: spec.purpose, yes }))
        }
        Effect::AskText(spec) => {
            let alert = NSAlert::new(mtm);
            alert.setMessageText(&ns(&spec.title));
            alert.setInformativeText(&ns(&spec.message));
            alert.addButtonWithTitle(&ns(&spec.ok));
            alert.addButtonWithTitle(&ns("Cancel"));
            let field = objc2_app_kit::NSTextField::initWithFrame(
                mtm.alloc(),
                objc2_foundation::NSRect::new(objc2_foundation::NSPoint::new(0.0, 0.0), objc2_foundation::NSSize::new(260.0, 24.0)),
            );
            field.setStringValue(&ns(&spec.initial));
            alert.setAccessoryView(Some(&field));
            alert.window().setInitialFirstResponder(Some(&field));
            let ok = alert.runModal() == NSAlertFirstButtonReturn;
            let text = ok.then(|| field.stringValue().to_string());
            Some(AppAction::Answer(Answer::Text { purpose: spec.purpose, text }))
        }
        Effect::Toast(text) => {
            crate::app::toast(&text);
            None
        }
        Effect::Alert { severity, title, message } => {
            let alert = NSAlert::new(mtm);
            alert.setAlertStyle(match severity {
                Severity::Info => NSAlertStyle::Informational,
                Severity::Warning => NSAlertStyle::Warning,
                Severity::Error => NSAlertStyle::Critical,
            });
            alert.setMessageText(&ns(&title));
            alert.setInformativeText(&ns(&message));
            alert.runModal();
            None
        }
        Effect::CaptureMouse(on) => {
            crate::display::capture_mouse(on);
            None
        }
        Effect::Reveal(path) => {
            if let Err(e) = icon_gui_core::model::paths::reveal(&path) {
                crate::app::toast(&format!("Can't show {}: {e}", path.display()));
            }
            None
        }
        Effect::CopyImage(shot) => {
            let pb = NSPasteboard::generalPasteboard();
            pb.clearContents();
            let ok = pb.setData_forType(Some(&NSData::with_bytes(&shot.png)), unsafe { NSPasteboardTypePNG });
            crate::app::toast(if ok { "Screenshot copied" } else { "The screenshot could not be copied" });
            None
        }
        Effect::Quit => {
            crate::app::allow_quit();
            NSApplication::sharedApplication(mtm).terminate(None);
            None
        }
    }
}

#[allow(dead_code)]
fn strings(items: &[String]) -> objc2::rc::Retained<NSArray<NSString>> {
    let v: Vec<_> = items.iter().map(|s| ns(s)).collect();
    NSArray::from_retained_slice(&v)
}
