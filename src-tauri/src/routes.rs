//! Route library: route files (GPX or FIT), pasted Rouvy geometry or MyWhoosh links the user added, and which one the planner plans.
//! Saved in `routes.json`. `routes:changed` carries the list; `route:selected` carries the
//! route the planner should use (or `null` when the selected route was removed).

use crate::profile::hash;
use crate::state::AppState;
use race_core::{fit, gpx, mywhoosh, route, rouvy};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_store::StoreExt;

const STORE: &str = "routes.json";
/// Points in the list's mini profile.
const SPARK: usize = 80;

#[derive(Clone, Serialize, Deserialize)]
pub struct RouteEntry {
    /// Content hash: the same route is never added twice.
    pub id: String,
    pub name: String,
    /// Unix seconds when added.
    pub added: u64,
    /// Metres
    pub total: f64,
    /// Metres of climbing
    pub gain: f64,
    /// Altitude every 50 m.
    pub alt: Vec<f64>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Library {
    pub routes: Vec<RouteEntry>,
    pub selected: Option<String>,
}

/// One row of the routes window (no full profile).
#[derive(Serialize)]
pub struct RouteSummary {
    id: String,
    name: String,
    added: u64,
    total: f64,
    gain: f64,
    /// Altitude at `SPARK` evenly spaced points.
    spark: Vec<f64>,
}

#[derive(Serialize)]
pub struct RoutesView {
    /// Newest first.
    routes: Vec<RouteSummary>,
    selected: Option<String>,
}

/// What the planner plans.
#[derive(Clone, Serialize)]
pub struct SelectedRoute {
    id: String,
    name: String,
    alt: Vec<f64>,
}

#[derive(Serialize)]
pub struct AddResult {
    view: RoutesView,
    added: usize,
    dup: Vec<String>,
    /// "file: reason"
    failed: Vec<String>,
    /// Name the added (or duplicate) route got, for single-route imports.
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    /// Imported, but something looks off.
    #[serde(skip_serializing_if = "Option::is_none")]
    warning: Option<String>,
}

fn now_s() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Route file (GPX or FIT) → altitude every 50 m.
fn parse(name: &str, bytes: &[u8]) -> Result<Vec<f64>, String> {
    let pts = if name.to_lowercase().ends_with(".gpx") {
        gpx::parse_gpx(&String::from_utf8_lossy(bytes))
    } else {
        fit::parse_fit(bytes).map(|f| f.recs)
    }
    .map_err(|e| e.to_string())?;
    let r = route::build_route(&pts).map_err(|e| e.to_string())?;
    Ok(route::route_alt(&r))
}

fn entry(id: String, name: String, alt: Vec<f64>) -> Result<RouteEntry, String> {
    let r = route::route_from_alt(&alt).map_err(|e| e.to_string())?;
    Ok(RouteEntry {
        id,
        name,
        added: now_s(),
        total: r.total,
        gain: r.gain,
        alt,
    })
}

/// "big-race.gpx" → "big-race"
fn title(file: &str) -> String {
    match file.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && matches!(ext.to_lowercase().as_str(), "gpx" | "fit") => stem.into(),
        _ => file.into(),
    }
}

fn spark(alt: &[f64]) -> Vec<f64> {
    if alt.len() <= SPARK {
        return alt.to_vec();
    }
    (0..SPARK).map(|i| alt[i * (alt.len() - 1) / (SPARK - 1)]).collect()
}

fn view(lib: &Library) -> RoutesView {
    let mut routes: Vec<RouteSummary> = lib
        .routes
        .iter()
        .map(|r| RouteSummary {
            id: r.id.clone(),
            name: r.name.clone(),
            added: r.added,
            total: r.total,
            gain: r.gain,
            spark: spark(&r.alt),
        })
        .collect();
    routes.sort_by(|a, b| b.added.cmp(&a.added));
    RoutesView {
        routes,
        selected: lib.selected.clone(),
    }
}

fn selected_of(lib: &Library) -> Option<SelectedRoute> {
    let id = lib.selected.as_ref()?;
    let r = lib.routes.iter().find(|r| &r.id == id)?;
    Some(SelectedRoute {
        id: r.id.clone(),
        name: r.name.clone(),
        alt: r.alt.clone(),
    })
}

