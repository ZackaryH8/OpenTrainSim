//! C-style number formatting (`%g`, `%e`, `%f`) for `tostring` and `string.format`.

/// `%.{prec}g`; `alt` keeps trailing zeros (the `#` flag).
pub fn fmt_g(x: f64, prec: usize, alt: bool) -> String {
    if x.is_nan() {
        return if x.is_sign_negative() {
            "-nan".into()
        } else {
            "nan".into()
        };
    }
    if x.is_infinite() {
        return if x < 0.0 { "-inf".into() } else { "inf".into() };
    }
    let p = prec.max(1);
    if x == 0.0 {
        let z = if alt {
            format!("0.{}", "0".repeat(p - 1))
        } else {
            "0".into()
        };
        return if x.is_sign_negative() {
            format!("-{z}")
        } else {
            z
        };
    }
    let e = format!("{:.*e}", p - 1, x);
    let (mant, exp) = e.split_once('e').unwrap_or((&e, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    if exp < -4 || exp >= p as i32 {
        let mut m = mant.to_string();
        if !alt && m.contains('.') {
            m = m.trim_end_matches('0').trim_end_matches('.').to_string();
        }
        format!("{m}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs())
    } else {
        let decimals = (p as i32 - 1 - exp).max(0) as usize;
        let mut s = format!("{x:.decimals$}");
        if !alt && s.contains('.') {
            s = s.trim_end_matches('0').trim_end_matches('.').to_string();
        }
        s
    }
}

/// `%.{prec}e`
pub fn fmt_e(x: f64, prec: usize, upper: bool) -> String {
    if !x.is_finite() {
        return fmt_g(x, 1, false);
    }
    let s = format!("{x:.prec$e}");
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    let e: i32 = e.parse().unwrap_or(0);
    let r = format!("{m}e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs());
    if upper { r.to_uppercase() } else { r }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn g_matches_c() {
        assert_eq!(fmt_g(0.1, 14, false), "0.1");
        assert_eq!(
            fmt_g(f64::from(1.0f32 / 3.0), 14, false),
            "0.33333334326744"
        );
        assert_eq!(fmt_g(1e20, 14, false), "1e+20");
        assert_eq!(fmt_g(123456.789, 6, false), "123457");
        assert_eq!(fmt_g(0.00001234, 6, false), "1.234e-05");
        assert_eq!(fmt_g(100.0, 6, false), "100");
    }
}
