//! Icon meanings (from the controller) to SF Symbols: the only place the Mac
//! app picks glyphs.

use objc2::rc::Retained;
use objc2_app_kit::{NSFontWeightRegular, NSImage, NSImageSymbolConfiguration};

use icon_gui_core::controller::chrome::Icon;

use crate::ui::ns;

pub fn symbol(icon: Icon) -> &'static str {
    match icon {
        Icon::Power => "power",
        Icon::Capture => "cursorarrow.rays",
        Icon::FullScreen => "arrow.up.left.and.arrow.down.right",
        Icon::Keys => "keyboard",
        Icon::Diskette => "externaldrive",
        Icon::HardDisk => "internaldrive",
        Icon::Files => "folder",
        Icon::Printer => "printer",
        Icon::Nvram => "memorychip",
        Icon::Network => "network",
        Icon::Trouble => "exclamationmark.triangle",
        Icon::Fileserver => "server.rack",
        Icon::Workstation => "desktopcomputer",
        Icon::Add => "plus",
        Icon::Remove => "minus",
        Icon::Rom => "cpu",
        Icon::Monitor => "display",
        Icon::Properties => "gearshape",
        Icon::CopyScreenshot => "camera",
        Icon::SaveScreenshot => "photo.badge.arrow.down",
        Icon::Record => "record.circle",
        Icon::Stop => "stop.circle.fill",
    }
}

/// The glyph for `icon` at `points`, described by `what` for accessibility.
pub fn image(icon: Icon, what: &str, points: f64) -> Option<Retained<NSImage>> {
    let img = NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns(symbol(icon)), Some(&ns(what)))?;
    let cfg = NSImageSymbolConfiguration::configurationWithPointSize_weight(points, unsafe { NSFontWeightRegular });
    img.imageWithSymbolConfiguration(&cfg).or(Some(img))
}
