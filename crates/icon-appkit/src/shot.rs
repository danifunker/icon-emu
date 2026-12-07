//! The test hook's `shot:FILE.png`: a window as it is drawn, saved as a PNG
//! (CI keeps it as an artifact, as it does the Windows and Linux apps').
//!
//! AppKit draws the window's controls into a bitmap
//! (`cacheDisplayInRect:toBitmapImageRep:`), but not a layer's own
//! contents, and the ICON's screen is just that: so the screen's frame is
//! drawn in where the screen is, and the reminder pill over it. Nor does it
//! draw a translucent sidebar: the library is drawn in on the window's
//! background colour.

use std::path::Path;

use objc2_app_kit::{NSBezierPath, NSBitmapImageFileType, NSColor, NSGraphicsContext, NSView, NSWindow};
use objc2_core_graphics::{CGContext, CGInterpolationQuality};
use objc2_foundation::{NSDictionary, NSString};


/// A screen in the window: its view, the frame it shows, and its pill.
pub struct Screen<'a> {
    pub view: &'a NSView,
    pub picture: &'a icon_gui_core::controller::app::Picture,
    pub pill: Option<&'a NSView>,
}

/// Save `window` as drawn. `screen` is drawn in where it is; each of
/// `plain` (views on a translucent sidebar, which AppKit does not draw into
/// a snapshot) on the window's background colour.
pub fn save(window: &NSWindow, screen: Option<Screen>, plain: &[&NSView], path: &Path) -> Result<(), String> {
    let content = window.contentView().ok_or("the window has no content view")?;
    // The frame view around the content: the title bar and toolbar too.
    // SAFETY: the content view is in the window, and its superview (the
    // window's frame view) lives as long as the window.
    let base = unsafe { content.superview() }.unwrap_or(content);
    let content = &base;
    let bounds = content.bounds();
    if bounds.size.width < 1.0 || bounds.size.height < 1.0 {
        return Err("the window has no size".into());
    }
    let rep = content.bitmapImageRepForCachingDisplayInRect(bounds).ok_or("no bitmap for the window")?;
    content.cacheDisplayInRect_toBitmapImageRep(bounds, &rep);
    let ctx = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep).ok_or("no graphics context for the bitmap")?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&ctx));
    for v in plain.iter().filter(|v| !v.isHiddenOrHasHiddenAncestor()) {
        let shown = v.visibleRect();
        let r = v.convertRect_toView(shown, Some(content));
        NSColor::windowBackgroundColor().setFill();
        NSBezierPath::fillRect(r);
        if let Some(pic) = v.bitmapImageRepForCachingDisplayInRect(shown) {
            v.cacheDisplayInRect_toBitmapImageRep(shown, &pic);
            pic.drawInRect(r);
        }
    }
    if let Some(s) = screen.filter(|s| !s.view.isHiddenOrHasHiddenAncestor()) {
        // As the layer draws it: square-cornered pixels, or smooth.
        let r = s.view.convertRect_toView(s.view.bounds(), Some(content));
        if let Some(image) = crate::display::rgba_image(s.picture.width, s.picture.height, &s.picture.rgba) {
            let cg = ctx.CGContext();
            CGContext::set_interpolation_quality(Some(&cg), if s.picture.smooth { CGInterpolationQuality::High } else { CGInterpolationQuality::None });
            CGContext::draw_image(Some(&cg), r, Some(&image));
        }
        // The pill: its dark rounded box (a layer's colour) and its text.
        if let Some(p) = s.pill.filter(|p| !p.isHidden()) {
            let pr = p.convertRect_toView(p.bounds(), Some(content));
            NSColor::colorWithWhite_alpha(0.0, 0.72).setFill();
            NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(pr, 10.0, 10.0).fill();
            if let Some(text) = p.bitmapImageRepForCachingDisplayInRect(p.bounds()) {
                p.cacheDisplayInRect_toBitmapImageRep(p.bounds(), &text);
                text.drawInRect(pr);
            }
        }
    }
    ctx.flushGraphics();
    NSGraphicsContext::restoreGraphicsState_class();
    // SAFETY: an empty dictionary is a valid properties dictionary.
    let data = unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }.ok_or("the bitmap could not be made a PNG")?;
    if data.writeToFile_atomically(&NSString::from_str(&path.to_string_lossy()), true) {
        Ok(())
    } else {
        Err("the PNG could not be written".into())
    }
}
