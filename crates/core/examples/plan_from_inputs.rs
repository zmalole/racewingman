//! Builds the overlay plan from planner inputs JSON: `cargo run -p race-core --example plan_from_inputs -- inputs.json`
fn main() {
    let path = std::env::args().nth(1).expect("path");
    let inp: race_core::planner::PlannerInputs = serde_json::from_slice(&std::fs::read(path).unwrap()).expect("inputs");
    let out = race_core::build_plan(&inp).expect("plan");
    println!("{}", serde_json::json!({ "plan": out.plan }));
}
