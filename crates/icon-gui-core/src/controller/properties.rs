//! Right-click menus and the Properties window, as data, after IRIS's
//! `commands::MenuEntry` and settings schema: the controller says what is in
//! them; every shell draws them with its own widgets (an AppKit menu and
//! form, a GTK popover and preferences page, a Win32 popup menu and dialog).

use super::chrome::Icon;
use super::Enabled;

/// One entry of a shell-drawn menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuEntry {
    /// The widget id the entry stands for (`AppController::action_for`; a
    /// `key.*` id presses and releases an ICON key).
    pub id: String,
    pub label: String,
    pub enabled: Enabled,
    pub checked: bool,
}

/// A menu: sections separated by lines, and submenus.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Menu {
    pub sections: Vec<Vec<MenuEntry>>,
    /// Submenus, after the sections: (title, entries).
    pub submenus: Vec<(String, Vec<MenuEntry>)>,
}

/// How a property is edited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldKind {
    /// One of these; the shell reports the position (`ControlValue::Index`).
    Choice { options: Vec<String>, selected: usize },
    /// On or off (`ControlValue::Bool`).
    Toggle(bool),
    /// Free text, sent when editing ends (`ControlValue::Text`).
    Text { value: String, monospace: bool },
    /// A file or a setting shown as text, with buttons (label, widget id).
    Path { value: String, buttons: Vec<(String, String)> },
    /// Several on/off choices in a row: (label, widget id, on). Each one
    /// reports `ControlValue::Bool` under its own id.
    Toggles(Vec<(String, String, bool)>),
    /// The 16 NVRAM words, each a hex text field (`nvram.word.N`).
    Words([u16; 16]),
    /// A line of text: a warning when `warn`.
    Note { text: String, warn: bool },
    /// Fixed-width text (a report).
    Report(String),
    /// A row of buttons: (label, widget id).
    Buttons(Vec<(String, String)>),
}

/// One property.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// The widget id its value goes to (`AppController::value_action`).
    pub id: String,
    pub label: String,
    /// One line under the control, if any.
    pub help: Option<String>,
    pub kind: FieldKind,
    pub enabled: Enabled,
}

/// A page of the Properties window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub id: &'static str,
    pub title: &'static str,
    /// One line for the section list on the left.
    pub summary: String,
    pub icon: Icon,
    pub fields: Vec<Field>,
}

/// The Properties window: one machine's sections, one of them shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertiesView {
    pub slot: usize,
    pub title: String,
    pub sections: Vec<Section>,
    pub selected: usize,
}

impl Field {
    pub fn new(id: impl Into<String>, label: impl Into<String>, kind: FieldKind) -> Self {
        Self { id: id.into(), label: label.into(), help: None, kind, enabled: Enabled::Yes }
    }

    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    pub fn enabled(mut self, e: Enabled) -> Self {
        self.enabled = e;
        self
    }
}
