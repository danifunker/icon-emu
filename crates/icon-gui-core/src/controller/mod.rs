//! Controllers, shared by every shell (AppKit now; Win32 and GTK 4 next).
//!
//! The contract is IRIS's: a shell sends `Action`s, carries out the
//! [`Effect`]s it gets back, and routes any [`Answer`] to the controller that
//! asked, carrying the spec's `purpose`.

pub mod app;
pub mod chrome;
pub mod files;
pub mod ids;
pub mod keys;
pub mod nvram;
pub mod properties;
pub mod script;
pub mod pacer;
pub mod printer;

use std::path::PathBuf;

/// The shape every controller shares.
pub trait Controller {
    /// User intents, such as `Power(slot)` or `EjectFloppy`.
    type Action;

    /// Handle one user intent.
    fn apply(&mut self, action: Self::Action) -> Vec<Effect>;

    /// Called by the shell on its frame timer (60 times a second): runs the
    /// machines for one frame and does the periodic work.
    fn tick(&mut self) -> Vec<Effect>;
}

/// What a value-carrying control (a checkbox, a pop-up, a text field)
/// reports; `AppController::value_action` turns it into an action by the
/// control's widget id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlValue {
    Bool(bool),
    /// A pop-up's choice, by position.
    Index(usize),
    Text(String),
}

/// Whether a control can be used now, and if not, why. The reason is the
/// tooltip a disabled control shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Enabled {
    Yes,
    No(String),
}

impl Enabled {
    pub fn is_yes(&self) -> bool {
        matches!(self, Enabled::Yes)
    }

    pub fn reason(&self) -> Option<&str> {
        match self {
            Enabled::Yes => None,
            Enabled::No(r) => Some(r),
        }
    }

    /// `Yes` when `ok`, otherwise `No(reason())`.
    pub fn when(ok: bool, reason: impl FnOnce() -> String) -> Self {
        if ok {
            Enabled::Yes
        } else {
            Enabled::No(reason())
        }
    }
}

/// How serious a message is; the shell picks the icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Info,
    Warning,
    Error,
}

/// Something only the shell can do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// An open or save file dialog (`spec.save`).
    PickFile(PickSpec),
    Confirm(ConfirmSpec),
    /// A one-line text prompt.
    AskText(TextSpec),
    /// A transient message (the status line).
    Toast(String),
    /// A message the user must dismiss.
    Alert { severity: Severity, title: String, message: String },
    /// Take the mouse (hide the pointer, report relative motion) or give it back.
    CaptureMouse(bool),
    /// Show a file in the host's file manager (`model::paths::reveal`).
    Reveal(PathBuf),
    /// Put a screenshot on the clipboard, and say so ("Screenshot copied").
    CopyImage(crate::model::media::Screenshot),
    /// Quit the application; every guard (disks written back) passed.
    Quit,
}

/// The user's answer to an [`Effect`] that asked something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// A file dialog closed; empty when cancelled.
    Picked { purpose: &'static str, paths: Vec<PathBuf> },
    Confirmed { purpose: &'static str, yes: bool },
    /// A text prompt closed; `None` when cancelled.
    Text { purpose: &'static str, text: Option<String> },
}

impl Answer {
    pub fn purpose(&self) -> &'static str {
        match self {
            Answer::Picked { purpose, .. } | Answer::Confirmed { purpose, .. } | Answer::Text { purpose, .. } => purpose,
        }
    }
}

/// A file picker; `purpose` says which action the answer belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickSpec {
    pub purpose: &'static str,
    pub title: String,
    /// `(name, extensions)` pairs; empty means any file.
    pub filters: Vec<(String, Vec<String>)>,
    pub save: bool,
    /// Allow choosing several files.
    pub multiple: bool,
    /// The name a save dialog suggests; empty for none.
    pub file_name: String,
}

impl PickSpec {
    pub fn open(purpose: &'static str, title: impl Into<String>) -> Self {
        Self { purpose, title: title.into(), filters: Vec::new(), save: false, file_name: String::new(), multiple: false }
    }

    pub fn save(purpose: &'static str, title: impl Into<String>, file_name: impl Into<String>) -> Self {
        Self { save: true, file_name: file_name.into(), ..Self::open(purpose, title) }
    }

    pub fn filter(mut self, name: impl Into<String>, exts: &[&str]) -> Self {
        self.filters.push((name.into(), exts.iter().map(|e| e.to_string()).collect()));
        self
    }
}

/// A yes/no question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmSpec {
    pub purpose: &'static str,
    pub title: String,
    pub message: String,
    /// The label of the button that answers yes.
    pub yes: String,
    /// Yes destroys something (the shell may colour the button).
    pub destructive: bool,
}

/// A one-line text prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextSpec {
    pub purpose: &'static str,
    pub title: String,
    pub message: String,
    /// The text the field starts with.
    pub initial: String,
    /// The label of the button that accepts.
    pub ok: String,
}
