//! Full planner pipeline (port of planner `run()` + `planJson()`): inputs → simulation → tactics → `Plan`.

use crate::js::{fixed, round};
use crate::plan::{Climb, Plan, Tactic};
use crate::power::{fit_cp, mmp_at, Mmp};
use crate::route::{repeat_route, route_from_alt, Route, STEP};
use crate::sim::{simulate, SimAttack, SimParams, SimResult};
use crate::tactics::{
    build_tactics, pick_sprint, plan_attacks, start_p, suggest_attacks, AttackInput, PlannedAttack, Rider, SprintPick,
    Zone,
};
use crate::Result;
use serde::{Deserialize, Serialize};

/// Everything the planner page lets you set (planner `st`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannerInputs {
    /// Rival FTP, W/kg
    pub pack: f64,
    /// Race character: 0.92 calm, 1 normal, 1.08 aggressive
    pub aggr: f64,
    pub laps: u32,
    pub draft: bool,
    pub mass: f64,
    pub bike: f64,
    /// Watts; `None` → fitted from `mmp`
    pub cp: Option<f64>,
    /// kJ; `None` → fitted from `mmp`
    pub wp: Option<f64>,
    pub cda: f64,
    /// Start surge, s (0 = none)
    pub start_d: f64,
    pub mmp: Mmp,
    pub route_src: String,
    /// Altitude every 50 m
    pub route_alt: Vec<f64>,
    #[serde(default)]
    pub attacks: Vec<AttackInput>,
}

impl PlannerInputs {
    /// Planner `ensureCP`: fill CP (W, rounded) and W′ (kJ, to 0.5) from the power curve.
    pub fn resolved_cp_wp(&self) -> (f64, f64) {
        let f = fit_cp(&self.mmp);
        let cp = self.cp.unwrap_or_else(|| f.map_or(220.0, |f| round(f.cp)));
        let wp = self
            .wp
            .unwrap_or_else(|| round(f.map_or(15000.0, |f| f.wp) / 500.0) / 2.0);
        (cp, wp)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannerOutput {
    /// What the overlay runs on.
    pub plan: Plan,
    pub route: Route,
    pub sim: SimResult,
    pub zones: Vec<Zone>,
    pub attacks: Vec<PlannedAttack>,
    pub sprint: SprintPick,
    pub start_p: f64,
    /// "Suggest from my profile"
    pub suggested_attacks: Vec<AttackInput>,
    pub cp: f64,
    /// kJ
    pub wp: f64,
}

pub fn build_plan(inp: &PlannerInputs) -> Result<PlannerOutput> {
    let (cp, wp_kj) = inp.resolved_cp_wp();
    let route = repeat_route(&route_from_alt(&inp.route_alt)?, inp.laps.max(1));
    let rider = Rider {
        mass: inp.mass,
        bike: inp.bike,
        cp,
        wp: wp_kj * 1000.0,
        cda: inp.cda,
        pack: inp.pack,
        aggr: inp.aggr,
        start_d: inp.start_d,
        mmp: &inp.mmp,
    };
    let sp0 = start_p(&rider);
    let mut params = SimParams {
        mass: inp.mass,
        bike: inp.bike,
        cp,
        wp: wp_kj * 1000.0,
        mmp: inp.mmp.clone(),
        pack_wkg: inp.pack,
        aggr: inp.aggr,
        draft: inp.draft,
        cda: inp.cda,
        crr: 0.004,
        start: (inp.start_d > 0.0).then_some((inp.start_d, sp0)),
        attacks: vec![],
    };
    let s0 = simulate(&route, &params);
    let attacks = plan_attacks(&s0, &route, &rider, &inp.attacks);
    let suggested_attacks = suggest_attacks(&s0, &route, &rider);
    let mut sim = if attacks.is_empty() {
        s0
    } else {
        params.attacks = attacks
            .iter()
            .map(|a| SimAttack {
                x0: a.x0,
                x1: a.x1,
                p: a.p,
            })
            .collect();
        simulate(&route, &params)
    };
    for (i, c) in sim.climbs.iter_mut().enumerate() {
        c.n = i as u32 + 1;
    }
    let zones = build_tactics(&route, &sim, &rider, &attacks);
    let sprint = pick_sprint(&route, &sim, &rider);
    let plan = to_plan(inp, &route, &sim, &zones, &sprint, cp, wp_kj * 1000.0);
    Ok(PlannerOutput {
        plan,
        route,
        sim,
        zones,
        attacks,
        sprint,
        start_p: sp0,
        suggested_attacks,
        cp,
        wp: wp_kj,
    })
}

/// Planner `planJson`: the compact plan the overlay reads.
fn to_plan(inp: &PlannerInputs, r: &Route, s: &SimResult, zones: &[Zone], sp: &SprintPick, cp: f64, wp: f64) -> Plan {
    let last = r.segs[r.segs.len() - 1];
    let nz = |x: Option<f64>| x.filter(|&v| v != 0.0);
    Plan {
        name: inp.route_src.clone(),
        total: r.total,
        step: STEP,
        alt: r
            .segs
            .iter()
            .map(|g| fixed(g.alt, 1))
            .chain([fixed(last.alt + last.g * STEP, 1)])
            .collect(),
        grade: r.segs.iter().map(|g| fixed(g.g, 4)).collect(),
        need: s.trace.iter().map(|t| round(t.p)).collect(),
        speed: s.trace.iter().map(|t| fixed(t.v, 2)).collect(),
        wbal: s.trace.iter().map(|t| fixed(t.w.max(0.0) / wp, 3)).collect(),
        tactics: zones
            .iter()
            .map(|z| Tactic {
                x0: z.x0,
                x1: z.x1,
                kind: Some(z.kind.as_str().into()),
                dur: nz(z.d),
                p: nz(z.p),
                label: z.kind.label().into(),
                txt: z.txt.clone(),
                color: z.kind.color().into(),
            })
            .collect(),
        climbs: s
            .climbs
            .iter()
            .map(|c| Climb {
                x: c.x,
                n: c.n,
                risk: c.risk.as_str().into(),
            })
            .collect(),
        mass: Some(inp.mass),
        cp: Some(cp),
        wp: Some(wp),
        mmp: Some(inp.mmp.iter().map(|(k, v)| (k.to_string(), *v)).collect()),
        sprint_p: Some(round(sp.p)),
        sprint_d: Some(sp.d),
        p30: mmp_at(&inp.mmp, 30.0).map(round),
        p60: mmp_at(&inp.mmp, 60.0).map(round),
    }
}
