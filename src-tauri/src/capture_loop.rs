//! Screenshot the cycling app's window → OCR → that app's parser → `Race::ingest` → "race:update".
//! Capturing runs without holding any lock; only the ingest locks the shared state.
//!
//! The rate adapts to keep CPU down: 0.5 s while racing, 1 s while stopped (enough to auto-start
//! within a second), 3 s when there's nothing to read (no plan, no app window, no permission).
//!
//! `RACEWINGMAN_FRAMES=<dir>`: every 5th capture is saved there (`f<unix s>.png`, `-detail.png` and `.json`
//! with the text boxes and capture time), to test the reader on new screens. Every capture also adds a line to
//! `<dir>/power.log`: `unix_ms read accepted w′ box_x box_w`, the screen power as read, the power `Race` uses
//! after it (a misread above the cap is dropped), W′ in J and the power text's box (`-` when missing).

use crate::live;
use crate::state::AppState;
use race_capture::{capture, CaptureError};
use race_core::screen::Observation;
use race_core::screen::{app_names, APPS};
use std::io::Write;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

const RACING: Duration = Duration::from_millis(500);
const STOPPED: Duration = Duration::from_secs(1);
const IDLE: Duration = Duration::from_secs(3);

fn why(e: &CaptureError) -> String {
    match e {
        CaptureError::NoPermission => "No screen recording permission: turn on RaceWingman in System Settings → Privacy & Security → Screen Recording, then restart the app.".into(),
        CaptureError::WindowNotFound => format!("{} not found: start it. Position follows the plan.", app_names()),
        e => format!("Screen reading paused: {e}. Position follows the plan."),
    }
}

/// Where to save this capture, when frames are being recorded.
fn frame_path(dir: Option<&str>, n: u64) -> Option<String> {
    let s = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    dir.filter(|_| n.is_multiple_of(5)).map(|d| format!("{d}/f{s}"))
}

fn opt<T: std::fmt::Display>(v: Option<T>) -> String {
    v.map_or("-".into(), |v| v.to_string())
}

/// Adds one capture's power to `<dir>/power.log`, to see whether misreads come one at a time or in runs.
fn log_power(dir: &str, read: Option<u32>, obs: &[Observation], accepted: Option<f64>, w: Option<f64>) {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let bx = read.and_then(|pw| obs.iter().find(|o| o.text.replace(' ', "") == format!("{pw}W")));
    let line = format!(
        "{ms} {} {} {} {} {}\n",
        opt(read),
        opt(accepted.map(|p| p.round())),
        opt(w.map(|w| w.round())),
        opt(bx.map(|o| format!("{:.3}", o.x))),
        opt(bx.map(|o| format!("{:.3}", o.w))),
    );
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(format!("{dir}/power.log"))
    {
        let _ = f.write_all(line.as_bytes());
    }
}

pub fn start(app: AppHandle) {
    let frames = std::env::var("RACEWINGMAN_FRAMES")
        .ok()
        .filter(|d| std::fs::create_dir_all(d).is_ok());
    let mut n = 0u64;
    std::thread::spawn(move || loop {
        let started = Instant::now();
        let st = app.state::<AppState>();
        let total = st.plan.lock().unwrap().as_ref().map(|p| p.total);
        let every = match total {
            None => IDLE,
            Some(total) => {
                n += 1;
                let save = frame_path(frames.as_deref(), n);
                let res = capture(APPS, save.as_deref()).map(|f| {
                    if let Some(s) = &save {
                        let ms = started.elapsed().as_millis();
                        let _ = std::fs::write(
                            format!("{s}.json"),
                            serde_json::json!({ "ms": ms, "obs": f.obs }).to_string(),
                        );
                    }
                    (f.app.name(), f.app.parse(&f.obs, total), f.obs)
                });
                let now = st.now();
                live::with_race(&app, |race, plan| match &res {
                    Ok((name, rd, obs)) => {
                        race.ingest(plan, name, rd, now);
                        if let Some(d) = &frames {
                            log_power(d, rd.power, obs, race.power, race.w);
                        }
                    }
                    Err(e) => race.no_reading(why(e)),
                });
                match res {
                    Err(_) => IDLE,
                    Ok(_) if st.race.lock().unwrap().run => RACING,
                    Ok(_) => STOPPED,
                }
            }
        };
        std::thread::sleep(every.saturating_sub(started.elapsed()));
    });
}
