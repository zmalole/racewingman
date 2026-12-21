//! ScreenCaptureKit + Vision (port of Swift `Reader.findWindow`, `Reader.read` and the Vision part of `Reader.ocr`),
//! for any app in `race_core::screen::APPS`.
//!
//! Blocking API: call it from a background thread. ScreenCaptureKit answers on its own queue,
//! so each call waits on a channel with a timeout.

use crate::{CaptureError, Frame, Observation, ScreenApp};
use block2::RcBlock;
use objc2::rc::{autoreleasepool, Retained};
use objc2::AnyThread;
use objc2_core_foundation::{CFDictionary, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    kCGWindowBounds, CGImage, CGPreflightScreenCaptureAccess, CGRectMakeWithDictionaryRepresentation,
    CGRequestScreenCaptureAccess, CGWindowID, CGWindowListCopyWindowInfo, CGWindowListOption,
};
use objc2_foundation::{NSArray, NSDictionary, NSError};
use objc2_screen_capture_kit::{
    SCContentFilter, SCScreenshotManager, SCShareableContent, SCStreamConfiguration, SCWindow,
};
use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel};
use race_core::screen::Region;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Recognition level used live (chosen by measuring both on real Rouvy screenshots).
const LEVEL: Level = Level::Accurate;
const TIMEOUT: Duration = Duration::from_secs(3);
/// Listing all windows is the costly part of a frame: reuse the found window this long (as the Swift app did).
const WINDOW_TTL: Duration = Duration::from_secs(10);
static ASKED: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Last found window and its app. SC objects aren't `Send`; the capture loop is one thread.
    static WINDOW: RefCell<Option<(Retained<SCWindow>, &'static dyn ScreenApp, Instant)>> = const { RefCell::new(None) };
}

/// Vision recognition level: `Accurate` is the Swift app's choice; `Fast` is cheaper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Accurate,
    Fast,
}

/// Ask macOS once per launch; never poll ScreenCaptureKit without permission (that re-triggers the prompt).
fn permitted() -> bool {
    if CGPreflightScreenCaptureAccess() {
        return true;
    }
    if !ASKED.swap(true, Ordering::Relaxed) {
        let _ = CGRequestScreenCaptureAccess();
    }
    false
}

/// The biggest window owned by one of `apps`, with its app.
fn find_window(apps: &[&'static dyn ScreenApp]) -> Result<(Retained<SCWindow>, &'static dyn ScreenApp), CaptureError> {
    let (tx, rx) = mpsc::channel::<Option<Retained<SCShareableContent>>>();
    let block = RcBlock::new(move |c: *mut SCShareableContent, _e: *mut NSError| {
        // SAFETY: ScreenCaptureKit hands over a valid (or null) object for the duration of the call.
        let _ = tx.send(unsafe { Retained::retain(c) });
    });
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(
            true, false, &block,
        )
    };
    let content = rx
        .recv_timeout(TIMEOUT)
        .ok()
        .flatten()
        .ok_or(CaptureError::NoPermission)?;
    let windows = unsafe { content.windows() };
    let area = |w: &SCWindow| {
        let f = unsafe { w.frame() };
        f.size.width * f.size.height
    };
    let mut best: Option<(Retained<SCWindow>, usize)> = None;
    for w in windows.iter() {
        let f = unsafe { w.frame() };
        if f.size.width <= 400.0 || f.size.height <= 300.0 {
            continue;
        }
        let Some(a) = (unsafe { w.owningApplication() }) else {
            continue;
        };
        let name = unsafe { a.applicationName() }.to_string().to_lowercase();
        let bid = unsafe { a.bundleIdentifier() }.to_string().to_lowercase();
        let Some(rank) = apps.iter().position(|app| app.owns_window(&name, &bid)) else {
            continue;
        };
        let better = best
            .as_ref()
            .is_none_or(|(bw, br)| rank < *br || (rank == *br && area(&w) > area(bw)));
        if better {
            best = Some((w, rank));
        }
    }
    best.map(|(w, r)| (w, apps[r])).ok_or(CaptureError::WindowNotFound)
}

