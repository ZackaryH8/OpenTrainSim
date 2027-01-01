//! Tests against the clouds that the game's own code makes for `SL_Cloudy`.

use super::*;

fn cloudy(wind: DVec2) -> Vec<Cloud> {
    clouds(Heap::Congestus, 100.0, 0.8, wind, &mut Random::default())
}

fn assert_near(cloud: &Cloud, place: [f64; 3], size: [f64; 3]) {
    let place = DVec3::from_array(place);
    assert!(cloud.place.abs_diff_eq(place, 0.06), "{}", cloud.place);
    let size = DVec3::from_array(size);
    assert!(cloud.size.abs_diff_eq(size, 0.51), "{}", cloud.size);
}

#[test]
fn a_still_layer_has_the_game_s_clouds() {
    let clouds = cloudy(DVec2::ZERO);
    assert_eq!(clouds.len(), 255);
    assert_near(&clouds[0], [6536.4, 67.1, 3865.9], [5145.0, 3345.0, 5145.0]);
    assert_near(
        &clouds[4],
        [-11005.6, 96.7, -9526.6],
        [4843.0, 3039.0, 4843.0],
    );
    assert_near(
        &clouds[11],
        [-3796.7, 98.1, -406.6],
        [4233.0, 2745.0, 4227.0],
    );
    assert_near(
        &clouds[254],
        [-3613.3, 5.3, -14396.4],
        [1180.0, 923.0, 1183.0],
    );
    assert!((clouds[254].piece - 130.132_733).abs() < 1e-5);
    assert_eq!(clouds[0].pieces.len(), 194);
    assert_eq!(clouds[2].pieces.len(), 140);
    assert_eq!(clouds[10].pieces.len(), 96);
    assert_eq!(clouds[60].pieces.len(), 6);
    assert_eq!(clouds[200].pieces.len(), 8);
}

#[test]
fn wind_leans_the_clouds() {
    let (sine, cosine) = 67_f64.to_radians().sin_cos();
    let clouds = cloudy(DVec2::new(sine, -cosine) * 25.0);
    assert_near(&clouds[0], [5933.3, 67.1, 3722.4], [7438.3, 3345.0, 6068.0]);
}

#[test]
fn small_clouds_fill_their_layer_too() {
    let clouds = clouds(
        Heap::Mediocris,
        100.0,
        0.5,
        DVec2::ZERO,
        &mut Random::default(),
    );
    assert!(clouds.len() > 50);
    for cloud in &clouds {
        assert!(cloud.size.max_element() < 20_000.0);
        assert!(
            cloud
                .pieces
                .iter()
                .all(|piece| (0.8..=1.2).contains(&piece.scale))
        );
    }
}
