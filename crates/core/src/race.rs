//! Live race position and W′ (port of the planner's race mode `tick`/`setX`/`zeroRace`
//! and Swift `Race.ingest`).
//!
//! Between readings the position advances at the plan's speed. Every fix, from the cycling app's
//! screen or by hand ("I'm here"), also tunes a speed factor `k`, so the estimate drifts less over time.

use crate::coach::{Coach, TestMode};
use crate::js::km;
use crate::plan::Plan;
use crate::screen::Reading;
use serde::{Deserialize, Serialize};

/// Live state. Serialized as-is for persistence and for the overlay.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Race {
    /// Position, m
    pub x: f64,
    pub run: bool,
    /// Speed correction from manual fixes (0.8–1.25)
    pub k: f64,
    /// W′ balance, J; `None` = full
    pub w: Option<f64>,
    /// Position at the last manual fix, m
    x0: f64,
    /// Distance by uncorrected plan speed since the last fix, m
    raw: f64,
    /// Last thing that happened, for the status line
    pub msg: String,
    /// What the screen reader sees
    #[serde(skip)]
    pub screen: String,
    /// Position follows the app's screen right now
    #[serde(skip)]
    pub locked: bool,
    /// The app last read, e.g. "Rouvy"
    #[serde(skip)]
    pub app: Option<String>,
    /// Your power from the app's screen, W, and how long ago it was read, s
    #[serde(skip)]
    pub power: Option<f64>,
    #[serde(skip)]
    power_age: f64,
    /// Clock time of the last screen fix, s
    #[serde(skip)]
    last_fix: Option<f64>,
    /// Screen readings in a row that agreed with the estimate
    #[serde(skip)]
    agree: u32,
    /// Where the app's screen showed you standing while the race was stopped, m: the race starts
    /// by itself once the screen is 20 m past it
    #[serde(skip)]
    stand: Option<f64>,
    /// Paused by hand: don't start by itself until Start is pressed
    #[serde(skip)]
    held: bool,
    /// Leaderboard coaching: group position, live pace, modes
    #[serde(skip)]
    pub coach: Coach,
}

impl Default for Race {
    fn default() -> Self {
        Race {
            x: 0.0,
            run: false,
            k: 1.0,
            w: None,
            x0: 0.0,
            raw: 0.0,
            msg: String::new(),
            screen: String::new(),
            locked: false,
            app: None,
            power: None,
            power_age: f64::INFINITY,
            last_fix: None,
            agree: 0,
            stand: None,
            held: false,
            coach: Coach::default(),
        }
    }
}

/// Screen power older than this is stale: W′ goes back to the plan's power.
const POWER_FRESH_S: f64 = 4.0;

/// Highest screen power taken as real, W: 1.3 × your best power from the passport (its 1 s best);
/// without one 4 × CP, else 2500 W.
fn power_cap(p: &Plan) -> f64 {
    let best = p
        .mmp
        .as_ref()
        .and_then(|m| m.values().copied().filter(|v| v.is_finite()).reduce(f64::max));
    match (best, p.cp) {
        (Some(b), _) if b > 0.0 => 1.3 * b,
        (_, Some(cp)) if cp > 0.0 => 4.0 * cp,
        _ => 2500.0,
    }
}

/// A user action: overlay buttons, keys and global hotkeys all map to one of these.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase")]
pub enum RaceCmd {
    Toggle,
    /// Move by `m` metres
    Nudge {
        m: f64,
    },
    /// "I'm here": set the position to `m` metres
    Set {
        m: f64,
    },
    /// Back to the start, stopped
    Zero,
    /// Fake a coaching mode to check the overlay (`None` stops the test)
    Test {
        mode: Option<TestMode>,
    },
}

const SEG: f64 = 50.0;

impl Race {
    fn idx(&self, p: &Plan) -> usize {
        let step = if p.step > 0.0 { p.step } else { SEG };
        ((self.x / step).floor().max(0.0) as usize).min(p.need.len().saturating_sub(1))
    }

