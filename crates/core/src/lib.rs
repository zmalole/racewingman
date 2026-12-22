//! Pure race-planning and live-race logic. No OS dependencies.

pub mod coach;
pub mod defaults;
pub mod fit;
pub mod gpx;
pub mod js;
pub mod mywhoosh;
pub mod physics;
pub mod plan;
pub mod planner;
pub mod power;
pub mod race;
pub mod route;
pub mod rouvy;
pub mod screen;
pub mod sim;
pub mod tactics;

pub use plan::Plan;
pub use planner::{build_plan, PlannerInputs, PlannerOutput};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Parse(String),
}

pub type Result<T> = std::result::Result<T, Error>;
