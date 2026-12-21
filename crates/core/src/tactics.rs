//! Start surge, planned attacks, attack suggestions, sprint pick and tactic zones
//! (port of planner `startP`, `planAttacks`, `suggestAttacks`, `pickSprint`, `buildTactics`).

use crate::js::{dec1, fmt_d, km, num, round, round5};
use crate::physics::Env;
use crate::power::{mmp_at, mmp_at_or, Mmp};
use crate::route::Route;
use crate::sim::SimResult;
use serde::{Deserialize, Serialize};

/// The rider/race settings the tactics need.
#[derive(Debug, Clone)]
pub struct Rider<'a> {
    pub mass: f64,
    pub bike: f64,
    pub cp: f64,
    /// Joules
    pub wp: f64,
    pub cda: f64,
    pub pack: f64,
    pub aggr: f64,
    pub start_d: f64,
    pub mmp: &'a Mmp,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AttackInput {
    pub km: f64,
    pub d: f64,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedAttack {
    pub x0: f64,
    pub x1: f64,
    pub p: f64,
    pub d: f64,
    pub w0: f64,
    pub cost: f64,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct SprintPick {
    pub d: f64,
    pub p: f64,
    /// Metres before the line
    pub m: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ZoneType {
    Wheel,
    Pos,
    Weak,
    Hard,
    Rec,
    Sprint,
    Attack,
    Start,
}

impl ZoneType {
    pub fn as_str(self) -> &'static str {
        use ZoneType::*;
        match self {
            Wheel => "wheel",
            Pos => "pos",
            Weak => "weak",
            Hard => "hard",
            Rec => "rec",
            Sprint => "sprint",
            Attack => "attack",
            Start => "start",
        }
    }
    pub fn label(self) -> &'static str {
        use ZoneType::*;
        match self {
            Wheel => "In the wheel",
            Pos => "Move up",
            Weak => "Weak zone 3–20 min",
            Hard => "Hard",
            Rec => "Recovery",
            Sprint => "Sprint",
            Attack => "My attack",
            Start => "Start",
        }
    }
    /// Colour used in the overlay plan (planner `planJson` palette).
    pub fn color(self) -> &'static str {
        use ZoneType::*;
        match self {
            Wheel => "#6b737c",
            Pos => "#5b8cff",
            Weak => "#e5302a",
            Hard => "#ff8a00",
            Rec => "#9db7ee",
            Sprint => "#ffffff",
            Attack => "#a78bfa",
            Start => "#22d3ee",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Zone {
    #[serde(rename = "type")]
    pub kind: ZoneType,
    pub x0: f64,
    pub x1: f64,
    /// Seconds (attack/start)
    pub d: Option<f64>,
    /// Watts (attack/start target, weak/hard average)
    pub p: Option<f64>,
    pub txt: String,
}

impl Zone {
    fn new(kind: ZoneType, x0: f64, x1: f64, txt: impl Into<String>) -> Self {
        Zone {
            kind,
            x0,
            x1,
            d: None,
            p: None,
            txt: txt.into(),
        }
    }
}

/// Start surge target: passport max for that duration (you’re fresh), 3% margin.
/// Big Rouvy fields hold 50+ km/h for ~3 min, so the default surge is 180 s, ridden evenly.
pub fn start_p(r: &Rider) -> f64 {
    if r.start_d > 0.0 {
        round5(mmp_at_or(r.mmp, r.start_d, r.cp * 1.5) * 0.97)
    } else {
        0.0
    }
}

/// Planned attacks: passport max for the duration, capped by W′ left at that point; 3% margin.
pub fn plan_attacks(s0: &SimResult, route: &Route, r: &Rider, attacks: &[AttackInput]) -> Vec<PlannedAttack> {
    let mut order: Vec<(usize, &AttackInput)> = attacks.iter().enumerate().collect();
    order.sort_by(|a, b| a.1.km.partial_cmp(&b.1.km).unwrap());
    let mut res: Vec<Option<PlannedAttack>> = vec![None; attacks.len()];
    let mut spent = 0.0;
    for (k, a) in order {
        let x0 = (route.total - 100.0).min((a.km * 1000.0).max(0.0));
        let i = (s0.trace.len() - 1).min((x0 / 50.0).floor() as usize);
        let w0 = s0.trace[i].w - spent;
        let d = a.d;
        let p = round5(mmp_at_or(r.mmp, d, r.cp * 1.5).min(r.cp + w0.max(0.0) / d) * 0.97);
        let x1 = route.total.min(x0 + s0.trace[i].v * 1.1 * d);
        let cost = ((p - r.cp) * d).max(0.0);
        spent += cost * 0.5;
        res[k] = Some(PlannedAttack { x0, x1, p, d, w0, cost });
    }
    res.into_iter().map(|a| a.unwrap()).collect()
}

/// Up to two attacks on short climbs where your 15–60 s power beats the pack’s most.
pub fn suggest_attacks(s0: &SimResult, route: &Route, r: &Rider) -> Vec<AttackInput> {
    let pf = |d: f64| {
        if d <= 30.0 {
            1.7
        } else if d <= 60.0 {
            1.5
        } else if d <= 120.0 {
            1.32
        } else {
            1.15
        }
    };
    let last = s0.trace.len() - 1;
    let mut c: Vec<(AttackInput, f64)> = Vec::new();
    for cl in &s0.climbs {
        if cl.t > 180.0 || cl.t < 10.0 {
            continue;
        }
        let d = round5((cl.t * 0.5).clamp(15.0, 60.0));
        let top = cl.x + cl.len;
        let score = mmp_at(r.mmp, d).unwrap_or(0.0) / r.mass / (r.pack * pf(d) * r.aggr);
        let v = s0.trace[last.min(((cl.x.max(top - 300.0)) / 50.0).floor() as usize)].v * 1.1;
        let x0 = cl.x.max(top - v * d);
        let wi = s0.trace[(x0 / 50.0).floor() as usize].w;
        if score >= 1.1 && wi > r.wp * 0.5 && route.total - top > 800.0 {
            c.push((
                AttackInput {
                    km: round(x0 / 100.0) / 10.0,
                    d,
                },
                score,
            ));
        }
    }
    c.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    c.truncate(2);
    c.sort_by(|a, b| a.0.km.partial_cmp(&b.0.km).unwrap());
    c.into_iter().map(|x| x.0).collect()
}

/// Sprint: 15 s if it’s still ≥95% fresh at the finish, else 10 s; start distance from speed on the final gradient.
pub fn pick_sprint(route: &Route, s: &SimResult, r: &Rider) -> SprintPick {
    let last = route.segs[route.segs.len() - 1];
    let o = Env {
        crr: 0.004,
        rho: 1.2,
        cda: r.cda,
        eff: 0.976,
    };
    let s15 = s.sprint_at(15.0);
    let pick = if s15.avail / s15.fresh.unwrap_or(0.0) > 0.95 {
        s15
    } else {
        s.sprint_at(10.0)
    };
    let (mut lo, mut hi) = (3.0, 30.0);
    for _ in 0..50 {
        let m = (lo + hi) / 2.0;
        let pw = ((r.mass + r.bike) * 9.81 * (last.g + o.crr) + 0.5 * o.rho * o.cda * 0.9 * m * m) * m / o.eff;
        if pw > pick.avail {
            hi = m
        } else {
            lo = m
        }
    }
    SprintPick {
        d: pick.d,
        p: pick.avail,
        m: round(lo * pick.d / 10.0) * 10.0,
    }
}

/// Splits the race into tactic zones; gaps are filled with "wheel".
pub fn build_tactics(route: &Route, s: &SimResult, r: &Rider, atk: &[PlannedAttack]) -> Vec<Zone> {
    use ZoneType::*;
    let tr = &s.trace;
    let n = tr.len();
    let cp = r.cp;
    let in_atk = |x: f64| atk.iter().any(|a| x >= a.x0 && x < a.x1);
    let dt = |i: usize| tr[i].t - if i > 0 { tr[i - 1].t } else { 0.0 };
    let hot = |i: usize| tr[i].p > cp * 1.02 && !in_atk(tr[i].x) && tr[i].t > r.start_d + 5.0;

    struct Effort {
        kind: ZoneType,
        x0: f64,
        x1: f64,
        t: f64,
        p: f64,
        pct: f64,
    }
    let mut z: Vec<Effort> = Vec::new();
    let mut i = 0;
    while i < n {
        if hot(i) {
            let (mut j, mut k) = (i, i);
            while k < n {
                if hot(k) {
                    j = k;
                    k += 1;
                } else if k - j <= 2 {
                    k += 1;
                } else {
                    break;
                }
            }
            let (mut t, mut e) = (0.0, 0.0);
            for q in i..=j {
                t += dt(q);
                e += tr[q].p * dt(q);
            }
            let p = e / t;
            let pct = mmp_at(r.mmp, t).filter(|&l| l != 0.0).map_or(1.0, |l| p / l);
            if t >= 15.0 {
                let kind = if t >= 150.0 && pct > 0.8 {
                    Some(Weak)
                } else if pct > 0.85 {
                    Some(Hard)
                } else {
                    None
                };
                if let Some(kind) = kind {
                    z.push(Effort {
                        kind,
                        x0: tr[i].x,
                        x1: tr[j].x + 50.0,
                        t,
                        p,
                        pct,
                    });
                }
            }
            i = j + 1;
        } else {
            i += 1;
        }
    }

    let fin = route.total;
    let sp = pick_sprint(route, s, r);
    let mut out: Vec<Zone> = Vec::new();
    for e in &z {
        out.push(Zone::new(Pos, (e.x0 - 500.0).max(0.0), e.x0, if e.kind == Weak {
            "Get into the front third of the group before the climb: then you can drift back on it without losing the wheel."
        } else {
            "Move up towards the front of the group: the surge is shorter if you’re not at the back."
        }));
        let txt = if e.kind == Weak {
            format!(
                "{} at ~{} W ({} W/kg) — {}% of your max. This is your weak duration: ride it steady, no surge at the bottom, don’t answer attacks. If the group goes faster than {} W, let it go for 5–10 s and catch up on the descent.",
                fmt_d(e.t), round(e.p), dec1(e.p / r.mass), round(e.pct * 100.0), round(mmp_at(r.mmp, e.t).unwrap_or(0.0) * 0.95)
            )
        } else {
            format!(
                "{} at ~{} W — {}% of max. Stay in the wheel, keep out of the wind.",
                fmt_d(e.t),
                round(e.p),
                round(e.pct * 100.0)
            )
        };
        out.push(Zone {
            kind: e.kind,
            x0: e.x0,
            x1: e.x1,
            d: None,
            p: Some(e.p),
            txt,
        });
        let mut r1 = e.x1;
        while r1 < fin - 1500.0 && r1 - e.x1 < 1500.0 {
            r1 += 50.0;
        }
        if r1 > e.x1 + 300.0 {
            out.push(Zone::new(
                Rec,
                e.x1,
                r1,
                "Recover: below CP your W′ comes back. Drink, don’t close gaps yourself.",
            ));
        }
    }
    for a in atk {
        out.push(Zone::new(Pos, (a.x0 - 500.0).max(0.0), a.x0, "Before your attack, get into the first 5 of the group, on someone’s wheel: attack from behind, not from the front."));
        out.push(Zone {
            kind: Attack, x0: a.x0, x1: (a.x0 + 50.0).max(a.x1), d: Some(a.d), p: Some(a.p),
            txt: format!(
                "Your attack: {} s at ~{} W ({} W/kg) — max from your power curve, allowing for fatigue. Go hard, from the wheel, don’t look back.",
                num(a.d), num(a.p), dec1(a.p / r.mass)
            ),
        });
        if a.x1 + 300.0 < fin - 1500.0 {
            out.push(Zone::new(Rec, a.x1, (fin - 1500.0).min(a.x1 + 1000.0), "After the attack: if they let you go, hold CP and don’t look back; if they caught you, hide in the wheel and recover."));
        }
    }
    if r.start_d > 0.0 {
        let p0 = start_p(r);
        let mut k = 0;
        while k < n - 1 && tr[k].t < r.start_d {
            k += 1;
        }
        out.push(Zone {
            kind: Start, x0: 0.0, x1: (tr[k].x + 50.0).max(100.0), d: Some(r.start_d), p: Some(p0),
            txt: format!(
                "Start: {} at ~{} W ({} W/kg) — your passport max for that time, so ride it evenly: after the first 15 s stay under ~{} W, the surge lasts the whole {}. Goal: go with the front group, then straight into the wheel. If your W′ is empty and the wheel goes, let it go and sit in the next group — don’t chase alone.",
                fmt_d(r.start_d), num(p0), dec1(p0 / r.mass), num(round5(p0 * 1.1)), fmt_d(r.start_d)
            ),
        });
    }
    let pos_start = (fin - 1500.0).max(0.0);
    let sp_start = (fin - sp.m).max(0.0);
    out.push(Zone::new(Pos, pos_start, sp_start, format!("Last {} km: stay in the first 10–15 of the group, on someone’s wheel. Don’t go to the front into the wind.", km(fin - pos_start))));
    let sp_txt = if sp.p < mmp_at(r.mmp, sp.d).unwrap_or(0.0) * 0.6 {
        format!("Almost nothing left for a sprint (~{} m to the finish): stay on the wheel to the line, keep your place in the group.", num(sp.m))
    } else {
        format!(
            "Sprint from {} km (~{} m before the finish): {} s at ~{} W.",
            km(sp_start),
            num(sp.m),
            num(sp.d),
            round(sp.p)
        )
    };
    out.push(Zone::new(Sprint, sp_start, fin, sp_txt));

    // Trim overlaps: key zones win over pos/rec.
    out.sort_by(|a, b| a.x0.partial_cmp(&b.x0).unwrap());
    let mut clean: Vec<Zone> = Vec::new();
    for mut o in out {
        if let Some(prev) = clean.last_mut() {
            if o.x0 < prev.x1 {
                if matches!(o.kind, Pos | Rec) {
                    o.x0 = prev.x1
                } else {
                    prev.x1 = o.x0
                }
            }
        }
        if o.x1 - o.x0 >= 50.0 {
            clean.push(o);
        }
    }
    // Fill gaps with "wheel".
    let mut t_out = Vec::new();
    let mut x = 0.0;
    for o in clean.into_iter().filter(|o| o.x1 - o.x0 >= 50.0) {
        if o.x0 - x >= 50.0 {
            t_out.push(Zone::new(Wheel, x, o.x0, "Sit in the wheel mid-group, save energy."));
        }
        x = o.x1;
        t_out.push(o);
    }
    if fin - x >= 50.0 {
        t_out.push(Zone::new(Wheel, x, fin, "Sit in the wheel."));
    }
    t_out
}
