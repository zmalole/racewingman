//! Rouvy (port of the regex/geometry part of Swift `Reader.ocr`).
//!
//! Layout (normalized, origin bottom left):
//! - bottom centre: `695 m →| 17.81 km   15 m ↗| 202 m` = done, to go; climbed, to climb
//! - top left: race place `1062 / 1530`, then the leaderboard: name, W/kg, gap in m
//! - bottom left: your power `151 W`, speed, heart rate, `91 RPM` (read only when the `RPM`/`KM/H` labels show it's the ride HUD)

use super::{num, re, Observation, Reading, Region, Row, ScreenApp};
use regex::Regex;
use std::sync::LazyLock;

/// Numbers that are not distances: speed, W/kg, grade.
static JUNK: LazyLock<Regex> = LazyLock::new(|| re(r"\d+([.,]\d+)?\s*(km/h|kmh|kph|w/kg|%)"));
/// `17.81 km`, `695 m` (the unit must not run on into a word; checked by hand, no lookahead in `regex`).
static UNIT: LazyLock<Regex> = LazyLock::new(|| re(r"(\d{1,3}(?:[.,]\d{1,3})?)\s*(km|m)"));
static DEC: LazyLock<Regex> = LazyLock::new(|| re(r"(\d{1,3}[.,]\d{1,3})\s*(km)?"));
static PLACE: LazyLock<Regex> = LazyLock::new(|| re(r"(\d{1,5})\s*/\s*(\d{1,5})"));
static DIGITS_LEAD: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*\d{1,3}\s+"));
static WKG: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*(\d{1,2}[.,]\d)\s*$"));
static GAP: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*[•·]?\s*([-−–]?)\s*(\d{1,4})\s*(m)?\s*$"));
static POW: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*(\d{1,4})\s*W\s*$"));
static RPM: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*(\d{2,3})\s*RPM"));
static INT: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*(\d{2,3})\s*$"));

/// Rouvy, read by layout and pattern (port of Swift `Reader.ocr`).
pub struct Rouvy;

impl ScreenApp for Rouvy {
    fn name(&self) -> &'static str {
        "Rouvy"
    }
    fn owns_window(&self, app: &str, bundle_id: &str) -> bool {
        app.contains("rouvy") || bundle_id.contains("rouvy")
    }
    fn parse(&self, obs: &[Observation], total: f64) -> Reading {
        parse(obs, total)
    }
    /// The leaderboard: its 1–2 digit gaps are small enough that a full-window pass misses many.
    fn detail(&self, obs: &[Observation]) -> Option<Region> {
        Some(board(obs).unwrap_or((0.0, 0.25, 0.33, 0.68)))
    }
}

/// The leaderboard as found from its rider names (x, y, w, h; origin bottom left), with room for rows
/// whose names weren't read. None when fewer than 2 names were found.
pub fn board(obs: &[Observation]) -> Option<Region> {
    let b = Board::find(obs);
    let (x0, x1) = ((b.names_x - 0.01).max(0.0), b.right.min(1.0));
    b.found.then_some((x0, b.lo, x1 - x0, b.hi - b.lo))
}

/// A rider name: some letters, not a "W/kg" label (and not "151 W").
fn is_name(o: &Observation) -> bool {
    let t = &o.text;
    t.chars().filter(|c| c.is_alphabetic()).count() >= 2 && t.chars().count() >= 3 && !t.to_lowercase().contains("w/kg")
}

fn median(mut v: Vec<f64>) -> Option<f64> {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied()
}

/// Leaderboard geometry. Rouvy draws it at a size that doesn't follow the window, so its share of the
/// window changes with the display: everything is measured from the rider names, not fixed shares.
struct Board<'a> {
    /// Found from at least 2 names (else the old fixed layout)
    found: bool,
    names: Vec<&'a Observation>,
    names_x: f64,
    /// W/kg values start right of this, gaps right of `gaps_x`; nothing of the board reaches `right`
    values_x: f64,
    gaps_x: f64,
    right: f64,
    /// Height band of the board
    lo: f64,
    hi: f64,
    /// How far a value may sit from its name's height
    tol: f64,
}

