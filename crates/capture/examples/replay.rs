//! Replays recorded frames through the live coach, as if racing: prints the group reading and modes.
//! Usage: cargo run --release -p race-capture --example replay -- <frames> <plan.json> <race start, s into the video> [--dump <out.jsonl>]
//! `<frames>` is a dir of f<sec>.png (OCR'd here; `--dump` saves the readings) or such a saved .jsonl, which skips OCR.
use race_core::{
    plan::Plan,
    race::Race,
    screen::{Reading, APPS},
};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&a[1]).unwrap()).unwrap();
    let plan: Plan = serde_json::from_value(v.get("plan").cloned().unwrap_or(v)).unwrap();
    let t0: f64 = a[2].parse().unwrap();
    let app = APPS[0];
    let total = plan.total;
    let mut dump = a
        .iter()
        .position(|x| x == "--dump")
        .map(|i| std::fs::File::create(&a[i + 1]).unwrap());

    // (s into the video, reading), one per frame
    let frames: Box<dyn Iterator<Item = (f64, Reading)>> = if a[0].ends_with(".jsonl") {
        let text = std::fs::read_to_string(&a[0]).unwrap();
        let rows: Vec<(f64, Reading)> = text
            .lines()
            .map(|l| {
                let mut j: serde_json::Value = serde_json::from_str(l).unwrap();
                (
                    j["t"].as_f64().unwrap(),
                    serde_json::from_value(j["rd"].take()).unwrap(),
                )
            })
            .collect();
        Box::new(rows.into_iter())
    } else {
        let mut files: Vec<_> = std::fs::read_dir(&a[0])
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "png"))
            .collect();
        files.sort();
        Box::new(files.into_iter().filter_map(move |f| {
            let s: f64 = f.file_stem().unwrap().to_string_lossy()[1..].parse().unwrap();
            let obs = race_capture::ocr_png(f.to_str().unwrap(), race_capture::Level::Accurate, Some(app))?;
            Some((s, app.parse(&obs, total)))
        }))
    };

    let mut race = Race::default();
    let mut last: Option<f64> = None;
    let mut prev = String::new();
    for (s, rd) in frames {
        if let Some(f) = dump.as_mut() {
            use std::io::Write;
            writeln!(f, "{}", serde_json::json!({ "t": s, "rd": rd })).unwrap();
        }
        let now = s - t0;
        if let Some(l) = last {
            let mut t = l;
            while t + 0.25 <= now {
                race.tick(&plan, 0.25, t);
                t += 0.25;
            }
        }
        last = Some(now);
        race.ingest(&plan, app.name(), &rd, now);
        let c = race.coach.view();
        let adv = c
            .advice
            .as_ref()
            .map(|a| format!(" → {}: {}", a.target, a.text))
            .unwrap_or_default();
        let line = format!("{:?} {:?} {}{adv}", c.mode, c.target, c.text);
        println!(
            "{:>2}:{:02} {:>4.0}s x={:>5.0} W′={:>3.0}% run={} group={} {} gap={:?} need={:?} | {}",
            s as u32 / 60,
            s as u32 % 60,
            now,
            race.x,
            race.w_frac(&plan) * 100.0,
            race.run as u8,
            c.group_pos,
            c.group_unit,
            c.gap,
            c.need_now.map(|n| n.round()),
            if line != prev { line.clone() } else { "·".into() }
        );
        prev = line;
    }
}
