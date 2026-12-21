//! Cyclist profile: the rides (FIT files) the power curve is built from.
//! Each ride keeps its own curve, so any ride can be removed later; the profile curve is
//! the best of all of them. Saved in `profile.json`; every change emits `profile:changed`.

use crate::state::AppState;
use race_core::fit;
use race_core::power::{fit_cp, merge_mmp, mmp, power_series, CpFit, Mmp};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_store::StoreExt;

const STORE: &str = "profile.json";

#[derive(Clone, Serialize, Deserialize)]
pub struct Ride {
    /// Content hash of the file: the same file is never added twice.
    pub id: String,
    pub name: String,
    /// Unix seconds of the first record.
    pub start: Option<i64>,
    /// Length of the power series, s.
    pub secs: u32,
    /// Rider weight stored in the file, kg.
    pub weight: Option<f64>,
    pub mmp: Mmp,
}

#[derive(Clone, Serialize)]
pub struct ProfileView {
    /// Newest first.
    pub rides: Vec<Ride>,
    /// Best of all rides.
    pub mmp: Mmp,
    pub cp: Option<CpFit>,
    /// Weight from the newest ride that has one.
    pub weight: Option<f64>,
}

#[derive(Serialize)]
pub struct AddResult {
    pub view: ProfileView,
    pub added: usize,
    /// Already in the profile.
    pub dup: Vec<String>,
    /// Not a FIT file or no power data.
    pub failed: Vec<String>,
}

/// FNV-1a, 64-bit: stable across builds, unlike `DefaultHasher`.
pub fn hash(b: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &x in b {
        h ^= x as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn view(rides: &[Ride]) -> ProfileView {
    let mut rides = rides.to_vec();
    rides.sort_by(|a, b| b.start.cmp(&a.start));
    let merged = merge_mmp(&rides.iter().map(|r| &r.mmp).collect::<Vec<_>>());
    let weight = rides.iter().find_map(|r| r.weight);
    ProfileView {
        cp: fit_cp(&merged),
        mmp: merged,
        weight,
        rides,
    }
}

fn save(app: &AppHandle, rides: &[Ride]) {
    if let Ok(s) = app.store(STORE) {
        s.set("rides", json!(rides));
        let _ = s.save();
    }
}

fn changed(app: &AppHandle, rides: &[Ride]) -> ProfileView {
    save(app, rides);
    let v = view(rides);
    let _ = app.emit("profile:changed", &v);
    v
}

/// At launch: rides saved last time.
pub fn load(app: &AppHandle) {
    let rides: Vec<Ride> = app
        .store(STORE)
        .ok()
        .and_then(|s| s.get("rides"))
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    *app.state::<AppState>().rides.lock().unwrap() = rides;
}

#[tauri::command]
pub fn profile_get(state: State<'_, AppState>) -> ProfileView {
    view(&state.rides.lock().unwrap())
}

/// Add ride FIT files to the profile; files already in it are skipped.
#[tauri::command]
pub fn profile_add(app: AppHandle, state: State<'_, AppState>, files: Vec<(String, Vec<u8>)>) -> AddResult {
    let mut rides = state.rides.lock().unwrap();
    let (mut added, mut dup, mut failed) = (0, Vec::new(), Vec::new());
    for (name, bytes) in files {
        let id = hash(&bytes);
        if rides.iter().any(|r| r.id == id) {
            dup.push(name);
            continue;
        }
        let Ok(f) = fit::parse_fit(&bytes) else {
            failed.push(name);
            continue;
        };
        let s = power_series(&f.recs);
        if s.len() <= 30 || s.iter().all(|&p| p <= 0.0) {
            failed.push(name);
            continue;
        }
        rides.push(Ride {
            id,
            name,
            start: f.info.start,
            secs: s.len() as u32,
            weight: f.info.weight,
            mmp: mmp(&s),
        });
        added += 1;
    }
    let view = if added > 0 { changed(&app, &rides) } else { view(&rides) };
    AddResult {
        view,
        added,
        dup,
        failed,
    }
}

#[tauri::command]
pub fn profile_remove(app: AppHandle, state: State<'_, AppState>, id: String) -> ProfileView {
    let mut rides = state.rides.lock().unwrap();
    rides.retain(|r| r.id != id);
    changed(&app, &rides)
}

/// Remove every ride.
#[tauri::command]
pub fn profile_clear(app: AppHandle, state: State<'_, AppState>) -> ProfileView {
    let mut rides = state.rides.lock().unwrap();
    rides.clear();
    changed(&app, &rides)
}

/// Bring up the profile window (planner "Cyclist profile" button).
#[tauri::command]
pub fn open_profile(app: AppHandle) -> Result<(), String> {
    crate::commands::show_window(&app, "profile")
}
