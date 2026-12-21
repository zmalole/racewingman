//! Overlay window behaviour: a floating panel on macOS (see `panel.rs`), zoom (content and window
//! scale together, kept on screen), and the window frame remembered between launches.

use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::{App, AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewWindow, WindowEvent};
use tauri_plugin_store::StoreExt;

const STORE: &str = "overlay.json";
/// Zoom steps; 1.0 is the window size from tauri.conf.json (Swift went up to 250%).
const LEVELS: [f64; 13] = [0.6, 0.7, 0.8, 0.9, 1.0, 1.1, 1.25, 1.4, 1.6, 1.8, 2.0, 2.2, 2.5];
/// The frame moved or resized since the last save.
static DIRTY: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Zoom {
    In,
    Out,
    Reset,
}

/// Window position and size, logical px.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Frame {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("overlay")
}

fn frame(w: &WebviewWindow) -> Option<Frame> {
    let sf = w.scale_factor().ok()?;
    let p = w.outer_position().ok()?.to_logical::<f64>(sf);
    let s = w.inner_size().ok()?.to_logical::<f64>(sf);
    Some(Frame {
        x: p.x,
        y: p.y,
        w: s.width,
        h: s.height,
    })
}

/// Work areas (without menu bar and Dock) of all monitors, logical px: (x, y, w, h).
fn work_areas(w: &WebviewWindow) -> Vec<(f64, f64, f64, f64)> {
    w.available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| {
            let (a, sf) = (m.work_area(), m.scale_factor());
            (
                a.position.x as f64 / sf,
                a.position.y as f64 / sf,
                a.size.width as f64 / sf,
                a.size.height as f64 / sf,
            )
        })
        .collect()
}

/// The saved frame, if its top-left still lies on a monitor (displays can change between races).
fn saved_frame(app: &AppHandle, w: &WebviewWindow) -> Option<Frame> {
    let f: Frame = serde_json::from_value(app.store(STORE).ok()?.get("frame")?).ok()?;
    work_areas(w)
        .iter()
        .any(|&(x, y, aw, ah)| f.x >= x - 1.0 && f.y >= y - 1.0 && f.x < x + aw - 40.0 && f.y < y + ah - 40.0)
        .then_some(f)
}

pub fn setup(app: &mut App) -> tauri::Result<()> {
    let Some(w) = app.get_webview_window("overlay") else {
        return Ok(());
    };
    #[cfg(target_os = "macos")]
    if let Ok(ns) = w.ns_window() {
        // SAFETY: setup runs on the main thread and `ns` is this window's live NSWindow.
        unsafe { crate::panel::make_overlay_panel(ns) };
    }
    #[cfg(not(target_os = "macos"))]
    {
        w.set_always_on_top(true)?;
        w.set_visible_on_all_workspaces(true)?;
    }
    let h = app.handle();
    let z = app
        .store(STORE)
        .ok()
        .and_then(|s| s.get("zoom"))
        .and_then(|v| v.as_f64())
        .unwrap_or(1.0);
    match saved_frame(h, &w) {
        // The saved size already includes the zoom: only zoom the page.
        Some(f) => {
            let _ = w.set_size(LogicalSize::new(f.w, f.h));
            let _ = w.set_position(LogicalPosition::new(f.x, f.y));
            let _ = w.set_zoom(z);
            *h.state::<AppState>().zoom.lock().unwrap() = z;
        }
        None if z != 1.0 => apply(h, &w, 1.0, z),
        None => {}
    }
    w.on_window_event(|e| {
        if matches!(e, WindowEvent::Moved(_) | WindowEvent::Resized(_)) {
            DIRTY.store(true, Ordering::Relaxed);
        }
    });
    // Save the frame at most twice a second, after it settles.
    let app = h.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(500));
        if !DIRTY.swap(false, Ordering::Relaxed) {
            continue;
        }
        let (Some(w), Ok(s)) = (window(&app), app.store(STORE)) else {
            continue;
        };
        if let Some(f) = frame(&w) {
            s.set("frame", serde_json::to_value(f).unwrap());
            let _ = s.save();
        }
    });
    Ok(())
}

