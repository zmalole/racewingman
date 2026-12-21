//! Global hotkeys that work while the cycling app has focus: ⌥⇧Space start/pause, ⌥⇧←/→ ±100 m, ⌥⇧↑/↓ ±1 km,
//! ⌥⇧= / ⌥⇧− (or keypad + / −) overlay zoom, ⌥⇧0 reset zoom, ⌥⇧O show/hide the overlay.

use crate::overlay::{self, Zoom};
use crate::{commands, live};
use race_core::race::RaceCmd;
use tauri::App;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

pub fn setup(app: &App) {
    let mods = Some(Modifiers::ALT | Modifiers::SHIFT);
    let keys = [
        (Code::Space, RaceCmd::Toggle),
        (Code::ArrowRight, RaceCmd::Nudge { m: 100.0 }),
        (Code::ArrowLeft, RaceCmd::Nudge { m: -100.0 }),
        (Code::ArrowUp, RaceCmd::Nudge { m: 1000.0 }),
        (Code::ArrowDown, RaceCmd::Nudge { m: -1000.0 }),
    ];
    for (code, cmd) in keys {
        let r = app
            .global_shortcut()
            .on_shortcut(Shortcut::new(mods, code), move |app, _, e| {
                if e.state == ShortcutState::Pressed {
                    live::dispatch(app, cmd);
                }
            });
        if let Err(e) = r {
            eprintln!("hotkey {code:?}: {e}");
        }
    }
    for (code, z) in [
        (Code::Equal, Zoom::In),
        (Code::NumpadAdd, Zoom::In),
        (Code::Minus, Zoom::Out),
        (Code::NumpadSubtract, Zoom::Out),
        (Code::Digit0, Zoom::Reset),
    ] {
        let r = app
            .global_shortcut()
            .on_shortcut(Shortcut::new(mods, code), move |app, _, e| {
                if e.state == ShortcutState::Pressed {
                    overlay::zoom(app, z);
                }
            });
        if let Err(e) = r {
            eprintln!("hotkey {code:?}: {e}");
        }
    }
    let r = app
        .global_shortcut()
        .on_shortcut(Shortcut::new(mods, Code::KeyO), |app, _, e| {
            if e.state == ShortcutState::Pressed {
                let _ = commands::toggle_overlay(app);
            }
        });
    if let Err(e) = r {
        eprintln!("hotkey KeyO: {e}");
    }
}
