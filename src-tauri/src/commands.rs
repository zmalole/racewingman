use crate::live::{self, RaceView};
use crate::overlay::{self, Zoom};
use crate::state::AppState;
use race_core::race::RaceCmd;
use race_core::{build_plan, defaults, Plan, PlannerInputs, PlannerOutput};
use tauri::{AppHandle, Emitter, Manager, State};

#[tauri::command]
pub fn get_plan(state: State<'_, AppState>) -> Option<Plan> {
    state.plan.lock().unwrap().clone()
}

/// Planner → overlay handoff (replaces “Copy for Mac”).
#[tauri::command]
pub fn set_plan(app: AppHandle, state: State<'_, AppState>, plan: Plan) -> Result<(), String> {
    let old = state.plan.lock().unwrap().replace(plan.clone());
    live::save_plan(&app, &plan);
    app.emit("plan:changed", &plan).map_err(|e| e.to_string())?;
    live::on_plan(&app, old.as_ref(), &plan);
    Ok(())
}

#[tauri::command]
pub fn race_get(state: State<'_, AppState>) -> RaceView {
    live::view_of(&state)
}

/// Start/pause, ±distance, “I'm here”, back to start.
#[tauri::command]
pub fn race_cmd(app: AppHandle, cmd: RaceCmd) -> RaceView {
    live::dispatch(&app, cmd)
}

/// Planner settings (`DEF`) with no route and no power curve.
#[tauri::command]
pub fn default_inputs() -> PlannerInputs {
    defaults::blank()
}

#[tauri::command]
pub fn simulate(inputs: PlannerInputs) -> Result<PlannerOutput, String> {
    build_plan(&inputs).map_err(|e| e.to_string())
}

/// Overlay header zoom buttons: "in", "out" or "reset"; returns the new level.
#[tauri::command]
pub fn overlay_zoom(app: AppHandle, dir: Zoom) -> f64 {
    overlay::zoom(&app, dir)
}

#[tauri::command]
pub fn overlay_zoom_get(app: AppHandle) -> f64 {
    overlay::level(&app)
}

/// Bring the planner back (it hides instead of closing): overlay "…" menu and Dock icon click.
pub fn show_planner(app: &AppHandle) -> Result<(), String> {
    show_window(app, "planner")
}

/// Show, unminimize and focus a window that hides instead of closing.
pub fn show_window(app: &AppHandle, label: &str) -> Result<(), String> {
    let w = app.get_webview_window(label).ok_or(format!("{label} window missing"))?;
    w.unminimize().map_err(|e| e.to_string())?;
    w.show().map_err(|e| e.to_string())?;
    w.set_focus().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_planner(app: AppHandle) -> Result<(), String> {
    show_planner(&app)
}

/// Bring the overlay back (it hides instead of closing): planner button, Dock icon click, ⌥⇧O.
/// No focus: the overlay is a non-activating panel and the cycling app should keep the keyboard.
pub fn show_overlay(app: &AppHandle) -> Result<(), String> {
    let w = app.get_webview_window("overlay").ok_or("overlay window missing")?;
    w.show().map_err(|e| e.to_string())
}

/// Hide the overlay (× in its header, "…" menu, ⌥⇧O); position and zoom are kept.
pub fn hide_overlay(app: &AppHandle) -> Result<(), String> {
    let w = app.get_webview_window("overlay").ok_or("overlay window missing")?;
    w.hide().map_err(|e| e.to_string())
}

/// ⌥⇧O: show the overlay if hidden, hide it otherwise.
pub fn toggle_overlay(app: &AppHandle) -> Result<(), String> {
    let w = app.get_webview_window("overlay").ok_or("overlay window missing")?;
    if w.is_visible().unwrap_or(false) {
        hide_overlay(app)
    } else {
        show_overlay(app)
    }
}

#[tauri::command]
pub fn open_overlay(app: AppHandle) -> Result<(), String> {
    show_overlay(&app)
}

#[tauri::command]
pub fn close_overlay(app: AppHandle) -> Result<(), String> {
    hide_overlay(&app)
}

/// Overlay "…" menu: quit the app.
#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}
