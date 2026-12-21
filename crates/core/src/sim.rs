//! Race simulation: pack pace by physics + Skiba W′ balance (port of planner `Core.simulate`).
//!
//! Rouvy calibration (race 06.12): in the pack the air drag is ~0.135 m² (not CdA×0.62),
//! the pack rides ~105% of rival FTP on the flat and doesn’t rest on descents (~80% of flat).
//! With this the model reproduces that race: 25.5 min vs 25.8 actual.

use crate::physics::{flat_if, power_for, push_factor, speed_for, Env};
use crate::power::{mmp_at, Mmp};
use crate::route::{find_climbs, Route};
use serde::Serialize;

#[derive(Debug, Clone)]
pub struct SimAttack {
    pub x0: f64,
    pub x1: f64,
    pub p: f64,
}

#[derive(Debug, Clone)]
pub struct SimParams {
    pub mass: f64,
    pub bike: f64,
    pub cp: f64,
    /// Joules
    pub wp: f64,
    pub mmp: Mmp,
    pub pack_wkg: f64,
    pub aggr: f64,
    pub draft: bool,
    pub cda: f64,
    pub crr: f64,
    /// Start surge: (seconds, watts)
    pub start: Option<(f64, f64)>,
    pub attacks: Vec<SimAttack>,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct TracePoint {
    pub x: f64,
    /// Elapsed seconds at the end of the segment
    pub t: f64,
    /// Watts you need
    pub p: f64,
    /// m/s
    pub v: f64,
    /// W′ balance, J (can go negative)
    pub w: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SimClimb {
    pub n: u32,
    pub i0: usize,
    pub i1: usize,
    pub x: f64,
    pub len: f64,
    pub gain: f64,
    pub g: f64,
    pub pack_p: f64,
    pub t: f64,
    pub e: f64,
    pub p_user: f64,
    pub pct: Option<f64>,
    pub w_before: f64,
    pub w_after: f64,
    pub cost: f64,
    pub risk: Risk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    Low,
    Mid,
    High,
}

impl Risk {
    pub fn as_str(self) -> &'static str {
        match self {
            Risk::Low => "low",
            Risk::Mid => "mid",
            Risk::High => "high",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct SprintOption {
    pub d: f64,
    pub fresh: Option<f64>,
    pub avail: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SimResult {
    pub trace: Vec<TracePoint>,
    pub climbs: Vec<SimClimb>,
    pub time: f64,
    pub min_w: f64,
    pub min_at: f64,
    pub w_end: f64,
    pub sprint: Vec<SprintOption>,
    pub if_flat: f64,
}

impl SimResult {
    pub fn sprint_at(&self, d: f64) -> &SprintOption {
        self.sprint.iter().find(|s| s.d == d).expect("sprint duration")
    }
}

pub fn simulate(route: &Route, p: &SimParams) -> SimResult {
    let o = Env {
        crr: p.crr,
        rho: 1.2,
        cda: 1.0,
        eff: 0.976,
    };
    let kc = p.cda / 0.32;
    let m_user = p.mass + p.bike;
    let m_pack = 72.0 + p.bike;
    let pack_ftp = p.pack_wkg * 72.0;
    let draft_user = if p.draft { 0.135 * kc } else { p.cda };
    let draft_pack = if p.draft { 0.175 * kc } else { p.cda };

    let mut climbs: Vec<SimClimb> = find_climbs(&route.segs)
        .into_iter()
        .map(|c| SimClimb {
            n: 0,
            i0: c.i0,
            i1: c.i1,
            x: c.x,
            len: c.len,
            gain: c.gain,
            g: c.g,
            pack_p: 0.0,
            t: 0.0,
            e: 0.0,
            p_user: 0.0,
            pct: None,
            w_before: 0.0,
            w_after: 0.0,
            cost: 0.0,
            risk: Risk::Low,
        })
        .collect();
    let mut in_climb: Vec<Option<usize>> = vec![None; route.segs.len()];
    for (ci, c) in climbs.iter().enumerate() {
        for slot in &mut in_climb[c.i0..=c.i1] {
            *slot = Some(ci);
        }
    }
    // First pass: how hard the pack climbs, from the climb duration at pack FTP.
    for c in &mut climbs {
        let t: f64 = (c.i0..=c.i1)
            .map(|i| route.segs[i].len / speed_for(pack_ftp, route.segs[i].g, m_pack, &o, draft_pack))
            .sum();
        c.pack_p = pack_ftp * push_factor(t) * p.aggr;
    }
    let est_min = route.total / 11.0 / 60.0; // ~40 km/h in the pack
    let if_flat = flat_if(est_min);

    let mut w = p.wp;
    let mut t = 0.0;
    let mut trace = Vec::with_capacity(route.segs.len());
    let (mut min_w, mut min_at) = (w, 0.0);
    for (i, s) in route.segs.iter().enumerate() {
        let ci = in_climb[i];
        let (v, mut pu);
        if let Some(ci) = ci {
            v = speed_for(climbs[ci].pack_p, s.g, m_pack, &o, draft_pack);
            pu = power_for(
                v,
                s.g,
                m_user,
                &o,
                if s.g > 0.04 { draft_user * 1.35 } else { draft_user },
            )
            .max(0.0);
        } else {
            pu = p.pack_wkg
                * p.mass
                * if_flat
                * (0.9 + 0.1 * p.aggr)
                * (1.0 + s.g.max(0.0) * 5.0)
                * if s.g < -0.02 { 0.8 } else { 1.0 };
            v = speed_for(pu, s.g, m_user, &o, draft_user).min(19.4);
        }
        for a in &p.attacks {
            if s.x >= a.x0 && s.x < a.x1 {
                pu = pu.max(a.p);
            }
        }
        if let Some((d, sp)) = p.start {
            if t < d {
                pu = pu.max(sp);
            }
        }
        let dt = s.len / v;
        if pu > p.cp {
            w -= (pu - p.cp) * dt
        } else {
            w = p.wp - (p.wp - w) * (-(p.cp - pu) * dt / p.wp).exp()
        }
        t += dt;
        if w < min_w {
            min_w = w;
            min_at = s.x;
        }
        trace.push(TracePoint { x: s.x, t, p: pu, v, w });
        if let Some(ci) = ci {
            let c = &mut climbs[ci];
            c.t += dt;
            c.e += pu * dt;
            if i == c.i1 {
                c.w_after = w;
            }
            if i == c.i0 {
                c.w_before = w + if pu > p.cp { (pu - p.cp) * dt } else { 0.0 };
            }
        }
    }
    for c in &mut climbs {
        c.p_user = c.e / c.t;
        c.pct = mmp_at(&p.mmp, c.t).filter(|&l| l != 0.0).map(|l| c.p_user / l);
        c.cost = (c.w_before - c.w_after).max(0.0);
        let pct = c.pct.unwrap_or(0.0);
        c.risk = if c.w_after < 0.0 || pct > 1.0 {
            Risk::High
        } else if c.w_after < p.wp * 0.3 || pct > 0.9 {
            Risk::Mid
        } else {
            Risk::Low
        };
    }
    let w_end = w.max(0.0);
    let sprint = [5.0, 10.0, 15.0, 20.0, 30.0]
        .into_iter()
        .map(|d| {
            let fresh = mmp_at(&p.mmp, d);
            SprintOption {
                d,
                fresh,
                avail: fresh.unwrap_or(0.0).min(p.cp + w_end / d),
            }
        })
        .collect();
    SimResult {
        trace,
        climbs,
        time: t,
        min_w,
        min_at,
        w_end,
        sprint,
        if_flat,
    }
}
