//! Live race: the 0.25 s tick, user commands, and saving the position so a restart resumes it.

use crate::state::AppState;
use race_core::coach::CoachView;
use race_core::js::km;
use race_core::race::{Race, RaceCmd};
use race_core::Plan;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_store::StoreExt;

const STORE: &str = "race.json";
/// The last plan, so the overlay works at launch before the planner recomputes it.
const PLAN_STORE: &str = "plan.json";
/// A saved position older than this belongs to another ride.
const MAX_AGE_S: u64 = 4 * 3600;
/// Restarted within this long while running: keep running.
const RESUME_RUN_S: u64 = 120;

/// What the overlay shows besides the plan.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RaceView {
    pub x: f64,
    pub run: bool,
    pub k: f64,
    /// W′ left, 0–1
    pub w_frac: f64,
    /// W′ follows your power from the app's screen (else the plan's power)
    pub w_live: bool,
    pub msg: String,
    /// Screen reader status
    pub screen: String,
    /// Position follows the app's screen
    pub locked: bool,
    /// The app being read, e.g. "Rouvy"
    pub app: Option<String>,
    /// Your power from the app's screen, W
    pub power: Option<f64>,
    /// Group position, live pace, advice and modes
    pub coach: CoachView,
}

/// The current view, locking `plan` before `race` like every other path (the other order deadlocks).
pub fn view_of(st: &AppState) -> RaceView {
    let plan = st.plan.lock().unwrap();
    view(&st.race.lock().unwrap(), plan.as_ref())
}

pub fn view(race: &Race, plan: Option<&Plan>) -> RaceView {
    RaceView {
        x: race.x,
        run: race.run,
        k: race.k,
        msg: race.msg.clone(),
        w_frac: plan.map_or(1.0, |p| race.w_frac(p)),
        w_live: race.power_live(),
        screen: race.screen.clone(),
        locked: race.locked,
        app: race.app.clone(),
        power: race.power,
        coach: race.coach.view(),
    }
}

#[derive(Serialize, Deserialize)]
struct Saved {
    race: Race,
    name: String,
    total: f64,
    at: u64,
}

fn now_s() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn save(app: &AppHandle, race: &Race, plan: &Plan) {
    if let Ok(s) = app.store(STORE) {
        s.set(
            "live",
            json!(Saved {
                race: race.clone(),
                name: plan.name.clone(),
                total: plan.total,
                at: now_s()
            }),
        );
        let _ = s.save();
    }
}

/// A saved position for this route from the last few hours, if any.
fn load(app: &AppHandle, plan: &Plan) -> Option<Race> {
    let v = app.store(STORE).ok()?.get("live")?;
    let s: Saved = serde_json::from_value(v).ok()?;
    let age = now_s().saturating_sub(s.at);
    if s.name != plan.name || s.total != plan.total || age > MAX_AGE_S {
        return None;
    }
    let mut r = s.race;
    r.run = r.run && age <= RESUME_RUN_S;
    r.msg = if r.x > 0.0 {
        format!("Resuming from {} km. Press “Back to start” to start over.", km(r.x))
    } else {
        String::new()
    };
    Some(r)
}

fn emit(app: &AppHandle, race: &Race, plan: Option<&Plan>) {
    let _ = app.emit("race:update", view(race, plan));
}

pub fn save_plan(app: &AppHandle, plan: &Plan) {
    if let Ok(s) = app.store(PLAN_STORE) {
        s.set("plan", json!(plan));
        let _ = s.save();
    }
}

/// At launch: the last plan, with its race position if it's recent.
pub fn load_plan(app: &AppHandle) {
    let Some(plan) = app
        .store(PLAN_STORE)
        .ok()
        .and_then(|s| s.get("plan"))
        .and_then(|v| serde_json::from_value::<Plan>(v).ok())
    else {
        return;
    };
    let st = app.state::<AppState>();
    if st.plan.lock().unwrap().is_some() {
        return;
    } // the planner was quicker
    *st.plan.lock().unwrap() = Some(plan.clone());
    let _ = app.emit("plan:changed", &plan);
    on_plan(app, None, &plan);
}

/// A new plan from the planner. Same route: keep riding. Another route: resume its saved position or start over.
pub fn on_plan(app: &AppHandle, old: Option<&Plan>, plan: &Plan) {
    let st = app.state::<AppState>();
    let mut race = st.race.lock().unwrap();
    let same = old.is_some_and(|o| o.name == plan.name && o.total == plan.total);
    if !same {
        *race = load(app, plan).unwrap_or_default();
    }
    emit(app, &race, Some(plan));
}

/// Overlay buttons, keys and global hotkeys all end up here.
pub fn dispatch(app: &AppHandle, cmd: RaceCmd) -> RaceView {
    let st = app.state::<AppState>();
    let plan = st.plan.lock().unwrap();
    let mut race = st.race.lock().unwrap();
    race.apply(plan.as_ref(), cmd, st.now());
    if let Some(p) = plan.as_ref() {
        save(app, &race, p);
    }
    emit(app, &race, plan.as_ref());
    view(&race, plan.as_ref())
}

/// Change the race from another thread (the screen reader); emits the result. No-op without a plan.
pub fn with_race(app: &AppHandle, f: impl FnOnce(&mut Race, &Plan)) {
    let st = app.state::<AppState>();
    let plan = st.plan.lock().unwrap();
    let Some(p) = plan.as_ref() else { return };
    let mut race = st.race.lock().unwrap();
    f(&mut race, p);
    emit(app, &race, Some(p));
}

/// Advances the race four times a second (and animates a coaching test); saves every 3 s while running.
/// Stopped, it still ticks while screen power is fresh, so W′ counts efforts before the race starts.
pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let (mut last, mut saved) = (Instant::now(), Instant::now());
        loop {
            std::thread::sleep(Duration::from_millis(250));
            let dt = last.elapsed().as_secs_f64();
            last = Instant::now();
            let st = app.state::<AppState>();
            let plan = st.plan.lock().unwrap();
            let Some(p) = plan.as_ref() else { continue };
            let mut race = st.race.lock().unwrap();
            if !race.run && !race.coach.testing() && !race.power_live() {
                continue;
            }
            let was_running = race.run;
            race.tick(p, dt, st.now());
            if was_running && (!race.run || saved.elapsed() >= Duration::from_secs(3)) {
                save(&app, &race, p);
                saved = Instant::now();
            }
            emit(&app, &race, Some(p));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{mpsc, Arc};

    /// The overlay's `race_get` while the tick thread (plan, then race) runs: both must finish.
    #[test]
    fn view_of_does_not_deadlock_with_the_tick_lock_order() {
        let st = Arc::new(AppState::default());
        let (tx, rx) = mpsc::channel();
        let tick = {
            let (st, tx) = (st.clone(), tx.clone());
            std::thread::spawn(move || {
                for _ in 0..10_000 {
                    let _plan = st.plan.lock().unwrap();
                    std::thread::yield_now();
                    let _race = st.race.lock().unwrap();
                }
                let _ = tx.send(());
            })
        };
        let reader = {
            let st = st.clone();
            std::thread::spawn(move || {
                for _ in 0..10_000 {
                    let _ = view_of(&st);
                    std::thread::yield_now();
                }
                let _ = tx.send(());
            })
        };
        for _ in 0..2 {
            rx.recv_timeout(Duration::from_secs(10))
                .expect("deadlock: view_of and the tick thread lock in opposite orders");
        }
        tick.join().unwrap();
        reader.join().unwrap();
    }
}
