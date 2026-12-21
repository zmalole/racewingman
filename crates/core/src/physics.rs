//! Cycling physics and pack-intensity model (port of planner `powerFor`, `speedFor`, `flatIF`, `pushFactor`).

#[derive(Debug, Clone, Copy)]
pub struct Env {
    pub crr: f64,
    pub rho: f64,
    pub cda: f64,
    pub eff: f64,
}

/// Power (W) to ride at `v` m/s on gradient `g` with mass `m`; `draft` is the effective CdA multiplier.
pub fn power_for(v: f64, g: f64, m: f64, o: &Env, draft: f64) -> f64 {
    let th = g.atan();
    let f = m * 9.81 * (th.sin() + o.crr * th.cos()) + 0.5 * o.rho * o.cda * draft * v * v;
    f * v / o.eff
}

/// Speed (m/s, 0.5…30) reached with power `p` — bisection.
pub fn speed_for(p: f64, g: f64, m: f64, o: &Env, draft: f64) -> f64 {
    let (mut lo, mut hi) = (0.5, 30.0);
    for _ in 0..50 {
        let mid = (lo + hi) / 2.0;
        if power_for(mid, g, m, o, draft) > p {
            hi = mid
        } else {
            lo = mid
        }
    }
    lo
}

/// Pack pace on the flat as a share of rival FTP, by race length in minutes.
/// ≤35 min calibrated on the 06.12 race (105%), down to ~76% at 5 h.
const IF_TAB: [(f64, f64); 6] = [
    (35.0, 1.05),
    (60.0, 0.97),
    (90.0, 0.90),
    (120.0, 0.86),
    (180.0, 0.80),
    (300.0, 0.76),
];

pub fn flat_if(min: f64) -> f64 {
    if min <= IF_TAB[0].0 {
        return IF_TAB[0].1;
    }
    for w in IF_TAB.windows(2) {
        let ((a, fa), (b, fb)) = (w[0], w[1]);
        if min <= b {
            let f = (min.ln() - a.ln()) / (b.ln() - a.ln());
            return fa + (fb - fa) * f;
        }
    }
    IF_TAB[IF_TAB.len() - 1].1
}

/// How hard the pack pushes over its FTP for an effort of `d` seconds.
pub fn push_factor(d: f64) -> f64 {
    match d {
        d if d <= 30.0 => 1.7,
        d if d <= 60.0 => 1.5,
        d if d <= 120.0 => 1.32,
        d if d <= 300.0 => 1.15,
        d if d <= 600.0 => 1.06,
        d if d <= 1200.0 => 1.0,
        _ => 0.95,
    }
}
