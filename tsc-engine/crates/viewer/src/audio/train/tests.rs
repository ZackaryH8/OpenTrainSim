//! Tests of what a train's sound is given.

use std::collections::HashMap;
use std::sync::Arc;

use controls::ControlSet;
use script::{Child, ChildKind, Object, VehicleObject};
use sound::{
    Config, Oneshot, PlayState, ProxyControl, Revision, Sample, SampleSource, Sound, SoundKind,
    SoundSystem, Trigger,
};

use super::super::parts::Component;
use super::*;

struct Tone;

impl SampleSource for Tone {
    fn load(&self, _: &str) -> Option<Arc<Sample>> {
        Some(Arc::new(Sample {
            rate: 1000,
            channels: 1,
            data: vec![1000; 10_000],
            loop_points: None,
        }))
    }
}

/// A cab sound that chimes each time `Chime` changes, on a train of one vehicle.
fn chiming_train() -> TrainSound {
    let control = ProxyControl {
        revision: Revision::Version2,
        activation_distance: 100.0,
        sounds: vec![Sound {
            name: "chime".into(),
            kind: SoundKind::Single,
            looped: false,
            priority: 50,
            volume: 1.0,
            volume_variation: 0.0,
            pitch: 1.0,
            pitch_variation: 0.0,
            start_distance: 50.0,
            end_distance: f32::MAX,
            group: None,
            samples: vec![(1.0, "chime.dav".into())],
        }],
        oneshots: vec![Oneshot {
            name: "chime".into(),
            play_state: PlayState::INSIDE_ONLY,
            sound: Some(0),
            chain: None,
            controller: "Chime".into(),
            trigger: Trigger::ValueIsChanging,
            value: 1.0,
            gate_time: 0.0,
            group: None,
        }],
        ..ProxyControl::default()
    };
    let car = Car {
        components: vec![Component {
            name: "cab".into(),
            child: "CabSound".into(),
            index: 0,
            control: Arc::new(control),
            offset: Vec3::ZERO,
            place: SoundPlace::Cab,
            proxy: None,
            heard: 0,
        }],
        speed: 0.0,
        flipped: false,
        switched_on: false,
        engine: true,
        disabled: false,
        length: 20.0,
        behind: 10.0,
        coupling: None,
        animations: Vec::new(),
        previous: None,
    };
    TrainSound {
        cars: vec![car],
        bogies: Vec::new(),
        joint: None,
        bogie_places: Vec::new(),
        joints: Joints::default(),
        under: Under::default(),
        nearest: None,
        speed: 0.0,
        last_speed: 0.0,
        manned: true,
    }
}

/// One frame of sound, in the cab or outside it; how many chimes are playing after it.
fn frame(train: &mut TrainSound, desk: &mut Desk, object: &VehicleObject, in_cab: bool) -> usize {
    let camera = render::Camera {
        position: DVec3::ZERO,
        yaw: 0.0,
        pitch: 0.0,
        roll: 0.0,
        fov: 1.0,
    };
    let inside = in_cab.then_some((0, true));
    desk.system.set_in_cab(in_cab);
    train.update(desk, &camera, inside, 0.1, &[(object, Mat3::IDENTITY)]);
    desk.system.update(0.1);
    desk.system.playing().len()
}

fn chime(object: &mut VehicleObject, value: f32) {
    object.set_sound_parameter("CabSound".into(), "Chime".into(), value);
}

#[test]
fn a_train_heard_again_keeps_what_its_scripts_said() {
    let mut train = chiming_train();
    train.cars[0].components[0].place = SoundPlace::RailVehicle;
    let mut desk = Desk {
        system: SoundSystem::new(Config::default(), Box::new(Tone)),
        unset: None,
    };
    let mut object = VehicleObject::new(ControlSet::new(Vec::new()));
    chime(&mut object, 1.0);
    frame(&mut train, &mut desk, &object, false);
    train.silence(&mut desk);
    frame(&mut train, &mut desk, &object, false);
    let proxy = train.cars[0].components[0].proxy.expect("it runs again");
    assert_eq!(desk.system.controller(proxy, "Chime"), Some(1.0));
}

#[test]
fn coming_back_to_the_cab_does_not_repeat_what_a_script_said_before() {
    let mut train = chiming_train();
    let mut desk = Desk {
        system: SoundSystem::new(Config::default(), Box::new(Tone)),
        unset: None,
    };
    let mut object = VehicleObject::new(ControlSet::new(Vec::new()));
    assert_eq!(frame(&mut train, &mut desk, &object, true), 0);
    chime(&mut object, 1.0);
    assert_eq!(frame(&mut train, &mut desk, &object, true), 1);

    frame(&mut train, &mut desk, &object, false);
    assert_eq!(frame(&mut train, &mut desk, &object, true), 0);

    // Said while there is no proxy: lost.
    frame(&mut train, &mut desk, &object, false);
    chime(&mut object, 0.0);
    chime(&mut object, 1.0);
    frame(&mut train, &mut desk, &object, false);
    assert_eq!(frame(&mut train, &mut desk, &object, true), 0);

    // Said again after coming back: heard, though the value is the old one.
    chime(&mut object, 1.0);
    assert_eq!(frame(&mut train, &mut desk, &object, true), 1);
}

#[test]
fn a_sound_switched_off_is_stopped_and_starts_again() {
    let mut train = chiming_train();
    let mut desk = Desk {
        system: SoundSystem::new(Config::default(), Box::new(Tone)),
        unset: None,
    };
    let mut object = VehicleObject::new(ControlSet::new(Vec::new()));
    let sound = Child {
        name: "CabSound".into(),
        kind: ChildKind::Sound,
        depth: 0,
        path: vec![0],
        place: [0.0; 3],
        light: None,
        emitter_rate: None,
    };
    object.children = Some([sound].into());
    let mut switched = |object: &mut VehicleObject, to: f32| {
        object.call("CabSound", "ActivateEntity", &[script::Value::Num(to)]);
        let playing = frame(&mut train, &mut desk, object, true);
        (train.sounding(), playing)
    };
    assert_eq!(switched(&mut object, 1.0), (1, 0));
    chime(&mut object, 1.0);
    assert_eq!(switched(&mut object, 1.0), (1, 1));
    assert_eq!(switched(&mut object, 0.0).0, 0);
    // Said while it is off: lost.
    chime(&mut object, 0.0);
    chime(&mut object, 1.0);
    assert_eq!(switched(&mut object, 0.0).0, 0);
    assert_eq!(switched(&mut object, 1.0), (1, 0));
}

#[test]
fn a_parameter_goes_only_to_the_child_it_was_set_on() {
    let all = HashMap::from([
        (("Horn".to_owned(), "Pitch".to_owned()), (0.5, 1)),
        (("Bell".to_owned(), "Pitch".to_owned()), (0.9, 2)),
    ]);
    let horn: Vec<_> = parameters_for(&all, "Horn", 0).collect();
    assert_eq!(horn, [("Pitch", 0.5)]);
    assert_eq!(parameters_for(&all, "Engine", 0).count(), 0);
    assert_eq!(parameters_for(&all, "Horn", 1).count(), 0);
}
