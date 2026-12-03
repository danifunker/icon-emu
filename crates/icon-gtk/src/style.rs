//! The app's own CSS: the few things the theme has no class for. Colours
//! come from libadwaita's palette (`@accent_color`, `@success_color`...), so
//! light and dark appearance both work; the ICON's screen stays black.

use gtk::gdk;
use gtk4 as gtk;

const CSS: &str = "
.icon-screen { background-color: #000000; }
/* A toolbar button whose mode is on (exclusive mode, full screen, power). */
button.icon-on { background-color: alpha(@accent_bg_color, 0.28); }
/* Status-bar lights and library glyphs. */
.icon-good { color: @success_color; }
.icon-bad { color: @error_color; }
.icon-faint { opacity: 0.35; }
.icon-accent { color: @accent_color; }
.icon-status { padding: 2px 8px; border-top: 1px solid alpha(currentColor, 0.12); }
.icon-status button { min-height: 22px; min-width: 22px; padding: 2px; }
.icon-toast { color: @accent_color; }
.icon-mono { font-family: monospace; }
/* The summary's label column. */
.icon-key { opacity: 0.6; }
/* A menu entry built from the controller's model. */
.icon-menu button { padding: 4px 10px; min-height: 26px; }
.icon-menu-heading { font-weight: bold; opacity: 0.6; padding: 6px 10px 2px 10px; }
/* A disabled control that still shows its reason (window::set_enabled). */
.icon-disabled { opacity: 0.45; }
button.icon-disabled:hover, button.icon-disabled:active { background-color: transparent; background-image: none; box-shadow: none; }
button.suggested-action.icon-disabled:hover, button.pill.icon-disabled:hover { background-color: @accent_bg_color; }
/* A chevron pointing back. */
.icon-flip { transform: scaleX(-1); }
.icon-section-row { padding: 6px 4px; }
.icon-printout { background-color: alpha(currentColor, 0.06); }
";

pub fn load() {
    let Some(display) = gdk::Display::default() else { return };
    let provider = gtk::CssProvider::new();
    provider.load_from_string(CSS);
    gtk::style_context_add_provider_for_display(&display, &provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
}
