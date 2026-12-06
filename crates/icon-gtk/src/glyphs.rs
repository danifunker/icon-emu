//! The shared icon set (`icon-gui-core/assets/icons/*.svg`) as GTK
//! paintables, after IRIS's: the controller says what an icon means
//! (`chrome::Icon`), the art is baked into icon-gui-core (`Icon::svg`), and
//! this draws it with resvg. GTK loads SVG through gdk-pixbuf, whose SVG
//! loader is a separate package on several distributions; a missing one
//! would mean no icons at all.
//!
//! What is rendered is a mask: [`SvgArt`] implements `GtkSymbolicPaintable`,
//! so GTK hands it the colour the widget is drawn in and the glyph follows
//! the theme, light and dark, a dimmed or insensitive control, and the
//! `icon-good` / `icon-bad` classes, with no redraw of ours.

use std::cell::{Cell, RefCell};

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use gtk4 as gtk;
use icon_gui_core::controller::chrome::{Glyph, Icon};

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct SvgArt {
        pub svg: RefCell<&'static str>,
        /// The size the art is laid out at, in logical pixels.
        pub size: Cell<i32>,
        /// The last mask rendered, with the pixel size it was rendered for.
        pub mask: RefCell<Option<(u32, u32, gdk::Texture)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for SvgArt {
        const NAME: &'static str = "IconSvgArt";
        type Type = super::SvgArt;
        type Interfaces = (gdk::Paintable, gtk::SymbolicPaintable);
    }

    impl ObjectImpl for SvgArt {}

    impl PaintableImpl for SvgArt {
        fn intrinsic_width(&self) -> i32 {
            self.size.get()
        }

        fn intrinsic_height(&self) -> i32 {
            self.size.get()
        }

        fn flags(&self) -> gdk::PaintableFlags {
            gdk::PaintableFlags::STATIC_SIZE
        }

        /// Drawn by something with no symbolic colour to give: mid grey,
        /// which reads on light and dark alike.
        fn snapshot(&self, snapshot: &gdk::Snapshot, width: f64, height: f64) {
            self.obj().snapshot_symbolic(snapshot, width, height, &[gdk::RGBA::new(0.5, 0.5, 0.5, 1.0)]);
        }
    }

    impl SymbolicPaintableImpl for SvgArt {
        fn snapshot_symbolic(&self, snapshot: &gdk::Snapshot, width: f64, height: f64, colors: &[gdk::RGBA]) {
            if width <= 0.0 || height <= 0.0 {
                return;
            }
            let Some(snapshot) = snapshot.downcast_ref::<gtk::Snapshot>() else { return };
            // Rendered at the device's scale, so it stays sharp on HiDPI.
            let scale = 2.0;
            let Some(mask) = self.mask(width * scale, height * scale) else { return };
            let bounds = graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
            // The glyph's alpha masks a flat fill of the widget's own colour.
            snapshot.push_mask(gsk::MaskMode::Alpha);
            snapshot.append_texture(&mask, &bounds);
            snapshot.pop();
            snapshot.append_color(colors.first().unwrap_or(&gdk::RGBA::BLACK), &bounds);
            snapshot.pop();
        }
    }

    impl SvgArt {
        fn mask(&self, width: f64, height: f64) -> Option<gdk::Texture> {
            let (w, h) = (width.round().max(1.0) as u32, height.round().max(1.0) as u32);
            if let Some((cw, ch, tex)) = self.mask.borrow().as_ref() {
                if *cw == w && *ch == h {
                    return Some(tex.clone());
                }
            }
            let tex = super::render(&self.svg.borrow(), w, h)?;
            *self.mask.borrow_mut() = Some((w, h, tex.clone()));
            Some(tex)
        }
    }
}

glib::wrapper! {
    /// One piece of the shared line art, drawn in the widget's own colour.
    pub struct SvgArt(ObjectSubclass<imp::SvgArt>) @implements gdk::Paintable, gtk::SymbolicPaintable;
}

impl SvgArt {
    pub fn new(svg: &'static str, size: i32) -> Self {
        let art: Self = glib::Object::new();
        let imp = art.imp();
        *imp.svg.borrow_mut() = svg;
        imp.size.set(size.max(1));
        art
    }
}

/// Render `svg` into a `w` x `h` texture. Premultiplied RGBA, as tiny-skia
/// leaves it and as `MemoryFormat::R8g8b8a8Premultiplied` reads it.
fn render(svg: &str, w: u32, h: u32) -> Option<gdk::Texture> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(w, h)?;
    let size = tree.size();
    let scale = (w as f32 / size.width()).min(h as f32 / size.height());
    let dx = (w as f32 - size.width() * scale) / 2.0;
    let dy = (h as f32 - size.height() * scale) / 2.0;
    resvg::render(&tree, tiny_skia::Transform::from_translate(dx, dy).pre_scale(scale, scale), &mut pixmap.as_mut());
    let bytes = glib::Bytes::from_owned(pixmap.take());
    Some(gdk::MemoryTexture::new(w as i32, h as i32, gdk::MemoryFormat::R8g8b8a8Premultiplied, &bytes, w as usize * 4).upcast())
}

fn image_of(svg: &'static str, size: i32, description: &str) -> gtk::Image {
    let image = gtk::Image::from_paintable(Some(&SvgArt::new(svg, size)));
    image.set_pixel_size(size);
    if !description.is_empty() {
        image.update_property(&[gtk::accessible::Property::Label(description)]);
    }
    image
}

/// An icon meaning's glyph at `size` logical pixels; `description` is its
/// accessible name (the tooltip, as on the other platforms).
pub fn image(icon: Icon, size: i32, description: &str) -> gtk::Image {
    image_of(icon.svg(), size, description)
}

/// One of the window's own glyphs.
pub fn glyph(g: Glyph, size: i32) -> gtk::Image {
    image_of(g.svg(), size, "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_renders() {
        use resvg::{tiny_skia, usvg};
        use Icon::*;
        let icons = [Power, Capture, FullScreen, Keys, Diskette, HardDisk, Files, Printer, Nvram, Network, Trouble, Fileserver, Workstation, Add, Remove, Rom, Monitor, Properties, CopyScreenshot, SaveScreenshot, Record, Stop];
        let glyphs = [Glyph::Sidebar, Glyph::ChevronDown, Glyph::ChevronRight, Glyph::Dot, Glyph::Check, Glyph::Folder, Glyph::File, Glyph::TextFile, Glyph::Up, Glyph::Refresh];
        for svg in icons.iter().map(|i| i.svg()).chain(glyphs.iter().map(|g| g.svg())) {
            let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).expect("parses");
            let mut px = tiny_skia::Pixmap::new(32, 32).unwrap();
            resvg::render(&tree, tiny_skia::Transform::from_scale(32.0 / 24.0, 32.0 / 24.0), &mut px.as_mut());
            assert!(px.data().chunks(4).any(|p| p[3] > 0), "draws nothing: {svg}");
        }
    }
}
