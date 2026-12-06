//! The main window's toolbar, after IRIS: icon buttons with tooltips from
//! `AppController::toolbar()`, enabled through `validateToolbarItem:`.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol};
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSMenu, NSMenuItem, NSMenuToolbarItem, NSToolbar, NSToolbarDelegate, NSToolbarItem, NSUserInterfaceItemIdentification};
use objc2_foundation::{NSArray, NSCopying, NSString};

use icon_gui_core::controller::chrome::{ToolItem, Toolbar};

use crate::ui::{ns, Target};

thread_local! {
    /// What the toolbar shows (set before it asks for items), and its target.
    static MODEL: RefCell<Option<(Toolbar, Retained<Target>)>> = const { RefCell::new(None) };
}

fn flexible() -> Retained<NSString> {
    unsafe { objc2_app_kit::NSToolbarFlexibleSpaceItemIdentifier }.copy()
}

fn ids(t: &Toolbar) -> Retained<NSArray<NSString>> {
    let mut v = vec![
        unsafe { objc2_app_kit::NSToolbarToggleSidebarItemIdentifier }.copy(),
        unsafe { objc2_app_kit::NSToolbarSidebarTrackingSeparatorItemIdentifier }.copy(),
    ];
    v.extend(t.leading.iter().map(|i| ns(i.id)));
    v.push(flexible());
    v.extend(t.trailing.iter().map(|i| ns(i.id)));
    NSArray::from_retained_slice(&v)
}

fn make_item(mtm: MainThreadMarker, it: &ToolItem, target: &Target) -> Retained<NSToolbarItem> {
    let id = ns(it.id);
    let item: Retained<NSToolbarItem> = if it.menu.is_empty() {
        let item = NSToolbarItem::initWithItemIdentifier(mtm.alloc(), &id);
        unsafe {
            item.setTarget(Some(target));
            item.setAction(Some(sel!(act:)));
        }
        item
    } else {
        let m = NSMenuToolbarItem::initWithItemIdentifier(mtm.alloc(), &id);
        let menu = NSMenu::new(mtm);
        for (title, cmd) in &it.menu {
            if title.is_empty() {
                menu.addItem(&NSMenuItem::separatorItem(mtm));
                continue;
            }
            let action = if cmd.starts_with("key.") { sel!(strip:) } else { sel!(act:) };
            let mi = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &ns(title), Some(action), &ns("")) };
            unsafe { mi.setTarget(Some(target)) };
            mi.setIdentifier(Some(&ns(cmd)));
            menu.addItem(&mi);
        }
        m.setMenu(&menu);
        m.setShowsIndicator(true);
        Retained::into_super(m)
    };
    item.setLabel(&ns(it.label));
    item.setPaletteLabel(&ns(it.label));
    item.setToolTip(Some(&ns(&it.tooltip)));
    if let Some(img) = crate::glyphs::image(it.icon, it.label, 15.0) {
        item.setImage(Some(&img));
    }
    item
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ICONToolbarDelegate"]
    pub struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSToolbarDelegate for Delegate {
        #[unsafe(method_id(toolbar:itemForItemIdentifier:willBeInsertedIntoToolbar:))]
        fn item(&self, _toolbar: &NSToolbar, id: &NSString, _insert: bool) -> Option<Retained<NSToolbarItem>> {
            let key = id.to_string();
            MODEL.with(|m| {
                let m = m.borrow();
                let (t, target) = m.as_ref()?;
                let it = t.leading.iter().chain(&t.trailing).find(|i| i.id == key)?;
                Some(make_item(self.mtm(), it, target))
            })
        }

        #[unsafe(method_id(toolbarDefaultItemIdentifiers:))]
        fn defaults(&self, _toolbar: &NSToolbar) -> Retained<NSArray<NSString>> {
            MODEL.with(|m| m.borrow().as_ref().map(|(t, _)| ids(t))).unwrap_or_default()
        }

        #[unsafe(method_id(toolbarAllowedItemIdentifiers:))]
        fn allowed(&self, _toolbar: &NSToolbar) -> Retained<NSArray<NSString>> {
            MODEL.with(|m| m.borrow().as_ref().map(|(t, _)| ids(t))).unwrap_or_default()
        }
    }
);

/// A toolbar showing `model`; keep the delegate alive with it.
pub fn new(mtm: MainThreadMarker, model: Toolbar, target: &Target) -> (Retained<NSToolbar>, Retained<Delegate>) {
    MODEL.with(|m| *m.borrow_mut() = Some((model, objc2::Message::retain(target))));
    let delegate: Retained<Delegate> = unsafe { msg_send![Delegate::alloc(mtm), init] };
    let tb = NSToolbar::initWithIdentifier(mtm.alloc(), &ns("ICONMainToolbar"));
    tb.setDelegate(Some(objc2::runtime::ProtocolObject::from_ref(&*delegate)));
    tb.setDisplayMode(objc2_app_kit::NSToolbarDisplayMode::IconOnly);
    (tb, delegate)
}

/// Bring tooltips (and the diskette menu's title) up to date.
pub fn refresh(tb: &NSToolbar, model: Toolbar) {
    for item in tb.items().iter() {
        let id = item.itemIdentifier().to_string();
        if let Some(it) = model.leading.iter().chain(&model.trailing).find(|i| i.id == id) {
            item.setToolTip(Some(&ns(&it.tooltip)));
            // Record becomes Stop.
            let was = MODEL.with(|m| m.borrow().as_ref().and_then(|(t, _)| t.leading.iter().chain(&t.trailing).find(|i| i.id == id).map(|i| i.icon)));
            if was != Some(it.icon) {
                item.setImage(crate::glyphs::image(it.icon, it.label, 15.0).as_deref());
            }
        }
    }
    MODEL.with(|m| {
        if let Some((t, _)) = &mut *m.borrow_mut() {
            *t = model;
        }
    });
}