/// Screenshot of one window, or of a `crop` of it (shares of the window, origin bottom left), at most
/// ~2400 px on the long side and 2 px per point. A crop of a big window is so much sharper than the
/// whole window shrunk to 2400 px: on a 3008 pt display that's 2 px per point instead of 0.8.
fn shoot(w: &SCWindow, crop: Option<Region>) -> Result<Retained<CGImage>, CaptureError> {
    let f = unsafe { w.frame() };
    let (rx, ry, rw, rh) = crop.unwrap_or((0.0, 0.0, 1.0, 1.0));
    let (cw, ch) = (f.size.width * rw, f.size.height * rh);
    let scale = (2400.0 / cw.max(ch).max(1.0)).min(2.0);
    let filter = unsafe { SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), w) };
    let cfg = unsafe { SCStreamConfiguration::new() };
    unsafe {
        cfg.setWidth((cw * scale) as usize);
        cfg.setHeight((ch * scale) as usize);
        cfg.setShowsCursor(false);
        if crop.is_some() {
            // Points, origin top left of the window.
            cfg.setSourceRect(CGRect::new(
                CGPoint::new(rx * f.size.width, (1.0 - ry - rh) * f.size.height),
                CGSize::new(cw, ch),
            ));
        }
    }
    let (tx, rx) = mpsc::channel::<Option<Retained<CGImage>>>();
    let block = RcBlock::new(move |img: *mut CGImage, _e: *mut NSError| {
        // SAFETY: the image is valid (or null) during the callback; retaining keeps it alive afterwards.
        let _ = tx.send(unsafe { Retained::retain(img) });
    });
    unsafe { SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(&filter, &cfg, Some(&block)) };
    rx.recv_timeout(TIMEOUT)
        .ok()
        .flatten()
        .ok_or(CaptureError::CaptureFailed)
}

/// The second, sharper pass's boxes replace the full pass's ones they overlap; the full pass keeps what it missed.
fn merge(mut obs: Vec<Observation>, zoom: Vec<Observation>) -> Vec<Observation> {
    obs.retain(|o| !zoom.iter().any(|z| overlap(o, z) > 0.5));
    obs.extend(zoom);
    obs
}

/// Boxes of an image of region `r` → whole-window coordinates.
fn place(obs: Vec<Observation>, (rx, ry, rw, rh): Region) -> Vec<Observation> {
    obs.into_iter()
        .map(|o| Observation {
            x: rx + o.x * rw,
            y: ry + o.y * rh,
            w: o.w * rw,
            h: o.h * rh,
            ..o
        })
        .collect()
}

/// Shared area of two boxes over the smaller one's area.
fn overlap(a: &Observation, b: &Observation) -> f64 {
    let w = (a.max_x().min(b.max_x()) - a.x.max(b.x)).max(0.0);
    let h = (a.max_y().min(b.max_y()) - a.y.max(b.y)).max(0.0);
    w * h / (a.w * a.h).min(b.w * b.h).max(1e-9)
}

/// Vision text recognition, without language correction (it "fixes" numbers). With `roi`, only that
/// region (Vision then works on it at a higher zoom); boxes come back in whole-window coordinates.
fn ocr(img: &CGImage, level: Level, roi: Option<Region>) -> Vec<Observation> {
    let req = VNRecognizeTextRequest::new();
    req.setRecognitionLevel(match level {
        Level::Accurate => VNRequestTextRecognitionLevel::Accurate,
        Level::Fast => VNRequestTextRecognitionLevel::Fast,
    });
    req.setUsesLanguageCorrection(false);
    if let Some((x, y, w, h)) = roi {
        unsafe { req.setRegionOfInterest(CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))) };
    }
    let handler = unsafe {
        VNImageRequestHandler::initWithCGImage_options(VNImageRequestHandler::alloc(), img, &NSDictionary::new())
    };
    let as_req: Retained<VNRequest> = Retained::into_super(Retained::into_super(req.clone()));
    if handler
        .performRequests_error(&NSArray::from_retained_slice(&[as_req]))
        .is_err()
    {
        return vec![];
    }
    let Some(results) = req.results() else { return vec![] };
    let obs = results
        .iter()
        .filter_map(|o| {
            let text = o.topCandidates(1).firstObject()?.string().to_string();
            let b = unsafe { o.boundingBox() };
            Some(Observation {
                text,
                x: b.origin.x,
                y: b.origin.y,
                w: b.size.width,
                h: b.size.height,
            })
        })
        .collect();
    place(obs, roi.unwrap_or((0.0, 0.0, 1.0, 1.0)))
}

/// The window's size in points now, from the window server (asking about one window is cheap).
/// None when the window is gone. An `SCWindow` keeps the frame it had when it was listed.
fn live_size(id: CGWindowID) -> Option<CGSize> {
    let list = CGWindowListCopyWindowInfo(CGWindowListOption::OptionIncludingWindow, id)?;
    if list.count() < 1 {
        return None;
    }
    // SAFETY: the window list holds CFDictionary entries; kCGWindowBounds maps to a CGRect dictionary.
    unsafe {
        let info = list.value_at_index(0).cast::<CFDictionary>().as_ref()?;
        let bounds = info
            .value((kCGWindowBounds as *const objc2_core_foundation::CFString).cast())
            .cast::<CFDictionary>()
            .as_ref()?;
        let mut r = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(0.0, 0.0));
        CGRectMakeWithDictionaryRepresentation(Some(bounds), &mut r).then_some(r.size)
    }
}

