//! Turns the overlay window into a floating, non-activating panel (port of Swift `OverlayPanel`
//! and its AppDelegate setup), the way tauri-nspanel does it:
//! - shows over full-screen apps and on every Space (`FullScreenAuxiliary`, `CanJoinAllSpaces`);
//! - clicking it doesn't take focus from Rouvy (`NonactivatingPanel`), yet it can still become
//!   key so the "I'm here" field takes typing.
//!
//! Tauri's window is a `TaoWindow` (an NSWindow subclass with its own ivars: 536 bytes vs 528 for
//! NSWindow/NSPanel on macOS 27). Swapping an object's class is only sound when both classes have
//! the same instance size, so the panel class is built at runtime as an NSPanel subclass padded to
//! exactly the window's size. tao keeps reading its ivars at their fixed offsets; the padding
//! covers the same bytes and is never touched. If the sizes can't be matched, nothing is swapped
//! and the window just floats on all Spaces (no crash).

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
use objc2::{sel, ClassType};
use objc2_app_kit::{NSPanel, NSStatusWindowLevel, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask};
use std::ffi::CString;

extern "C-unwind" fn yes(_this: &AnyObject, _cmd: Sel) -> Bool {
    Bool::YES
}
extern "C-unwind" fn no(_this: &AnyObject, _cmd: Sel) -> Bool {
    Bool::NO
}

/// An NSPanel subclass whose instances are exactly `size` bytes, or `None` if that's impossible.
fn panel_class(size: usize) -> Option<&'static AnyClass> {
    let name = CString::new(format!("RaceWingmanPanel{size}")).ok()?;
    if let Some(c) = AnyClass::get(&name) {
        return (c.instance_size() == size).then_some(c);
    }
    let base = NSPanel::class();
    // Instance sizes are multiples of 8, so pad with 8-byte ivars.
    let pad = size.checked_sub(base.instance_size()).filter(|p| p % 8 == 0)?;
    let mut b = ClassBuilder::new(&name, base)?;
    for i in 0..pad / 8 {
        b.add_ivar::<u64>(&CString::new(format!("_pad{i}")).ok()?);
    }
    // SAFETY: signatures match `- (BOOL)canBecomeKeyWindow` / `- (BOOL)canBecomeMainWindow`.
    unsafe {
        // Non-activating panels refuse key status by default; we need it for text input.
        b.add_method(sel!(canBecomeKeyWindow), yes as extern "C-unwind" fn(_, _) -> _);
        b.add_method(sel!(canBecomeMainWindow), no as extern "C-unwind" fn(_, _) -> _);
    }
    let c = b.register();
    (c.instance_size() == size).then_some(c)
}

/// Make the Tauri window `ns_window` (an `NSWindow*`) a floating overlay panel. Main thread only.
///
/// # Safety
/// `ns_window` must be a live `NSWindow` from `WebviewWindow::ns_window()`.
pub unsafe fn make_overlay_panel(ns_window: *mut std::ffi::c_void) {
    let obj = ns_window as *mut AnyObject;
    if obj.is_null() {
        return;
    }
    let obj = unsafe { &*obj };
    let size = obj.class().instance_size();
    let swapped = match panel_class(size) {
        Some(cls) => {
            // SAFETY: same instance size, NSPanel is an NSWindow, and we're on the main thread.
            unsafe { AnyObject::set_class(obj, cls) };
            true
        }
        None => {
            eprintln!("overlay: can’t make a panel from a {size}-byte window; it floats without non-activating");
            false
        }
    };
    let Some(win) = (unsafe { Retained::retain(obj as *const AnyObject as *mut NSWindow) }) else {
        return;
    };
    if swapped {
        // SAFETY: the object is now an instance of our NSPanel subclass.
        let panel = unsafe { &*(Retained::as_ptr(&win) as *const NSPanel) };
        panel.setStyleMask(panel.styleMask() | NSWindowStyleMask::NonactivatingPanel);
        panel.setFloatingPanel(true);
        panel.setBecomesKeyOnlyIfNeeded(true);
    }
    win.setHidesOnDeactivate(false);
    win.setLevel(NSStatusWindowLevel);
    win.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary,
    );
    win.orderFrontRegardless();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_class_matches_the_window_size() {
        // TaoWindow is 536 bytes on macOS 27; plain NSWindow/NSPanel 528.
        for size in [536, 528, 552] {
            let c = panel_class(size).expect("panel class");
            assert_eq!(c.instance_size(), size);
            assert!(c.superclass() == Some(NSPanel::class()));
            assert!(c.responds_to(sel!(canBecomeKeyWindow)));
            assert_eq!(
                panel_class(size).map(|c| c as *const _),
                Some(c as *const _),
                "built once, then reused"
            );
        }
        assert!(panel_class(100).is_none(), "smaller than NSPanel: no swap");
        assert!(panel_class(541).is_none(), "not 8-byte aligned: no swap");
    }
}
