//! Per-machine windows and modes on [`AppController`]: the NVRAM editor
//! (`controller::nvram`), typing text in at the ICON's pace, and full screen.

use std::time::{Duration, Instant};

use icon_core::network::FILESERVER;
use icon_core::{icon2nv, nvconfig};

use super::{alert, AppAction, AppController};
use crate::controller::nvram::{NvFieldSpec, NvRow, NvramView, FIELDS, GROUPS, ICON2_FIELDS, ICON2_GROUPS, LOADERS};
use crate::controller::{Answer, Effect, PickSpec};

pub(super) const PICK_NV_LOAD: &str = "nvram-load";
pub(super) const PICK_NV_SAVE: &str = "nvram-save";

/// After a line is typed and the keyboard has taken it, wait this long before
/// the next, so a long paste does not overrun QNX's type-ahead.
const LINE_PAUSE: Duration = Duration::from_millis(400);

/// The NVRAM window's state.
#[derive(Debug, Clone, Default)]
pub(super) struct NvramState {
    pub(super) slot: usize,
    /// The last change was refused: why.
    refused: Option<String>,
    /// Said once after a load.
    loaded: Option<String>,
}

/// Text being typed into a machine, a piece at a time.
#[derive(Debug, Clone)]
pub(super) struct Typing {
    slot: usize,
    pub(super) pieces: Vec<String>,
    next: usize,
    wait_until: Instant,
}

/// The Type Text window and what is being typed.
#[derive(Debug, Clone, Default)]
pub(super) struct TypingState {
    pub(super) open: bool,
    pub(super) job: Option<Typing>,
    status: String,
}

impl NvramState {
    pub(super) fn for_slot(slot: usize) -> Self {
        Self { slot, ..Default::default() }
    }
}

impl AppController {
    // ---- NVRAM ----------------------------------------------------------------

    /// The NVRAM window's contents, while it is open.
    pub fn nvram(&self) -> Option<NvramView> {
        let st = self.nvram_window.as_ref()?;
        let slot = st.slot;
        let image = self.net.nvram(slot);
        let icon2 = image.len() == icon2nv::FILE_LEN;
        let (fields, words, other, report, specs, groups): (_, [u16; 16], Vec<String>, String, &[NvFieldSpec], _) = if icon2 {
            let w = icon2nv::from_bin(&image).ok()?;
            (icon2nv::fields(&w), std::array::from_fn(|i| w[i]), Vec::new(), icon2nv::report(&w), ICON2_FIELDS, ICON2_GROUPS)
        } else {
            let w = nvconfig::from_bin(&image).ok()?;
            let other = nvconfig::other_bits(&w).iter().map(|(i, m, v)| format!("w{i}&{m:04X}={v:04X}")).collect();
            (nvconfig::fields(&w), w, other, nvconfig::report(&w), FIELDS, GROUPS)
        };
        let rows = specs
            .iter()
            .filter_map(|spec| {
                let f = fields.iter().find(|f| f.name == spec.name)?;
                Some(NvRow { name: spec.name, label: spec.label, kind: spec.kind, value: f.value.clone(), meaning: f.meaning.clone() })
            })
            .collect::<Vec<_>>();
        let own = self.net.has_own_nvram(slot);
        let mut note = match (own, icon2) {
            (true, false) => "This machine has its own NVRAM, kept in the app's settings as the real chip keeps what is written to it.".to_string(),
            (false, false) => "Built-in settings for this slot. Changing anything gives the machine its own NVRAM.".to_string(),
            (true, true) => "This ICON2 has its own NVRAM, kept in the app's settings. Its expansion card is the one the Expansion card setting names.".to_string(),
            (false, true) => "Built-in settings: a workstation with the I/O card. Changing anything gives this ICON2 its own NVRAM; its expansion card is the one the Expansion card setting names.".to_string(),
        };
        if self.is_on(slot) {
            note += " It is on: the ROM reads the NVRAM at the next power-on.";
        }
        let mut warn = false;
        if let Some(ram) = rows.iter().find(|r| r.name == "ram" && !icon2).map(|r| r.value.clone()) {
            let fitted = self.settings.ram_kb.to_string();
            if own && ram != fitted {
                warn = true;
                note += &format!(
                    " Memory (Machine menu) is {}, but this NVRAM has the ROM test {}: expect a memory error at power-on.",
                    if self.settings.ram_kb == 1024 { "1 MB" } else { "512 KB" },
                    if ram == "1024" { "1 MB".to_string() } else { format!("{ram} KB") }
                );
            }
        }
        if let Some(why) = &st.refused {
            warn = true;
            note = format!("{why} {note}");
        } else if let Some(what) = &st.loaded {
            note = format!("{what} {note}");
        }
        Some(NvramView {
            slot,
            title: format!("NVRAM — {} (node {})", self.machine_label(slot), self.node(slot)),
            rows,
            words,
            other: (!other.is_empty()).then(|| format!("Bits with no known meaning yet: {}. Edit them in the words.", other.join(", "))),
            report,
            note,
            warn,
            own,
            groups,
        })
    }

