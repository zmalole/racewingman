//! Live coaching from the app's leaderboard (port of Swift `Race.updatePosition`, `updateLive`,
//! `realistic` and the test modes, plus a Bridge mode).
//!
//! From each screen reading: your position in the group and advice on it, the group's live pace
//! as "W needed", rival attacks, and full-screen modes (sprint, my attack, bridge, rival's attack)
//! with a target power you can actually hold given your passport and the W′ you have left.

use crate::js::{km, round};
use crate::plan::Plan;
use crate::screen::Reading;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

/// Riders closer than this are in your group, m.
const G: i32 = 15;
/// Live group pace is trusted this long after the last reading, s.
const NEED_FRESH_S: f64 = 4.0;
/// Group position is kept this long after the last reading with leaderboard gaps, s.
const GROUP_HOLD_S: f64 = 3.0;
/// Bridge: time to close the gap, s.
const BRIDGE_T: f64 = 25.0;
/// Past this gap the group is gone: no Bridge mode, ride with the riders around you, m.
const BRIDGE_MAX: i32 = 100;
/// Bridge starts only from this gap (smaller ones come and go in the draft), m...
const BRIDGE_MIN: f64 = 25.0;
/// ...held for this many readings in a row.
const BRIDGE_READINGS: u32 = 3;
/// Rival attack: pulling away from the group at least this fast, m/s (~7 km/h faster than the group)...
const ATTACK_RATE: f64 = 2.0;
/// ...measured over this much of the rider's history, s...
const RATE_WINDOW_S: f64 = 4.0;
/// ...by someone who rode in your group this recently, s.
const ATTACK_FROM_S: f64 = 10.0;
/// A gap moving faster than this is an OCR misread (a lost minus sign, "184" for "18"), m/s.
const RATE_MAX: f64 = 8.0;
/// Readings in a row of pulling away before it counts as an attack.
const ATTACK_READINGS: u32 = 2;
/// Bridge only to a group you were in this recently: a group that was never yours isn't one you were dropped from, s.
const DROPPED_S: f64 = 60.0;
/// Sprint speed used to turn distance to go into seconds, m/s (~50 km/h).
const SPRINT_V: f64 = 14.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    None,
    Sprint,
    /// Your planned attack
    Mine,
    /// A rival's attack
    Attack,
    /// Closing a gap to the group ahead
    Bridge,
}

/// What the test menu can fake.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TestMode {
    Sprint,
    Mine,
    Attack,
    Bridge,
    Position,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PosAdvice {
    /// Target place in the group, e.g. "2–3"
    pub target: String,
    pub text: String,
}

fn adv(target: &str, text: String) -> Option<PosAdvice> {
    Some(PosAdvice {
        target: target.into(),
        text,
    })
}

/// What the overlay shows.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoachView {
    pub mode: Mode,
    /// Target power, W
    pub target: Option<f64>,
    pub unit: String,
    pub text: String,
    pub cadence: Option<u32>,
    /// The group's live pace as the power you need, W (None when stale)
    pub need_now: Option<f64>,
    /// "3", "≥5" or "40 m"
    pub group_pos: String,
    /// "in group" or "to group"
    pub group_unit: String,
    pub place: Option<(u32, u32)>,
    pub advice: Option<PosAdvice>,
    /// Bridge: gap to the group ahead, m, and how fast it's closing, m/s
    pub gap: Option<f64>,
    pub closing: Option<f64>,
    pub test: bool,
    /// Fake power while a test runs, W
    pub test_power: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Coach {
    v: CoachView,
    /// `Some(x)`: advice `x` was seen once and shows if the next reading agrees
    pending: Option<Option<PosAdvice>>,
    live_need: Option<f64>,
    live_at: f64,
    /// Usual group pace, W/kg
    baseline: Option<f64>,
    /// Rider → recent gaps, for rival attacks
    track: HashMap<String, Track>,
    /// Rider → readings in a row pulling away from the group
    pulling: HashMap<String, u32>,
    attack_until: f64,
    attacker: (String, f64),
    mode_start: f64,
    last_mode: Mode,
    mine_done: Option<usize>,
    /// Bridge: readings in a row with a gap worth closing, last gap and time
    gap_n: u32,
    gap_last: Option<(f64, f64)>,
    /// Readings in a row back in a group
    in_n: u32,
    /// A bridge under way: (start time, gap then, gap now)
    bridge: Option<(f64, f64, f64)>,
    /// This bridge was found out of reach once: it stays advice, not a mode flickering on and off
    cant_close: bool,
    /// The gap when a bridge was given up; no new bridge until it shrinks or you're back in a group
    gave_up: Option<f64>,
    /// Rider → last time they were in your group (within `G`)
    near: HashMap<String, f64>,
    /// Time of the last reading with leaderboard gaps
    group_at: f64,
    test: Option<TestMode>,
    /// Something worth a status line ("Attack done…"); taken by `Race`
    pub msg: Option<String>,
}

/// One rider's recent gaps, with OCR misreads filtered out.
#[derive(Debug, Clone, Default, PartialEq)]
struct Track {
    /// (time, m ahead of you), last few seconds
    pts: VecDeque<(f64, f64)>,
    /// A reading that jumped: kept only if the next one agrees with it
    held: Option<(f64, f64)>,
    /// Last time within `G` of you
    near_at: Option<f64>,
}

impl Track {
    /// Adds a reading; false if it looks like a misread (it jumps from the last one and nothing confirms it).
    fn push(&mut self, t: f64, ahead: f64) -> bool {
        let fits = |p: (f64, f64)| (ahead - p.1).abs() <= RATE_MAX * (t - p.0) + 5.0;
        self.pts.retain(|p| t - p.0 <= 8.0);
        let ok = match (self.pts.back().copied(), self.held) {
            (None, _) => true,
            (Some(last), _) if fits(last) => true,
            (_, Some(h)) if fits(h) => {
                self.pts.clear();
                self.pts.push_back(h);
                true
            } // a real jump: two readings agree
            _ => false,
        };
        if ok {
            self.pts.push_back((t, ahead));
            self.held = None;
            if ahead.abs() <= G as f64 {
                self.near_at = Some(t);
            }
        } else {
            self.held = Some((t, ahead));
        }
        ok
    }

    /// How fast the gap grows, m/s, over the last few seconds.
    fn rate(&self, now: f64) -> Option<f64> {
        let first = self.pts.iter().find(|p| now - p.0 <= RATE_WINDOW_S)?;
        let last = self.pts.back()?;
        (last.0 - first.0 >= 1.5).then(|| (last.1 - first.1) / (last.0 - first.0))
    }
}

fn round5(x: f64) -> f64 {
    round(x / 5.0) * 5.0
}

fn fmt_dist(m: f64) -> String {
    if m < 1000.0 {
        format!("{} m", ((m / 10.0).round() * 10.0).max(0.0))
    } else {
        format!("{} km", km(m))
    }
}

