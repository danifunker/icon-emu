//! A form drawn from the controller's fields (`controller::properties::Field`):
//! the Properties window and the New Network wizard share it.

use objc2::rc::Retained;
use objc2::{sel, MainThreadMarker};
use objc2_app_kit::{NSColor, NSFont, NSLayoutAttribute, NSStackView, NSTextField, NSUserInterfaceLayoutOrientation, NSView};
use objc2_foundation::NSArray;

use icon_gui_core::controller::app::AppController;
use icon_gui_core::controller::ids;
use icon_gui_core::controller::properties::{Field, FieldKind};

use crate::ui::{button, checkbox, field, label, manual, ns, popup, Target};

fn stack(mtm: MainThreadMarker, vertical: bool, spacing: f64) -> Retained<NSStackView> {
    let s = NSStackView::stackViewWithViews(&NSArray::new(), mtm);
    s.setOrientation(if vertical { NSUserInterfaceLayoutOrientation::Vertical } else { NSUserInterfaceLayoutOrientation::Horizontal });
    s.setSpacing(spacing);
    s.setAlignment(if vertical { NSLayoutAttribute::Leading } else { NSLayoutAttribute::CenterY });
    s
}

/// One property: the label on the left, the control, help underneath.
/// `wrap`: how wide the text right of the names may be (the form's width
/// less the names); longer notes and help wrap to it.
pub fn field_row(mtm: MainThreadMarker, t: &Target, app: &AppController, f: &Field, wrap: f64) -> Retained<NSView> {
    let enabled = f.enabled.is_yes();
    let control: Retained<NSView> = match &f.kind {
        FieldKind::Choice { options, selected } => {
            let items: Vec<(String, bool)> = options.iter().enumerate().map(|(i, o)| (o.clone(), i == *selected)).collect();
            let p = popup(mtm, &f.id, &items, t);
            p.setEnabled(enabled);
            Retained::into_super(Retained::into_super(Retained::into_super(p)))
        }
        FieldKind::Toggle(on) => {
            let b = checkbox(mtm, "", &f.id, *on, t, sel!(value:));
            b.setEnabled(enabled);
            Retained::into_super(Retained::into_super(b))
        }
        FieldKind::Text { value, monospace } => {
            let tf = field(mtm, &f.id, value, 260.0, t);
            if *monospace {
                tf.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(12.0, 0.0)));
            }
            tf.setEnabled(enabled);
            Retained::into_super(Retained::into_super(tf))
        }
        FieldKind::Path { value, buttons } => {
            let s = stack(mtm, true, 6.0);
            let v = label(mtm, value, 12.0);
            crate::ui::show_whole(&v, 460.0);
            s.addArrangedSubview(&v);
            s.addArrangedSubview(&button_row(mtm, t, app, buttons));
            Retained::into_super(s)
        }
        FieldKind::Toggles(items) => {
            let s = stack(mtm, false, 12.0);
            for (title, id, on) in items {
                s.addArrangedSubview(&checkbox(mtm, title, id, *on, t, sel!(value:)));
            }
            Retained::into_super(s)
        }
        FieldKind::Words(words) => {
            let rows = stack(mtm, true, 6.0);
            for half in 0..2 {
                let r = stack(mtm, false, 6.0);
                for (i, w) in words.iter().enumerate().skip(half * 8).take(8) {
                    r.addArrangedSubview(&label(mtm, &format!("w{i}"), 11.0));
                    let tf = field(mtm, &ids::nvram_word(i), &format!("{w:04X}"), 50.0, t);
                    tf.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(11.5, 0.0)));
                    r.addArrangedSubview(&tf);
                }
                rows.addArrangedSubview(&r);
            }
            Retained::into_super(rows)
        }
        FieldKind::Note { text, warn } => {
            let l = wrapping(mtm, text, 12.0, wrap);
            l.setTextColor(Some(&*(if *warn { NSColor::systemOrangeColor() } else { NSColor::secondaryLabelColor() })));
            l.setSelectable(true);
            Retained::into_super(Retained::into_super(l))
        }
        FieldKind::Report(text) => {
            let l = label(mtm, text, 10.5);
            l.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(10.5, 0.0)));
            l.setSelectable(true);
            Retained::into_super(Retained::into_super(l))
        }
        FieldKind::Buttons(buttons) => Retained::into_super(button_row(mtm, t, app, buttons)),
    };
    let right = stack(mtm, true, 3.0);
    right.addArrangedSubview(&control);
    if let Some(h) = f.help.as_ref().filter(|h| !h.is_empty()) {
        let l = wrapping(mtm, h, 11.0, wrap);
        l.setTextColor(Some(&NSColor::secondaryLabelColor()));
        right.addArrangedSubview(&l);
    }
    if let Some(why) = f.enabled.reason() {
        let l = wrapping(mtm, why, 11.0, wrap);
        l.setTextColor(Some(&NSColor::systemOrangeColor()));
        right.addArrangedSubview(&l);
    }
    let row = stack(mtm, false, 14.0);
    row.setAlignment(NSLayoutAttribute::FirstBaseline);
    let name: Retained<NSTextField> = label(mtm, &f.label, 12.0);
    name.setAlignment(objc2_app_kit::NSTextAlignment::Right);
    name.setTextColor(Some(&NSColor::secondaryLabelColor()));
    manual(&name);
    name.widthAnchor().constraintEqualToConstant(120.0).setActive(true);
    row.addArrangedSubview(&name);
    row.addArrangedSubview(&right);
    Retained::into_super(row)
}

