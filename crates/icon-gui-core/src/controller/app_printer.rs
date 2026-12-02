//! The Printer window's actions on [`AppController`] (see `controller::printer`).

use std::path::PathBuf;

use icon_core::network::FILESERVER;

use super::{alert, AppAction, AppController};
use crate::controller::printer::{PrinterView, PrintoutRow};
use crate::controller::{Answer, ConfirmSpec, Effect, PickSpec};
use crate::model::settings::PrintLook;

pub(super) const PICK_PDF: &str = "print-pdf";
pub(super) const CONFIRM_CLEAR: &str = "print-clear";

/// A finished printout: the bytes the ICON sent, kept as a file.
#[derive(Debug, Clone)]
pub(super) struct Printout {
    id: u32,
    time: String,
    pages: usize,
    data: Vec<u8>,
    /// The look it came out with; kept beside it as `N.json`.
    look: PrintLook,
}

/// The tray and the Printer window's state.
#[derive(Debug, Clone, Default)]
pub(super) struct PrinterState {
    pub(super) printouts: Vec<Printout>,
    open: bool,
    selected: Option<u32>,
    pub(super) page: usize,
}

fn pages_of(data: &[u8]) -> usize {
    icon_printer::interpret(data).pages.len().max(1)
}

impl AppController {
    /// Where printouts are kept: `printouts/` beside the settings file.
    fn printouts_dir(&self) -> PathBuf {
        self.data_dir().join("printouts")
    }

    /// Read the tray back from the printouts folder.
    pub(super) fn load_printouts(&mut self) {
        let dir = self.printouts_dir();
        let Ok(rd) = std::fs::read_dir(&dir) else { return };
        let mut outs: Vec<Printout> = rd
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                let id: u32 = p.file_stem()?.to_str()?.parse().ok()?;
                (p.extension()? == "prn").then_some(())?;
                let data = std::fs::read(&p).ok()?;
                let look = std::fs::read(p.with_extension("json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(self.settings.print_look);
                let time = e
                    .metadata()
                    .and_then(|m| m.modified())
                    .map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%b %-d, %H:%M").to_string())
                    .unwrap_or_default();
                Some(Printout { id, time, pages: pages_of(&data), data, look })
            })
            .collect();
        outs.sort_by_key(|o| o.id);
        self.printer.printouts = outs;
    }

    fn printout(&self, id: u32) -> Option<&Printout> {
        self.printer.printouts.iter().find(|o| o.id == id)
    }

    // ---- Read accessors -------------------------------------------------------

    /// The Printer window's contents, while it is open.
    pub fn printer(&self) -> Option<PrinterView> {
        if !self.printer.open {
            return None;
        }
        Some(PrinterView {
            online: self.settings.printer_online,
            busy: self.net.printer_busy(FILESERVER),
            powered: self.net.is_on(FILESERVER),
            look: self.settings.print_look,
            printouts: self
                .printer
                .printouts
                .iter()
                .rev()
                .map(|o| PrintoutRow {
                    id: o.id,
                    caption: format!("#{} · {} page{} · {} · {}", o.id, o.pages, if o.pages == 1 { "" } else { "s" }, o.time, o.look.describe()),
                    pages: o.pages,
                    look: o.look,
                })
                .collect(),
            selected: self.printer.selected,
            page: self.printer.page,
        })
    }

    /// One page of a printout drawn `width` pixels wide in its own look:
    /// (width, height, RGBA).
    pub fn printout_page(&self, id: u32, page: usize, width: u32) -> Option<(u32, u32, Vec<u8>)> {
        let o = self.printout(id)?;
        Some(icon_printer::preview(&icon_printer::interpret(&o.data), page, &o.look.options(), width))
    }

    fn save_look(&self, o: &Printout) {
        let _ = std::fs::write(self.printouts_dir().join(format!("{}.json", o.id)), serde_json::to_vec(&o.look).unwrap_or_default());
    }

    // ---- The printer ------------------------------------------------------------

