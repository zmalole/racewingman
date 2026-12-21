use crate::profile::Ride;
use crate::routes::Library;
use race_core::race::Race;
use race_core::Plan;
use std::sync::Mutex;
use std::time::Instant;

/// Shared state for both windows.
pub struct AppState {
    pub plan: Mutex<Option<Plan>>,
    pub race: Mutex<Race>,
    /// Cyclist profile rides (power curve source)
    pub rides: Mutex<Vec<Ride>>,
    /// Route library and the planned route
    pub routes: Mutex<Library>,
    /// Overlay zoom, 1.0 = as configured
    pub zoom: Mutex<f64>,
    /// One clock for the tick loop, the screen reader and commands
    pub t0: Instant,
}

impl AppState {
    /// Seconds since start on the shared clock.
    pub fn now(&self) -> f64 {
        self.t0.elapsed().as_secs_f64()
    }
}

impl Default for AppState {
    fn default() -> Self {
        AppState {
            plan: Mutex::new(None),
            race: Mutex::new(Race::default()),
            rides: Mutex::new(Vec::new()),
            routes: Mutex::new(Library::default()),
            zoom: Mutex::new(1.0),
            t0: Instant::now(),
        }
    }
}
