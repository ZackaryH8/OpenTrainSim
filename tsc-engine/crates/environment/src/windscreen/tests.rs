//! Tests of the drops: how they land, run, join and dry, and what the blades take away.

use super::*;

const RAIN: Shower = Shower {
    density: 1.0,
    motion: Vec3::ZERO,
};
const DRY: Shower = Shower {
    density: 0.0,
    motion: Vec3::ZERO,
};
const NONE: [Option<f32>; 2] = [None; 2];

/// Of 64 by 1 texels.
fn strip(texel: impl Fn(u16) -> [u8; 4]) -> Picture {
    Picture::new(64, 1, (0..64).flat_map(texel).collect()).unwrap()
}

/// Blade A goes over the texture from left to right, blade B nowhere.
fn mask() -> [Option<Mask>; 2] {
    Mask::read(&strip(|x| {
        let [low, high] = (65534 - x * 1040).to_le_bytes();
        [low, high, 255, 255]
    }))
}

fn left_of(pane: &Pane, x: f32) -> usize {
    pane.beads().iter().filter(|bead| bead.at.x < x).count()
}

#[test]
fn rain_wets_the_glass_and_it_dries_again() {
    let mut pane = Pane::new(Glass::default(), [None, None]);
    pane.advance(5.0, DRY, NONE);
    assert!(pane.beads().is_empty());
    pane.advance(5.0, RAIN, NONE);
    assert!(pane.beads().len() > 1000);
    assert!(pane.beads().len() <= MOST);
    for _ in 0..10 {
        pane.advance(30.0, DRY, NONE);
    }
    assert!(pane.beads().is_empty());
}

#[test]
fn no_water_is_beside_the_glass() {
    let normals = strip(|x| [128, 128, 255, if x < 32 { 255 } else { 0 }]);
    let mut pane = Pane::new(Glass::new(Some(normals)), [None, None]);
    pane.advance(10.0, RAIN, NONE);
    assert!(!pane.beads().is_empty());
    let clear = |bead: &Bead| pane.glass.is_clear(bead.at) || bead.velocity == Vec2::ZERO;
    assert!(pane.beads().iter().all(clear));
    assert!(left_of(&pane, 0.5) * 100 > pane.beads().len() * 99);
}

#[test]
fn heavy_drops_run_down_and_light_ones_stay() {
    let mut pane = Pane::new(Glass::default(), [None, None]);
    pane.beads = vec![
        Bead::resting(Vec2::new(0.2, 0.2), 0.5),
        Bead::resting(Vec2::new(0.8, 0.2), 1.5),
    ];
    pane.advance(
        1.0,
        Shower {
            density: 1e-9,
            ..DRY
        },
        NONE,
    );
    assert_eq!(pane.beads()[0].at, Vec2::new(0.2, 0.2));
    assert!(pane.beads()[1].at.y > 0.25);
    // It has left something behind.
    assert!(pane.beads().len() > 2);
}

#[test]
fn the_air_pushes_water_up_slanted_glass() {
    let slanted = strip(|_| [128, 218, 218, 255]);
    let glass = Glass::new(Some(slanted));
    let at = Vec2::splat(0.5);
    let force = |speed: f32| {
        let motion = Vec3::Z * speed;
        Vec3::NEG_Y - motion * motion.length() / (AIR_SPEED * AIR_SPEED) * AIR_SHARE
    };
    assert!(glass.along(at, force(0.0)).y > 0.0);
    assert!(glass.along(at, force(60.0)).y < 0.0);
}

#[test]
fn a_mask_tells_when_each_blade_passes() {
    let [a, b] = mask();
    let a = a.unwrap();
    assert!(b.is_none());
    assert_eq!(a.passed_at(Vec2::ZERO), Some(1.0 / 65534.0));
    assert!((a.passed_at(Vec2::new(0.999, 0.5)).unwrap() - 1.0).abs() < 0.01);
    assert!(Picture::new(2, 2, vec![0; 15]).is_none());
    assert!(Picture::new(0, 2, Vec::new()).is_none());
}

#[test]
fn a_blade_takes_what_it_goes_over() {
    let mut pane = Pane::new(Glass::default(), mask());
    pane.advance(3.0, RAIN, [Some(0.0), None]);
    let before = pane.beads().len();
    assert!(left_of(&pane, 0.4) > 0);
    pane.advance(0.0, RAIN, [Some(0.5), None]);
    assert_eq!(left_of(&pane, 0.48), 0);
    assert!(pane.beads().len() > before / 3);
    // One that stands still takes nothing.
    pane.advance(1.0, RAIN, [Some(0.5), None]);
    assert!(left_of(&pane, 0.4) > 0);
}

#[test]
fn an_animation_that_starts_again_wipes_its_ends() {
    let mut pane = Pane::new(Glass::default(), mask());
    pane.advance(3.0, RAIN, [Some(0.9), None]);
    pane.advance(0.0, RAIN, [Some(0.1), None]);
    let within = |range: std::ops::Range<f32>| {
        let mut beads = pane.beads().iter();
        beads.any(|bead| range.contains(&bead.at.x))
    };
    assert!(!within(0.0..0.08));
    assert!(within(0.2..0.8));
    assert!(!within(0.92..1.0));
}
