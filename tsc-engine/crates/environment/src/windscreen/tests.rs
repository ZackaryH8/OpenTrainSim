use super::*;

const DOWNPOUR: Shower = Shower {
    density: 1.0,
    sheltered: false,
    boost: 0.0,
};

/// Rain on `panes` panes, after the step that dries them.
fn rain(panes: usize) -> Rain {
    let mut rain = Rain::default();
    rain.enter(panes);
    let first = rain.advance(0.0, Shower::default()).unwrap();
    assert!(first.anew);
    rain
}

/// What a step lets land in all cells at each pane's turn, of 255.
#[derive(Default)]
struct Seen(std::collections::HashMap<[u16; 2], u32>);

impl Seen {
    fn mass(&mut self, step: &Step, pane: usize) -> u32 {
        let before = step.before.iter().filter(|_| pane == 0);
        for &(at, [left, _]) in before.chain(&step.landing[pane]) {
            self.0.insert(at, u32::from(255 - left));
        }
        self.0.values().sum()
    }
}

#[test]
fn each_kind_wets_the_glass_by_its_share() {
    let of = |precipitation_type| {
        on_glass(&Conditions {
            precipitation_type,
            precipitation_density: 0.5,
            ..Conditions::default()
        })
    };
    assert_eq!([0, 1, 2, 3, 4].map(of), [0.5, 0.2, 0.3, 0.05, 0.0]);
}

#[test]
fn there_is_at_most_one_step_in_a_frame() {
    let mut rain = rain(1);
    assert_eq!(rain.advance(0.02, DOWNPOUR), None);
    assert!(rain.advance(0.02, DOWNPOUR).is_some());
    assert_eq!(rain.advance(0.02, DOWNPOUR), None);
    assert!(rain.advance(5.0, DOWNPOUR).is_some());
    assert_eq!(rain.advance(0.02, DOWNPOUR), None);
}

#[test]
fn nothing_happens_on_dry_glass() {
    let mut rain = rain(2);
    assert_eq!(rain.advance(1.0, Shower::default()), None);
    assert!(rain.advance(1.0, DOWNPOUR).is_some());
    // What has landed still runs and dries.
    assert!(rain.advance(1.0, Shower::default()).is_some());
    rain.enter(2);
    assert!(rain.advance(0.0, Shower::default()).unwrap().anew);
    assert_eq!(rain.advance(1.0, Shower::default()), None);
}

#[test]
fn drops_land_as_hard_as_it_rains() {
    let landed = |shower: Shower| {
        let mut rain = rain(1);
        let falling = shower.density;
        let counts = (0..2000).map(|_| rain.count(0, 0.03, falling, shower.boost));
        counts.sum::<usize>() as f32 / 2000.0
    };
    // `rand() % n` with n = 0.03 · 512 · 9.1 = 139: 69 on average.
    assert!((landed(DOWNPOUR) - 69.0).abs() < 4.0);
    let shower = Shower {
        density: 0.4,
        ..DOWNPOUR
    };
    assert!((landed(shower) - 27.0).abs() < 3.0);
    let boosted = Shower {
        boost: 0.25,
        ..DOWNPOUR
    };
    assert!((landed(boosted) - 197.0).abs() < 4.0);
    let mut rain = rain(1);
    let sheltered = Shower {
        sheltered: true,
        ..DOWNPOUR
    };
    // Blades may still gather water.
    let step = rain.advance(1.0, sheltered).unwrap();
    assert_eq!((Seen::default().mass(&step, 0), step.density), (0, 1.0));
}

#[test]
fn a_drop_is_taken_away_in_the_next_step() {
    let mut rain = rain(1);
    let mut seen = Seen::default();
    let step = rain.advance(1.0, DOWNPOUR).unwrap();
    let landed = rain.panes[0].landed.len() as u32;
    assert!(landed > 0);
    // 12 to 199 each.
    assert!((landed * 12..landed * 200).contains(&seen.mass(&step, 0)));
    let step = rain.advance(1.0, Shower::default()).unwrap();
    assert_eq!(seen.mass(&step, 0), 0);
}

#[test]
fn panes_share_what_has_not_been_taken_away() {
    let mut rain = rain(2);
    let step = rain.advance(1.0, DOWNPOUR).unwrap();
    let mut seen = Seen::default();
    let first = seen.mass(&step, 0);
    assert!(seen.mass(&step, 1) > first);
    // The second pane's are still there when the first has taken away its own.
    let step = rain.advance(1.0, Shower::default()).unwrap();
    assert!(seen.mass(&step, 0) > 0);
    assert_eq!(seen.mass(&step, 1), 0);
}

#[test]
fn nothing_goes_along_to_another_vehicle() {
    let mut rain = rain(2);
    let mut seen = Seen::default();
    let step = rain.advance(1.0, DOWNPOUR).unwrap();
    assert!(seen.mass(&step, 0) > 0 && seen.mass(&step, 1) > 0);
    rain.enter(1);
    let step = rain.advance(0.0, Shower::default()).unwrap();
    assert_eq!(seen.mass(&step, 0), 0);
}

#[test]
fn what_evaporates_adds_up_and_starts_again() {
    let mut rain = rain(1);
    rain.advance(1.0, DOWNPOUR);
    let dry: Vec<_> = (0..40)
        .map(|_| rain.advance(0.05, Shower::default()).unwrap().evaporation)
        .collect();
    assert!((dry[0] - 0.00005).abs() < 1e-7);
    assert!((dry[1] - 0.0001).abs() < 1e-7);
    let most = dry.iter().copied().fold(0.0, f32::max);
    assert!((0.0005..0.00056).contains(&most), "{most}");
    assert!(dry.windows(2).any(|two| two[1] < two[0]));
}

#[test]
fn a_splash_stays_on_the_pane() {
    let near = |at| round(at).collect::<Vec<_>>();
    assert_eq!(near([5, 5]), [[5, 4], [4, 5], [5, 6], [6, 5]]);
    assert_eq!(near([0, 0]), [[0, 1], [1, 0]]);
    assert_eq!(near([511, 511]), [[511, 510], [510, 511]]);
}

#[test]
fn no_more_panes_get_wet_than_there_are_maps() {
    let mut rain = Rain::default();
    rain.enter(12);
    assert_eq!(rain.panes(), PANES);
}