    /// The node number in a slot's NVRAM (what the ICON calls itself).
    pub(super) fn nvram_node(&self, slot: usize) -> Option<usize> {
        node_in_image(&self.net.nvram(slot))
    }

    fn nvram_set(&mut self, name: &str, value: &str) {
        let Some(slot) = self.nvram_window.as_ref().map(|s| s.slot) else { return };
        let image = self.net.nvram(slot);
        let result = if image.len() == icon2nv::FILE_LEN {
            icon2nv::from_bin(&image).and_then(|mut w| {
                icon2nv::set(&mut w, name, value).map_err(|e| format!("{name}: {e}"))?;
                self.net.set_nvram(slot, &icon2nv::to_bin(&w))
            })
        } else {
            nvconfig::from_bin(&image).and_then(|mut w| {
                nvconfig::set(&mut w, name, value).map_err(|e| format!("{name}: {e}"))?;
                self.net.set_nvram(slot, &nvconfig::to_bin(&w))
            })
        };
        if let Some(st) = &mut self.nvram_window {
            st.loaded = None;
            st.refused = result.as_ref().err().map(|e| format!("Not changed: {e}."));
        }
        if result.is_ok() {
            self.persist_nvram(slot);
        }
    }

    // ---- Typing ---------------------------------------------------------------

    /// The Type Text window's status line, while it is open.
    pub fn typing(&self) -> Option<(&str, bool)> {
        self.typing.open.then_some((self.typing.status.as_str(), self.typing.job.is_some()))
    }

    /// Type the next piece once the keyboard has taken the last one.
    pub(super) fn pump_typing(&mut self) {
        let Some(t) = &mut self.typing.job else { return };
        if !self.net.is_on(t.slot) {
            self.typing.job = None;
            self.typing.status = "Stopped: the machine is off.".into();
            return;
        }
        if self.net.keys_pending(t.slot) > 0 || Instant::now() < t.wait_until {
            return;
        }
        if t.next >= t.pieces.len() {
            self.typing.status = format!("Typed {} line{}.", t.pieces.len(), if t.pieces.len() == 1 { "" } else { "s" });
            self.typing.job = None;
            return;
        }
        let piece = t.pieces[t.next].clone();
        t.next += 1;
        t.wait_until = Instant::now() + LINE_PAUSE;
        self.typing.status = format!("Typing line {} of {}…", t.next, t.pieces.len());
        let slot = t.slot;
        self.net.type_text(slot, &piece);
    }

    /// Start typing `text` into the machine the keyboard goes to. `enter`
    /// presses Enter after every non-empty line (the Type Text window);
    /// without it the text goes in as it is, a line at a time (paste).
    fn start_typing(&mut self, text: &str, enter: bool, fx: &mut Vec<Effect>) {
        let slot = self.key_slot();
        if !self.is_on(slot) {
            fx.push(alert("Nothing to type into", "Power the machine on (and select it) first."));
            return;
        }
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let pieces: Vec<String> = if enter {
            text.lines().filter(|l| !l.trim().is_empty()).map(|l| format!("{l}\r")).collect()
        } else {
            let lines: Vec<&str> = text.split('\n').collect();
            let last = lines.len() - 1;
            lines.iter().enumerate().map(|(i, l)| if i < last { format!("{l}\r") } else { l.to_string() }).filter(|p| !p.is_empty()).collect()
        };
        if pieces.is_empty() {
            return;
        }
        self.typing.status = format!("Typing into {}…", self.machine_label(slot));
        self.typing.job = Some(Typing { slot, pieces, next: 0, wait_until: Instant::now() });
    }

    // ---- Actions ----------------------------------------------------------------

    pub(super) fn machine_action(&mut self, action: AppAction, fx: &mut Vec<Effect>) {
        match action {
            AppAction::OpenNvram(slot) => {
                if slot < self.slots() {
                    self.nvram_window = Some(NvramState::for_slot(slot));
                }
            }
            AppAction::CloseNvram => self.nvram_window = None,
            AppAction::NvramSet { name, value } => self.nvram_set(&name, &value),
            AppAction::NvramToggleLoader(loader) => {
                let Some(row) = self.nvram().and_then(|v| v.rows.into_iter().find(|r| r.name == "loaders")) else { return };
                let on = !row.has_loader(&loader);
                let picked: Vec<&str> = LOADERS.iter().map(|(k, _)| *k).filter(|k| if *k == loader { on } else { row.has_loader(k) }).collect();
                let value = if picked.is_empty() { "none".to_string() } else { picked.join(",") };
                self.nvram_set("loaders", &value);
            }
            AppAction::NvramLoad => fx.push(Effect::PickFile(PickSpec::open(PICK_NV_LOAD, "Load an NVRAM Image (32 bytes)").filter("NVRAM images", &["bin", "nv"]))),
            AppAction::NvramSave => {
                let Some(slot) = self.nvram_window.as_ref().map(|s| s.slot) else { return };
                let node = self.nvram_node(slot).unwrap_or(slot);
                fx.push(Effect::PickFile(PickSpec::save(PICK_NV_SAVE, "Save the NVRAM Image", format!("icon-nvram-node{node}.bin"))));
            }
            AppAction::NvramReset => {
                let Some(slot) = self.nvram_window.as_ref().map(|s| s.slot) else { return };
                let _ = self.net.set_nvram(slot, &[]);
                if let Some(st) = &mut self.nvram_window {
                    st.refused = None;
                    st.loaded = Some("Back to the built-in settings.".into());
                }
                self.persist_nvram(slot);
            }
            AppAction::OpenTyping => self.typing.open = true,
            AppAction::CloseTyping => self.typing.open = false,
            AppAction::TypeLines(text) => self.start_typing(&text, true, fx),
            AppAction::Paste(text) => self.start_typing(&text, false, fx),
            AppAction::StopTyping => {
                if self.typing.job.take().is_some() {
                    self.typing.status = "Stopped.".into();
                }
            }
            AppAction::SetFullScreen(on) => {
                self.full_screen = on && self.is_on(self.selected);
                self.hint_from = std::time::Instant::now();
                if !self.full_screen {
                    self.release_capture(fx);
                }
            }
            _ => {}
        }
    }

