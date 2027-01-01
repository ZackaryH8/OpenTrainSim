use script::{Child, ChildKind, LightDefaults};

use super::*;

fn child(index: usize, name: &str, kind: ChildKind) -> Child {
    Child {
        name: name.to_owned(),
        kind,
        depth: 0,
        path: vec![index],
        place: [0.0; 3],
        light: (kind == ChildKind::Light).then_some(LightDefaults {
            colour: [1.0; 3],
            range: 1.0,
            day_night: false,
            cone: None,
        }),
        emitter_rate: None,
    }
}

const CHUFFS: Chuffs = Chuffs {
    apart: 1.5,
    heard: 500.0,
};

/// Near its sound, and out of its reach.
const NEAR: (&[Chuffs], f32) = (&[CHUFFS], 100.0);
const FAR: (&[Chuffs], f32) = (&[CHUFFS], 600.0);

/// An engine with a chimney that puffs, an exhaust and a firebox.
fn engine(controls: &[(&str, f32)]) -> (Exhaust, VehicleObject) {
    let spec = Arc::new(world::EmitterSpec {
        rate: 0.5,
        ..world::EmitterSpec::default()
    });
    let list = [
        child(0, STACK, ChildKind::Emitter),
        child(1, "Exhaust", ChildKind::Emitter),
        child(2, "FireboxLight", ChildKind::Light),
    ];
    let controls = controls
        .iter()
        .map(|&(name, value)| controls::Setting::new(name, 0.0, 1.0, value));
    let mut object = VehicleObject::new(ControlSet::new(controls.collect()));
    for child in &list[..2] {
        let emitter = script::Emitter {
            rate: 0.5,
            ..Default::default()
        };
        object.emitters.insert(child.name.clone(), emitter);
    }
    let kinds = Exhausts {
        emitters: vec![
            (0, glam::Mat4::IDENTITY, spec.clone()),
            (1, glam::Mat4::IDENTITY, spec),
        ],
        chuffs: vec![CHUFFS],
    };
    let exhaust = Exhaust::new(&kinds, &list);
    object.children = Some(list.into());
    (exhaust, object)
}

fn on(object: &VehicleObject) -> [bool; 2] {
    [STACK, "Exhaust"].map(|name| object.emitters[name].active)
}

#[test]
fn an_engine_without_a_driver_has_its_emitters_off() {
    let (mut exhaust, mut object) = engine(&[("Startup", 1.0)]);
    exhaust.start(&mut object, false);
    assert_eq!(on(&object), [false, false]);
    object.controls.set_value("Startup", 1.0);
    exhaust.work(&mut object, (false, false), NEAR, 0.0, 0.1);
    assert_eq!(on(&object), [false, false]);
    assert_eq!(object.controls.value("Startup"), Some(0.0));
}

#[test]
fn startup_switches_them_when_it_changes() {
    let (mut exhaust, mut object) = engine(&[("Startup", 0.0)]);
    exhaust.start(&mut object, true);
    // As they come, until it has been above 0.
    exhaust.work(&mut object, (true, false), NEAR, 0.0, 0.1);
    assert!(on(&object)[1]);
    for (startup, lit) in [(1.0, true), (0.0, false)] {
        object.controls.set_value("Startup", startup);
        exhaust.work(&mut object, (true, false), NEAR, 0.0, 0.1);
        assert_eq!(on(&object)[1], lit);
    }
    // A script that drives them is left alone.
    object.controls.set_value("Startup", 1.0);
    exhaust.work(&mut object, (true, true), NEAR, 0.0, 0.1);
    assert!(!on(&object)[1]);
}

#[test]
fn one_without_the_control_leaves_them_to_the_script() {
    let (mut exhaust, mut object) = engine(&[]);
    exhaust.start(&mut object, true);
    object.emitters.get_mut("Exhaust").unwrap().active = false;
    exhaust.work(&mut object, (true, false), NEAR, 0.0, 0.1);
    assert_eq!(on(&object), [true, false]);
}

#[test]
fn the_chimney_puffs_with_the_wheels() {
    let (mut exhaust, mut object) = engine(&[]);
    exhaust.start(&mut object, true);
    let mut run = |chuffs, speed: f32, steps: usize| {
        let mut shown = Vec::new();
        for _ in 0..steps {
            exhaust.work(&mut object, (true, false), chuffs, speed, 0.01);
            shown.push(on(&object)[0]);
        }
        (shown, object.emitters[STACK].rate)
    };
    // Standing it smokes on.
    assert_eq!(run(NEAR, 0.0, 1), (vec![true], 0.01));
    // Backwards at 10 m/s: five puffs in 7.5 m, each 0.48 m long.
    let (shown, _) = run(NEAR, -10.0, 75);
    let begun = shown.windows(2).filter(|two| !two[0] && two[1]).count();
    assert_eq!(begun, 5);
    let lit = shown.iter().filter(|shown| **shown).count();
    assert!((20..=25).contains(&lit), "{lit}");
    // Out of reach of the sound it does not, and fast it smokes on again.
    assert!(!run(FAR, 10.0, 200).0[199]);
    assert_eq!(run(NEAR, 14.0, 1), (vec![true], 0.01));
}

#[test]
fn a_slow_rate_keeps_the_chimney_out_of_it() {
    let (mut exhaust, mut object) = engine(&[]);
    exhaust.start(&mut object, true);
    let stack = object.emitters.get_mut(STACK).unwrap();
    (stack.rate, stack.active) = (11.0, false);
    exhaust.work(&mut object, (true, false), NEAR, 0.0, 0.1);
    assert_eq!(object.emitters[STACK].rate, 11.0);
    assert!(!on(&object)[0]);
}

#[test]
fn the_door_of_the_firebox_lights_the_cab() {
    let (mut exhaust, mut object) = engine(&[("FireboxDoor", 0.0)]);
    exhaust.start(&mut object, true);
    for (door, lit) in [(0.5, true), (0.0, false)] {
        object.controls.set_value("FireboxDoor", door);
        exhaust.work(&mut object, (true, false), NEAR, 0.0, 0.1);
        assert_eq!(object.lights["FireboxLight"].active, Some(lit));
    }
}

#[test]
fn an_emitter_goes_by_its_script_and_its_vehicle() {
    let (mut exhaust, mut object) = engine(&[]);
    let emitter = object.emitters.get_mut("Exhaust").unwrap();
    (emitter.rate, emitter.colour) = (0.02, [0.5; 4]);
    object.position = [100.0, 2.0, 300.0];
    let axes = Mat3::from_rotation_y(1.0);
    exhaust.ready(&object, axes, Vec3::X, Quality::High);
    let pipe = &exhaust.pipes[1];
    assert!(pipe.on);
    assert_eq!(pipe.place, DVec3::new(100.0, 2.0, 300.0));
    assert_eq!((pipe.control.rate, pipe.control.tint), (0.02, [0.5; 4]));
    // What it stops by itself its script sees.
    exhaust.pipes[1].control.rate = 0.0;
    exhaust.note(&mut object);
    assert_eq!(object.emitters["Exhaust"].rate, 0.0);
}
