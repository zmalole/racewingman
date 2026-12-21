//! Live capture of any app's window, saving what the reader sees (checks the sharp detail crop).
//! Usage: cargo run -p race-capture --example snap -- <app name, e.g. rouvy or finder> <out path without .png>
//! For an app other than Rouvy the detail region is the Rouvy fallback: the left third, 25–93% high.

use race_capture::{capture, Observation, ScreenApp};
use race_core::screen::Region;
use std::time::Instant;

struct Any(&'static str);

impl ScreenApp for Any {
    fn name(&self) -> &'static str {
        self.0
    }
    fn owns_window(&self, app: &str, bundle_id: &str) -> bool {
        app.contains(self.0) || bundle_id.contains(self.0)
    }
    fn parse(&self, obs: &[Observation], total: f64) -> race_core::screen::Reading {
        race_core::screen::rouvy::parse(obs, total)
    }
    fn detail(&self, obs: &[Observation]) -> Option<Region> {
        race_core::screen::APPS[0].detail(obs)
    }
}

fn main() {
    // A command-line process must connect to the window server first (the app does this by itself).
    let _ = objc2_core_graphics::CGMainDisplayID();
    let mut a = std::env::args().skip(1);
    let name: &'static str = Box::leak(a.next().expect("app name").to_lowercase().into_boxed_str());
    let out = a.next().expect("out path");
    let app: &'static Any = Box::leak(Box::new(Any(name)));
    let t = Instant::now();
    let f = capture(&[app], Some(&out)).unwrap_or_else(|e| panic!("{e}"));
    eprintln!(
        "{} boxes in {} ms; detail region {:?}",
        f.obs.len(),
        t.elapsed().as_millis(),
        app.detail(&f.obs)
    );
    let t = Instant::now();
    let _ = capture(&[app], None);
    eprintln!("again without saving: {} ms", t.elapsed().as_millis());
    println!("{}", serde_json::to_string(&f.obs).unwrap());
}
