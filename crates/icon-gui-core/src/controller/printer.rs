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