    /// Advance by `dt` seconds (capped at 2 s, like the planner); `now` is the clock, s.
    /// Stopped, only W′ moves, and only from screen power: efforts before the race starts still count.
    pub fn tick(&mut self, p: &Plan, dt: f64, now: f64) {
        self.coach.test_tick(p, self.w, now);
        let dt = dt.clamp(0.0, 2.0);
        self.power_age += dt;
        let live = self.power.filter(|_| self.power_age < POWER_FRESH_S);
        if !self.run || p.need.is_empty() {
            if let Some(pw) = live {
                self.spend(p, pw, dt);
            }
            return;
        }
        let i = self.idx(p);
        let (v, pw) = (p.speed[i], live.unwrap_or(p.need[i]));
        self.raw += v * dt;
        self.x = p.total.min(self.x + v * self.k * dt);
        self.spend(p, pw, dt);
        if self.x >= p.total {
            self.run = false;
            self.msg = "Finish!".into();
        }
    }

    /// W′ after riding `pw` watts for `dt` s (Skiba: linear spend above CP, exponential recovery below).
    fn spend(&mut self, p: &Plan, pw: f64, dt: f64) {
        if let (Some(cp), Some(w0)) = (p.cp, p.wp) {
            let w = self.w.unwrap_or(w0);
            // Floored at 0: below it is only ever a misread or a wrong CP/W′, which recovery would then have to undo.
            self.w = Some(if pw > cp {
                (w - (pw - cp) * dt).max(0.0)
            } else {
                w0 - (w0 - w) * (-(cp - pw) * dt / w0).exp()
            });
        }
    }

    pub fn apply(&mut self, p: Option<&Plan>, c: RaceCmd, now: f64) {
        let total = p.map_or(f64::INFINITY, |p| p.total);
        match c {
            RaceCmd::Toggle => {
                if p.is_none() {
                    self.msg = "No plan loaded.".into();
                    return;
                }
                if !self.run && self.x >= total {
                    self.msg = "Finished. Press “Back to start” to ride again.".into();
                    return;
                }
                self.run = !self.run;
                self.held = !self.run;
                self.stand = None;
                self.msg = String::new();
            }
            RaceCmd::Nudge { m } => self.set_x(self.x + m, total),
            RaceCmd::Set { m } => {
                self.set_x(m, total);
                self.msg = format!("Position: {} km. Speed correction ×{:.2}", km(self.x), self.k);
            }
            RaceCmd::Zero => {
                *self = Race {
                    msg: "Reset to the start".into(),
                    screen: std::mem::take(&mut self.screen),
                    ..Race::default()
                };
            }
            RaceCmd::Test { mode } => {
                if mode.is_some() && p.is_none() {
                    self.msg = "No plan loaded.".into();
                    return;
                }
                self.coach.start_test(mode, now);
                if let Some(p) = p {
                    self.coach.test_tick(p, self.w, now);
                }
                self.msg = if mode.is_some() {
                    "TEST. Stop it with … → Stop test".into()
                } else {
                    "Test stopped".into()
                };
            }
        }
    }

    /// Jump to `nx`; after more than 800 m of riding, the fix also tunes `k`.
    fn set_x(&mut self, nx: f64, total: f64) {
        let nx = nx.clamp(0.0, total);
        let done = nx - self.x0;
        if self.raw > 800.0 && done > 0.0 {
            self.k = (self.k * 0.4 + done / self.raw * 0.6).clamp(0.8, 1.25);
        }
        self.x = nx;
        self.x0 = nx;
        self.raw = 0.0;
    }

    /// W′ is following your power from the screen (read in the last few seconds).
    pub fn power_live(&self) -> bool {
        self.power.is_some() && self.power_age < POWER_FRESH_S
    }

    /// The screen reader couldn't read (no permission, no app window…).
    pub fn no_reading(&mut self, why: impl Into<String>) {
        self.screen = why.into();
        self.locked = false;
    }

