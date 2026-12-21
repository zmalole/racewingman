//! Number formatting that matches JavaScript exactly, so plans and texts stay identical to the planner.

/// `Math.round`: halves round toward +∞.
pub fn round(x: f64) -> f64 {
    let f = x.floor();
    if x - f >= 0.5 {
        f + 1.0
    } else {
        f
    }
}

/// `Math.round(x / 5) * 5`
pub fn round5(x: f64) -> f64 {
    round(x / 5.0) * 5.0
}

/// `Number.prototype.toFixed`: exact decimal value, ties away from zero.
pub fn to_fixed(x: f64, digits: usize) -> String {
    if !x.is_finite() {
        return format!("{x}");
    }
    let neg = x < 0.0;
    let exact = format!("{:.60}", x.abs());
    let (int, frac) = exact.split_once('.').unwrap();
    let mut digs: Vec<u8> = int.bytes().chain(frac.bytes().take(digits)).map(|b| b - b'0').collect();
    let round_up = frac.as_bytes().get(digits).is_some_and(|&b| b >= b'5');
    if round_up {
        let mut i = digs.len();
        loop {
            if i == 0 {
                digs.insert(0, 1);
                break;
            }
            i -= 1;
            if digs[i] == 9 {
                digs[i] = 0
            } else {
                digs[i] += 1;
                break;
            }
        }
    }
    let n_int = digs.len() - digits;
    let mut s: String = digs[..n_int].iter().map(|d| (d + b'0') as char).collect();
    if digits > 0 {
        s.push('.');
        s.extend(digs[n_int..].iter().map(|d| (d + b'0') as char));
    }
    let is_zero = digs.iter().all(|&d| d == 0);
    if neg && !is_zero {
        format!("-{s}")
    } else {
        s
    }
}

/// `+x.toFixed(n)`
pub fn fixed(x: f64, digits: usize) -> f64 {
    to_fixed(x, digits).parse().unwrap()
}

/// `String(n)` for the numbers that show up in texts (integers and short decimals).
pub fn num(x: f64) -> String {
    format!("{x}")
}

/// Planner `km()`: metres → "12.3"
pub fn km(x: f64) -> String {
    to_fixed(x / 1000.0, 1)
}

/// One decimal: "4.2"
pub fn dec1(x: f64) -> String {
    to_fixed(x, 1)
}

/// Planner `fmtT`
pub fn fmt_t(s: f64) -> String {
    let s = round(s) as i64;
    let (h, m, x) = (s / 3600, s % 3600 / 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{x:02}")
    } else {
        format!("{m}:{x:02}")
    }
}

/// Planner `fmtD`
pub fn fmt_d(s: f64) -> String {
    if s < 90.0 {
        format!("{} s", round(s))
    } else {
        fmt_t(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_js() {
        assert_eq!(to_fixed(12.25, 1), "12.3"); // JS ties up; Rust’s {:.1} would give 12.2
        assert_eq!(to_fixed(1.005, 2), "1.00"); // 1.005 is really 1.00499…
        assert_eq!(to_fixed(-0.04, 1), "0.0");
        assert_eq!(to_fixed(9.96, 1), "10.0");
        assert_eq!(round(-2.5), -2.0);
        assert_eq!(round(2.5), 3.0);
        assert_eq!(km(12250.0), "12.3");
        assert_eq!(fmt_t(6980.4), "1:56:20");
        assert_eq!(fmt_d(42.6), "43 s");
        assert_eq!(num(20.0), "20");
    }
}