    /// Collect a finished print job from the fileserver's printer.
    pub(super) fn collect_printout(&mut self, fx: &mut Vec<Effect>) {
        if !self.net.is_on(FILESERVER) {
            return;
        }
        let data = self.net.take_printout(FILESERVER);
        if data.is_empty() {
            return;
        }
        let id = self.printer.printouts.last().map_or(1, |o| o.id + 1);
        let dir = self.printouts_dir();
        if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(dir.join(format!("{id}.prn")), &data)) {
            eprintln!("printouts: {}: {e}", dir.display());
        }
        let pages = pages_of(&data);
        let time = chrono::Local::now().format("%b %-d, %H:%M").to_string();
        let out = Printout { id, time, pages, data, look: self.settings.print_look };
        self.save_look(&out);
        self.printer.printouts.push(out);
        self.printer.selected = Some(id);
        self.printer.page = 0;
        fx.push(Effect::Toast(format!(
            "Printout #{id} ({pages} page{}) is in the Printer window",
            if pages == 1 { "" } else { "s" }
        )));
    }

    // ---- Actions ----------------------------------------------------------------

    pub(super) fn printer_action(&mut self, action: AppAction, fx: &mut Vec<Effect>) {
        match action {
            AppAction::OpenPrinter => {
                self.printer.open = true;
                if self.printer.selected.is_none() {
                    self.printer.selected = self.printer.printouts.last().map(|o| o.id);
                }
            }
            AppAction::ClosePrinter => self.printer.open = false,
            AppAction::PrintoutSelect(id) => {
                if self.printout(id).is_some() {
                    self.printer.selected = Some(id);
                    self.printer.page = 0;
                }
            }
            AppAction::PrintoutPage(page) => {
                let pages = self.printer.selected.and_then(|id| self.printout(id)).map_or(1, |o| o.pages);
                self.printer.page = page.min(pages - 1);
            }
            AppAction::PrintoutSavePdf => {
                let Some(id) = self.printer.selected else { return };
                fx.push(Effect::PickFile(PickSpec::save(PICK_PDF, format!("Save Printout #{id} as PDF"), format!("icon-printout-{id}.pdf")).filter("PDF", &["pdf"])));
            }
            AppAction::PrintoutDelete => {
                let Some(id) = self.printer.selected.take() else { return };
                self.printer.printouts.retain(|o| o.id != id);
                let _ = std::fs::remove_file(self.printouts_dir().join(format!("{id}.prn")));
                let _ = std::fs::remove_file(self.printouts_dir().join(format!("{id}.json")));
                self.printer.selected = self.printer.printouts.last().map(|o| o.id);
                self.printer.page = 0;
            }
            AppAction::PrintoutClear => fx.push(Effect::Confirm(ConfirmSpec {
                purpose: CONFIRM_CLEAR,
                title: "Throw away every printout?".into(),
                message: format!("{} printouts are deleted. Save any you want to keep as PDFs first.", self.printer.printouts.len()),
                yes: "Throw Away".into(),
                destructive: true,
            })),
            AppAction::SetPrinterOnline(on) => {
                self.settings.printer_online = on;
                self.net.set_printer(FILESERVER, on);
                self.save_settings();
            }
            AppAction::SetPrintLook(look) => {
                self.settings.print_look = look;
                self.save_settings();
            }
            AppAction::PrintoutRestyle => {
                let look = self.settings.print_look;
                let Some(id) = self.printer.selected else { return };
                if let Some(o) = self.printer.printouts.iter_mut().find(|o| o.id == id) {
                    o.look = look;
                }
                if let Some(o) = self.printout(id).cloned() {
                    self.save_look(&o);
                }
            }
            _ => {}
        }
    }

    /// Answers to the Printer window's questions; `false` if not ours.
    pub(super) fn printer_answer(&mut self, answer: &Answer, fx: &mut Vec<Effect>) -> bool {
        match answer {
            Answer::Picked { purpose: PICK_PDF, paths } => {
                let (Some(dest), Some(id)) = (paths.first(), self.printer.selected) else { return true };
                let Some(o) = self.printout(id) else { return true };
                let pdf = icon_printer::pdf_titled(&icon_printer::interpret(&o.data), &o.look.options(), &format!("ICON printout #{id} ({})", o.look.describe()));
                match std::fs::write(dest, pdf) {
                    Ok(()) => fx.push(Effect::Toast(format!("Saved {}", dest.display()))),
                    Err(e) => fx.push(alert("The PDF could not be saved", format!("{}: {e}", dest.display()))),
                }
                true
            }
            Answer::Confirmed { purpose: CONFIRM_CLEAR, yes } => {
                if *yes {
                    let dir = self.printouts_dir();
                    for o in self.printer.printouts.drain(..) {
                        let _ = std::fs::remove_file(dir.join(format!("{}.prn", o.id)));
                        let _ = std::fs::remove_file(dir.join(format!("{}.json", o.id)));
                    }
                    self.printer.selected = None;
                    self.printer.page = 0;
                }
                true
            }
            _ => false,
        }
    }
}
