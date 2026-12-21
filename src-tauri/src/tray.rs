//! Menu-bar (tray) icon: a monochrome template image that macOS tints for light and dark menu bars,
//! with a menu for the windows and race start/pause. Accelerators are labels only; the real shortcuts
//! are the global ⌥⇧ hotkeys in `hotkeys.rs`.

use crate::{commands, live};
use race_core::race::RaceCmd;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{App, AppHandle};

pub fn setup(app: &App) -> tauri::Result<()> {
    let item = |id: &str, text: &str, accel: Option<&str>| MenuItem::with_id(app, id, text, true, accel);
    let menu = Menu::with_items(
        app,
        &[
            &item("overlay", "Show/hide overlay", Some("Alt+Shift+O"))?,
            &item("race", "Start/pause race", Some("Alt+Shift+Space"))?,
            &PredefinedMenuItem::separator(app)?,
            &item("planner", "Race plan", None)?,
            &item("routes", "Routes", None)?,
            &item("profile", "Cyclist profile", None)?,
            &PredefinedMenuItem::separator(app)?,
            &item("quit", "Quit RaceWingman", Some("Cmd+Q"))?,
        ],
    )?;
    // Built with an id, the tray stays registered with the app after the builder goes out of scope.
    TrayIconBuilder::with_id("main")
        .icon_templated(tauri::include_image!("icons/tray.png"))
        .tooltip("RaceWingman")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, e| on_menu(app, e.id().as_ref()))
        .build(app)?;
    Ok(())
}

fn on_menu(app: &AppHandle, id: &str) {
    let r = match id {
        "overlay" => commands::toggle_overlay(app),
        "race" => {
            live::dispatch(app, RaceCmd::Toggle);
            Ok(())
        }
        "planner" | "routes" | "profile" => commands::show_window(app, id),
        "quit" => {
            commands::quit_app(app.clone());
            Ok(())
        }
        _ => Ok(()),
    };
    if let Err(e) = r {
        eprintln!("tray {id}: {e}");
    }
}
