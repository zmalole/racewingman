//! Parity with the original planner JS. Regenerate references with `node tools/golden.mjs`.

use race_core::{build_plan, fit, gpx, power, route, PlannerInputs};
use serde_json::Value;
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name)
}
/// Integers and floats compare equal (8100 vs 8100.0).
fn norm(v: Value) -> Value {
    match v {
        Value::Number(n) => serde_json::Number::from_f64(n.as_f64().unwrap()).map_or(Value::Null, Value::Number),
        Value::Array(a) => Value::Array(a.into_iter().map(norm).collect()),
        Value::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (k, norm(v))).collect()),
        x => x,
    }
}
fn load(name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(fixture(name)).unwrap()).unwrap()
}

/// Collects mismatches so one run shows all of them.
#[derive(Default)]
struct Diff(Vec<String>);
impl Diff {
    fn num(&mut self, what: &str, got: f64, want: &Value, tol: f64) {
        let ok = match want.as_f64() {
            Some(w) => (got - w).abs() <= tol.max(w.abs() * 1e-9),
            None => want.is_null() && got.is_nan(),
        };
        if !ok {
            self.0.push(format!("{what}: got {got}, want {want}"));
        }
    }
    fn opt(&mut self, what: &str, got: Option<f64>, want: &Value, tol: f64) {
        match got {
            Some(g) => self.num(what, g, want, tol),
            None if want.is_null() => {}
            None => self.0.push(format!("{what}: got None, want {want}")),
        }
    }
    fn arr(&mut self, what: &str, got: &[f64], want: &Value, tol: f64) {
        let w = want.as_array().unwrap();
        if got.len() != w.len() {
            self.0.push(format!("{what}: len {} vs {}", got.len(), w.len()));
            return;
        }
        let bad: Vec<usize> = (0..w.len())
            .filter(|&i| (got[i] - w[i].as_f64().unwrap()).abs() > tol)
            .collect();
        if !bad.is_empty() {
            let i = bad[0];
            self.0.push(format!(
                "{what}: {} of {} differ, first [{i}] got {} want {}",
                bad.len(),
                w.len(),
                got[i],
                w[i]
            ));
        }
    }
    fn eq<T: PartialEq + std::fmt::Debug>(&mut self, what: &str, got: T, want: T) {
        if got != want {
            self.0.push(format!("{what}: got {got:?}, want {want:?}"));
        }
    }
    fn check(self, name: &str) {
        assert!(
            self.0.is_empty(),
            "{name}: {} mismatches\n  {}",
            self.0.len(),
            self.0.join("\n  ")
        );
    }
}

#[test]
fn parsing_matches_js() {
    let g = load("golden/parse.json");
    let mut d = Diff::default();

    let pts = gpx::parse_gpx(&std::fs::read_to_string(fixture("sample-race.gpx")).unwrap()).unwrap();
    let r = route::build_route(&pts).unwrap();
    d.num("gpx.total", r.total, &g["gpx"]["total"], 1e-9);
    d.num("gpx.gain", r.gain, &g["gpx"]["gain"], 1e-6);
    d.arr("gpx.alt", &route::route_alt(&r), &g["gpx"]["alt"], 1e-9);

    let f = fit::parse_fit(&std::fs::read(fixture("synthetic-ride.fit")).unwrap()).unwrap();
    let gf = &g["fit"];
    d.eq("fit.n", f.recs.len() as u64, gf["n"].as_u64().unwrap());
    for (rec, want) in [(&f.recs[0], &gf["first"]), (f.recs.last().unwrap(), &gf["last"])] {
        for (k, v) in [
            ("t", rec.t),
            ("p", rec.p),
            ("hr", rec.hr),
            ("dist", rec.dist),
            ("alt", rec.alt),
            ("lat", rec.lat),
            ("lon", rec.lon),
        ] {
            d.opt(&format!("fit.rec.{k}"), v, &want[k], 1e-9);
        }
    }
    d.opt("fit.weight", f.info.weight, &gf["weight"], 1e-9);
    d.opt("fit.manufacturer", f.info.manufacturer, &gf["manufacturer"], 0.0);
    let s = power::power_series(&f.recs);
    d.eq("fit.seriesLen", s.len() as u64, gf["seriesLen"].as_u64().unwrap());
    let m = power::mmp(&s);
    let wm = gf["mmp"].as_object().unwrap();
    d.eq("fit.mmp.keys", m.len(), wm.len());
    for (k, v) in wm {
        d.opt(&format!("fit.mmp[{k}]"), m.get(&k.parse().unwrap()).copied(), v, 1e-9);
    }
    let cp = power::fit_cp(&m);
    d.opt("fit.cp", cp.map(|c| c.cp), &gf["fitCP"]["cp"], 1e-6);
    d.opt("fit.wp", cp.map(|c| c.wp), &gf["fitCP"]["wp"], 1e-6);
    d.num(
        "fit.routeTotal",
        route::build_route(&f.recs).unwrap().total,
        &gf["routeTotal"],
        1e-9,
    );
    d.check("parse");
}

