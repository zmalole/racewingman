//! Power profile (port of planner `powerSeries`, `mmp`, `mergeMmp`, `mmpAt`, `fitCP`).

use crate::fit::TrackPoint;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Best mean power by duration in seconds.
pub type Mmp = BTreeMap<u32, f64>;

pub const DUR: [u32; 23] = [
    1, 2, 3, 5, 8, 10, 15, 20, 30, 45, 60, 90, 120, 180, 240, 300, 420, 600, 900, 1200, 1800, 2700, 3600,
];

/// 1 Hz power series from records (gaps = 0 W), from the earliest to the latest timestamp (records may
/// be out of order, e.g. after a clock reset). Empty if longer than 12 h.
pub fn power_series(recs: &[TrackPoint]) -> Vec<f64> {
    let ts: Vec<(f64, Option<f64>)> = recs
        .iter()
        .filter_map(|x| Some((x.t.filter(|t| t.is_finite())?, x.p)))
        .collect();
    if ts.len() < 2 {
        return vec![];
    }
    let t0 = ts.iter().map(|x| x.0).fold(f64::INFINITY, f64::min);
    let t1 = ts.iter().map(|x| x.0).fold(f64::NEG_INFINITY, f64::max);
    let n = (t1 - t0 + 1.0) as usize;
    if n > 6 * 3600 * 2 {
        return vec![];
    }
    let mut s = vec![0.0; n];
    for (t, p) in ts {
        if let Some(p) = p {
            s[(t - t0) as usize] = p;
        }
    }
    s
}

pub fn mmp(s: &[f64]) -> Mmp {
    let mut cs = vec![0.0; s.len() + 1];
    for i in 0..s.len() {
        cs[i + 1] = cs[i] + s[i];
    }
    let mut o = Mmp::new();
    for d in DUR {
        let d = d as usize;
        if d > s.len() {
            break;
        }
        let mut b: f64 = 0.0;
        for i in 0..=(s.len() - d) {
            let x = cs[i + d] - cs[i];
            if x > b {
                b = x;
            }
        }
        o.insert(d as u32, b / d as f64);
    }
    o
}

/// Best of several curves, made non-increasing (power at d ≥ power at any longer duration).
pub fn merge_mmp(list: &[&Mmp]) -> Mmp {
    let mut best = Mmp::new();
    for m in list {
        for (&k, &v) in m.iter() {
            let e = best.entry(k).or_insert(0.0);
            *e = e.max(v);
        }
    }
    let mut env = Mmp::new();
    let mut run = f64::NEG_INFINITY;
    for (&k, &v) in best.iter().rev() {
        run = run.max(v);
        env.insert(k, run);
    }
    env
}

/// Interpolated (log-time) power for duration `d`. `None` when beyond the data or empty.
pub fn mmp_at(env: &Mmp, d: f64) -> Option<f64> {
    let ks: Vec<(f64, f64)> = env.iter().map(|(&k, &v)| (k as f64, v)).collect();
    let &(k0, v0) = ks.first()?;
    if d <= k0 {
        return Some(v0);
    }
    for w in ks.windows(2) {
        let ((a, va), (b, vb)) = (w[0], w[1]);
        if d <= b {
            let f = (d.ln() - a.ln()) / (b.ln() - a.ln());
            return Some(va + (vb - va) * f);
        }
    }
    None
}

/// JS `mmpAt(...) || fallback` (0 and null both fall back).
pub fn mmp_at_or(env: &Mmp, d: f64, fallback: f64) -> f64 {
    mmp_at(env, d).filter(|&x| x != 0.0).unwrap_or(fallback)
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CpFit {
    /// Watts
    pub cp: f64,
    /// Joules
    pub wp: f64,
}

/// Linear work–time fit on 2–20 min points.
pub fn fit_cp(env: &Mmp) -> Option<CpFit> {
    let t: Vec<f64> = env
        .keys()
        .filter(|&&d| (120..=1200).contains(&d))
        .map(|&d| d as f64)
        .collect();
    if t.len() < 3 {
        return None;
    }
    let w: Vec<f64> = t.iter().map(|&d| d * env[&(d as u32)]).collect();
    let n = t.len() as f64;
    let tm = t.iter().sum::<f64>() / n;
    let wm = w.iter().sum::<f64>() / n;
    let (mut sxy, mut sxx) = (0.0, 0.0);
    for i in 0..t.len() {
        sxy += (t[i] - tm) * (w[i] - wm);
        sxx += (t[i] - tm).powi(2);
    }
    let cp = sxy / sxx;
    Some(CpFit {
        cp,
        wp: (wm - cp * tm).max(5000.0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(t: f64, p: f64) -> TrackPoint {
        TrackPoint {
            t: Some(t),
            p: Some(p),
            ..Default::default()
        }
    }

    #[test]
    fn series_in_order() {
        let s = power_series(&[rec(100.0, 200.0), rec(101.0, 210.0), rec(103.0, 230.0)]);
        assert_eq!(s, vec![200.0, 210.0, 0.0, 230.0]);
    }

    #[test]
    fn series_out_of_order_does_not_panic() {
        // Last record earlier than one in the middle, and one before the first (a timestamp reset).
        let s = power_series(&[
            rec(100.0, 200.0),
            rec(105.0, 250.0),
            rec(98.0, 180.0),
            rec(102.0, 220.0),
        ]);
        assert_eq!(s.len(), 8);
        assert_eq!((s[0], s[2], s[4], s[7]), (180.0, 200.0, 220.0, 250.0));
    }
}