/// Next zoom level, nearest step in that direction.
fn step(cur: f64, z: Zoom) -> f64 {
    match z {
        Zoom::Reset => 1.0,
        Zoom::In => LEVELS
            .iter()
            .copied()
            .find(|&l| l > cur + 1e-9)
            .unwrap_or(LEVELS[LEVELS.len() - 1]),
        Zoom::Out => LEVELS
            .iter()
            .rev()
            .copied()
            .find(|&l| l < cur - 1e-9)
            .unwrap_or(LEVELS[0]),
    }
}

/// Fit a frame into a work area: no bigger than it, shifted left/up only as far as needed.
fn fit(f: Frame, (ax, ay, aw, ah): (f64, f64, f64, f64)) -> Frame {
    let (w, h) = (f.w.min(aw), f.h.min(ah));
    Frame {
        x: f.x.min(ax + aw - w).max(ax),
        y: f.y.min(ay + ah - h).max(ay),
        w,
        h,
    }
}

/// Scale the page and resize the window by the same factor, so the layout looks the same, just bigger.
/// The window stays inside the screen it's on (Swift kept it within the visible frame too).
fn apply(app: &AppHandle, w: &WebviewWindow, from: f64, to: f64) {
    if let Some(f) = frame(w) {
        let want = Frame {
            w: f.w * to / from,
            h: f.h * to / from,
            ..f
        };
        let area = w.current_monitor().ok().flatten().map(|m| {
            let (a, sf) = (m.work_area(), m.scale_factor());
            (
                a.position.x as f64 / sf,
                a.position.y as f64 / sf,
                a.size.width as f64 / sf,
                a.size.height as f64 / sf,
            )
        });
        let g = area.map_or(want, |a| fit(want, a));
        let _ = w.set_size(LogicalSize::new(g.w, g.h));
        if (g.x, g.y) != (f.x, f.y) {
            let _ = w.set_position(LogicalPosition::new(g.x, g.y));
        }
    }
    let _ = w.set_zoom(to);
    *app.state::<AppState>().zoom.lock().unwrap() = to;
}

/// Current zoom level (1.0 = 100%).
pub fn level(app: &AppHandle) -> f64 {
    *app.state::<AppState>().zoom.lock().unwrap()
}

/// Zoom one step (header buttons, keys and ⌥⇧ hotkeys); returns the new level and tells the overlay.
pub fn zoom(app: &AppHandle, z: Zoom) -> f64 {
    let cur = level(app);
    let Some(w) = window(app) else { return cur };
    let to = step(cur, z);
    if to == cur {
        return cur;
    }
    apply(app, &w, cur, to);
    if let Ok(s) = app.store(STORE) {
        s.set("zoom", to);
        let _ = s.save();
    }
    let _ = app.emit("overlay:zoom", to);
    to
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_through_levels_and_stops_at_the_ends() {
        assert_eq!(step(1.0, Zoom::In), 1.1);
        assert_eq!(step(1.0, Zoom::Out), 0.9);
        assert_eq!(step(2.0, Zoom::In), 2.2);
        assert_eq!(step(2.5, Zoom::In), 2.5);
        assert_eq!(step(0.6, Zoom::Out), 0.6);
        assert_eq!(step(1.17, Zoom::In), 1.25);
        assert_eq!(step(1.6, Zoom::Reset), 1.0);
    }

    #[test]
    fn zoomed_window_stays_on_screen() {
        let area = (0.0, 25.0, 1440.0, 875.0); // a laptop screen below the menu bar
                                               // Grows in place when there's room.
        let f = fit(
            Frame {
                x: 80.0,
                y: 80.0,
                w: 705.0,
                h: 639.0,
            },
            area,
        );
        assert_eq!((f.x, f.y, f.w, f.h), (80.0, 80.0, 705.0, 639.0));
        // Near the right/bottom edge: shifted left/up just enough.
        let f = fit(
            Frame {
                x: 1000.0,
                y: 500.0,
                w: 705.0,
                h: 639.0,
            },
            area,
        );
        assert_eq!((f.x, f.y), (735.0, 261.0));
        // Bigger than the screen: shrunk to it.
        let f = fit(
            Frame {
                x: 0.0,
                y: 25.0,
                w: 1175.0,
                h: 1065.0,
            },
            area,
        );
        assert_eq!((f.w, f.h, f.y), (1175.0, 875.0, 25.0));
    }
}
