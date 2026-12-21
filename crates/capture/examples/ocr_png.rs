//! OCR a saved app screenshot and show what each supported app's parser makes of it.
//! Usage: cargo run -p race-capture --example ocr_png -- <shot.png> [plan length, m] [--fast] [--quiet] [--no-detail]
//! Reads it like a live capture of the first supported app (with its zoomed detail pass unless `--no-detail`).

use race_capture::Level;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |f: &str| args.iter().any(|a| a == f);
    let mut pos = args.iter().filter(|a| !a.starts_with("--"));
    let path = pos
        .next()
        .expect("usage: ocr_png <shot.png> [total m] [--fast] [--quiet]");
    let total: f64 = pos.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let level = if flag("--fast") { Level::Fast } else { Level::Accurate };
    let t = Instant::now();
    let app = if flag("--no-detail") {
        None
    } else {
        Some(race_core::screen::APPS[0])
    };
    let obs = race_capture::ocr_png(path, level, app).expect("can't read PNG");
    eprintln!(
        "{level:?}: {} text boxes in {:.0} ms",
        obs.len(),
        t.elapsed().as_secs_f64() * 1000.0
    );
    if !flag("--quiet") {
        for o in &obs {
            println!("{:>6.3} {:>6.3} {:>6.3} {:>6.3}  {}", o.x, o.y, o.w, o.h, o.text);
        }
    }
    for app in race_core::screen::APPS {
        let rd = app.parse(&obs, total);
        println!(
            "== {}: pair {:?} place {:?} power {:?} cadence {:?} gaps {:?}",
            app.name(),
            rd.pair,
            rd.place,
            rd.power,
            rd.cadence,
            rd.gaps
        );
    }
}
