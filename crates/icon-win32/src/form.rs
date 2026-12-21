//! A form drawn from the controller's fields
//! (`controller::properties::Field`): the Properties window and the New
//! Network wizard share it. Each field is a row: its label on the left, the
//! control, then its help (wrapping) and why it is disabled.

use windows::Win32::Foundation::HWND;

use icon_gui_core::controller::app::AppController;
use icon_gui_core::controller::ids;
use icon_gui_core::controller::properties::{Field, FieldKind};
use icon_gui_core::controller::Enabled;

use crate::win::{self, Flow, Kind, Tone, F};

/// The label column's width (device-independent pixels).
const LABEL_W: i32 = 130;

/// A row of buttons at (x, y), each enabled as the controller says; returns
/// the row's height.
pub fn button_row(flow: &Flow, app: &AppController, x: i32, y: i32, buttons: &[(String, String)]) -> i32 {
    // A row wider than the page wraps.
    let right = flow.x + flow.width;
    let (mut bx, mut by) = (x, y);
    for (title, id) in buttons {
        let b = win::control(flow.page, Kind::Button, title, id);
        let bw = win::button_width(flow.dpi, title).max(flow.s(80));
        if bx > x && bx + bw > right {
            bx = x;
            by += flow.s(34);
        }
        win::place(b, bx, by, bw, flow.s(28));
        if let Some(a) = app.action_for(id) {
            win::set_enabled(b, &app.enabled(&a), None);
        }
        bx += bw + flow.s(6);
    }
    by - y + flow.s(28)
}

/// Lay out `fields` down the page.
pub fn fields(flow: &mut Flow, app: &AppController, fields: &[Field]) {
    for f in fields {
        field_row(flow, app, f);
    }
}

fn disable(h: HWND, e: &Enabled) {
    if !e.is_yes() {
        win::set_enabled(h, e, None);
    }
}

fn field_row(flow: &mut Flow, app: &AppController, f: &Field) {
    let fdpi = flow.dpi;
    let s = |d| win::sc(fdpi, d);
    let lx = flow.x;
    let cx = flow.x + s(LABEL_W) + s(14);
    let cw = (flow.x + flow.width - cx).max(s(160));
    let top = flow.y;
    let ch = win::control_height(flow.dpi);
    let mut y = top;
    match &f.kind {
        FieldKind::Choice { options, selected } => {
            let c = win::control(flow.page, Kind::Combo, "", &f.id);
            // Wide enough for the longest choice (and the arrow), up to the page.
            let longest = options.iter().map(|o| win::measure(fdpi, F::Body, o, None).0).max().unwrap_or(0) + s(36);
            win::place(c, cx, y, longest.max(s(420)).min(cw), s(320));
            win::set_combo(c, options, Some(*selected));
            disable(c, &f.enabled);
            y += ch;
        }
        FieldKind::Toggle(on) => {
            let c = win::control(flow.page, Kind::Check, "", &f.id);
            win::place(c, cx, y + s(3), s(22), s(20));
            win::set_check(c, *on);
            disable(c, &f.enabled);
            y += ch;
        }
        FieldKind::Text { value, monospace } => {
            let c = win::control(flow.page, Kind::Field, value, &f.id);
            if *monospace {
                win::set_font(c, F::Mono);
            }
            win::place(c, cx, y, cw.min(s(300)), ch);
            win::set_field(c, value);
            disable(c, &f.enabled);
            y += ch;
        }
        FieldKind::Path { value, buttons } => {
            let v = win::control(flow.page, Kind::ReadOnly, value, "");
            win::set_font(v, F::Body);
            let (_, vh) = win::measure(flow.dpi, F::Body, value, Some(cw));
            win::place(v, cx, y + s(4), cw, vh.max(s(18)));
            y += vh.max(s(18)) + s(8);
            y += button_row(flow, app, cx, y, buttons);
        }
        FieldKind::Toggles(items) => {
            let mut x = cx;
            for (title, id, on) in items {
                let c = win::control(flow.page, Kind::Check, title, id);
                let w = win::measure(flow.dpi, F::Body, title, None).0 + s(28);
                if x + w > cx + cw && x > cx {
                    x = cx;
                    y += ch;
                }
                win::place(c, x, y + s(3), w, s(20));
                win::set_check(c, *on);
                disable(c, &f.enabled);
                x += w + s(14);
            }
            y += ch;
        }
        FieldKind::Words(words) => {
            for half in 0..2 {
                let mut x = cx;
                for (i, w) in words.iter().enumerate().skip(half * 8).take(8) {
                    let (l, _) = flow.label_at(x, y + s(4), s(26), &format!("w{i}"), F::Small, Tone::Dim, false);
                    let _ = l;
                    let e = win::control(flow.page, Kind::Field, &format!("{w:04X}"), &ids::nvram_word(i));
                    win::set_font(e, F::Mono);
                    win::place(e, x + s(26), y, s(54), ch);
                    win::set_field(e, &format!("{w:04X}"));
                    disable(e, &f.enabled);
                    x += s(26) + s(54) + s(8);
                }
                y += ch + s(6);
            }
        }
        FieldKind::Note { text, warn } => {
            let (_, h) = flow.label_at(cx, y + s(4), cw, text, F::Body, if *warn { Tone::Warn } else { Tone::Dim }, false);
            y += h + s(4);
        }
        FieldKind::Report(text) => {
            let saved = flow.y;
            flow.y = y;
            flow.report(cx, text, cw);
            y = flow.y - s(6);
            flow.y = saved;
        }
        FieldKind::Buttons(buttons) => {
            y += button_row(flow, app, cx, y, buttons);
        }
    }
    if let Some(h) = f.help.as_ref().filter(|h| !h.is_empty()) {
        y += s(4);
        let (_, hh) = flow.label_at(cx, y, cw, h, F::Small, Tone::Dim, false);
        y += hh;
    }
    if let Some(why) = f.enabled.reason() {
        y += s(3);
        let (_, hh) = flow.label_at(cx, y, cw, why, F::Small, Tone::Warn, false);
        y += hh;
    }
    if !f.label.is_empty() {
        flow.label_at(lx, top + s(5), s(LABEL_W), &f.label, F::Body, Tone::Dim, true);
    }
    flow.y = y + s(16);
}
