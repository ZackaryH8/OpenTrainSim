//! Tests of `track`.

use super::*;

#[test]
fn swept_strips_are_wound_towards_their_normal() {
    let fence = assets::Segment {
        points: [[0.0, 0.0], [0.0, 2.0]],
        normals: [[1.0, 0.0]; 2],
        u: [0.0, 1.0],
    };
    let points = [0.0, 10.0].map(|at| PathPoint {
        at,
        position: [0.0, 0.0, f64::from(at)],
        direction: [0.0, 1.0],
    });
    let outline = Outline {
        name: String::new(),
        shader: "LoftTexDiffTrans.fx".to_owned(),
        textures: Vec::new(),
        stride: 1.0,
        visible: [0.0, 100.0],
        two_sided: false,
        segments: vec![fence],
    };
    let mut mesh = Mesh::default();
    let part = mesh.part(&outline, "", outline.visible, Vec3::ZERO);
    extrude(part, &outline, &points, DVec3::ZERO, |_, x| x, 0.0, |_| 0.0);
    assert!(!part.material.two_sided);
    for corners in part.indices.as_chunks::<3>().0 {
        let [a, b, c] = [0, 1, 2].map(|i| part.vertices[corners[i] as usize]);
        let [p, q, r] = [a, b, c].map(|v| Vec3::from(v.position));
        // Anticlockwise from the front, in a left-handed space.
        assert!((r - p).cross(q - p).dot(Vec3::from(a.normal)) > 0.0);
    }
}

#[test]
fn a_banked_strip_drops_its_right_side() {
    let flat = assets::Segment {
        points: [[-1.0, 0.0], [1.0, 0.0]],
        normals: [[0.0, 1.0]; 2],
        u: [0.0, 1.0],
    };
    let outline = Outline {
        name: String::new(),
        shader: String::new(),
        textures: Vec::new(),
        stride: 1.0,
        visible: [0.0, 100.0],
        two_sided: false,
        segments: vec![flat],
    };
    let points = [0.0, 10.0].map(|at| PathPoint {
        at,
        position: [0.0, 0.0, f64::from(at)],
        direction: [0.0, 1.0],
    });
    let mut mesh = Mesh::default();
    let part = mesh.part(&outline, "", outline.visible, Vec3::ZERO);
    extrude(part, &outline, &points, DVec3::ZERO, |_, x| x, 0.0, |_| 0.1);
    let [left, right] = [0, 1].map(|end| part.vertices[end]);
    assert!(left.position[1] > 0.09 && right.position[1] < -0.09);
    assert!(right.position[0] > 0.9 && right.normal[0] > 0.0);
}

#[test]
fn holes_are_left_out() {
    let holes = [[2.0, 3.0], [5.0, 9.0]];
    assert_eq!(without([0.0, 7.0], &holes), [[0.0, 2.0], [3.0, 5.0]]);
    assert_eq!(without([2.5, 4.0], &holes), [[3.0, 4.0]]);
    assert_eq!(without([6.0, 8.0], &holes), Vec::<[f32; 2]>::new());
    assert_eq!(without([0.0, 1.0], &holes), [[0.0, 1.0]]);
}

#[test]
fn only_see_through_sections_are_cut_out() {
    let cut = |shader: &str| {
        let outline = Outline {
            name: String::new(),
            shader: shader.to_owned(),
            textures: Vec::new(),
            stride: 1.0,
            visible: [0.0, 100.0],
            two_sided: true,
            segments: Vec::new(),
        };
        let material = material(&outline);
        (material.alpha_test, material.blend == AlphaBlend::Blend)
    };
    assert_eq!(cut("LoftPostDPPTexDiffSpec.fx"), (Some(127), false));
    assert_eq!(cut("LoftTexDiffTrans.fx"), (Some(8), true));
    assert_eq!(cut("LoftTexDiffSpec.fx"), (None, false));
}