/// A label that wraps at `width` (a status line with a fingerprint is longer
/// than the form is wide).
fn wrapping(mtm: MainThreadMarker, text: &str, size: f64, width: f64) -> Retained<NSTextField> {
    let l = NSTextField::wrappingLabelWithString(&ns(text), mtm);
    l.setFont(Some(&NSFont::systemFontOfSize(size)));
    l.setSelectable(false);
    l.setPreferredMaxLayoutWidth(width);
    l.widthAnchor().constraintLessThanOrEqualToConstant(width).setActive(true);
    l
}

/// Someone is busy with `window`'s form: a menu is open (a popup's list:
/// the run loop is tracking it), or a text field holds text not yet sent
/// (its value differs from the one in `fields`). Building the form again
/// now would close the menu or lose what is being typed.
pub fn busy(window: &objc2_app_kit::NSWindow, fields: &[Field]) -> bool {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSRunLoop, NSString};
    let tracking = NSRunLoop::currentRunLoop().currentMode().is_some_and(|m| &*m == unsafe { objc2_app_kit::NSEventTrackingRunLoopMode });
    if tracking {
        return true;
    }
    // A text field being edited: the window's field editor has the keyboard.
    let Some(r) = window.firstResponder() else { return false };
    let Ok(editor) = r.downcast::<objc2_app_kit::NSText>() else { return false };
    let owner: Option<Retained<AnyObject>> = unsafe { msg_send![&*editor, delegate] };
    let Some(owner) = owner else { return false };
    let id: Option<Retained<NSString>> = unsafe { msg_send![&*owner, identifier] };
    let typed = editor.string().to_string();
    let id = id.map(|i| i.to_string()).unwrap_or_default();
    match fields.iter().find(|f| f.id == id).map(|f| &f.kind) {
        Some(FieldKind::Text { value, .. }) => *value != typed,
        _ => true,
    }
}

/// The buttons side by side, in more than one line when they would be wider
/// than the form (the Boot ROM's four).
pub fn button_row(mtm: MainThreadMarker, t: &Target, app: &AppController, buttons: &[(String, String)]) -> Retained<NSStackView> {
    const WIDE: f64 = 520.0;
    let lines = stack(mtm, true, 6.0);
    let mut s = stack(mtm, false, 6.0);
    let mut used = 0.0;
    for (title, id) in buttons {
        let b = button(mtm, title, id, t, sel!(act:));
        if let Some(a) = app.action_for(id) {
            let e = app.enabled(&a);
            b.setEnabled(e.is_yes());
            b.setToolTip(e.reason().map(ns).as_deref());
        }
        let w = b.fittingSize().width;
        if used > 0.0 && used + 6.0 + w > WIDE {
            lines.addArrangedSubview(&s);
            s = stack(mtm, false, 6.0);
            used = 0.0;
        }
        used += if used > 0.0 { 6.0 + w } else { w };
        s.addArrangedSubview(&b);
    }
    lines.addArrangedSubview(&s);
    lines
}