fn idx(p: &Plan, x: f64) -> usize {
    let step = if p.step > 0.0 { p.step } else { 50.0 };
    ((x / step).floor().max(0.0) as usize).min(p.need.len().saturating_sub(1))
}

/// Zone at `x` (port of `zoneIndex`).
pub fn zone_index(p: &Plan, x: f64) -> Option<usize> {
    if p.tactics.is_empty() {
        return None;
    }
    Some(
        p.tactics
            .iter()
            .position(|t| x >= t.x0 && x < t.x1)
            .unwrap_or(if x >= p.total - 1.0 { p.tactics.len() - 1 } else { 0 }),
    )
}

fn kind(p: &Plan, zi: Option<usize>) -> &str {
    zi.and_then(|i| p.tactics[i].kind.as_deref()).unwrap_or("wheel")
}

/// Your best power for `d` s from the passport; past the data, CP + W′/d.
pub fn passport(p: &Plan, d: f64) -> Option<f64> {
    let m = p.mmp.as_ref()?;
    let mut pts: Vec<(f64, f64)> = m
        .iter()
        .filter_map(|(k, v)| k.parse().ok().map(|k: f64| (k, *v)))
        .collect();
    pts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (first, last) = (*pts.first()?, *pts.last()?);
    if d <= first.0 {
        return Some(first.1);
    }
    for w in pts.windows(2) {
        if d <= w[1].0 {
            let f = (d.ln() - w[0].0.ln()) / (w[1].0.ln() - w[0].0.ln());
            return Some(w[0].1 + (w[1].1 - w[0].1) * f);
        }
    }
    Some(match (p.cp, p.wp) {
        (Some(cp), Some(wp)) => cp + wp / d,
        _ => last.1,
    })
}

/// The best you can really hold for `d` s now: passport, capped by the W′ left (`w`, J); 3% margin.
pub fn realistic(p: &Plan, w: Option<f64>, d: f64) -> f64 {
    let (cp, wp) = (p.cp.unwrap_or(250.0), p.wp.unwrap_or(15000.0));
    let fresh = passport(p, d).unwrap_or(cp + wp / d);
    let tired = cp + w.unwrap_or(wp).max(0.0) / d;
    round5(fresh.min(tired) * 0.97)
}

impl Coach {
    pub fn view(&self) -> CoachView {
        let mut v = self.v.clone();
        v.test = self.test.is_some();
        v
    }

    pub fn testing(&self) -> bool {
        self.test.is_some()
    }

    /// Live group pace, if read in the last 4 s.
    pub fn need_now(&self, now: f64) -> Option<f64> {
        self.live_need.filter(|_| now - self.live_at < NEED_FRESH_S)
    }

    /// Show/clear advice only when two readings in a row agree on it (no flicker). The text may differ
    /// (a gap that keeps growing), so they only have to agree on the target.
    fn settle(&mut self, a: Option<PosAdvice>) {
        let key = |x: &Option<PosAdvice>| x.as_ref().map(|x| x.target.clone());
        if self.pending.as_ref().is_some_and(|p| key(p) == key(&a)) {
            self.v.advice = a.clone();
        }
        self.pending = Some(a);
    }

    /// Advice from the live state (a bridge given up or out of reach): shows now, without waiting for agreement.
    fn force_advice(&mut self, a: Option<PosAdvice>) {
        self.v.advice = a.clone();
        self.pending = Some(a);
    }

    fn set_mode(&mut self, m: Mode, target: Option<f64>, unit: String, text: String) {
        self.v.mode = m;
        self.v.target = target;
        self.v.unit = unit;
        self.v.text = text;
    }

    /// One screen reading. `x` is your position (m), `w` your W′ balance (J).
    pub fn update(&mut self, p: &Plan, x: f64, w: Option<f64>, rd: &Reading, now: f64) {
        if self.test.is_some() {
            return;
        } // live data doesn't override a test
        if rd.place.is_some() {
            self.v.place = rd.place;
        }
        let zi = zone_index(p, x);
        if rd.gaps.is_empty() || zi.is_none() {
            // One missed OCR pass shouldn't blank the group position: hold it briefly.
            if zi.is_none() || now - self.group_at >= GROUP_HOLD_S {
                self.v.group_pos.clear();
                self.v.group_unit.clear();
                self.v.gap = None;
            }
            self.settle(None);
            self.live(p, x, w, rd, now, false, 0, false);
            return;
        }
        let zi = zi.unwrap();
        self.group_at = now;
        let mut ahead: Vec<i32> = rd.gaps.iter().filter(|&&g| g < 0).map(|g| -g).collect();
        ahead.sort();
        let mut behind: Vec<i32> = rd.gaps.iter().copied().filter(|&g| g >= 0).collect();
        behind.sort();
        let (mut a, mut last) = (0usize, 0);
        for &g in &ahead {
            if g - last <= G {
                a += 1;
                last = g;
            } else {
                break;
            }
        }
        let more = a == ahead.len() && ahead.len() >= 3; // the group may go on above the visible list
        let pos_txt = if more {
            format!("≥{}", a + 1)
        } else {
            (a + 1).to_string()
        };
        let behind_in = behind.iter().filter(|&&g| g <= G).count();
        let front = a == 0 && behind_in > 0; // first in the group: in the wind
        let gap = if a == 0 { ahead.first().copied().unwrap_or(0) } else { 0 }; // to the group ahead
                                                                                // Bridge only to a group bigger than your own: from the front of a group to a rider or two up the
                                                                                // road is a breakaway, not your group. Riders at 0.0 W/kg ahead are stopped, not a group.
        let chain = |gs: &[i32], from: i32| {
            let (mut n, mut last) = (0usize, from);
            for &g in gs {
                if g - last <= G {
                    n += 1;
                    last = g;
                } else {
                    break;
                }
            }
            n
        };
        let own = 1 + chain(&behind, 0);
        let mut moving = ahead.clone();
        for r in rd.rows.iter().filter(|r| r.wkg == Some(0.0)) {
            if let Some(i) = r.gap.and_then(|g| moving.iter().position(|&m| m == -g)) {
                moving.remove(i);
            }
        }
        let cluster = moving.first().map(|&f| {
            let n = chain(&moving[1..], f);
            (f, if n == 0 { f } else { moving[n] }, 1 + n)
        });
        // ...and only to a group you were dropped from: someone in it rode with you in the last minute.
        let dropped_from = cluster.is_some_and(|(lo, hi, _)| {
            rd.rows.iter().any(|r| {
                r.gap.is_some_and(|g| -g >= lo && -g <= hi)
                    && self.near.get(&r.name).is_some_and(|&t| now - t <= DROPPED_S)
            })
        });
        let bridgeable = cluster.is_some_and(|(_, _, n)| n > own) && dropped_from;
        for r in rd
            .rows
            .iter()
            .filter(|r| r.name != "?" && r.gap.is_some_and(|g| g.abs() <= G))
        {
            self.near.insert(r.name.clone(), now);
        }
        self.near.retain(|_, &mut t| now - t <= DROPPED_S);
        let final_run = p.tactics.get(zi + 1).and_then(|t| t.kind.as_deref()) == Some("sprint");
        (self.v.group_pos, self.v.group_unit) = if gap > G {
            (format!("{gap} m"), "to group".into())
        } else {
            (pos_txt.clone(), "in group".into())
        };
        self.v.gap = (gap > G).then_some(gap as f64);

        let advice = match kind(p, Some(zi)) {
            "sprint" if a > 3 => adv(
                "2–3",
                format!("Too far back for the sprint (now {pos_txt}). Move up wheel by wheel."),
            ),
            "pos" if gap > G => adv(
                "3",
                format!("Catch the group: it’s {gap} m ahead. Close it now, before the key point."),
            ),
            "pos" if a >= 3 => adv(
                if final_run { "2–4" } else { "3" },
                format!("Move up (now {pos_txt}), but stay on someone’s wheel."),
            ),
            "pos" if front && final_run => adv(
                "2–3",
                "Not first into the finish: let one or two pass and take a wheel.".into(),
            ),
            "weak" | "hard" if front => adv(
                "3–5",
                "Don’t pull the group on the climb: drift back and let others set the pace.".into(),
            ),
            "weak" | "hard" if gap > 60 => adv(
                "own pace",
                format!("Gap {gap} m: don’t chase, ride steady and catch them after the top."),
            ),
            "sprint" | "pos" | "weak" | "hard" => None,
            _ if front => adv(
                "3–5",
                "You’re in the wind: let someone pass and hide in the wheel.".into(),
            ),
            _ if gap > BRIDGE_MAX => adv(
                "own group",
                format!("The group is {gap} m ahead: too far to close alone. Ride steady with the riders around you."),
            ),
            // A bridge given up, or a group up the road that you weren't dropped from: not worth a chase.
            _ if gap > G && (self.gave_up.is_some() || (gap as f64 >= BRIDGE_MIN && !bridgeable)) => adv(
                "own group",
                format!("The group is {gap} m ahead: ride steady with the riders around you."),
            ),
            _ if gap > G => adv(
                "into group",
                format!("You’re {gap} m behind: close the gap now while it’s cheap."),
            ),
            _ => None,
        };
        self.settle(advice);
        self.live(p, x, w, rd, now, front, gap, bridgeable);
    }

