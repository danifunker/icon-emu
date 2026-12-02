//! What the Printer window shows: the fileserver's printer (a Panasonic
//! KX-P1091, Epson FX-80 compatible) and the tray of finished printouts. The
//! state and the actions live on [`super::app::AppController`]
//! (`AppAction::Print*`), as the web page's printer panel does it.

use crate::model::settings::PrintLook;

/// One finished printout in the tray.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintoutRow {
    pub id: u32,
    /// "#3 · 2 pages · Dec 2, 10:42 · dot matrix, green bar"
    pub caption: String,
    pub pages: usize,
    /// The look it was printed with (each printout keeps its own, like paper).
    pub look: PrintLook,
}

/// The Printer window's contents.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PrinterView {
    pub online: bool,
    /// The printer received a byte in the last half second.
    pub busy: bool,
    /// The fileserver is on (the printer has power).
    pub powered: bool,
    /// The look the next printouts get.
    pub look: PrintLook,
    /// Newest first.
    pub printouts: Vec<PrintoutRow>,
    pub selected: Option<u32>,
    /// The page shown, from 0.
    pub page: usize,
}

impl PrinterView {
    pub fn selected_row(&self) -> Option<&PrintoutRow> {
        let id = self.selected?;
        self.printouts.iter().find(|p| p.id == id)
    }
}

impl PrinterView {
    /// The printer's state in one line.
    pub fn status_line(&self) -> &'static str {
        match (self.powered, self.online, self.busy) {
            (false, _, _) => "Printer: off (the fileserver is off)",
            (true, false, _) => "Printer: off-line",
            (true, true, true) => "Printer: printing…",
            (true, true, false) => "Printer: ready",
        }
    }

    /// "Page 2 of 3", or nothing with no printout chosen.
    pub fn page_label(&self) -> String {
        self.selected_row().map(|r| format!("Page {} of {}", self.page + 1, r.pages)).unwrap_or_default()
    }
}

/// The Printer window's title.
pub const TITLE: &str = "Printer — Panasonic KX-P1091 on the fileserver";
/// How wide pages are drawn (pixels); the preview scales them to fit.
pub const PAGE_PIXELS: u32 = 1020;
/// The tray's buttons: (label, widget id).
pub const TRAY_BUTTONS: &[(&str, &str)] = &[("Save as PDF…", super::ids::cmd::PRINT_SAVE_PDF), ("Delete", super::ids::cmd::PRINT_DELETE), ("Throw Away All…", super::ids::cmd::PRINT_CLEAR)];
/// The looks a new printout can have: (label, widget id), each a toggle.
pub const LOOKS: &[(&str, &str)] = &[
    ("Clean (Courier on Letter)", super::ids::cmd::PRINT_CLEAN),
    ("Green-bar paper", super::ids::cmd::PRINT_GREEN_BAR),
    ("Worn ribbon", super::ids::cmd::PRINT_WORN),
    ("Keep sprocket strips", super::ids::cmd::PRINT_TRACTOR),
];
pub const LOOKS_LABEL: &str = "Look for new printouts:";
pub const RESTYLE: &str = "Give This Printout That Look";
pub const ONLINE: &str = "On-line";
pub const ONLINE_HELP: &str = "Off-line, the ICON waits for the printer, as for a real one";
/// What the preview says with no printouts.
pub const EMPTY: &str = "No printouts yet. Print on the ICON (for example `print /config/boot_message`) and the pages appear here.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_line_follows_power_line_and_paper() {
        let mut v = PrinterView::default();
        assert_eq!(v.status_line(), "Printer: off (the fileserver is off)");
        v.powered = true;
        assert_eq!(v.status_line(), "Printer: off-line");
        v.online = true;
        assert_eq!(v.status_line(), "Printer: ready");
        v.busy = true;
        assert_eq!(v.status_line(), "Printer: printing…");
        assert_eq!(v.page_label(), "");
        v.printouts.push(PrintoutRow { id: 3, caption: String::new(), pages: 2, look: PrintLook::default() });
        v.selected = Some(3);
        v.page = 1;
        assert_eq!(v.page_label(), "Page 2 of 2");
    }
}
