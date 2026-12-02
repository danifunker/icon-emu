//! The desktop apps' shared core: model and controllers, no UI toolkit.
//!
//! Modelled on IRIS's `iris-gui-core` (one controller contract, native shells
//! as thin views): a shell owns an [`controller::app::AppController`], sends
//! it user intents as actions, draws from its read accessors, and carries out
//! the [`controller::Effect`]s it returns (file pickers, confirmations,
//! alerts, mouse capture), replying with another action where the effect has
//! an answer.
//!
//! Rules (as in IRIS):
//! - No toolkit here: no AppKit, GTK or Win32 UI.
//! - Action and Effect enums are exhaustive and shells match them with no `_`
//!   arm, so a new variant fails to compile in every shell that ignores it.
//! - Every control has a stable id ([`controller::ids`]) that each shell sets
//!   as its accessibility identifier.
//! - Keys and shortcuts are data ([`controller::keys`]), never decided in a shell.

pub mod controller;
pub mod model;
