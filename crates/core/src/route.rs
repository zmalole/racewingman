//! Route profile (port of planner `buildRoute`, `repeatRoute`, `findClimbs`).

use crate::fit::TrackPoint;
use crate::{Error, Result};
use serde::Serialize;

pub const STEP: f64 = 50.0;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Seg {
    pub x: f64,
    pub len: f64,
    pub alt: f64,
    pub g: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Route {
    pub segs: Vec<Seg>,
    pub total: f64,
    pub gain: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClimbSpan {
    pub i0: usize,
    pub i1: usize,
    pub x: f64,
    pub len: f64,
    pub gain: f64,
    pub g: f64,
}

/// Resample to 50 m, smooth over 5 points, split into segments with gradient.
pub fn build_route(points: &[TrackPoint]) -> Result<Route> {
    let pts: Vec<(f64, f64)> = points.iter().filter_map(|p| Some((p.dist?, p.alt?))).collect();
    if pts.len() < 10 {
        return Err(Error::Parse(
            "The file has no distance and elevation, so it doesn’t look like a ride of a route".into(),
        ));
    }
    let d0 = pts[0].0;
    let total = pts[pts.len() - 1].0 - d0;
    let mut alt = Vec::new();
    let mut j = 0;
    let mut x = 0.0;
    while x <= total {
        while j < pts.len() - 2 && pts[j + 1].0 - d0 < x {
            j += 1;
        }
        let (a, b) = (pts[j], pts[j + 1]);
        let span = if b.0 - a.0 != 0.0 { b.0 - a.0 } else { 1.0 };
        let f = ((x - (a.0 - d0)) / span).clamp(0.0, 1.0);
        alt.push(a.1 + (b.1 - a.1) * f);
        x += STEP;
    }
    let n = alt.len() as isize;
    let sm: Vec<f64> = (0..n)
        .map(|i| {
            let (mut s, mut c) = (0.0, 0.0);
            for k in -2..=2 {
                if (0..n).contains(&(i + k)) {
                    s += alt[(i + k) as usize];
                    c += 1.0;
                }
            }
            s / c
        })
        .collect();
    let segs: Vec<Seg> = (0..sm.len().saturating_sub(1))
        .map(|i| Seg {
            x: i as f64 * STEP,
            len: STEP,
            alt: sm[i],
            g: (sm[i + 1] - sm[i]) / STEP,
        })
        .collect();
    let gain = segs.iter().fold(0.0, |a, s| a + (s.g * s.len).max(0.0));
    Ok(Route {
        total: segs.len() as f64 * STEP,
        gain,
        segs,
    })
}

/// Route from altitudes every 50 m (planner `routeFromAlt`).
pub fn route_from_alt(alts: &[f64]) -> Result<Route> {
    let pts: Vec<TrackPoint> = alts
        .iter()
        .enumerate()
        .map(|(i, &a)| TrackPoint {
            dist: Some(i as f64 * STEP),
            alt: Some(a),
            ..Default::default()
        })
        .collect();
    build_route(&pts)
}

/// Altitudes every 50 m as the planner stores them after loading a file.
pub fn route_alt(r: &Route) -> Vec<f64> {
    let r10 = |x: f64| crate::js::round(x * 10.0) / 10.0;
    let mut v: Vec<f64> = r.segs.iter().map(|s| r10(s.alt)).collect();
    if let Some(l) = r.segs.last() {
        v.push(r10(l.alt + l.g * STEP));
    }
    v
}

pub fn repeat_route(r: &Route, laps: u32) -> Route {
    if laps <= 1 {
        return r.clone();
    }
    let mut segs = Vec::with_capacity(r.segs.len() * laps as usize);
    for l in 0..laps {
        segs.extend(r.segs.iter().map(|s| Seg {
            x: s.x + l as f64 * r.total,
            ..*s
        }));
    }
    Route {
        segs,
        total: r.total * laps as f64,
        gain: r.gain * laps as f64,
    }
}

/// Climbs: ≥ 2.5% start, continues while ≥ 1.5% (dips up to 200 m), ≥ 300 m and ≥ 12 m gain.
pub fn find_climbs(segs: &[Seg]) -> Vec<ClimbSpan> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < segs.len() {
        if segs[i].g >= 0.025 {
            let (mut j, mut dip, mut k) = (i, 0.0, i);
            while k < segs.len() {
                if segs[k].g >= 0.015 {
                    j = k;
                    dip = 0.0;
                } else {
                    dip += 1.0;
                    if dip * segs[k].len > 200.0 {
                        break;
                    }
                }
                k += 1;
            }
            let len = (j - i + 1) as f64 * segs[i].len;
            let gain = segs[j].alt + segs[j].g * segs[j].len - segs[i].alt;
            if len >= 300.0 && gain >= 12.0 {
                out.push(ClimbSpan {
                    i0: i,
                    i1: j,
                    x: segs[i].x,
                    len,
                    gain,
                    g: gain / len,
                });
            }
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}