fn check_case(name: &str) {
    let g = load(&format!("golden/case-{name}.json"));
    let inp: PlannerInputs = serde_json::from_value(g["inputs"].clone()).unwrap();
    let out = build_plan(&inp).unwrap();
    let (p, gp, gs) = (&out.plan, &g["plan"], &g["sim"]);
    let mut d = Diff::default();

    // Simulation
    d.num("time", out.sim.time, &gs["time"], 1e-6);
    d.num("minW", out.sim.min_w, &gs["minW"], 1e-6);
    d.num("minAt", out.sim.min_at, &gs["minAt"], 0.0);
    d.num("wEnd", out.sim.w_end, &gs["wEnd"], 1e-6);
    d.num("ifFlat", out.sim.if_flat, &gs["ifFlat"], 1e-12);
    let gc = gs["climbs"].as_array().unwrap();
    d.eq("climbs.len", out.sim.climbs.len(), gc.len());
    for (c, w) in out.sim.climbs.iter().zip(gc) {
        let n = c.n;
        d.num(&format!("climb{n}.x"), c.x, &w["x"], 0.0);
        d.num(&format!("climb{n}.t"), c.t, &w["t"], 1e-6);
        d.num(&format!("climb{n}.pUser"), c.p_user, &w["pUser"], 1e-6);
        d.opt(&format!("climb{n}.pct"), c.pct, &w["pct"], 1e-9);
        d.num(&format!("climb{n}.wAfter"), c.w_after, &w["wAfter"], 1e-6);
        d.num(&format!("climb{n}.cost"), c.cost, &w["cost"], 1e-6);
        d.eq(&format!("climb{n}.risk"), c.risk.as_str(), w["risk"].as_str().unwrap());
    }
    for (sp, w) in out.sim.sprint.iter().zip(gs["sprint"].as_array().unwrap()) {
        d.num(&format!("sprint{}.avail", sp.d), sp.avail, &w["avail"], 1e-9);
    }
    d.num("pickSprint.m", out.sprint.m, &g["pickSprint"]["m"], 0.0);
    d.num("pickSprint.p", out.sprint.p, &g["pickSprint"]["p"], 1e-9);
    d.num("startP", out.start_p, &g["startP"], 0.0);
    d.eq(
        "suggest",
        norm(serde_json::to_value(&out.suggested_attacks).unwrap()),
        norm(g["suggest"].clone()),
    );
    for (a, w) in out.attacks.iter().zip(g["attacks"].as_array().unwrap()) {
        d.num("attack.x0", a.x0, &w["x0"], 1e-9);
        d.num("attack.x1", a.x1, &w["x1"], 1e-6);
        d.num("attack.p", a.p, &w["p"], 0.0);
    }

    // Plan (what the overlay reads); one unit in the last printed digit is allowed for libm differences.
    d.eq("name", p.name.as_str(), gp["name"].as_str().unwrap());
    d.num("total", p.total, &gp["total"], 0.0);
    d.arr("alt", &p.alt, &gp["alt"], 0.1 + 1e-9);
    d.arr("grade", &p.grade, &gp["grade"], 1e-4 + 1e-12);
    d.arr("need", &p.need, &gp["need"], 1.0);
    d.arr("speed", &p.speed, &gp["speed"], 0.01 + 1e-12);
    d.arr("wbal", &p.wbal, &gp["wbal"], 0.001 + 1e-12);
    let gt = gp["tactics"].as_array().unwrap();
    d.eq("tactics.len", p.tactics.len(), gt.len());
    for (i, (t, w)) in p.tactics.iter().zip(gt).enumerate() {
        d.eq(&format!("tactic{i}.type"), t.kind.as_deref(), w["type"].as_str());
        d.num(&format!("tactic{i}.x0"), t.x0, &w["x0"], 1e-6);
        d.num(&format!("tactic{i}.x1"), t.x1, &w["x1"], 1e-6);
        d.opt(&format!("tactic{i}.dur"), t.dur, &w["dur"], 0.0);
        d.opt(&format!("tactic{i}.p"), t.p, &w["p"], 1e-6);
        d.eq(
            &format!("tactic{i}.label"),
            t.label.as_str(),
            w["label"].as_str().unwrap(),
        );
        d.eq(
            &format!("tactic{i}.color"),
            t.color.as_str(),
            w["color"].as_str().unwrap(),
        );
        d.eq(&format!("tactic{i}.txt"), t.txt.as_str(), w["txt"].as_str().unwrap());
    }
    d.eq(
        "climbs",
        norm(serde_json::to_value(&p.climbs).unwrap()),
        norm(gp["climbs"].clone()),
    );
    for k in ["mass", "cp", "wp", "sprintP", "sprintD", "p30", "p60"] {
        let got = serde_json::to_value(p).unwrap()[k].as_f64();
        d.opt(k, got, &gp[k], 0.0);
    }
    d.check(name);
}

#[test]
fn case_default() {
    check_case("default");
}
#[test]
fn case_laps2_nodraft() {
    check_case("laps2_nodraft");
}
#[test]
fn case_attacks() {
    check_case("attacks");
}
#[test]
fn case_gpx0612() {
    check_case("gpx0612");
}

#[test]
fn defaults_match_golden_default_inputs() {
    let g = load("golden/case-default.json");
    let def = race_core::defaults::inputs();
    let (cp, wp) = def.resolved_cp_wp();
    assert_eq!(cp, g["inputs"]["cp"].as_f64().unwrap());
    assert_eq!(wp, g["inputs"]["wp"].as_f64().unwrap());
    assert_eq!(def.route_alt.len(), g["inputs"]["routeAlt"].as_array().unwrap().len());
}
