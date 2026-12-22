//! MyWhoosh routes from a link. Pure parsing: the app shell does the HTTP.
//!
//! An event link (`event.mywhoosh.com/event/detail/<id>`) leads to the public event API
//! (`event.mywhoosh.com/whoosh/events/<id>`), whose `links.course_details` points at a
//! mywhooshinfo.com route page. That page carries the profile in an HTML-escaped attribute,
//! `data-mywhoosh-map-data="[{"distance":km,"elevation":m,"lat":…,"lon":…,…}, …]"`.
//! Its `lat`/`lon` are game-map pixels, not geo coordinates, so only distance and elevation are kept.

use crate::fit::TrackPoint;
use crate::{Error, Result};
use regex::Regex;
use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq)]
pub enum Link {
    /// Event id.
    Event(String),
    /// Normalized mywhooshinfo.com route page URL.
    Route(String),
}

static EVENT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:https?://)?event\.mywhoosh\.com/event/detail/([0-9a-fA-F]+)/?(?:[?#].*)?$").unwrap()
});
static ROUTE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:https?://)?(?:www\.)?mywhooshinfo\.com/routes/([a-z0-9-]+)/([A-Za-z0-9_-]+)/?(?:[?#].*)?$")
        .unwrap()
});
static TITLE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?is)<title[^>]*>(.*?)</title>").unwrap());
static WORLD_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*\([^()]*\)\s*$").unwrap());

pub fn parse_link(s: &str) -> Result<Link> {
    let s = s.trim();
    if let Some(c) = EVENT_RE.captures(s) {
        return Ok(Link::Event(c[1].to_lowercase()));
    }
    if let Some(c) = ROUTE_RE.captures(s) {
        return Ok(Link::Route(format!(
            "https://mywhooshinfo.com/routes/{}/{}",
            &c[1], &c[2]
        )));
    }
    Err(Error::Parse(
        "Paste a MyWhoosh event link or a mywhooshinfo.com route link".into(),
    ))
}

pub fn event_api_url(id: &str) -> String {
    format!("https://event.mywhoosh.com/whoosh/events/{id}")
}

#[derive(Debug, Clone, PartialEq)]
pub struct EventInfo {
    pub name: String,
    pub course_url: String,
    /// Metres
    pub distance_m: Option<f64>,
    pub laps: u32,
}

#[derive(Deserialize)]
struct EvResp {
    data: EvData,
}
#[derive(Deserialize)]
struct EvData {
    event: Ev,
}
#[derive(Deserialize)]
struct Ev {
    name: Option<String>,
    distance: Option<serde_json::Value>,
    laps: Option<serde_json::Value>,
    links: Option<EvLinks>,
}
#[derive(Deserialize)]
struct EvLinks {
    course_details: Option<String>,
}

/// "55.6 km" (or a bare number of km) → metres.
fn km_text(v: &serde_json::Value) -> Option<f64> {
    let km = match v {
        serde_json::Value::Number(n) => n.as_f64()?,
        serde_json::Value::String(s) => s.trim().trim_end_matches("km").trim().parse().ok()?,
        _ => return None,
    };
    (km.is_finite() && km > 0.0).then_some(km * 1000.0)
}

pub fn parse_event(json: &str) -> Result<EventInfo> {
    let r: EvResp = serde_json::from_str(json.trim())
        .map_err(|_| Error::Parse("This doesn’t look like a MyWhoosh event".into()))?;
    let ev = r.data.event;
    let course_url = ev
        .links
        .and_then(|l| l.course_details)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::Parse("This event has no course details link".into()))?;
    let laps = ev
        .laps
        .and_then(|v| v.as_u64().or_else(|| v.as_str()?.trim().parse().ok()))
        .unwrap_or(0) as u32;
    Ok(EventInfo {
        name: ev.name.map(|s| s.trim().to_string()).unwrap_or_default(),
        course_url,
        distance_m: ev.distance.as_ref().and_then(km_text),
        laps,
    })
}

#[derive(Debug, Clone)]
pub struct Profile {
    pub points: Vec<TrackPoint>,
    /// From the page title, e.g. "France - Col du Galibier".
    pub name: Option<String>,
    /// The unescaped profile JSON (stable across page loads, unlike the page).
    pub data: String,
}

#[derive(Deserialize)]
struct Pt {
    distance: Option<f64>,
    elevation: Option<f64>,
}

fn fin(x: Option<f64>) -> Option<f64> {
    x.filter(|v| v.is_finite())
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';').filter(|&e| e <= 12) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..end];
        let ch = match ent {
            "quot" => Some('"'),
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
            }
            _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn page_name(html: &str) -> Option<String> {
    let t = unescape(TITLE_RE.captures(html)?[1].trim());
    let t = t.trim_end_matches("| MyWhooshInfo").trim();
    let t = t.strip_suffix(" route").unwrap_or(t);
    let t = WORLD_RE.replace(t, "");
    let t = t.trim();
    (!t.is_empty()).then(|| t.to_string())
}

