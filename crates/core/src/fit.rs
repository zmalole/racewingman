//! FIT parsing (port of planner `Core.parseFit`): record messages + weight/manufacturer.

use crate::{Error, Result};
use serde::Serialize;

const FIT_EPOCH: i64 = 631_065_600;

/// One sample. `dist`/`alt` are metres, `lat`/`lon` degrees.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct TrackPoint {
    pub t: Option<f64>,
    pub p: Option<f64>,
    pub hr: Option<f64>,
    pub dist: Option<f64>,
    pub alt: Option<f64>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct FitInfo {
    pub weight: Option<f64>,
    pub manufacturer: Option<f64>,
    /// Unix seconds of the first record.
    pub start: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct Fit {
    pub recs: Vec<TrackPoint>,
    pub info: FitInfo,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    U,
    S,
    F,
    D,
    Str,
}

fn base_type(bt: u8) -> Option<(usize, Kind)> {
    use Kind::*;
    Some(match bt {
        0 | 2 | 10 | 13 => (1, U),
        1 => (1, S),
        3 => (2, S),
        4 | 11 => (2, U),
        5 => (4, S),
        6 | 12 => (4, U),
        7 => (1, Str),
        8 => (4, F),
        9 => (8, D),
        _ => return None,
    })
}

struct Def {
    le: bool,
    global: u16,
    fields: Vec<(u8, usize, u8)>,
    dev_size: usize,
}

fn bad() -> Error {
    Error::Parse("Corrupt FIT file".into())
}

pub fn parse_fit(buf: &[u8]) -> Result<Fit> {
    if buf.len() < 14 || &buf[8..12] != b".FIT" {
        return Err(Error::Parse("Not a FIT file".into()));
    }
    let hs = buf[0] as usize;
    let size = u32::from_le_bytes(buf[4..8].try_into().unwrap()) as usize;
    let end = (hs + size).min(buf.len());
    let mut p = hs;
    let mut defs: [Option<Def>; 16] = Default::default();
    let mut recs = Vec::new();
    let mut info = FitInfo::default();
    let mut last_ts: Option<f64> = None;
    let get = |p: usize, n: usize| buf.get(p..p + n).ok_or_else(bad);

    while p < end {
        let h = buf[p];
        p += 1;
        let (lt, comp, off);
        if h & 0x80 != 0 {
            lt = ((h >> 5) & 3) as usize;
            off = (h & 0x1f) as f64;
            comp = true;
        } else {
            lt = (h & 0x0f) as usize;
            off = 0.0;
            comp = false;
            if h & 0x40 != 0 {
                let hd = get(p, 5)?;
                let le = hd[1] == 0;
                let g = if le {
                    u16::from_le_bytes([hd[2], hd[3]])
                } else {
                    u16::from_be_bytes([hd[2], hd[3]])
                };
                let n = hd[4] as usize;
                p += 5;
                let mut fields = Vec::with_capacity(n);
                for _ in 0..n {
                    let f = get(p, 3)?;
                    fields.push((f[0], f[1] as usize, f[2] & 0x1f));
                    p += 3;
                }
                let mut dev_size = 0;
                if h & 0x20 != 0 {
                    let nd = *buf.get(p).ok_or_else(bad)? as usize;
                    p += 1;
                    for _ in 0..nd {
                        dev_size += *buf.get(p + 1).ok_or_else(bad)? as usize;
                        p += 3;
                    }
                }
                defs[lt] = Some(Def {
                    le,
                    global: g,
                    fields,
                    dev_size,
                });
                continue;
            }
        }
        let d = defs[lt].as_ref().ok_or_else(bad)?;
        let mut v: [Option<f64>; 256] = [None; 256];
        for &(num, sz, bt) in &d.fields {
            if let Some((tsz, kind)) = base_type(bt) {
                if tsz == sz && kind != Kind::Str {
                    let b = get(p, sz)?;
                    let x: f64 = match (kind, sz) {
                        (Kind::F, _) => {
                            (if d.le {
                                f32::from_le_bytes(b.try_into().unwrap())
                            } else {
                                f32::from_be_bytes(b.try_into().unwrap())
                            }) as f64
                        }
                        (Kind::D, _) => {
                            if d.le {
                                f64::from_le_bytes(b.try_into().unwrap())
                            } else {
                                f64::from_be_bytes(b.try_into().unwrap())
                            }
                        }
                        (Kind::S, 1) => b[0] as i8 as f64,
                        (_, 1) => b[0] as f64,
                        (Kind::S, 2) => {
                            (if d.le {
                                i16::from_le_bytes([b[0], b[1]])
                            } else {
                                i16::from_be_bytes([b[0], b[1]])
                            }) as f64
                        }
                        (_, 2) => {
                            (if d.le {
                                u16::from_le_bytes([b[0], b[1]])
                            } else {
                                u16::from_be_bytes([b[0], b[1]])
                            }) as f64
                        }
                        (Kind::S, _) => {
                            (if d.le {
                                i32::from_le_bytes(b.try_into().unwrap())
                            } else {
                                i32::from_be_bytes(b.try_into().unwrap())
                            }) as f64
                        }
                        _ => {
                            (if d.le {
                                u32::from_le_bytes(b.try_into().unwrap())
                            } else {
                                u32::from_be_bytes(b.try_into().unwrap())
                            }) as f64
                        }
                    };
                    let invalid = match (sz, kind) {
                        (1, Kind::S) => x == 127.0 || x == -128.0,
                        (1, _) => x == 255.0,
                        (2, Kind::S) => x == 32767.0 || x == -32768.0,
                        (2, _) => x == 65535.0,
                        (4, Kind::S) => x == 2147483647.0 || x == -2147483648.0,
                        (4, Kind::U) => x == 4294967295.0,
                        _ => false,
                    };
                    v[num as usize] = if invalid { None } else { Some(x) };
                }
            }
            p += sz;
        }
        p += d.dev_size;
        if let Some(ts) = v[253] {
            last_ts = Some(ts);
        } else if let (true, Some(lts)) = (comp, last_ts) {
            let lts_i = lts as i64;
            let mut ts = (lts_i & !0x1f) as f64 + off;
            if ts < lts {
                ts += 32.0;
            }
            last_ts = Some(ts);
            v[253] = Some(ts);
        }
        match d.global {
            20 if v[253].is_some() => {
                let alt = v[78].or(v[2]).map(|a| a / 5.0 - 500.0);
                let semi = 180.0 / 2f64.powi(31);
                recs.push(TrackPoint {
                    t: v[253],
                    p: v[7],
                    hr: v[3],
                    dist: v[5].map(|x| x / 100.0),
                    alt,
                    lat: v[0].map(|x| x * semi),
                    lon: v[1].map(|x| x * semi),
                });
            }
            3 => {
                if let Some(w) = v[4].filter(|&w| w != 0.0) {
                    info.weight = Some(w / 10.0);
                }
            }
            0 => info.manufacturer = v[1],
            _ => {}
        }
    }
    recs.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
    info.start = recs.first().and_then(|r| r.t).map(|t| t as i64 + FIT_EPOCH);
    Ok(Fit { recs, info })
}
