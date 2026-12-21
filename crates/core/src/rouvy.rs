//! Rouvy geometry API response (`{"geometry":[{"latitude","longitude","altitude","distance"}]}`),
//! pasted by the user, to track points with distance and elevation.

use crate::fit::TrackPoint;
use crate::gpx::haversine;
use crate::{Error, Result};
use serde::Deserialize;

#[derive(Deserialize)]
struct Geo {
    geometry: Vec<Pt>,
}

#[derive(Deserialize)]
struct Pt {
    latitude: Option<f64>,
    longitude: Option<f64>,
    altitude: Option<f64>,
    distance: Option<f64>,
}

fn fin(x: Option<f64>) -> Option<f64> {
    x.filter(|v| v.is_finite())
}

pub fn parse_geometry(text: &str) -> Result<Vec<TrackPoint>> {
    let geo: Geo = serde_json::from_str(text.trim())
        .map_err(|_| Error::Parse("This doesn’t look like a Rouvy geometry response".into()))?;
    let mut pts: Vec<TrackPoint> = geo
        .geometry
        .into_iter()
        .filter_map(|p| {
            Some(TrackPoint {
                alt: Some(fin(p.altitude)?),
                lat: fin(p.latitude),
                lon: fin(p.longitude),
                dist: fin(p.distance),
                ..Default::default()
            })
        })
        .collect();
    if pts.len() < 2 {
        return Err(Error::Parse("The geometry has no points".into()));
    }
    if pts.iter().any(|p| p.dist.is_none()) {
        if pts.iter().any(|p| p.lat.is_none() || p.lon.is_none()) {
            return Err(Error::Parse("The geometry has no distance or coordinates".into()));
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
    }
    Ok(pts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_distance_and_altitude() {
        let pts: Vec<String> = (0..=200)
            .map(|i| {
                format!(
                    r#"{{"latitude":50.2,"longitude":15.88,"altitude":{},"distance":{}}}"#,
                    240.0 + i as f64 * 0.1,
                    i as f64 * 5.0
                )
            })
            .collect();
        let text = format!(r#"{{"geometry":[{}]}}"#, pts.join(","));
        let p = parse_geometry(&text).unwrap();
        assert_eq!(p.len(), 201);
        assert_eq!(p[200].dist, Some(1000.0));
        let r = crate::route::build_route(&p).unwrap();
        assert!((r.total - 1000.0).abs() <= 50.0);
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_geometry("hello").is_err());
        assert!(parse_geometry(r#"{"geometry":[]}"#).is_err());
    }
}