    pub(super) fn machine_answer(&mut self, answer: &Answer, fx: &mut Vec<Effect>) -> bool {
        match answer {
            Answer::Picked { purpose: PICK_NV_LOAD, paths } => {
                let (Some(path), Some(slot)) = (paths.first(), self.nvram_window.as_ref().map(|s| s.slot)) else { return true };
                let result = std::fs::read(path).map_err(|e| e.to_string()).and_then(|b| self.net.set_nvram(slot, &b));
                match result {
                    Ok(()) => {
                        if let Some(st) = &mut self.nvram_window {
                            st.refused = None;
                            st.loaded = Some(format!("Loaded {}.", path.file_name().unwrap_or_default().to_string_lossy()));
                        }
                        self.persist_nvram(slot);
                    }
                    Err(e) => fx.push(alert("That NVRAM image could not be loaded", format!("{}: {e}", path.display()))),
                }
                true
            }
            Answer::Picked { purpose: PICK_NV_SAVE, paths } => {
                let (Some(path), Some(slot)) = (paths.first(), self.nvram_window.as_ref().map(|s| s.slot)) else { return true };
                match std::fs::write(path, self.net.nvram(slot)) {
                    Ok(()) => fx.push(Effect::Toast(format!("Saved {}", path.display()))),
                    Err(e) => fx.push(alert("The NVRAM image could not be saved", format!("{}: {e}", path.display()))),
                }
                true
            }
            _ => false,
        }
    }

    /// Full screen: the selected machine's screen fills the display.
    pub fn full_screen(&self) -> bool {
        self.full_screen
    }

    /// Whether the fileserver is the machine in `slot`.
    pub fn is_fileserver(&self, slot: usize) -> bool {
        slot == FILESERVER
    }
}

/// The node number an NVRAM image gives its machine, ICON (32 bytes) or
/// ICON2 (64 bytes).
pub(super) fn node_in_image(image: &[u8]) -> Option<usize> {
    let fields = match image.len() {
        icon2nv::FILE_LEN => icon2nv::fields(&icon2nv::from_bin(image).ok()?),
        _ => nvconfig::fields(&nvconfig::from_bin(image).ok()?),
    };
    fields.iter().find(|f| f.name == "node")?.value.parse().ok()
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::Controller;

    #[test]
    fn an_icon2_gets_its_own_settings_in_the_nvram_window() {
        let dir = std::env::temp_dir().join(format!("icon-gui-core-icon2nv-{}-{:?}", std::process::id(), std::thread::current().id()));
        let (mut a, _) = AppController::with_settings_file(dir.join("settings.json"));
        a.apply(AppAction::AddIcon2Workstation);
        let slot = a.slots() - 1;
        a.apply(AppAction::OpenNvram(slot));
        let v = a.nvram().unwrap();
        let get = |v: &NvramView, n: &str| v.rows.iter().find(|r| r.name == n).map(|r| r.value.clone());
        assert_eq!(v.groups, ICON2_GROUPS);
        assert_eq!((get(&v, "card").as_deref(), get(&v, "scsi").as_deref(), get(&v, "loaders").as_deref()), (Some("io"), Some("yes"), Some("network")));

        a.apply(AppAction::NvramSet { name: "card".into(), value: "video".into() });
        let v = a.nvram().unwrap();
        assert!(v.own && !v.warn, "{}", v.note);
        assert_eq!((get(&v, "card").as_deref(), get(&v, "scsi").as_deref()), (Some("video"), Some("no")));
        assert_eq!(a.settings.nvram.get(&slot).map(|h| h.len()), Some(128), "a 64-byte image in the settings");
        assert_eq!(node_in_image(&a.net.nvram(slot)), Some(a.node(slot)));

        a.apply(AppAction::NvramSet { name: "card".into(), value: "cga".into() });
        assert!(a.nvram().unwrap().warn);
    }
}