pub fn parse_route_page(html: &str) -> Result<Profile> {
    const ATTR: &str = "data-mywhoosh-map-data=\"";
    let not_page = || Error::Parse("This doesn’t look like a MyWhooshInfo route page".into());
    let start = html.find(ATTR).ok_or_else(not_page)? + ATTR.len();
    let len = html[start..].find('"').ok_or_else(not_page)?;
    let data = unescape(&html[start..start + len]);
    let raw: Vec<Pt> = serde_json::from_str(&data).map_err(|_| not_page())?;
    let points: Vec<TrackPoint> = raw
        .into_iter()
        .filter_map(|p| {
            Some(TrackPoint {
                dist: Some(fin(p.distance)? * 1000.0),
                alt: Some(fin(p.elevation)?),
                ..Default::default()
            })
        })
        .collect();
    if points.len() < 2 {
        return Err(Error::Parse("The route profile has no points".into()));
    }
    Ok(Profile {
        points,
        name: page_name(html),
        data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links() {
        let ev = Link::Event("6b0bcc0fb586f988cc0a3478".into());
        assert_eq!(
            parse_link("https://event.mywhoosh.com/event/detail/6b0bcc0fb586f988cc0a3478").unwrap(),
            ev
        );
        assert_eq!(
            parse_link("  event.mywhoosh.com/event/detail/6B0BCC0FB586F988CC0A3478/?x=1 ").unwrap(),
            ev
        );
        let rt = Link::Route("https://mywhooshinfo.com/routes/custom-route/30938293".into());
        assert_eq!(
            parse_link("https://mywhooshinfo.com/routes/custom-route/30938293").unwrap(),
            rt
        );
        assert_eq!(
            parse_link("http://www.mywhooshinfo.com/routes/custom-route/30938293/#map").unwrap(),
            rt
        );
        assert!(parse_link("https://evil.com/event.mywhoosh.com/event/detail/abc").is_err());
        assert!(parse_link("https://mywhooshinfo.com.evil.com/routes/x/1").is_err());
        assert!(parse_link("").is_err());
        assert_eq!(event_api_url("abc"), "https://event.mywhoosh.com/whoosh/events/abc");
    }

    #[test]
    fn event() {
        let j = r#"{"status":true,"data":{"user":[],"event":{"id":"x","name":"Sunday Race Club  - Men Finals",
            "distance":"55.6 km","elevation":"1080 m","laps":0,
            "links":{"course_details":"https:\/\/mywhooshinfo.com\/routes\/custom-route\/30938293"}}}}"#;
        let e = parse_event(j).unwrap();
        assert_eq!(e.name, "Sunday Race Club  - Men Finals");
        assert_eq!(e.course_url, "https://mywhooshinfo.com/routes/custom-route/30938293");
        assert!((e.distance_m.unwrap() - 55_600.0).abs() < 1e-6);
        assert_eq!(e.laps, 0);
        let no_link = r#"{"data":{"event":{"name":"A","links":{"course_details":null}}}}"#;
        assert!(parse_event(no_link)
            .unwrap_err()
            .to_string()
            .contains("no course details"));
        assert!(parse_event("<html>").is_err());
    }

    fn page(n: usize) -> String {
        let pts: Vec<String> = (0..n)
            .map(|i| {
                format!(
                    "&#123;&quot;distance&quot;:{},&quot;elevation&quot;:{},&quot;lat&quot;:2486.45,&quot;windSector&quot;:&quot;Headwind&quot;&#125;",
                    i as f64 * 0.02,
                    -5.0 + i as f64 * 0.5
                )
            })
            .collect();
        format!(
            "<html><head><title>France - Col du Galibier (France) route | MyWhooshInfo</title></head>\
             <body><div data-mywhoosh-map-distance=\"55.6\" data-mywhoosh-map-data=\"[{}]\" data-mywhoosh-map-plot-lines=\"[]\"></div></body></html>",
            pts.join(",")
        )
    }

    #[test]
    fn route_page() {
        let p = parse_route_page(&page(101)).unwrap();
        assert_eq!(p.points.len(), 101);
        assert_eq!(p.points[0].alt, Some(-5.0));
        assert!((p.points[100].dist.unwrap() - 2000.0).abs() < 1e-6);
        assert!(p.points[0].lat.is_none());
        assert_eq!(p.name.as_deref(), Some("France - Col du Galibier"));
        assert!(p.data.starts_with("[{\"distance\":0"));
        let r = crate::route::build_route(&p.points).unwrap();
        assert!((r.total - 2000.0).abs() <= 50.0);
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_route_page("").is_err());
        assert!(parse_route_page("<html>hello</html>").is_err());
        assert!(parse_route_page(r#"<div data-mywhoosh-map-data="[]"></div>"#).is_err());
        assert!(parse_route_page(r#"<div data-mywhoosh-map-data="not json"></div>"#).is_err());
    }

    #[test]
    fn unescapes() {
        assert_eq!(
            unescape("a&amp;b &lt;&#39;&#x41;&gt; & &bogus; &"),
            "a&b <'A> & &bogus; &"
        );
    }
}
