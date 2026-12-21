//! Planner settings defaults, plus the reference route and passport from the planner artifact.
//! The app starts from [`blank`]; [`inputs`] is the fixed case for golden tests and examples.

use crate::planner::PlannerInputs;
use crate::power::Mmp;

pub const ROUTE_SRC: &str = "Sample road stage (hilly, 50 m steps)";
const ROUTE_ALT_JSON: &str = include_str!("../data/sample-route.json");
const PASSPORT_JSON: &str = include_str!("../data/passport-mmp.json");

/// Altitude every 50 m of the sample route.
pub fn route_alt() -> Vec<f64> {
    serde_json::from_str(ROUTE_ALT_JSON).expect("bundled route")
}

/// Sample power passport (best power for 1 s to 30 min).
pub fn passport() -> Mmp {
    serde_json::from_str(PASSPORT_JSON).expect("bundled passport")
}

/// Planner `DEF` + reference route/passport; CP/W′ get fitted from the passport.
pub fn inputs() -> PlannerInputs {
    PlannerInputs {
        mmp: passport(),
        route_src: ROUTE_SRC.into(),
        route_alt: route_alt(),
        ..blank()
    }
}

/// Planner `DEF` with no route and no power curve: the user loads both.
pub fn blank() -> PlannerInputs {
    PlannerInputs {
        pack: 3.4,
        aggr: 1.0,
        laps: 1,
        draft: true,
        mass: 68.0,
        bike: 8.0,
        cp: None,
        wp: None,
        cda: 0.32,
        start_d: 180.0,
        mmp: Mmp::new(),
        route_src: String::new(),
        route_alt: vec![],
        attacks: vec![],
    }
}
