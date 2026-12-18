//! The plan handed from planner to overlay. JSON shape matches the Swift `Plan`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Tactic {
    pub x0: f64,
    pub x1: f64,
    pub label: String,
    pub txt: String,
    pub color: String,
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Climb {
    pub x: f64,
    pub n: u32,
    pub risk: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub name: String,
    pub total: f64,
    pub step: f64,
    pub alt: Vec<f64>,
    pub grade: Vec<f64>,
    pub need: Vec<f64>,
    pub speed: Vec<f64>,
    pub wbal: Vec<f64>,
    pub tactics: Vec<Tactic>,
    pub climbs: Vec<Climb>,
    pub mass: Option<f64>,
    pub cp: Option<f64>,
    pub sprint_p: Option<f64>,
    pub sprint_d: Option<f64>,
    pub p30: Option<f64>,
    pub p60: Option<f64>,
    pub wp: Option<f64>,
    pub mmp: Option<BTreeMap<String, f64>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_swift_overlay_json() {
        let j = r##"{"name":"t","total":1000,"step":50,"alt":[1,2],"grade":[0],"need":[200],
            "speed":[10],"wbal":[1],"tactics":[{"x0":0,"x1":1000,"label":"Sprint","txt":"go","color":"#fff","type":"sprint"}],
            "climbs":[],"cp":250,"sprintP":900,"mmp":{"5":800}}"##;
        let p: Plan = serde_json::from_str(j).unwrap();
        assert_eq!(p.tactics[0].kind.as_deref(), Some("sprint"));
        assert_eq!(p.sprint_p, Some(900.0));
        let back: Plan = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(p, back);
    }
}
