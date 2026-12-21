//! GPX parsing (port of planner `Core.parseGpx`): track/route points with elevation, cumulative distance.

use crate::fit::TrackPoint;
use crate::{Error, Result};
use regex::Regex;
use std::sync::LazyLock;

static PT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<(?:trkpt|rtept)\b([^>]*)>(.*?)</(?:trkpt|rtept)>").unwrap());
static LAT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"\blat\s*=\s*["']([^"']+)["']"#).unwrap());
static LON: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"\blon\s*=\s*["']([^"']+)["']"#).unwrap());
static ELE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<ele>([^<]+)</ele>").unwrap());

/// Great-circle distance in metres.
pub fn haversine(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let r = std::f64::consts::PI / 180.0;
    let (dla, dlo) = ((lat2 - lat1) * r, (lon2 - lon1) * r);
    let s = (dla / 2.0).sin().powi(2) + (lat1 * r).cos() * (lat2 * r).cos() * (dlo / 2.0).sin().powi(2);
    2.0 * 6_371_000.0 * s.sqrt().asin()
}

fn num(re: &Regex, s: &str) -> Option<f64> {
    re.captures(s)?
        .get(1)?
        .as_str()
        .trim()
        .parse()
        .ok()
        .filter(|x: &f64| x.is_finite())
}

pub fn parse_gpx(text: &str) -> Result<Vec<TrackPoint>> {
    let mut pts: Vec<TrackPoint> = Vec::new();
    for c in PT.captures_iter(text) {
        let (attrs, body) = (&c[1], &c[2]);
        if let (Some(lat), Some(lon), Some(alt)) = (num(&LAT, attrs), num(&LON, attrs), num(&ELE, body)) {
            pts.push(TrackPoint {
                lat: Some(lat),
                lon: Some(lon),
                alt: Some(alt),
                ..Default::default()
            });
        }
    }
    if pts.len() < 2 {
        return Err(Error::Parse("GPX has no points with elevation".into()));
    }
    let mut d = 0.0;
    pts[0].dist = Some(0.0);
    for i in 1..pts.len() {
        d += haversine(
            pts[i - 1].lat.unwrap(),
            pts[i - 1].lon.unwrap(),
            pts[i].lat.unwrap(),
            pts[i].lon.unwrap(),
        );
        pts[i].dist = Some(d);
    }
    Ok(pts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pts(xml: &str) -> Vec<(f64, f64, f64)> {
        parse_gpx(xml)
            .unwrap()
            .iter()
            .map(|p| (p.lat.unwrap(), p.lon.unwrap(), p.alt.unwrap()))
            .collect()
    }

    const WANT: [(f64, f64, f64); 2] = [(50.2, 15.8, 230.0), (50.21, 15.81, 240.0)];

    #[test]
    fn double_quoted_attributes() {
        assert_eq!(
            pts(
                r#"<trkpt lat="50.2" lon="15.8"><ele>230</ele></trkpt><trkpt lat="50.21" lon="15.81"><ele>240</ele></trkpt>"#
            ),
            WANT
        );
    }

    #[test]
    fn single_and_mixed_quoted_attributes() {
        assert_eq!(pts("<trkpt lat='50.2' lon='15.8'><ele>230</ele></trkpt><trkpt lat='50.21' lon='15.81'><ele>240</ele></trkpt>"), WANT);
        assert_eq!(
            pts(
                r#"<trkpt lat='50.2' lon="15.8"><ele>230</ele></trkpt><rtept lon = '15.81' lat="50.21"><ele>240</ele></rtept>"#
            ),
            WANT
        );
    }
}