impl<'a> Board<'a> {
    fn find(obs: &'a [Observation]) -> Self {
        // Names share a left edge: take the biggest such group (team names and labels start elsewhere).
        let cand: Vec<&Observation> = obs
            .iter()
            .filter(|o| o.x > 0.005 && o.x < 0.4 && o.mid_y() > 0.2 && o.mid_y() < 0.95 && is_name(o))
            .collect();
        let group = |a: &Observation| cand.iter().filter(|n| (n.x - a.x).abs() < 0.01).count();
        let anchor = cand
            .iter()
            .max_by(|a, b| group(a).cmp(&group(b)).then(b.x.total_cmp(&a.x)));
        let mut names: Vec<&Observation> = anchor.map_or(vec![], |a| {
            cand.iter().filter(|n| (n.x - a.x).abs() < 0.01).copied().collect()
        });
        // A team name sits right under its rider's name, in smaller type (on a big display its indent is too small to tell).
        let all = names.clone();
        names.retain(|o| {
            !all.iter()
                .any(|n| n.h > o.h && n.mid_y() > o.mid_y() && n.mid_y() - o.mid_y() < n.h)
        });
        if names.len() < 2 {
            // Old fixed layout (2576×1446 screenshot), for a board with one name or none.
            let names: Vec<&Observation> = obs
                .iter()
                .filter(|o| o.x > 0.01 && o.x < 0.13 && o.mid_y() > 0.25 && o.mid_y() < 0.9 && is_name(o))
                .collect();
            let names_x = names.iter().map(|o| o.x).fold(f64::INFINITY, f64::min);
            let values_x = if names_x.is_finite() { names_x + 0.05 } else { 0.1 };
            let mut b = Board {
                found: false,
                names,
                names_x,
                values_x,
                gaps_x: values_x,
                right: 0.33,
                lo: 0.25,
                hi: 0.9,
                tol: 0.04,
            };
            b.gaps_x = b.wkg_right(obs).unwrap_or(values_x);
            return b;
        }
        let names_x = names.iter().map(|o| o.x).fold(f64::INFINITY, f64::min);
        let mut ys: Vec<f64> = names.iter().map(|o| o.mid_y()).collect();
        ys.sort_by(f64::total_cmp);
        let u = median(names.iter().map(|o| o.h).collect()).unwrap_or(0.02);
        let step = ys
            .windows(2)
            .map(|w| w[1] - w[0])
            .filter(|&d| d > u * 0.5)
            .fold(f64::INFINITY, f64::min);
        let step = if step.is_finite() { step } else { 3.0 * u };
        let widest = names.iter().map(|o| o.max_x()).fold(0.0, f64::max);
        let values_x = names_x + names.iter().map(|o| o.w).fold(f64::INFINITY, f64::min);
        // Rows whose names weren't read still sit within a couple of rows of those that were.
        let (lo, hi) = (
            (ys[0] - 2.0 * step).max(0.15),
            (ys[ys.len() - 1] + 2.0 * step).min(0.95),
        );
        let mut b = Board {
            found: true,
            names,
            names_x,
            values_x,
            gaps_x: values_x,
            // W/kg is never further right than three name widths
            right: names_x + 3.0 * (widest - names_x),
            lo,
            hi,
            tol: (0.45 * step).min(1.5 * u),
        };
        match b.wkg_right(obs) {
            // Gaps take about as much room right of W/kg as the gaps column needs: 0.6 of the board so far.
            Some(g) => {
                b.gaps_x = g;
                b.right = g + 0.6 * (g - names_x);
            }
            None => b.right = names_x + 2.0 * (widest - names_x),
        }
        b
    }