/// Same window size, give or take a point of rounding.
fn same_size(a: CGSize, b: CGSize) -> bool {
    (a.width - b.width).abs() <= 1.0 && (a.height - b.height).abs() <= 1.0
}

/// The app window to read: the cached one while fresh and the same size, else a new search
/// (shots and crops are sized from the frame the window was found with).
fn window(apps: &[&'static dyn ScreenApp]) -> Result<(Retained<SCWindow>, &'static dyn ScreenApp), CaptureError> {
    let cached = WINDOW.with_borrow(|c| c.clone()).filter(|(w, _, at)| {
        at.elapsed() < WINDOW_TTL
            && live_size(unsafe { w.windowID() }).is_some_and(|s| same_size(s, unsafe { w.frame() }.size))
    });
    if let Some((w, app, _)) = cached {
        return Ok((w, app));
    }
    let found = find_window(apps);
    WINDOW.with_borrow_mut(|c| *c = found.as_ref().ok().map(|(w, a)| (w.clone(), *a, Instant::now())));
    found
}

/// Full-window OCR, then the app's small-text `detail` region (found from the first pass) shot again
/// as a sharp crop and read on its own. With `save`, writes `<save>.png` and `<save>-detail.png`.
pub fn capture(apps: &[&'static dyn ScreenApp], save: Option<&str>) -> Result<Frame, CaptureError> {
    if !permitted() {
        return Err(CaptureError::NoPermission);
    }
    autoreleasepool(|_| {
        let (mut w, app) = window(apps)?;
        let img = match shoot(&w, None) {
            Ok(img) => img,
            Err(_) => {
                // The cached window may be gone (app closed, window recreated): search again once.
                WINDOW.with_borrow_mut(|c| *c = None);
                w = window(apps)?.0;
                shoot(&w, None)?
            }
        };
        if let Some(s) = save {
            write_png(&img, &format!("{s}.png"));
        }
        let mut obs = ocr(&img, LEVEL, None);
        if let Some(r) = app.detail(&obs) {
            if let Ok(crop) = shoot(&w, Some(r)) {
                if let Some(s) = save {
                    write_png(&crop, &format!("{s}-detail.png"));
                }
                obs = merge(obs, place(ocr(&crop, LEVEL, None), r));
            }
        }
        Ok(Frame { app, obs })
    })
}

/// Saves an image as PNG (frames for testing the reader); failures are ignored.
fn write_png(img: &CGImage, path: &str) {
    use objc2_core_foundation::{CFString, CFURLPathStyle, CFURL};
    use objc2_image_io::CGImageDestination;
    let Some(url) = CFURL::with_file_system_path(
        None,
        Some(&CFString::from_str(path)),
        CFURLPathStyle::CFURLPOSIXPathStyle,
        false,
    ) else {
        return;
    };
    unsafe {
        let Some(d) = CGImageDestination::with_url(&url, &CFString::from_static_str("public.png"), 1, None) else {
            return;
        };
        d.add_image(img, None);
        d.finalize();
    }
}

/// OCR a PNG file, e.g. a saved app screenshot (for debugging the parser on real frames). A file has
/// no window to shoot again, so the app's `detail` region is read as a zoomed region of the same pixels.
pub fn ocr_png(path: &str, level: Level, app: Option<&dyn ScreenApp>) -> Option<Vec<Observation>> {
    use objc2_core_graphics::{CGColorRenderingIntent, CGDataProvider};
    let c = std::ffi::CString::new(path).ok()?;
    autoreleasepool(|_| {
        let dp = unsafe { CGDataProvider::with_filename(c.as_ptr()) }?;
        let img = unsafe {
            CGImage::with_png_data_provider(
                Some(&dp),
                std::ptr::null(),
                false,
                CGColorRenderingIntent::RenderingIntentDefault,
            )
        }?;
        let obs = ocr(&img, level, None);
        Some(match app.and_then(|a| a.detail(&obs)) {
            Some(r) => merge(obs, ocr(&img, level, Some(r))),
            None => obs,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_size_allows_a_point_of_rounding_only() {
        let s = |w, h| CGSize::new(w, h);
        assert!(same_size(s(1512.0, 945.0), s(1512.0, 945.0)));
        assert!(same_size(s(1512.0, 945.0), s(1512.5, 944.0)));
        assert!(
            !same_size(s(1512.0, 945.0), s(1512.0, 982.0)),
            "full screen adds the title bar height"
        );
        assert!(!same_size(s(1200.0, 800.0), s(1512.0, 982.0)));
    }
}
