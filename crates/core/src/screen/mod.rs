//! Reading a cycling app's screen: shared types, and one parser per app.
//!
//! The capture side (screenshot + OCR) is app-agnostic and returns `Observation`s; each app
//! knows how to find its window and turn those observations into a `Reading`. To support a new
//! app, add a module with a `ScreenApp` implementation and list it in `APPS`.

pub mod rouvy;

use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

/// One recognized text box. Coordinates are normalized 0…1 with the origin at the bottom left (Vision convention).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Observation {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Observation {
    pub fn mid_y(&self) -> f64 {
        self.y + self.h / 2.0
    }
    pub fn mid_x(&self) -> f64 {
        self.x + self.w / 2.0
    }
    pub fn max_x(&self) -> f64 {
        self.x + self.w
    }
    pub fn max_y(&self) -> f64 {
        self.y + self.h
    }
}

/// A leaderboard row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub name: String,
    pub wkg: Option<f64>,
    /// m; < 0 ahead of you, ≥ 0 behind
    pub gap: Option<i32>,
    pub(crate) y: f64,
    /// Left edge, share of the width
    #[serde(skip)]
    pub(crate) x: f64,
}

/// Serializable both ways so OCR results can be saved once and replayed (`examples/replay.rs`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    /// Distance done and to go, m
    pub pair: Option<(f64, f64)>,
    /// Other distances anywhere on screen when there's no pair: (m, had "km")
    pub loose: Vec<(f64, bool)>,
    /// Race place and field size: (1062, 1530)
    pub place: Option<(u32, u32)>,
    /// Leaderboard gaps, m: < 0 ahead, ≥ 0 behind
    pub gaps: Vec<i32>,
    pub rows: Vec<Row>,
    /// Your current power, W
    pub power: Option<u32>,
    pub cadence: Option<u32>,
}

impl Reading {
    pub fn is_empty(&self) -> bool {
        self.pair.is_none() && self.loose.is_empty()
    }
}

/// A cycling app whose screen we can read.
pub trait ScreenApp: Send + Sync {
    /// Shown in the overlay, e.g. "Rouvy".
    fn name(&self) -> &'static str;
    /// Is this window one of ours? `app` and `bundle_id` are lowercased.
    fn owns_window(&self, app: &str, bundle_id: &str) -> bool;
    /// Observations of one window → reading. `total` is the plan length, m.
    fn parse(&self, obs: &[Observation], total: f64) -> Reading;
    /// Given the full-window pass, a part of the window with small text worth a second, sharper OCR pass (x, y, w, h as shares
    /// of the window, origin bottom left), e.g. the leaderboard.
    fn detail(&self, _obs: &[Observation]) -> Option<Region> {
        None
    }
}

/// x, y, width, height as shares of the window, origin bottom left (like Vision).
pub type Region = (f64, f64, f64, f64);

/// Supported apps, in priority order when several are open.
pub static APPS: &[&dyn ScreenApp] = &[&rouvy::Rouvy];

/// "Rouvy", "Rouvy or Zwift"… for messages.
pub fn app_names() -> String {
    let n: Vec<&str> = APPS.iter().map(|a| a.name()).collect();
    match n.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        _ => n.join(""),
    }
}

/// Case-insensitive regex.
pub(crate) fn re(p: &str) -> Regex {
    RegexBuilder::new(p).case_insensitive(true).build().unwrap()
}

/// "17,81" or "17.81" → 17.81
pub(crate) fn num(s: &str) -> Option<f64> {
    s.replace(',', ".").parse().ok()
}
