//! Icon meanings (from the controller) to SF Symbols: the only place the Mac
//! app picks glyphs.

use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2_app_kit::{NSFontWeightRegular, NSFontWeightSemibold, NSImage, NSImageSymbolConfiguration};
use objc2_foundation::{NSPoint, NSRect};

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
        Icon::CopyScreenshot => "clipboard", // and a camera on it: `image`
        Icon::SaveScreenshot => "photo.badge.arrow.down",
        Icon::Record => "record.circle",
        Icon::Stop => "stop.circle.fill",
    }
}

/// The glyph for `icon` at `points`, described by `what` for accessibility.
pub fn image(icon: Icon, what: &str, points: f64) -> Option<Retained<NSImage>> {
    let img = sized(symbol(icon), what, points, unsafe { NSFontWeightRegular })?;
    if icon != Icon::CopyScreenshot {
        return Some(img);
    }
    // A camera on a clipboard, as MiSTerKVMS has it: there is no such symbol.
    let camera = sized("camera.fill", what, points * 0.42, unsafe { NSFontWeightSemibold })?;
    let draw = block2::RcBlock::new(move |r: NSRect| -> Bool {
        img.drawInRect(r);
        let c = camera.size();
        let at = NSPoint::new(r.origin.x + (r.size.width - c.width) / 2.0, r.origin.y + (r.size.height - c.height) / 2.0 - r.size.height * 0.06);
        camera.drawInRect(NSRect::new(at, c));
        Bool::YES
    });
    let size = sized(symbol(icon), what, points, unsafe { NSFontWeightRegular })?.size();
    let both = NSImage::imageWithSize_flipped_drawingHandler(size, false, &draw);
    both.setTemplate(true);
    both.setAccessibilityDescription(Some(&ns(what)));
    Some(both)
}

fn sized(symbol: &str, what: &str, points: f64, weight: objc2_app_kit::NSFontWeight) -> Option<Retained<NSImage>> {
    let img = NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns(symbol), Some(&ns(what)))?;
    let cfg = NSImageSymbolConfiguration::configurationWithPointSize_weight(points, weight);
    img.imageWithSymbolConfiguration(&cfg).or(Some(img))
}
