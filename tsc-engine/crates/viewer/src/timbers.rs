//! How a junction timber is laid across its length: where its texture is stretched and where not.

/// Across-the-line positions of a timber's edges between `left` and `right`, each with its u.
///
/// A timber no longer than a plain sleeper is one quad, the sleeper texture stretched over it. A
/// longer one keeps the plain sleeper's texture scale over 2·`overhang` at each end (the overhang and
/// the outer rail's chair) and stretches only the middle. `half` is from the centre line to the
/// middle of a rail; a plain sleeper is 2·(`half` + `overhang`) long.
pub fn rungs(
    left: f32,
    right: f32,
    half: f32,
    overhang: f32,
    [u0, u1]: [f32; 2],
) -> Vec<(f32, f32)> {
    let length = right - left;
    let end = (2.0 * overhang).min(length / 2.0);
    let mut rungs = vec![(left, u0)];
    if length - end > 2.0 * half * 1.1 {
        let step = overhang / (half + overhang) * (u1 - u0);
        rungs.extend([(left + end, u0 + step), (right - end, u1 - step)]);
    }
    rungs.push((right, u1));
    rungs
}

#[cfg(test)]
mod tests {
    use super::rungs;

    const HALF: f32 = 0.7525;
    const OVERHANG: f32 = 0.45;

    #[test]
    fn a_plain_length_timber_is_one_quad() {
        let found = rungs(-1.2, 1.2, HALF, OVERHANG, [0.0, 1.0]);
        assert_eq!(found, vec![(-1.2, 0.0), (1.2, 1.0)]);
    }

    #[test]
    fn a_long_timber_keeps_the_sleeper_scale_at_its_ends() {
        let found = rungs(-1.2, 3.3, HALF, OVERHANG, [0.0, 1.0]);
        assert_eq!(found.len(), 4);
        let scale = 1.0 / (2.0 * (HALF + OVERHANG));
        let [(a, ua), (b, ub), (c, uc), (d, ud)] = found[..] else {
            unreachable!()
        };
        assert!(((ub - ua) / (b - a) - scale).abs() < 1e-5);
        assert!(((ud - uc) / (d - c) - scale).abs() < 1e-5);
        assert!((b - a - 0.9).abs() < 1e-5 && (d - c - 0.9).abs() < 1e-5);
    }
}