/// Save, tell the routes window, and the planner too if the selection moved.
fn changed(app: &AppHandle, lib: &Library, selection_moved: bool) -> RoutesView {
    if let Ok(s) = app.store(STORE) {
        s.set("library", json!(lib));
        let _ = s.save();
    }
    let v = view(lib);
    let _ = app.emit("routes:changed", &v);
    if selection_moved {
        let _ = app.emit("route:selected", selected_of(lib));
    }
    v
}

/// At launch: the library saved last time.
pub fn load(app: &AppHandle) {
    let lib: Library = app
        .store(STORE)
        .ok()
        .and_then(|s| s.get("library"))
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    *app.state::<AppState>().routes.lock().unwrap() = lib;
}

#[tauri::command]
pub fn routes_get(state: State<'_, AppState>) -> RoutesView {
    view(&state.routes.lock().unwrap())
}

/// The route the planner should plan, if any.
#[tauri::command]
pub fn route_selected(state: State<'_, AppState>) -> Option<SelectedRoute> {
    selected_of(&state.routes.lock().unwrap())
}

/// Add route files; ones already in the library are skipped. With nothing selected yet,
/// the first new route gets selected so the planner has something to plan.
#[tauri::command]
pub fn routes_add(app: AppHandle, state: State<'_, AppState>, files: Vec<(String, Vec<u8>)>) -> AddResult {
    let mut lib = state.routes.lock().unwrap();
    let (mut added, mut dup, mut failed) = (0, Vec::new(), Vec::new());
    let mut first_new = None;
    for (name, bytes) in files {
        let id = hash(&bytes);
        if lib.routes.iter().any(|r| r.id == id) {
            dup.push(name);
            continue;
        }
        match parse(&name, &bytes).and_then(|alt| entry(id.clone(), title(&name), alt)) {
            Ok(e) => {
                lib.routes.push(e);
                first_new.get_or_insert(id);
                added += 1;
            }
            Err(e) => failed.push(format!("{name}: {e}")),
        }
    }
    let select = lib.selected.is_none() && first_new.is_some();
    if select {
        lib.selected = first_new;
    }
    let view = if added > 0 {
        changed(&app, &lib, select)
    } else {
        view(&lib)
    };
    AddResult {
        view,
        added,
        dup,
        failed,
        name: None,
        warning: None,
    }
}

/// Add a route from a pasted Rouvy geometry API response (`{"geometry":[…]}`).
#[tauri::command]
pub fn routes_paste(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    text: String,
) -> Result<AddResult, String> {
    let name = match name.trim() {
        "" => "Pasted route".to_string(),
        n => n.to_string(),
    };
    let text = text.trim();
    let id = hash(text.as_bytes());
    if state.routes.lock().unwrap().routes.iter().any(|r| r.id == id) {
        // Already there: reported as a duplicate without parsing.
        return add_one(&app, &state, id, name, &[], None);
    }
    let pts = rouvy::parse_geometry(text).map_err(|e| e.to_string())?;
    add_one(&app, &state, id, name, &pts, None)
}

/// Add one parsed route unless a route with this id is already in the library.
/// With nothing selected yet, the new route gets selected.
fn add_one(
    app: &AppHandle,
    state: &AppState,
    id: String,
    name: String,
    pts: &[fit::TrackPoint],
    warning: Option<String>,
) -> Result<AddResult, String> {
    let mut lib = state.routes.lock().unwrap();
    if lib.routes.iter().any(|r| r.id == id) {
        return Ok(AddResult {
            view: view(&lib),
            added: 0,
            dup: vec![name.clone()],
            failed: vec![],
            name: Some(name),
            warning: None,
        });
    }
    let r = route::build_route(pts).map_err(|e| e.to_string())?;
    lib.routes.push(entry(id.clone(), name.clone(), route::route_alt(&r))?);
    let select = lib.selected.is_none();
    if select {
        lib.selected = Some(id);
    }
    let view = changed(app, &lib, select);
    Ok(AddResult {
        view,
        added: 1,
        dup: vec![],
        failed: vec![],
        name: Some(name),
        warning,
    })
}

async fn get(client: &reqwest::Client, url: &str, site: &str) -> Result<String, String> {
    let res = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Couldn’t reach {site}: {}", e.without_url()))?;
    let status = res.status();
    if !status.is_success() {
        return Err(format!("{site} returned {}", status.as_u16()));
    }
    res.text()
        .await
        .map_err(|e| format!("Couldn’t read the {site} response: {}", e.without_url()))
}