    /// Live pace, rival attacks and the mode (port of `updateLive`, plus Bridge).
    #[allow(clippy::too_many_arguments)]
    fn live(
        &mut self,
        p: &Plan,
        x: f64,
        w: Option<f64>,
        rd: &Reading,
        now: f64,
        front: bool,
        dropped: i32,
        bridgeable: bool,
    ) {
        let (mass, cp) = (p.mass.unwrap_or(70.0), p.cp.unwrap_or(250.0));
        if let Some(c) = rd.cadence {
            self.v.cadence = Some(c);
        }
        // Group pace: average W/kg of riders in your group (or of the group ahead when dropped).
        let refs: Vec<f64> = rd
            .rows
            .iter()
            .filter(|r| match (r.gap, r.wkg) {
                (Some(g), Some(_)) => {
                    if dropped > 0 {
                        g < 0 && -g <= dropped + G
                    } else {
                        g.abs() <= G
                    }
                }
                _ => false,
            })
            .filter_map(|r| r.wkg)
            .collect();
        let mut group_w = None; // the group's own power for your mass, W (no draft factor)
        if !refs.is_empty() {
            let avg = refs.iter().sum::<f64>() / refs.len() as f64;
            self.baseline = Some(self.baseline.map_or(avg, |b| b * 0.96 + avg * 0.04));
            group_w = Some(avg * mass);
            let mut need = avg * mass * if front { 1.0 } else { 0.88 };
            if dropped > G {
                need *= 1.12;
            } // to catch up
            self.live_need = Some(self.live_need.map_or(need, |l| l * 0.4 + need * 0.6));
            self.live_at = now;
        }
        self.v.need_now = self.need_now(now);

        // Rival attack: someone who rode in your group in the last seconds pulls away from the group (not just
        // from you: when you ease off, everyone ahead "pulls away"), two readings in a row, at clearly more than
        // the others' W/kg. Rates come from each rider's last few seconds, so a misread or a missed reading
        // doesn't make or break one.
        let base = self.baseline.unwrap_or(3.0);
        struct Move {
            name: String,
            ahead: f64,
            rate: f64,
            near: bool,
            wkg: Option<f64>,
        }
        let mut moves = Vec::new();
        for r in rd.rows.iter().filter(|r| r.name != "?") {
            let Some(g) = r.gap else { continue };
            let ahead = -g as f64;
            let t = self.track.entry(r.name.clone()).or_default();
            if !t.push(now, ahead) {
                continue;
            }
            if let Some(rate) = t.rate(now) {
                let near = t.near_at.is_some_and(|n| now - n <= ATTACK_FROM_S);
                moves.push(Move {
                    name: r.name.clone(),
                    ahead,
                    rate,
                    near,
                    wkg: r.wkg,
                });
            }
        }
        self.track
            .retain(|_, t| t.pts.back().is_some_and(|p| now - p.0 <= ATTACK_FROM_S));
        let mut pulling = HashMap::new();
        for m in &moves {
            let in_group = |o: &&Move| o.name != m.name && o.ahead.abs() <= G as f64;
            let mut drift: Vec<f64> = moves.iter().filter(in_group).map(|o| o.rate).collect();
            drift.sort_by(f64::total_cmp);
            // Nobody around you to compare with (riders just come onto the board): can't tell their attack
            // from you easing off, so no call.
            let known = !drift.is_empty();
            let drift = if known {
                (drift[(drift.len() - 1) / 2] + drift[drift.len() / 2]) / 2.0
            } else {
                0.0
            };
            let rel = m.rate - drift;
            // The riders around you: median W/kg of the others on the leaderboard (one surging neighbour
            // doesn't move it; 0.0 is a stopped rider).
            let mut wk: Vec<f64> = rd
                .rows
                .iter()
                .filter(|r| r.name != m.name)
                .filter_map(|r| r.wkg.filter(|&w| w > 0.0))
                .collect();
            wk.sort_by(f64::total_cmp);
            let pace = if wk.len() < 3 {
                base
            } else {
                (wk[(wk.len() - 1) / 2] + wk[wk.len() / 2]) / 2.0
            };
            if known
                && m.near
                && m.ahead > 0.0
                && m.ahead < 60.0
                && rel >= ATTACK_RATE
                && m.rate <= RATE_MAX
                && m.wkg.is_some_and(|w| w >= (pace * 1.4).max(pace + 1.2))
            {
                let n = self.pulling.get(&m.name).copied().unwrap_or(0) + 1;
                pulling.insert(m.name.clone(), n);
                if n >= ATTACK_READINGS {
                    self.attack_until = now + 15.0;
                    self.attacker = (m.name.clone(), m.wkg.unwrap());
                }
            } else if m.name == self.attacker.0 && rel <= 0.3 && self.attack_until > now + 4.0 {
                self.attack_until = now + 4.0; // caught, or they gave up
            }
        }
        self.pulling = pulling;

        // Bridge state: how fast the gap closes; a bridge starts, goes on, is given up or ends in the group.
        let gap = (dropped > G).then_some(dropped as f64);
        let k = kind(p, zone_index(p, x)).to_string();
        let climb = k == "weak" || k == "hard";
        match gap {
            Some(g) => {
                self.in_n = 0;
                if let Some((pg, pt)) = self.gap_last {
                    let dt = now - pt;
                    if dt > 0.2 && dt < 4.0 {
                        let rate = (pg - g) / dt;
                        self.v.closing = Some(self.v.closing.map_or(rate, |c| c * 0.5 + rate * 0.5));
                    }
                }
                self.gap_last = Some((g, now));
                if let Some(gu) = self.gave_up {
                    self.gave_up = if g < gu * 0.7 { None } else { Some(gu.max(g)) };
                }
                let reachable = g <= BRIDGE_MAX as f64 && !(climb && g > 60.0);
                if let Some((t0, g0, _)) = self.bridge {
                    if !reachable {
                        self.bridge = None;
                        self.gap_n = 0;
                    } else if g > g0 + 20.0 || (now - t0 >= BRIDGE_T && g > g0 * 0.7) {
                        // Not closing: stop asking for a bridge every second, ride with whoever is around.
                        self.bridge = None;
                        self.gap_n = 0;
                        self.gave_up = Some(g);
                        self.force_advice(adv(
                            "own group",
                            format!(
                                "The group is {} m ahead: ride steady with the riders around you.",
                                g as i32
                            ),
                        ));
                    } else if now - t0 >= BRIDGE_T {
                        self.bridge = Some((now, g, g)); // closing well: another window
                    } else {
                        self.bridge = Some((t0, g0, g));
                    }
                } else if reachable && bridgeable && self.gave_up.is_none() && g >= BRIDGE_MIN {
                    self.gap_n += 1;
                    if self.gap_n >= BRIDGE_READINGS {
                        self.bridge = Some((now, g, g));
                        self.cant_close = false;
                    }
                } else if !(reachable && bridgeable && self.gave_up.is_none()) {
                    self.gap_n = 0;
                }
                // A gap between G and BRIDGE_MIN neither counts nor resets: riders drift in and out of the draft.
            }
            None => {
                self.gap_last = None;
                self.v.closing = None;
                // One "in group" reading may be a rider drifting past G: two in a row and you're back.
                self.in_n += 1;
                if self.in_n >= 2 {
                    self.gap_n = 0;
                    self.gave_up = None;
                    if self.bridge.take().is_some() {
                        self.msg = Some("Back in the group: sit in the wheel and recover.".into());
                    }
                }
            }
        }

        // Mode: sprint > my attack > bridge > rival's attack.
        let zi = zone_index(p, x);
        let surge = self.live_need.unwrap_or(0.0) / mass >= (5.5f64).max(base * 1.8) * if front { 1.0 } else { 0.88 };
        let i = idx(p, x);
        if k == "sprint" || (x > p.total - 1200.0 && surge) {
            let d = ((p.total - x) / SPRINT_V).max(5.0);
            let t = realistic(p, w, d);
            let text = if d > 40.0 {
                format!(
                    "Too early to sprint: {} to go. Hold {t} W in the wheel; go at {} m.",
                    fmt_dist(p.total - x),
                    round(p.sprint_d.unwrap_or(15.0) * SPRINT_V / 10.0) * 10.0
                )
            } else {
                format!(
                    "{} to go. {t} W is your max for {} s, allowing for fatigue. Cadence 100+.",
                    fmt_dist(p.total - x),
                    round(d)
                )
            };
            self.set_mode(Mode::Sprint, Some(t), format!("target · {} s", round(d)), text);
        } else if k == "attack" && self.mine_done != zi {
            if self.last_mode != Mode::Mine {
                self.mode_start = now;
            }
            let d = zi.and_then(|z| p.tactics[z].dur).unwrap_or(20.0);
            let left = d - (now - self.mode_start);
            if left > 0.0 {
                let t = realistic(p, w, left.max(3.0));
                self.set_mode(Mode::Mine, Some(t), format!("target · {} s left", left.ceil()),
                    format!("Your attack: from the wheel, hard, don’t look back. {t} W is your max for the seconds left, allowing for fatigue."));
            } else {
                self.mine_done = zi;
                self.set_mode(Mode::None, None, String::new(), String::new());
                self.msg = Some(format!(
                    "Attack done: if they let you go, hold {cp} W; if they caught you, hide in the wheel."
                ));
            }
        } else if let Some((t0, _, g)) = self.bridge {
            // The window counts down; the effort is sized for what's left of it (at least 10 s).
            let left = (BRIDGE_T - (now - t0)).max(0.0);
            let d = left.max(10.0);
            let v = p.speed.get(i).copied().unwrap_or(10.0).max(1.0);
            let pace = group_w
                .or(self.need_now(now))
                .unwrap_or_else(|| p.need.get(i).copied().unwrap_or(cp));
            let need = (pace * (1.0 + g / (v * d)).powi(3)).max(cp * 1.05);
            let cap = realistic(p, w, d);
            self.cant_close |= need > cap * 0.95; // a bridge right at your limit isn't one to start
            if !self.cant_close {
                let t = round5(need);
                self.set_mode(
                    Mode::Bridge,
                    Some(t),
                    format!("target · {} s", left.ceil()),
                    format!(
                        "Bridge to the group: {} ahead. {t} W for ~{} s, then sit in the wheel.",
                        fmt_dist(g),
                        left.ceil()
                    ),
                );
            } else {
                // Not closable with the W′ you have: nothing to chase, so no full-screen mode, just advice to
                // hold a pace you can keep.
                let keep = round5(pace.min(realistic(p, w, 120.0)));
                self.set_mode(Mode::None, None, String::new(), String::new());
                self.force_advice(adv(&format!("{keep} W"),
                    format!("Can’t close {} in {} s with the W′ you have: hold {keep} W, catch them on a descent or sit in the next group.", fmt_dist(g), d.ceil())));
            }
        } else if self.attack_until > now {
            if self.last_mode != Mode::Attack {
                self.mode_start = now;
            }
            let left = (20.0 - (now - self.mode_start)).max(5.0);
            let cap = realistic(p, w, left);
            let follow = (self.attacker.1 * mass * 0.85).max(cp * 1.05);
            let name = self.attacker.0.clone();
            if k == "weak" || k == "hard" {
                let t = p.need.get(i).copied().unwrap_or(cp).min(realistic(p, w, 120.0));
                self.set_mode(
                    Mode::Attack,
                    Some(t),
                    "target · steady".into(),
                    format!("{name} attacks on the climb: don’t answer, ride steady."),
                );
            } else if follow <= cap {
                self.set_mode(
                    Mode::Attack,
                    Some(round5(follow)),
                    format!("target · {} s", left.floor()),
                    format!(
                        "{name} attacks ({:.1} W/kg). Get on the wheel, don’t pass; recover after.",
                        self.attacker.1
                    ),
                );
            } else {
                let keep = round5(self.live_need.unwrap_or(cp).min(realistic(p, w, 60.0)));
                self.set_mode(Mode::Attack, Some(keep), "target · don’t answer".into(),
                    format!("Following {name} takes {} W, but your max for {} s right now is {cap}. Let go and hold {keep} W with the group.", round(follow), left.floor()));
            }
        } else {
            self.set_mode(Mode::None, None, String::new(), String::new());
        }
        self.last_mode = self.v.mode;
    }

