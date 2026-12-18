//! Prints the overlay plan JSON for the built-in defaults: `cargo run -p race-core --example plan_json`
fn main() {
    let out = race_core::build_plan(&race_core::defaults::inputs()).expect("plan");
    println!("{}", serde_json::to_string(&out.plan).unwrap());
}