    /// One screen reading of `app` (e.g. "Rouvy") at clock time `now` (s). Moves the position when the reading
    /// is plausible; a big jump has to show up twice in a row first. Starts the race by itself
    /// once the distance on screen starts growing.
    pub fn ingest(&mut self, p: &Plan, app: &str, rd: &Reading, now: f64) {
        self.app = Some(app.to_string());
        self.coach.update(p, self.x, self.w, rd, now);
        if let Some(m) = self.coach.msg.take() {
            self.msg = m;
        }
        // Above the cap it's a misread (e.g. Rouvy's red Z6 power icon read as a leading "1": 292 W → 1292 W):
        // keep the last good reading.
        if let Some(pw) = rd.power.map(f64::from).filter(|&pw| pw <= power_cap(p)) {
            self.power = Some(pw);
            self.power_age = 0.0;
        }
        // The app's route length and the plan's can differ a little: use the done share.
        let (cand, strong) = match rd.pair {
            Some((done, left)) if done + left > 0.0 => (Some(done / (done + left) * p.total), true),
            _ => {
                let mut best: Option<(f64, f64)> = None;
                for &(m, has_km) in &rd.loose {
                    for c in [m, p.total - m] {
                        if c < -50.0 || c > p.total + 50.0 {
                            continue;
                        }
                        let pen =
                            (c - self.x).abs() + if has_km { 0.0 } else { 120.0 } + if c == m { 0.0 } else { 40.0 };
                        if best.is_none_or(|b| pen < b.1) {
                            best = Some((c, pen));
                        }
                    }
                }
                (best.map(|b| b.0), false)
            }
        };
        let Some(c) = cand else {
            self.no_reading(format!("No distance visible in the {app} window"));
            return;
        };
        let since = self.last_fix.map_or(999.0, |t| now - t);
        let mut tol = match self.last_fix {
            None if self.x < 1.0 => 400.0,
            None => 1500.0,
            Some(_) => 150.0 + 25.0 * since.min(120.0),
        };
        if strong {
            tol = (tol * 2.0).max(if self.last_fix.is_none() { p.total } else { 400.0 });
        }
        if (c - self.x).abs() >= tol {
            self.agree = 0;
            self.no_reading(format!(
                "The distance in {app} doesn’t match the expected one. Correct it by hand."
            ));
            return;
        }
        self.agree += 1;
        if self.agree < 2 && self.last_fix.is_some() && (c - self.x).abs() > 300.0 {
            return;
        } // a jump: wait for a second reading
        if self.run {
            self.stand = None;
        } else if !self.held {
            // Compare with where you stood, not with the last reading: at 1 reading/s you only move ~14 m between two.
            let s = self.stand.map_or(c, |s| s.min(c));
            self.stand = Some(s);
            if c > s + 20.0 && c < p.total {
                self.run = true;
                self.stand = None;
                self.msg = String::new();
            }
        }
        self.set_x(c, p.total);
        self.last_fix = Some(now);
        self.locked = true;
        self.screen = match rd.pair {
            Some((done, left)) => format!("{app}: {} done, {} to go", fmt_dist(done), fmt_dist(left)),
            None => format!("{app}: {} km (indirect) · ×{:.2}", km(c), self.k),
        };
    }

    /// W′ left as a share of full (0–1). Falls back to the plan's curve when CP/W′ are unknown.
    pub fn w_frac(&self, p: &Plan) -> f64 {
        match (self.w, p.wp) {
            (Some(w), Some(w0)) if w0 > 0.0 => (w / w0).max(0.0),
            (None, Some(_)) => 1.0,
            _ => p.wbal.get(self.idx(p)).copied().unwrap_or(1.0),
        }
    }
}