    /// Right edge of the W/kg column (median of its boxes), so a W/kg misread as "3" isn't taken for a gap.
    fn wkg_right(&self, obs: &[Observation]) -> Option<f64> {
        median(
            obs.iter()
                .filter(|o| {
                    o.x > self.values_x
                        && o.max_x() < self.right
                        && o.mid_y() > self.lo
                        && o.mid_y() < self.hi
                        && WKG.is_match(&o.text)
                })
                .map(|o| o.max_x())
                .collect(),
        )
    }
}

/// `total` is the plan length, m: a done/to-go pair must add up to roughly that.
pub fn parse(obs: &[Observation], total: f64) -> Reading {
    let clean = |s: &str| JUNK.replace_all(s, " ").into_owned();
    let mut rd = Reading::default();

    // 1) Bottom centre band: "done →| to go   climbed ↗| to climb".
    let mut band: Vec<&Observation> = obs
        .iter()
        .filter(|o| o.mid_y() < 0.2 && o.x > 0.25 && o.max_x() < 0.9)
        .collect();
    band.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut toks = Vec::new();
    for o in band {
        let s = clean(&o.text);
        for c in UNIT.captures_iter(&s) {
            let end = c.get(0).unwrap().end();
            if s[end..]
                .chars()
                .next()
                .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '/')
            {
                continue;
            }
            let Some(v) = num(&c[1]) else { continue };
            toks.push(if c[2].eq_ignore_ascii_case("km") { v * 1000.0 } else { v });
        }
    }
    if total > 0.0 {
        rd.pair = toks
            .windows(2)
            .find(|w| {
                let sum = w[0] + w[1];
                sum > total * 0.6 && sum < total * 1.6
            })
            .map(|w| (w[0], w[1]));
    }

    // 2) Fallback: any decimal number in km anywhere in the window.
    if rd.pair.is_none() {
        for o in obs {
            let s = clean(&o.text);
            for c in DEC.captures_iter(&s) {
                if let Some(v) = num(&c[1]) {
                    rd.loose.push((v * 1000.0, c.get(2).is_some()));
                }
            }
        }
    }

    // 3) Race place, top left.
    rd.place = obs.iter().filter(|o| o.x < 0.35 && o.mid_y() > 0.75).find_map(|o| {
        let c = PLACE.captures(&o.text)?;
        let (a, n) = (c[1].parse().ok()?, c[2].parse().ok()?);
        (a >= 1 && a <= n).then_some((a, n))
    });

    // Leaderboard rows by height: name (left), W/kg (middle), gap in m (right).
    let b = Board::find(obs);
    let lb: Vec<&Observation> = obs
        .iter()
        .filter(|o| o.mid_y() > b.lo && o.mid_y() < b.hi && o.max_x() < b.right)
        .collect();
    for o in &b.names {
        rd.rows.push(Row {
            name: DIGITS_LEAD.replace(&o.text, "").into_owned(),
            wkg: None,
            gap: None,
            y: o.mid_y(),
            x: o.x,
        });
    }
    let nearest = |rows: &[Row], y: f64| {
        rows.iter()
            .enumerate()
            .filter(|(_, r)| (r.y - y).abs() < b.tol)
            .min_by(|a, b| (a.1.y - y).abs().total_cmp(&(b.1.y - y).abs()))
            .map(|(i, _)| i)
    };
    for o in lb.iter().filter(|o| o.x > b.values_x) {
        let Some(v) = WKG.captures(&o.text).and_then(|c| num(&c[1])) else {
            continue;
        };
        match nearest(&rd.rows, o.mid_y()) {
            Some(i) => rd.rows[i].wkg = Some(v),
            None => rd.rows.push(Row {
                name: "?".into(),
                wkg: Some(v),
                gap: None,
                y: o.mid_y(),
                x: o.x,
            }),
        }
    }
    for o in lb.iter().filter(|o| o.x > b.gaps_x) {
        let Some(c) = GAP.captures(&o.text) else { continue };
        let Ok(v) = c[2].parse::<i32>() else { continue };
        let g = if c[1].is_empty() { v } else { -v };
        rd.gaps.push(g);
        match nearest(&rd.rows, o.mid_y()) {
            Some(i) => rd.rows[i].gap = Some(g),
            None => rd.rows.push(Row {
                name: "?".into(),
                wkg: None,
                gap: Some(g),
                y: o.mid_y(),
                x: o.x,
            }),
        }
    }

    // Vision often misses a gap. A named row without one sits between the rows above and below it:
    // between "ahead" and "behind" it's you or a rider level with you (0); else it's between its neighbours.
    let mut list: Vec<&Row> = rd.rows.iter().filter(|r| r.wkg.is_some() || r.gap.is_some()).collect();
    list.sort_by(|a, b| b.y.total_cmp(&a.y));
    let (mut level, mut between) = (0usize, Vec::new());
    for (i, r) in list.iter().enumerate() {
        if r.name == "?" || r.wkg.is_none() || r.gap.is_some() {
            continue;
        }
        let above = list[..i].iter().rev().find_map(|r| r.gap);
        let below = list[i + 1..].iter().find_map(|r| r.gap);
        match (above, below) {
            (Some(a), Some(b)) if a > 0 || b < 0 => between.push((a + b) / 2),
            (Some(a), None) if a > 0 => {}
            (None, Some(b)) if b < 0 => {}
            _ => level += 1,
        }
    }
    rd.gaps.extend(std::iter::repeat_n(0, level.saturating_sub(1))); // one of them is you
    rd.gaps.extend(between);

    // Your power and cadence, bottom left (on a small window they reach up to the middle). Only with the
    // ride HUD (its "RPM" / "KM/H" labels) on screen: menus have power charts with "362 W" axis labels there.
    let low_left = |o: &&Observation| o.max_x() < 0.5 && o.mid_y() < 0.35;
    let hud = obs.iter().filter(low_left).any(|o| {
        let t = o.text.to_uppercase();
        t.contains("RPM") || t.contains("KM/H")
    });
    if !hud {
        return rd;
    }
    rd.power = obs
        .iter()
        .filter(|o| o.max_x() < 0.5 && o.mid_y() < 0.55)
        .find_map(|o| POW.captures(&o.text)?[1].parse().ok());
    for o in obs.iter().filter(low_left) {
        if let Some(c) = RPM.captures(&o.text) {
            rd.cadence = c[1].parse().ok();
            break;
        }
        if o.text.to_uppercase().contains("RPM") {
            // "91" just above the "RPM" label (distances in the label's own size)
            rd.cadence = obs
                .iter()
                .filter(|u| {
                    (u.mid_x() - o.mid_x()).abs() < o.w.max(o.h) && u.y > o.mid_y() && u.y < o.max_y() + 4.0 * o.h
                })
                .find_map(|u| INT.captures(&u.text)?[1].parse().ok());
            if rd.cadence.is_some() {
                break;
            }
        }
    }
    rd
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Box from pixel coordinates of a 2576×1446 screenshot (origin top left), like Vision would report it.
    fn ob(text: &str, px: f64, py: f64, pw: f64, ph: f64) -> Observation {
        let (w, h) = (2576.0, 1446.0);
        Observation {
            text: text.into(),
            x: px / w,
            y: 1.0 - (py + ph) / h,
            w: pw / w,
            h: ph / h,
        }
    }

    /// Text boxes from the Rouvy screenshot at 1:40 into the race (Tenerife, ~18.5 km): pixels of the 2576×1446
    /// screenshot, and the window corner each is drawn from ('l' top left, 'b' bottom left, 'c' bottom centre,
    /// 'r' top right, 'q' bottom right). Rouvy keeps those offsets whatever the window size.
    const START: &[(&str, f64, f64, f64, f64, char)] = &[
        ("POSITION", 55.0, 48.0, 120.0, 28.0, 'l'),
        ("1062 / 1530", 58.0, 105.0, 205.0, 50.0, 'l'),
        ("00:01:40", 2035.0, 45.0, 145.0, 40.0, 'r'),
        ("80 RiderBB", 140.0, 205.0, 185.0, 40.0, 'l'),
        ("1.7", 485.0, 197.0, 45.0, 30.0, 'l'),
        ("-4", 600.0, 197.0, 30.0, 30.0, 'l'),
        ("78 riderhd", 140.0, 300.0, 260.0, 40.0, 'l'),
        ("2.2", 485.0, 292.0, 45.0, 30.0, 'l'),
        ("-3", 600.0, 292.0, 30.0, 30.0, 'l'),
        ("64 RiderJE", 140.0, 585.0, 255.0, 40.0, 'l'),
        ("2.4", 485.0, 578.0, 45.0, 30.0, 'l'),
        ("42 Rk71", 140.0, 870.0, 130.0, 40.0, 'l'),
        ("1.5", 485.0, 862.0, 45.0, 30.0, 'l'),
        ("1", 612.0, 862.0, 20.0, 30.0, 'l'),
        ("151 W", 215.0, 1050.0, 260.0, 100.0, 'b'),
        ("48.9", 100.0, 1320.0, 110.0, 50.0, 'b'),
        ("KM/H", 130.0, 1375.0, 70.0, 22.0, 'b'),
        ("91", 560.0, 1320.0, 60.0, 50.0, 'b'),
        ("RPM", 565.0, 1375.0, 55.0, 22.0, 'b'),
        ("695 m", 1095.0, 1355.0, 125.0, 45.0, 'c'),
        ("17.81 km", 1300.0, 1355.0, 180.0, 45.0, 'c'),
        ("15 m", 1573.0, 1355.0, 95.0, 45.0, 'c'),
        ("202 m", 1750.0, 1355.0, 125.0, 45.0, 'c'),
        ("-4.2 %", 2370.0, 1340.0, 150.0, 55.0, 'q'),
    ];

    /// `START` as Rouvy would draw it in a window of `w`×`h` of the same pixels.
    fn start_in(w: f64, h: f64) -> Vec<Observation> {
        let (dx, dy) = (2576.0 - w, 1446.0 - h);
        START
            .iter()
            .map(|&(t, x, y, bw, bh, a)| {
                let (x, y) = match a {
                    'l' => (x, y),
                    'b' => (x, y - dy),
                    'c' => (x - dx / 2.0, y - dy),
                    'r' => (x - dx, y),
                    _ => (x - dx, y - dy),
                };
                Observation {
                    text: t.into(),
                    x: x / w,
                    y: 1.0 - (y + bh) / h,
                    w: bw / w,
                    h: bh / h,
                }
            })
            .collect()
    }

    fn rouvy_start() -> Vec<Observation> {
        start_in(2576.0, 1446.0)
    }

    #[test]
    fn reads_rouvy_screen() {
        let rd = parse(&rouvy_start(), 18500.0);
        assert_eq!(rd.pair, Some((695.0, 17810.0)));
        assert!(rd.loose.is_empty());
        assert_eq!(rd.place, Some((1062, 1530)));
        assert_eq!(rd.power, Some(151));
        assert_eq!(rd.cadence, Some(91));
        assert_eq!(rd.gaps, vec![-4, -3, 1]);
        let me = rd.rows.iter().find(|r| r.name == "RiderJE").unwrap();
        assert_eq!((me.wkg, me.gap), (Some(2.4), None));
        assert_eq!(rd.rows[0].name, "RiderBB");
        assert_eq!((rd.rows[0].wkg, rd.rows[0].gap), (Some(1.7), Some(-4)));
    }

    #[test]
    fn no_power_in_menu() {
        // Rouvy's workout menu: its power chart's axis labels sit where the ride HUD shows your power.
        let o = |text: &str, x: f64, y: f64, w: f64, h: f64| Observation {
            text: text.into(),
            x,
            y,
            w,
            h,
        };
        let obs = vec![
            o("START WORKOUT", 0.2122, 0.4570, 0.0959, 0.0185),
            o("362 W", 0.2020, 0.3204, 0.0203, 0.0129),
            o("MY FTP", 0.2049, 0.2636, 0.0203, 0.0129),
            o("241 W", 0.2064, 0.2504, 0.0247, 0.0158),
            o("100 W", 0.2035, 0.1783, 0.0189, 0.0129),
            o("00:05:00", 0.3387, 0.0982, 0.0247, 0.0129),
        ];
        let rd = parse(&obs, 18500.0);
        assert_eq!((rd.power, rd.cadence), (None, None));
    }

    #[test]
    fn reads_single_digit_power() {
        // Stopped pedalling: Rouvy shows "0 W", which must replace the last sprint power.
        for (text, want) in [("0 W", 0), ("7 W", 7)] {
            let obs: Vec<Observation> = rouvy_start()
                .into_iter()
                .map(|o| {
                    if o.text == "151 W" {
                        Observation { text: text.into(), ..o }
                    } else {
                        o
                    }
                })
                .collect();
            assert_eq!(parse(&obs, 18500.0).power, Some(want), "{text}");
        }
    }

    #[test]
    fn pair_must_fit_the_plan_length() {
        // Late in the race: "17.82 km →| 681 m".
        let obs = vec![
            ob("17.82 km", 1030.0, 1355.0, 185.0, 45.0),
            ob("681 m", 1295.0, 1355.0, 125.0, 45.0),
            ob("187 m", 1545.0, 1355.0, 125.0, 45.0),
            ob("30 m", 1750.0, 1355.0, 95.0, 45.0),
        ];
        assert_eq!(parse(&obs, 18500.0).pair, Some((17820.0, 681.0)));
        // A plan of another length: no pair, distances fall back to loose numbers.
        let rd = parse(&obs, 84400.0);
        assert_eq!(rd.pair, None);
        assert_eq!(rd.loose, vec![(17820.0, true)]);
    }

    #[test]
    fn riders_level_with_you_count_as_zero_gaps() {
        // Like the 20.29.00 screenshot: "riderac" is level with you, its "0" not recognized.
        let obs = vec![
            ob("100 LanceLegStr...", 130.0, 205.0, 320.0, 40.0),
            ob("3.4", 485.0, 197.0, 45.0, 30.0),
            ob("-4", 600.0, 197.0, 30.0, 30.0),
            ob("71 riderac", 140.0, 490.0, 190.0, 40.0),
            ob("2.9", 485.0, 483.0, 45.0, 30.0),
            ob("64 RiderJE", 140.0, 585.0, 255.0, 40.0),
            ob("3.4", 485.0, 578.0, 45.0, 30.0),
            ob("22 Rider_TB", 140.0, 775.0, 210.0, 40.0),
            ob("5.1", 485.0, 768.0, 45.0, 30.0),
            ob("2", 612.0, 768.0, 20.0, 30.0),
        ];
        assert_eq!(parse(&obs, 18500.0).gaps, vec![-4, 2, 0]);
    }

    /// Normalized box, as `ocr_png` prints it.
    fn nb(text: &str, x: f64, y: f64, w: f64, h: f64) -> Observation {
        Observation {
            text: text.into(),
            x,
            y,
            w,
            h,
        }
    }

    #[test]
    fn finds_leaderboard_columns_on_a_big_screen() {
        // A 5.8 km race: the leaderboard takes only the left 17% of a large display.
        let obs = vec![
            nb("110 / 385", 0.020, 0.915, 0.044, 0.026),
            nb("54 Rider_One", 0.040, 0.878, 0.068, 0.026),
            nb("Example Team Na", 0.054, 0.870, 0.051, 0.013),
            nb("4.1", 0.125, 0.886, 0.015, 0.013),
            nb("W/kg", 0.122, 0.871, 0.016, 0.013),
            nb("-260", 0.144, 0.886, 0.020, 0.013),
            nb("80 RiderTwo", 0.040, 0.711, 0.044, 0.026),
            nb("3.1", 0.125, 0.718, 0.015, 0.013),
            nb("-253", 0.144, 0.721, 0.020, 0.013),
            nb("26 rider3", 0.041, 0.668, 0.044, 0.018),
            nb("3.0", 0.125, 0.677, 0.013, 0.013),
            nb("56 ride04", 0.041, 0.628, 0.041, 0.016),
            nb("2.3", 0.125, 0.636, 0.013, 0.013),
            nb("54 Rider08", 0.041, 0.585, 0.048, 0.029),
            nb("3.0", 0.125, 0.594, 0.013, 0.013),
            nb("• 8", 0.150, 0.594, 0.012, 0.013),
            nb("85 Rider67", 0.039, 0.539, 0.058, 0.023),
            nb("3.7", 0.125, 0.553, 0.015, 0.013),
            nb("9", 0.153, 0.553, 0.012, 0.013),
        ];
        let rd = parse(&obs, 84400.0);
        assert_eq!(rd.place, Some((110, 385)));
        assert_eq!(
            rd.gaps,
            vec![-260, -253, 8, 9, 0],
            "ride04 is level with you (its 0 unread)"
        );
        let r = rd.rows.iter().find(|r| r.name == "RiderTwo").unwrap();
        assert_eq!((r.wkg, r.gap), (Some(3.1), Some(-253)));
    }

    #[test]
    fn missing_gaps_away_from_you_are_not_zeros() {
        // Rows ahead whose "-9" and "-5" weren't read: between -10 and -5… not level with you.
        let obs = vec![
            nb("50 ridera", 0.040, 0.878, 0.06, 0.02),
            nb("3.5", 0.125, 0.886, 0.013, 0.013),
            nb("-21", 0.148, 0.886, 0.015, 0.013),
            nb("59 Riderb", 0.040, 0.795, 0.06, 0.02),
            nb("5.0", 0.125, 0.804, 0.015, 0.013),
            nb("-10", 0.148, 0.804, 0.015, 0.013),
            nb("87 Rdr74", 0.040, 0.755, 0.06, 0.02),
            nb("3.5", 0.125, 0.762, 0.013, 0.013),
            nb("85 riderc", 0.040, 0.712, 0.06, 0.02),
            nb("3.8", 0.125, 0.721, 0.015, 0.013),
            nb("-5", 0.148, 0.721, 0.012, 0.013),
            nb("26 rider3", 0.041, 0.670, 0.044, 0.018),
            nb("3.5", 0.125, 0.677, 0.013, 0.016),
            nb("98 Rider11235", 0.040, 0.585, 0.06, 0.02),
            nb("4.8", 0.125, 0.594, 0.013, 0.013),
            nb("17", 0.148, 0.594, 0.015, 0.013),
        ];
        assert_eq!(parse(&obs, 84400.0).gaps, vec![-21, -10, -5, 17, -7]);
    }

    /// The same race screen at several window sizes, from a narrow window (where the leaderboard takes 40% of
    /// the width) to an ultrawide one. Below ~1320 px high this fixed layout would overlap itself.
    #[test]
    fn reads_rouvy_at_any_window_size() {
        for (w, h) in [
            (1500.0, 1330.0),
            (1900.0, 1330.0),
            (2576.0, 1446.0),
            (3840.0, 2160.0),
            (5120.0, 2160.0),
        ] {
            let rd = parse(&start_in(w, h), 18500.0);
            let at = format!("{w}×{h}");
            assert_eq!(rd.pair, Some((695.0, 17810.0)), "{at}");
            assert_eq!(rd.place, Some((1062, 1530)), "{at}");
            assert_eq!(rd.power, Some(151), "{at}");
            assert_eq!(rd.cadence, Some(91), "{at}");
            assert_eq!(rd.gaps, vec![-4, -3, 1], "{at}");
            let names: Vec<_> = rd.rows.iter().map(|r| (r.name.as_str(), r.wkg, r.gap)).collect();
            assert_eq!(
                names,
                vec![
                    ("RiderBB", Some(1.7), Some(-4)),
                    ("riderhd", Some(2.2), Some(-3)),
                    ("RiderJE", Some(2.4), None),
                    ("Rk71", Some(1.5), Some(1))
                ],
                "{at}"
            );
            let (x, y, bw, bh) = board(&start_in(w, h)).unwrap();
            assert!(
                x < 140.0 / w && x + bw > 632.0 / w && y < 1.0 - 910.0 / h && y + bh > 1.0 - 205.0 / h,
                "{at}: board {:?}",
                (x, y, bw, bh)
            );
        }
    }

    #[test]
    fn rows_close_together_on_a_5k_display() {
        // The same board at 0.6 of its width share and 0.7 of its height share: rows ~0.03 apart,
        // team names indented by less than the names' own jitter.
        let s = |o: Observation| Observation {
            x: o.x * 0.6,
            y: 1.0 - (1.0 - o.y) * 0.7 - o.h * 0.7,
            w: o.w * 0.6,
            h: o.h * 0.7,
            ..o
        };
        let obs: Vec<Observation> = vec![
            nb("110 / 385", 0.020, 0.915, 0.044, 0.026),
            nb("54 Rider_One", 0.040, 0.878, 0.068, 0.026),
            nb("Example Team Na", 0.054, 0.870, 0.051, 0.013),
            nb("4.1", 0.125, 0.886, 0.015, 0.013),
            nb("W/kg", 0.122, 0.871, 0.016, 0.013),
            nb("-260", 0.144, 0.886, 0.020, 0.013),
            nb("80 RiderTwo", 0.040, 0.711, 0.044, 0.026),
            nb("3.1", 0.125, 0.718, 0.015, 0.013),
            nb("-253", 0.144, 0.721, 0.020, 0.013),
            nb("26 rider3", 0.041, 0.668, 0.044, 0.018),
            nb("3.0", 0.125, 0.677, 0.013, 0.013),
            nb("56 ride04", 0.041, 0.628, 0.041, 0.016),
            nb("2.3", 0.125, 0.636, 0.013, 0.013),
            nb("54 Rider08", 0.041, 0.585, 0.048, 0.029),
            nb("3.0", 0.125, 0.594, 0.013, 0.013),
            nb("• 8", 0.150, 0.594, 0.012, 0.013),
            nb("85 Rider67", 0.039, 0.539, 0.058, 0.023),
            nb("3.7", 0.125, 0.553, 0.015, 0.013),
            nb("9", 0.153, 0.553, 0.012, 0.013),
        ]
        .into_iter()
        .map(s)
        .collect();
        let rd = parse(&obs, 84400.0);
        assert_eq!(rd.gaps, vec![-260, -253, 8, 9, 0]);
        assert!(rd.rows.iter().all(|r| r.name != "Example Team Na"));
        let r = rd.rows.iter().find(|r| r.name == "Rider08").unwrap();
        assert_eq!((r.wkg, r.gap), (Some(3.0), Some(8)));
    }

    #[test]
    fn ignores_speed_grade_and_wkg() {
        let rd = parse(
            &[
                ob("48.9 km/h", 1100.0, 1355.0, 200.0, 45.0),
                ob("3.4 W/kg", 1400.0, 1355.0, 200.0, 45.0),
                ob("6.0 %", 1700.0, 1355.0, 120.0, 45.0),
            ],
            18500.0,
        );
        assert!(rd.is_empty());
    }
}
