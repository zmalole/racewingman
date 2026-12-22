use tauri::Manager;

mod capture_loop;
mod commands;
mod hotkeys;
mod live;
mod overlay;
#[cfg(target_os = "macos")]
mod panel;
mod profile;
mod routes;
mod state;
mod tray;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(state::AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::get_plan,
            commands::set_plan,
            commands::default_inputs,
            commands::simulate,
            profile::profile_get,
            profile::profile_add,
            profile::profile_remove,
            profile::profile_clear,
            profile::open_profile,
            routes::routes_get,
            routes::route_selected,
            routes::routes_add,
            routes::routes_paste,
            routes::routes_fetch,
            routes::routes_clear,
            routes::routes_adopt,
            routes::routes_select,
            routes::routes_remove,
            routes::open_routes,
            commands::race_get,
            commands::race_cmd,
            commands::overlay_zoom,
            commands::overlay_zoom_get,
            commands::open_planner,
            commands::open_overlay,
            commands::close_overlay,
            commands::quit_app
        ])
        .setup(|app| {
            overlay::setup(app)?;
            // Closing a window hides it, so "Open planner" / "Open overlay" and the Dock can bring it back.
            for label in ["planner", "overlay", "profile", "routes"] {
                if let Some(w) = app.get_webview_window(label) {
                    let hw = w.clone();
                    w.on_window_event(move |e| {
                        if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                            api.prevent_close();
                            let _ = hw.hide();
                        }
                    });
                }
            }
            hotkeys::setup(app);
            tray::setup(app)?;
            profile::load(app.handle());
            routes::load(app.handle());
            live::load_plan(app.handle());
            live::start(app.handle().clone());
            capture_loop::start(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building RaceWingman")
        .run(|app, event| {
            // Dock icon click: bring back every hidden window.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                let _ = commands::show_overlay(app);
                let _ = commands::show_planner(app);
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (app, event);
        });
}