/// "680 m" under 1 km, else "17.8 km".
fn fmt_dist(m: f64) -> String {
    if m < 1000.0 {
        format!("{} m", ((m / 10.0).round() * 10.0).max(0.0))
    } else {
        format!("{} km", km(m))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(n: usize, v: f64, need: f64) -> Plan {
        Plan {
            name: "t".into(),
            total: n as f64 * 50.0,
            step: 50.0,
            alt: vec![0.0; n + 1],
            grade: vec![0.0; n],
            need: vec![need; n],
            speed: vec![v; n],
            wbal: vec![1.0; n],
            tactics: vec![],
            climbs: vec![],
            mass: Some(70.0),
            cp: Some(250.0),
            sprint_p: None,
            sprint_d: None,
            p30: None,
            p60: None,
            wp: Some(10000.0),
            mmp: None,
        }
    }

    #[test]
    fn advances_at_plan_speed_and_stops_at_finish() {
        let p = plan(20, 10.0, 200.0);
        let mut r = Race::default();
        r.tick(&p, 1.0, 0.0);
        assert_eq!(r.x, 0.0, "stopped race doesn't move");
        r.apply(Some(&p), RaceCmd::Toggle, 0.0);
        for _ in 0..40 {
            r.tick(&p, 0.25, 0.0);
        }
        assert!((r.x - 100.0).abs() < 1e-9);
        for _ in 0..1000 {
            r.tick(&p, 1.0, 0.0);
        }
        assert_eq!(r.x, 1000.0);
        assert!(!r.run);
        assert_eq!(r.msg, "Finish!");
    }

    #[test]
    fn spends_and_recovers_w_prime() {
        let mut r = Race {
            run: true,
            ..Race::default()
        };
        r.tick(&plan(20, 10.0, 350.0), 10.0, 0.0); // dt capped at 2 s: 100 W over CP × 2 s
        assert_eq!(r.w, Some(9800.0));
        r.tick(&plan(20, 10.0, 150.0), 2.0, 0.0);
        assert!(r.w.unwrap() > 9800.0 && r.w.unwrap() < 10000.0);
    }

    #[test]
    fn manual_fix_tunes_speed_factor() {
        let p = plan(100, 10.0, 200.0);
        let mut r = Race::default();
        r.apply(Some(&p), RaceCmd::Toggle, 0.0);
        for _ in 0..100 {
            r.tick(&p, 1.0, 0.0);
        } // 1000 m by plan
        r.apply(Some(&p), RaceCmd::Set { m: 1100.0 }, 0.0); // really 10% further
        assert!((r.k - 1.06).abs() < 1e-9);
        assert_eq!(r.msg, "Position: 1.1 km. Speed correction ×1.06");
        r.apply(Some(&p), RaceCmd::Nudge { m: -5000.0 }, 0.0);
        assert_eq!(r.x, 0.0);
        r.apply(Some(&p), RaceCmd::Zero, 0.0);
        assert_eq!((r.x, r.k, r.run), (0.0, 1.0, false));
    }

    fn screen(done: f64, left: f64) -> Reading {
        Reading {
            pair: Some((done, left)),
            ..Reading::default()
        }
    }

    #[test]
    fn screen_distance_starts_and_steers_the_race() {
        let p = plan(370, 10.0, 200.0); // 18.5 km
        let mut r = Race::default();
        r.ingest(&p, "Rouvy", &screen(0.0, 18500.0), 0.0);
        assert!(!r.run && r.locked, "standing at the start");
        r.ingest(&p, "Rouvy", &screen(60.0, 18440.0), 0.5);
        assert!(r.run, "distance grows: the race starts by itself");
        assert_eq!(r.x, 60.0);
        assert_eq!(r.screen, "Rouvy: 60 m done, 18.4 km to go");
        // Minutes later; the app's route is 1% longer than the plan: the done share maps onto the plan.
        r.ingest(&p, "Rouvy", &screen(5050.0, 13635.0), 300.0);
        assert!((r.x - 5000.0).abs() < 1.0);
    }

    #[test]
    fn starts_by_itself_on_small_steady_steps() {
        let p = plan(370, 10.0, 200.0);
        let mut r = Race::default();
        r.ingest(&p, "Rouvy", &screen(0.0, 18500.0), 0.0);
        r.ingest(&p, "Rouvy", &screen(14.0, 18486.0), 1.0); // 50 km/h, one reading a second
        assert!(!r.run);
        r.ingest(&p, "Rouvy", &screen(28.0, 18472.0), 2.0);
        assert!(r.run, "28 m from where you stood: started");
    }

    #[test]
    fn paused_by_hand_stays_paused() {
        let p = plan(370, 10.0, 200.0);
        let mut r = Race::default();
        r.ingest(&p, "Rouvy", &screen(0.0, 18500.0), 0.0);
        r.ingest(&p, "Rouvy", &screen(60.0, 18440.0), 1.0);
        assert!(r.run);
        r.apply(Some(&p), RaceCmd::Toggle, 1.5);
        r.ingest(&p, "Rouvy", &screen(120.0, 18380.0), 5.0);
        assert!(!r.run && r.x == 120.0, "follows the screen but doesn't restart");
        r.apply(Some(&p), RaceCmd::Toggle, 6.0);
        assert!(r.run);
    }

    #[test]
    fn stopped_w_prime_follows_screen_power_only() {
        let p = plan(370, 10.0, 400.0); // plan power over CP: must not count while stopped
        let mut r = Race::default();
        r.tick(&p, 1.0, 0.0);
        assert_eq!(r.w, None, "no screen power: W′ untouched");
        r.ingest(
            &p,
            "Rouvy",
            &Reading {
                power: Some(350),
                ..Reading::default()
            },
            0.0,
        );
        r.tick(&p, 1.0, 0.0);
        assert!(!r.run);
        assert_eq!(r.w, Some(9900.0)); // 100 W over CP for 1 s, before the race runs
        assert_eq!(r.x, 0.0);
    }

    #[test]
    fn rejects_nonsense_and_confirms_jumps_after_it() {
        let p = plan(370, 10.0, 200.0);
        let mut r = Race::default();
        r.ingest(&p, "Rouvy", &screen(1000.0, 17500.0), 0.0);
        assert_eq!(r.x, 1000.0);
        r.ingest(&p, "Rouvy", &screen(9000.0, 9500.0), 1.0); // misread: rejected, back to estimating
        assert_eq!(r.x, 1000.0);
        assert!(!r.locked);
        r.ingest(&p, "Rouvy", &screen(1350.0, 17150.0), 4.0); // plausible but a 350 m jump right after a misread: wait
        assert_eq!(r.x, 1000.0);
        r.ingest(&p, "Rouvy", &screen(1360.0, 17140.0), 4.5); // confirmed
        assert_eq!(r.x, 1360.0);
        assert!(r.locked);
    }

    #[test]
    fn screen_power_drives_w_prime() {
        let p = plan(370, 10.0, 200.0); // plan says 200 W, under CP
        let mut r = Race {
            run: true,
            ..Race::default()
        };
        r.ingest(
            &p,
            "Rouvy",
            &Reading {
                power: Some(450),
                ..Reading::default()
            },
            0.0,
        );
        assert!(r.power_live());
        r.tick(&p, 1.0, 0.0);
        assert_eq!(r.w, Some(9800.0)); // 200 W over CP for 1 s
        for _ in 0..4 {
            r.tick(&p, 1.0, 0.0);
        } // reading gets stale: back to the plan's 200 W
        assert!(!r.power_live());
        assert!(r.w.unwrap() > 9000.0 && r.w.unwrap() < 10000.0);
    }

    #[test]
    fn rejects_impossible_screen_power() {
        // Frame f1797534672: Rouvy's red Z6 bolt read as "1", 292 W → "1292 W"; best 1 s power 812 W.
        let p = Plan {
            mmp: Some([("1".to_string(), 812.0), ("60".to_string(), 325.0)].into()),
            ..plan(370, 10.0, 200.0)
        };
        let mut r = Race {
            run: true,
            ..Race::default()
        };
        r.ingest(
            &p,
            "Rouvy",
            &Reading {
                power: Some(300),
                ..Reading::default()
            },
            0.0,
        );
        r.ingest(
            &p,
            "Rouvy",
            &Reading {
                power: Some(1292),
                ..Reading::default()
            },
            0.0,
        );
        assert_eq!(r.power, Some(300.0));
        r.tick(&p, 1.0, 0.0);
        assert_eq!(r.w, Some(9950.0), "spent at 300 W, not 1292 W");
        r.ingest(
            &p,
            "Rouvy",
            &Reading {
                power: Some(1000),
                ..Reading::default()
            },
            0.0,
        );
        assert_eq!(
            r.power,
            Some(1000.0),
            "a real sprint under 1.3 × the 1 s best still counts"
        );
    }

    #[test]
    fn w_prime_never_negative() {
        let mut r = Race {
            run: true,
            ..Race::default()
        };
        for _ in 0..100 {
            r.tick(&plan(20, 10.0, 900.0), 1.0, 0.0);
        }
        assert_eq!(r.w, Some(0.0));
    }
}