    /// Start a test (or stop it with `None`): fake modes and advice, no race needed.
    pub fn start_test(&mut self, m: Option<TestMode>, now: f64) {
        *self = Coach {
            test: m,
            mode_start: now,
            attacker: ("TestRider".into(), 6.5),
            ..Coach::default()
        };
        if m == Some(TestMode::Position) {
            self.v.advice = adv("3", "TEST. Move up (now ≥5), but stay on someone’s wheel.".into());
            self.v.group_pos = "≥5".into();
            self.v.group_unit = "in group".into();
            self.v.place = Some((1062, 1530));
        }
    }

    /// Animate a running test (port of `fillTest`); loops every 24 s.
    pub fn test_tick(&mut self, p: &Plan, w: Option<f64>, now: f64) {
        let Some(m) = self.test else { return };
        let mut el = now - self.mode_start;
        if el > 24.0 {
            self.mode_start = now;
            el = 0.0;
        }
        let (cp, mass) = (p.cp.unwrap_or(250.0), p.mass.unwrap_or(70.0));
        let left = (20.0 - el).max(1.0);
        let (mode, target, unit, text) = match m {
            TestMode::Sprint => (
                Mode::Sprint,
                realistic(p, w, left.max(5.0)),
                format!("target · {} s", left.ceil()),
                format!(
                    "TEST. {} m to the finish. Target: your max for the seconds left. Cadence 100+.",
                    round(left * SPRINT_V)
                ),
            ),
            TestMode::Mine => (
                Mode::Mine,
                realistic(p, w, left),
                format!("target · {} s left", left.ceil()),
                "TEST. Your attack: from the wheel, hard, don’t look back.".into(),
            ),
            TestMode::Attack => (
                Mode::Attack,
                round5(realistic(p, w, left).min((6.5 * mass * 0.85).max(cp * 1.05))),
                format!("target · {} s", left.ceil()),
                "TEST. TestRider attacks (6.5 W/kg). Get on the wheel, don’t pass.".into(),
            ),
            TestMode::Bridge => {
                let g = (60.0 - el * 2.5).max(16.0);
                self.v.gap = Some(round(g));
                self.v.closing = Some(2.5);
                (
                    Mode::Bridge,
                    realistic(p, w, BRIDGE_T),
                    format!("target · {} s", BRIDGE_T),
                    format!(
                        "TEST. Bridge to the group: {} ahead. Hold it for ~{} s, then sit in the wheel.",
                        fmt_dist(g),
                        BRIDGE_T
                    ),
                )
            }
            TestMode::Position => return,
        };
        self.set_mode(mode, Some(target), unit, text);
        self.v.test_power = Some(round(target * (0.82 + 0.22 * ((el * 1.3).sin() * 0.5 + 0.5))));
        self.v.cadence = Some((96.0 + el.sin() * 8.0) as u32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::Tactic;
    use crate::screen::Row;

    fn zone(x0: f64, x1: f64, kind: &str, dur: Option<f64>) -> Tactic {
        Tactic {
            x0,
            x1,
            label: kind.into(),
            txt: String::new(),
            color: "#fff".into(),
            kind: Some(kind.into()),
            dur,
            p: None,
        }
    }

    /// 10 km, 10 m/s, 200 W planned; CP 250, W′ 15 kJ, 70 kg; a flat passport at 1000→300 W.
    fn plan(tactics: Vec<Tactic>) -> Plan {
        let n = 200;
        Plan {
            name: "t".into(),
            total: 10000.0,
            step: 50.0,
            alt: vec![0.0; n + 1],
            grade: vec![0.0; n],
            need: vec![200.0; n],
            speed: vec![10.0; n],
            wbal: vec![1.0; n],
            tactics,
            climbs: vec![],
            mass: Some(70.0),
            cp: Some(250.0),
            sprint_p: None,
            sprint_d: Some(15.0),
            p30: None,
            p60: None,
            wp: Some(15000.0),
            mmp: Some(
                [("5", 1000.0), ("30", 600.0), ("60", 450.0), ("300", 300.0)]
                    .into_iter()
                    .map(|(k, v)| (k.into(), v))
                    .collect(),
            ),
        }
    }

    fn wheel() -> Plan {
        plan(vec![zone(0.0, 10000.0, "wheel", None)])
    }

    fn row(name: &str, wkg: f64, gap: i32) -> Row {
        Row {
            name: name.into(),
            wkg: Some(wkg),
            gap: Some(gap),
            y: 0.0,
            x: 0.0,
        }
    }

    fn reading(rows: Vec<Row>) -> Reading {
        Reading {
            gaps: rows.iter().filter_map(|r| r.gap).collect(),
            rows,
            ..Reading::default()
        }
    }

    /// You ride with "a" and "b" (a bridge needs a group you were dropped from).
    fn rode_with_them(c: &mut Coach, p: &Plan, now: f64) {
        c.update(
            p,
            1000.0,
            None,
            &reading(vec![row("a", 3.0, -3), row("b", 3.0, -6)]),
            now,
        );
    }

    #[test]
    fn counts_your_place_in_the_group_like_the_screenshots() {
        let p = wheel();
        let mut c = Coach::default();
        c.update(
            &p,
            1000.0,
            None,
            &Reading {
                gaps: vec![-4, -3, -2, -1, 0, 0, 1],
                ..Reading::default()
            },
            0.0,
        );
        assert_eq!((c.v.group_pos.as_str(), c.v.group_unit.as_str()), ("≥5", "in group"));
        c.update(
            &p,
            1000.0,
            None,
            &Reading {
                gaps: vec![-4, -2, -1, 0, 1, 2, 2],
                ..Reading::default()
            },
            0.5,
        );
        assert_eq!(c.v.group_pos, "≥4");
        c.update(
            &p,
            1000.0,
            None,
            &Reading {
                gaps: vec![-3, -40, 2],
                ..Reading::default()
            },
            1.0,
        );
        assert_eq!(c.v.group_pos, "2", "the rider 40 m up is another group");
    }

    #[test]
    fn group_position_holds_through_a_missed_reading_then_clears() {
        let p = wheel();
        let mut c = Coach::default();
        c.update(
            &p,
            1000.0,
            None,
            &Reading {
                gaps: vec![-3, 2],
                ..Reading::default()
            },
            10.0,
        );
        assert_eq!((c.v.group_pos.as_str(), c.v.group_unit.as_str()), ("2", "in group"));
        c.update(&p, 1000.0, None, &Reading::default(), 12.0);
        assert_eq!(
            (c.v.group_pos.as_str(), c.v.group_unit.as_str()),
            ("2", "in group"),
            "held for a moment"
        );
        c.update(&p, 1000.0, None, &Reading::default(), 13.5);
        assert_eq!(
            (c.v.group_pos.as_str(), c.v.group_unit.as_str()),
            ("", ""),
            "no stale \"in group\" label"
        );
    }

    #[test]
    fn advice_shows_on_the_second_identical_reading() {
        let p = wheel();
        let mut c = Coach::default();
        let front = Reading {
            gaps: vec![3, 5, 8],
            ..Reading::default()
        };
        c.update(&p, 1000.0, None, &front, 0.0);
        assert_eq!(c.v.advice, None);
        c.update(&p, 1000.0, None, &front, 0.5);
        assert_eq!(
            c.v.advice.as_ref().map(|a| a.target.as_str()),
            Some("3–5"),
            "on the front in a wheel zone: hide"
        );
    }

    #[test]
    fn live_need_follows_the_group() {
        let p = wheel();
        let mut c = Coach::default();
        c.update(
            &p,
            1000.0,
            None,
            &reading(vec![row("a", 3.0, -2), row("b", 3.0, 4)]),
            0.0,
        );
        assert!(
            (c.v.need_now.unwrap() - 3.0 * 70.0 * 0.88).abs() < 1e-9,
            "in the wheel: 88% of the group's power"
        );
        c.update(
            &p,
            1000.0,
            None,
            &reading(vec![row("a", 4.0, -2), row("b", 4.0, 4)]),
            0.5,
        );
        assert!(
            (c.v.need_now.unwrap() - (184.8 * 0.4 + 246.4 * 0.6)).abs() < 1e-9,
            "smoothed 0.4/0.6"
        );
        assert_eq!(c.need_now(10.0), None, "stale after 4 s");
    }

    /// Readings `from..=to` s: "Rival" rides with "b" at 3 W/kg (0 s), then pulls away at 4 m/s and 6 W/kg.
    fn rival_goes(c: &mut Coach, p: &Plan, from: usize, to: usize) {
        for i in from..=to {
            let wkg = if i == 0 { 3.0 } else { 6.0 };
            c.update(
                p,
                1000.0,
                None,
                &reading(vec![row("Rival", wkg, -2 - 4 * i as i32), row("b", 3.0, 3)]),
                i as f64,
            );
        }
    }

    #[test]
    fn spots_a_rival_attack_and_lets_it_end() {
        let p = wheel();
        let mut c = Coach::default();
        rival_goes(&mut c, &p, 0, 2);
        assert_eq!(c.v.mode, Mode::None, "one reading with a rate isn't an attack yet");
        rival_goes(&mut c, &p, 3, 3);
        assert_eq!(c.v.mode, Mode::Attack);
        assert!(c.v.text.contains("Rival"));
        // They stop pulling away: the attack ends 4 s after their rate drops.
        for t in 4..=8 {
            c.update(
                &p,
                1000.0,
                None,
                &reading(vec![row("Rival", 3.0, -14), row("b", 3.0, 3)]),
                t as f64,
            );
        }
        assert_eq!(c.v.mode, Mode::Attack);
        c.update(
            &p,
            1000.0,
            None,
            &reading(vec![row("Rival", 3.0, -14), row("b", 3.0, 3)]),
            12.5,
        );
        assert_eq!(c.v.mode, Mode::None);
    }

    #[test]
    fn no_attack_call_without_riders_to_compare_with() {
        // Filiposis, 6:01–6:09 in the 2026-12-13 race: pulls away at 2.2 m/s, but the riders around you
        // have no history yet (just come onto the board), so "him attacking" and "you easing off" look alike.
        let p = wheel();
        let mut c = Coach::default();
        for i in 0..6 {
            let mut rows = vec![
                row("Filiposis", 6.7, -2 - 2 * i),
                row("w1", 3.3, 40),
                row("w2", 3.4, 45),
                row("w3", 3.2, 50),
            ];
            rows.push(row(&format!("new{i}"), 3.4, 2)); // a different rider beside you each time
            c.update(&p, 1000.0, None, &reading(rows), i as f64);
            assert_eq!(c.v.mode, Mode::None, "{i}");
        }
    }

    #[test]
    fn an_attack_through_missed_readings_and_a_lost_minus() {
        // flatrider, 5:38–6:04 in the 2026-12-13 race: comes up from behind, passes you, rides away at ~3.5 m/s
        // and 5.2 W/kg while the group (3.5 W/kg) drifts ahead of you at ~1 m/s. Readings missing for 5 s, and
        // one with the minus sign lost.
        let p = wheel();
        let mut c = Coach::default();
        let at = |c: &mut Coach, t: f64, fl: Option<i32>| {
            let d = (t - 338.0) as i32; // the group gains 1 m/s on you
            let mut rows = vec![
                row("Tirman", 3.4, -d / 2),
                row("Adela", 3.6, 14 - d),
                row("Filip", 3.5, 20 - d),
            ];
            if let Some(g) = fl {
                rows.push(row("flatrider", 5.2, g));
            }
            c.update(&p, 1000.0, None, &reading(rows), t);
        };
        for (t, g) in [
            (338.0, 26),
            (339.0, 22),
            (340.0, 18),
            (341.0, 15),
            (342.0, 11),
            (343.0, 8),
            (346.0, -2),
            (351.0, -20),
        ] {
            at(&mut c, t, Some(g));
            assert_eq!(c.v.mode, Mode::None, "{t}");
        }
        at(&mut c, 352.0, Some(24)); // "-24" read without its minus
        at(&mut c, 353.0, Some(-27));
        at(&mut c, 354.0, None);
        at(&mut c, 355.0, Some(-34));
        at(&mut c, 356.0, Some(-38));
        assert_eq!(c.v.mode, Mode::Attack);
        assert!(c.v.text.contains("flatrider"), "{}", c.v.text);
    }

    #[test]
    fn empty_need_does_not_panic_on_a_bridge_or_a_rival_attack() {
        // A stored plan with no `need` (e.g. an older plan.json): advice falls back to CP instead of panicking.
        let mut p = wheel();
        p.need.clear();
        let mut c = Coach::default();
        let dropped = |g: i32| reading(vec![row("a", 3.0, -g), row("b", 3.0, -g - 3)]);
        rode_with_them(&mut c, &p, -1.0);
        c.update(&p, 1000.0, None, &dropped(30), 0.0);
        c.update(&p, 1000.0, None, &dropped(29), 0.5);
        c.update(&p, 1000.0, None, &dropped(28), 1.0);
        assert_eq!(c.v.mode, Mode::Bridge);

        let mut p = plan(vec![zone(0.0, 10000.0, "hard", None)]);
        p.need.clear();
        let mut c = Coach::default();
        rival_goes(&mut c, &p, 0, 3);
        assert_eq!(c.v.mode, Mode::Attack);
        assert!(c.v.text.contains("don’t answer"));
    }

    #[test]
    fn sprint_in_the_sprint_zone() {
        let p = plan(vec![
            zone(0.0, 9700.0, "wheel", None),
            zone(9700.0, 10000.0, "sprint", None),
        ]);
        let mut c = Coach::default();
        c.update(&p, 9800.0, None, &Reading::default(), 0.0);
        assert_eq!(c.v.mode, Mode::Sprint);
        // 200 m at 14 m/s ≈ 14 s → passport between 5 s (1000 W) and 30 s (600 W), ×0.97
        assert_eq!(c.v.unit, "target · 14 s");
        assert!(c.v.target.unwrap() > 600.0 && c.v.target.unwrap() < 1000.0);
    }

    #[test]
    fn my_attack_counts_down_then_is_done() {
        let p = plan(vec![
            zone(0.0, 5000.0, "wheel", None),
            zone(5000.0, 5300.0, "attack", Some(20.0)),
            zone(5300.0, 10000.0, "wheel", None),
        ]);
        let mut c = Coach::default();
        c.update(&p, 5050.0, None, &Reading::default(), 0.0);
        assert_eq!((c.v.mode, c.v.unit.as_str()), (Mode::Mine, "target · 20 s left"));
        c.update(&p, 5150.0, None, &Reading::default(), 12.0);
        assert_eq!(c.v.unit, "target · 8 s left");
        c.update(&p, 5250.0, None, &Reading::default(), 21.0);
        assert_eq!(c.v.mode, Mode::None);
        assert!(c.msg.take().unwrap().starts_with("Attack done"));
        c.update(&p, 5260.0, None, &Reading::default(), 21.5);
        assert_eq!(c.v.mode, Mode::None, "an attack zone fires once");
    }

    #[test]
    fn bridge_needs_three_readings_is_capped_and_ends_in_the_group() {
        let p = wheel();
        let mut c = Coach::default();
        let dropped = |g: i32| reading(vec![row("a", 3.0, -g), row("b", 3.0, -g - 3)]);
        rode_with_them(&mut c, &p, -1.0);
        c.update(&p, 1000.0, None, &dropped(30), 0.0);
        c.update(&p, 1000.0, None, &dropped(29), 0.5);
        assert_eq!(c.v.mode, Mode::None, "two readings aren't enough");
        c.update(&p, 1000.0, None, &dropped(28), 1.0);
        assert_eq!(c.v.mode, Mode::Bridge);
        assert_eq!((c.v.group_pos.as_str(), c.v.group_unit.as_str()), ("28 m", "to group"));
        assert!((c.v.closing.unwrap() - 2.0).abs() < 1e-9);
        // 210 W group × (1 + 28/250)³ ≈ 292 W: under the 25 s cap, so that's the target.
        assert_eq!((c.v.target, c.v.unit.as_str()), (Some(290.0), "target · 25 s"));
        // With W′ nearly gone it can’t close: no full-screen mode, advice to hold a steady pace...
        c.update(&p, 1000.0, Some(500.0), &dropped(40), 1.5);
        assert_eq!(c.v.mode, Mode::None);
        let keep = round5(210.0f64.min(realistic(&p, Some(500.0), 120.0)));
        let a = c.v.advice.clone().unwrap();
        assert_eq!(a.target, format!("{keep} W"));
        assert!(a.text.starts_with("Can’t close 40 m"), "{}", a.text);
        // ...for the rest of this bridge, even if W′ looks enough again a second later (no flicker).
        c.update(&p, 1000.0, None, &dropped(30), 11.0);
        assert_eq!(c.v.mode, Mode::None);
        assert!(
            c.v.advice
                .as_ref()
                .unwrap()
                .text
                .starts_with("Can’t close 30 m in 15 s"),
            "the window counts down"
        );
        // One "in group" reading may be a flicker; the second one ends it.
        c.update(&p, 1000.0, None, &reading(vec![row("a", 3.0, -3)]), 11.5);
        assert!(c.msg.is_none());
        c.update(&p, 1000.0, None, &reading(vec![row("a", 3.0, -3)]), 12.0);
        assert_eq!(c.v.mode, Mode::None);
        assert!(c.msg.take().unwrap().starts_with("Back in the group"));
    }

    #[test]
    fn no_bridge_from_the_front_of_your_own_group() {
        // 3:59 in the 2026-12-17 race: five riders on your wheel, one rider 20–30 m up the road.
        let p = wheel();
        let mut c = Coach::default();
        for (i, g) in [26, 27, 28, 29, 30].into_iter().enumerate() {
            let rd = reading(vec![
                row("up", 4.1, -g),
                row("idle", 0.0, -g - 7),
                row("r1", 3.9, 2),
                row("r2", 5.3, 3),
                row("r3", 2.8, 4),
                row("r4", 0.2, 7),
                row("r5", 1.8, 8),
            ]);
            c.update(&p, 1000.0, None, &rd, i as f64);
        }
        assert_eq!(c.v.mode, Mode::None);
        assert_eq!(
            c.v.advice.as_ref().map(|a| a.target.as_str()),
            Some("3–5"),
            "in the wind: let someone pass"
        );
    }

    #[test]
    fn small_or_flickering_gaps_are_no_bridge() {
        let p = wheel();
        let mut c = Coach::default();
        let ahead = |g: i32| reading(vec![row("a", 3.0, -g), row("b", 3.0, -g - 3), row("c", 3.0, -g - 6)]);
        for (i, g) in [14, 16, 27, 14, 20, 27, 16, 14, 18, 22].into_iter().enumerate() {
            c.update(&p, 1000.0, None, &ahead(g), i as f64);
            assert_eq!(c.v.mode, Mode::None, "gap {g} at {i} s");
        }
    }

    #[test]
    fn a_bridge_that_does_not_close_is_given_up() {
        // 4:47–5:27 in the race: the gap grew from 35 to 98 m while Bridge asked for a new 25 s effort every second.
        let p = wheel();
        let mut c = Coach::default();
        let dropped = |g: i32| reading(vec![row("a", 3.0, -g), row("b", 3.0, -g - 3)]);
        rode_with_them(&mut c, &p, -1.0);
        let mut t = 0.0;
        for g in 35..=54 {
            c.update(&p, 1000.0, None, &dropped(g), t);
            t += 1.0;
        }
        assert_eq!(c.v.mode, Mode::Bridge, "still within 20 m of the start");
        c.update(&p, 1000.0, None, &dropped(58), t);
        assert_eq!(c.v.mode, Mode::None, "the gap grew by 20 m: given up");
        assert_eq!(c.v.advice.as_ref().map(|a| a.target.as_str()), Some("own group"));
        for g in 59..=70 {
            t += 1.0;
            c.update(&p, 1000.0, None, &dropped(g), t);
            assert_eq!(c.v.mode, Mode::None, "no new bridge while the gap grows ({g} m)");
            assert_eq!(c.v.advice.as_ref().map(|a| a.target.as_str()), Some("own group"));
        }
        // Gap not shrinking by 30% in 25 s ends it as well.
        let mut c = Coach::default();
        rode_with_them(&mut c, &p, -1.0);
        for i in 0..40 {
            c.update(&p, 1000.0, None, &dropped(30), i as f64);
            if i == 2 {
                assert_eq!(c.v.mode, Mode::Bridge);
            }
            if i == 12 {
                assert_eq!(c.v.unit, "target · 15 s", "the window counts down");
            }
        }
        assert_eq!(c.v.mode, Mode::None);
    }

    #[test]
    fn a_rider_up_the_road_or_a_misread_is_no_attack() {
        // 5:39 in the race: Sille63 rode steadily ~30 m ahead at 4.1 W/kg; one misread gap must not make an attack.
        let p = wheel();
        let mut c = Coach::default();
        let rd = |s: i32, sw: f64| {
            reading(vec![
                row("Sille63", sw, s),
                row("x", 4.0, -2),
                row("y", 4.5, 1),
                row("z", 4.2, 14),
            ])
        };
        for (i, (s, sw)) in [(-29, 4.1), (-3, 4.1), (-29, 6.5), (-30, 6.5), (-34, 6.5), (-38, 6.5)]
            .into_iter()
            .enumerate()
        {
            c.update(&p, 1000.0, None, &rd(s, sw), i as f64);
            assert_eq!(c.v.mode, Mode::None, "reading {i}");
        }
    }

    #[test]
    fn no_attack_at_the_group_pace_or_when_you_ease_off() {
        let p = wheel();
        // Pulling away at 4.1 W/kg while the others ride 4.0: no attack.
        let mut c = Coach::default();
        for (i, g) in [-2, -5, -8, -11].into_iter().enumerate() {
            c.update(
                &p,
                1000.0,
                None,
                &reading(vec![row("r", 4.1, g), row("a", 4.0, -1), row("b", 4.0, 2)]),
                i as f64,
            );
            assert_eq!(c.v.mode, Mode::None);
        }
        // You ease off: everyone drifts ahead 3 m/s, the strong one too. No attack.
        let mut c = Coach::default();
        for i in 0..4 {
            let d = 3 * i;
            c.update(
                &p,
                1000.0,
                None,
                &reading(vec![
                    row("r", 6.0, -2 - d),
                    row("a", 3.0, -1 - d),
                    row("b", 3.0, 2 - d),
                    row("c", 3.0, 5 - d),
                ]),
                i as f64,
            );
            assert_eq!(c.v.mode, Mode::None);
        }
    }

    #[test]
    fn no_bridge_to_a_group_you_were_never_in() {
        // 6:30 and 8:18 in the 2026-12-17 race: you ride in your own group, another one is 86–93 m up the road.
        let p = wheel();
        let mut c = Coach::default();
        let ahead = |g: i32| reading(vec![row("x", 3.0, -g), row("y", 3.0, -g - 2), row("z", 3.0, -g - 4)]);
        for i in 0..6 {
            c.update(&p, 1000.0, None, &ahead(30 + i), i as f64);
            assert_eq!(c.v.mode, Mode::None);
        }
        assert_eq!(
            c.v.advice.as_ref().map(|a| a.target.as_str()),
            Some("own group"),
            "no \"close the gap\" either"
        );
        // Rode with them more than a minute ago: still not your group.
        let mut c = Coach::default();
        c.update(
            &p,
            1000.0,
            None,
            &reading(vec![row("x", 3.0, -3), row("y", 3.0, -5), row("z", 3.0, -7)]),
            0.0,
        );
        for i in 0..6 {
            c.update(&p, 1000.0, None, &ahead(30 + i), 70.0 + i as f64);
            assert_eq!(c.v.mode, Mode::None);
        }
        // Dropped half a minute ago: bridge.
        let mut c = Coach::default();
        c.update(
            &p,
            1000.0,
            None,
            &reading(vec![row("x", 3.0, -3), row("y", 3.0, -5), row("z", 3.0, -7)]),
            0.0,
        );
        for i in 0..3 {
            c.update(&p, 1000.0, None, &ahead(30 + i), 30.0 + i as f64);
        }
        assert_eq!(c.v.mode, Mode::Bridge);
    }

    #[test]
    fn no_bridge_once_the_group_is_gone() {
        let p = wheel();
        let mut c = Coach::default();
        let dropped = |g: i32| reading(vec![row("a", 3.0, -g), row("b", 3.0, -g - 2)]);
        c.update(&p, 1000.0, None, &dropped(250), 0.0);
        c.update(&p, 1000.0, None, &dropped(253), 0.5);
        c.update(&p, 1000.0, None, &dropped(255), 1.0);
        assert_eq!(c.v.mode, Mode::None);
        assert_eq!(c.v.advice.as_ref().unwrap().target, "own group");
    }

    #[test]
    fn no_bridge_on_a_climb_with_a_big_gap() {
        let p = plan(vec![zone(0.0, 10000.0, "weak", None)]);
        let mut c = Coach::default();
        let dropped = |g: i32| reading(vec![row("a", 3.0, -g)]);
        c.update(&p, 1000.0, None, &dropped(80), 0.0);
        c.update(&p, 1000.0, None, &dropped(80), 0.5);
        assert_eq!(c.v.mode, Mode::None);
        assert_eq!(c.v.advice.as_ref().map(|a| a.target.as_str()), Some("own pace"));
    }

    #[test]
    fn realistic_is_capped_by_w_prime_left() {
        let p = wheel();
        assert_eq!(realistic(&p, None, 60.0), round5(450.0 * 0.97));
        assert_eq!(realistic(&p, Some(3000.0), 60.0), round5((250.0 + 50.0) * 0.97));
    }

    #[test]
    fn tests_fake_modes_without_a_race() {
        let p = wheel();
        let mut c = Coach::default();
        c.start_test(Some(TestMode::Bridge), 100.0);
        c.test_tick(&p, None, 104.0);
        assert_eq!(c.view().mode, Mode::Bridge);
        assert!(c.view().test && c.view().test_power.is_some());
        c.update(&p, 1000.0, None, &Reading::default(), 104.5);
        assert_eq!(c.view().mode, Mode::Bridge, "live data doesn't override a test");
        c.start_test(None, 105.0);
        assert_eq!(c.view(), CoachView::default());
    }
}
