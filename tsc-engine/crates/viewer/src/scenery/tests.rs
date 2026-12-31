//! Tests of scenery: sounds on children, clock hands, and shared values.

use super::sounds::sound_offset;
use super::*;

#[test]
fn a_sound_on_a_child_moves_as_the_route_moves_the_child() {
    let quarter = Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
    let mount = Mat4::from_translation(Vec3::new(5.0, 0.0, 0.0)) * quarter;
    let sound = KindSound {
        mount: Some((0, mount)),
        to_object: mount * Mat4::from_translation(Vec3::new(1.0, 2.0, 0.0)),
        part: vec![0],
        proxy: String::new(),
        place: SoundPlace::Ambient,
    };
    let near = |a: Vec3, b: Vec3| assert!(a.distance(b) < 1e-5, "{a} is not {b}");
    near(sound_offset(&sound, &[]), Vec3::new(5.0, 2.0, -1.0));
    // Three metres along the child's own X.
    let moved = Mat4::from_translation(Vec3::new(3.0, 0.0, 0.0)).to_cols_array();
    near(sound_offset(&sound, &[moved]), Vec3::new(5.0, 2.0, -4.0));
}

#[test]
fn scaling_an_object_leaves_its_children_as_they_are() {
    let mount = Mat4::from_translation(Vec3::new(0.0, 0.0, -30.0));
    let raised = Mat4::from_translation(Vec3::new(0.0, 2.0, 0.0)).to_cols_array();
    let twice = Vec3::splat(2.0);
    assert_eq!(moved(None, twice, &[raised]), Mat4::from_scale(twice));
    let child = moved(Some((0, mount)), twice, &[raised]) * mount;
    assert_eq!(child, Mat4::from_translation(Vec3::new(0.0, 2.0, -30.0)));
    assert_eq!(moved(Some((1, mount)), twice, &[raised]), Mat4::IDENTITY);
}

#[test]
fn hands_turn_with_the_time_of_day() {
    // 15:30:45 is three and a half hours round a twelve hour face.
    let [hours, minutes, seconds] = turns(15 * 3600 + 30 * 60 + 45);
    assert!((hours * 12.0 - 3.5125).abs() < 1e-3);
    assert!((minutes * 60.0 - 30.75).abs() < 1e-3);
    assert!((seconds - 0.75).abs() < 1e-6);
}

#[test]
fn digital_clocks_write_hours_with_minutes_and_seconds() {
    assert_eq!(clock_texts(0), ["0000", "00"]);
    assert_eq!(clock_texts(9 * 3600 + 5 * 60 + 7), ["0905", "07"]);
    assert_eq!(clock_texts(86_399), ["2359", "59"]);
}

#[test]
fn shared_values_are_made_once_and_dropped_when_unused() {
    let shared = Shared::<u8, Arc<u8>>::default();
    let first = shared.get(1, || Arc::new(5));
    let again = shared.get(1, || unreachable!());
    assert!(Arc::ptr_eq(&first, &again));
    shared.retain(|value| Arc::strong_count(value) > 1);
    assert_eq!(shared.lock().len(), 1);
    drop((first, again));
    shared.retain(|value| Arc::strong_count(value) > 1);
    assert_eq!(shared.lock().len(), 0);
}

#[test]
fn colours_left_open_differ_from_place_to_place_but_stay() {
    let at = |x: f64, slots: &[usize]| palettes([None; 2], glam::DVec3::new(x, 0.0, 5.0), slots);
    assert_eq!(at(1.0, &[]), at(1.0, &[]));
    assert_ne!(at(1.0, &[]), at(1.0, &[1]));
    let different: HashSet<_> = (0..100).map(|x| at(f64::from(x), &[])).collect();
    assert!(different.len() > 90, "only {}", different.len());
    // What the blueprint says stays.
    let [first, second] = palettes([Some(7), None], glam::DVec3::new(1.0, 0.0, 5.0), &[]);
    assert_eq!((first, second), (7, at(1.0, &[])[1]));
}