/// Add a route from a MyWhoosh event link or a mywhooshinfo.com route link: the event API names
/// the course page, and the course page carries the profile. This is the app's only outbound HTTP.
#[tauri::command]
pub async fn routes_fetch(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    url: String,
) -> Result<AddResult, String> {
    let client = reqwest::Client::builder()
        .user_agent("RaceWingman")
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let (event, course) = match mywhoosh::parse_link(&url).map_err(|e| e.to_string())? {
        mywhoosh::Link::Route(u) => (None, u),
        mywhoosh::Link::Event(id) => {
            let json = get(&client, &mywhoosh::event_api_url(&id), "MyWhoosh").await?;
            let e = mywhoosh::parse_event(&json).map_err(|e| e.to_string())?;
            let Ok(mywhoosh::Link::Route(u)) = mywhoosh::parse_link(&e.course_url) else {
                return Err(format!(
                    "The event’s course details link isn’t a mywhooshinfo.com route: {}",
                    e.course_url
                ));
            };
            (Some(e), u)
        }
    };
    let html = get(&client, &course, "mywhooshinfo.com").await?;
    let profile = mywhoosh::parse_route_page(&html).map_err(|e| e.to_string())?;

    let typed = name.trim();
    let name = [
        Some(typed.to_string()),
        event.as_ref().map(|e| e.name.clone()),
        profile.name.clone(),
    ]
    .into_iter()
    .flatten()
    .find(|n| !n.trim().is_empty())
    .unwrap_or_else(|| "MyWhoosh route".into());

    let course_m = profile.points.iter().filter_map(|p| p.dist).fold(0.0, f64::max);
    let warning = event.as_ref().and_then(|e| {
        let ev = e.distance_m?;
        let laps = if e.laps > 1 {
            format!(" ({} laps)", e.laps)
        } else {
            String::new()
        };
        ((ev - course_m).abs() > 0.03 * ev).then(|| {
            format!(
                "The event is {:.1} km{laps} but the course profile is {:.1} km: check laps.",
                ev / 1000.0,
                course_m / 1000.0
            )
        })
    });
    add_one(
        &app,
        &state,
        hash(profile.data.as_bytes()),
        name,
        &profile.points,
        warning,
    )
}

/// Planner saves from before the library existed: keep the route the planner already had.
#[tauri::command]
pub fn routes_adopt(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    alt: Vec<f64>,
) -> Result<SelectedRoute, String> {
    let mut lib = state.routes.lock().unwrap();
    let id = hash(&serde_json::to_vec(&alt).map_err(|e| e.to_string())?);
    if !lib.routes.iter().any(|r| r.id == id) {
        lib.routes.push(entry(id.clone(), title(&name), alt)?);
    }
    lib.selected = Some(id);
    changed(&app, &lib, true);
    selected_of(&lib).ok_or_else(|| "route not saved".into())
}

/// Plan this route: select it and bring the planner forward.
#[tauri::command]
pub fn routes_select(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<RoutesView, String> {
    let v = {
        let mut lib = state.routes.lock().unwrap();
        if !lib.routes.iter().any(|r| r.id == id) {
            return Err("This route is no longer in the list".into());
        }
        let moved = lib.selected.as_ref() != Some(&id);
        lib.selected = Some(id);
        changed(&app, &lib, moved)
    };
    crate::commands::show_planner(&app)?;
    Ok(v)
}

/// Remove a route; if it was the planned one, the planner is left with no route.
#[tauri::command]
pub fn routes_remove(app: AppHandle, state: State<'_, AppState>, id: String) -> RoutesView {
    let mut lib = state.routes.lock().unwrap();
    lib.routes.retain(|r| r.id != id);
    let moved = lib.selected.as_ref() == Some(&id);
    if moved {
        lib.selected = None;
    }
    changed(&app, &lib, moved)
}

/// Remove every route; the planner is left with no route.
#[tauri::command]
pub fn routes_clear(app: AppHandle, state: State<'_, AppState>) -> RoutesView {
    let mut lib = state.routes.lock().unwrap();
    lib.routes.clear();
    let moved = lib.selected.take().is_some();
    changed(&app, &lib, moved)
}

#[tauri::command]
pub fn open_routes(app: AppHandle) -> Result<(), String> {
    crate::commands::show_window(&app, "routes")
}
