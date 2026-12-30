//! Overhead wires: finds the wires in an outline or a model, and builds each as a strip that the
//! shader turns to the camera (DIFFERENCES.md, "Thin things").

use std::collections::HashMap;

use assets::{AlphaBlend, Draw, Material, Model, Outline, Segment, Vertex};
use glam::{Vec2, Vec3};
use render::WIRE_SHADER;

/// Outlines thicker than this, in metres from the middle, are not taken for wires.
const THICKEST: f32 = 0.1;
/// Segments nearer than this belong to the same wire, in metres.
const TOUCHING: f32 = 1e-3;
/// Parts of models thicker than this, in metres from the middle, keep their shape.
const THICKEST_PART: f32 = 0.03;
/// Parts of models have to be this long, in metres,
const SHORTEST_PART: f32 = 1.0;
/// and this many times as long as they are thick.
const SLENDER: f32 = 30.0;
/// Triangles are long the same way if the cosine between them is above this.
const PARALLEL: f32 = 0.995;

/// One wire of an outline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wire {
    /// To the right and up, in metres.
    pub middle: [f32; 2],
    pub radius: f32,
    /// The texture coordinate across the wire.
    u: f32,
    /// Which way its surfaces face on average, to the right and up.
    normal: [f32; 2],
    /// How much they face outwards, from -1 to 1.
    outwards: f32,
}

/// The wires that `outline` is made of. `None` if anything in it is too thick for one.
pub fn wires(outline: &Outline) -> Option<Vec<Wire>> {
    /// The smallest and largest corner, and the numbers of the segments.
    type Group = (Vec2, Vec2, Vec<usize>);
    let mut groups: Vec<Group> = Vec::new();
    for (number, segment) in outline.segments.iter().enumerate() {
        let [a, b] = segment.points.map(Vec2::from);
        let mut own: Group = (a.min(b), a.max(b), vec![number]);
        // Everything it touches becomes one group with it.
        while let Some(index) = groups.iter().position(|(min, max, _)| {
            own.0.cmple(*max + TOUCHING).all() && min.cmple(own.1 + TOUCHING).all()
        }) {
            let (min, max, numbers) = groups.swap_remove(index);
            own.0 = own.0.min(min);
            own.1 = own.1.max(max);
            own.2.extend(numbers);
        }
        groups.push(own);
    }
    groups
        .into_iter()
        .map(|(min, max, numbers)| {
            let size = max - min;
            if size.max_element() / 2.0 > THICKEST {
                return None;
            }
            let middle = (min + max) / 2.0;
            let segments = || numbers.iter().map(|&number| &outline.segments[number]);
            let share = 1.0 / numbers.len() as f32;
            let faces = |segment: &Segment| {
                let [a, b] = segment.normals.map(Vec2::from);
                (a + b) / 2.0
            };
            let normal = segments().map(faces).sum::<Vec2>() * share;
            let outwards = segments().map(|segment| {
                let [a, b] = segment.points.map(Vec2::from);
                let out = (a + b) / 2.0 - middle;
                // One through the middle has no outside.
                let out = if out.length() > size.max_element() / 10.0 {
                    out.normalize()
                } else {
                    Vec2::ZERO
                };
                (faces(segment) - normal).dot(out)
            });
            Some(Wire {
                middle: middle.to_array(),
                radius: size.element_sum() / 4.0,
                u: segments().map(|s| (s.u[0] + s.u[1]) / 2.0).sum::<f32>() * share,
                normal: normal.to_array(),
                outwards: outwards.sum::<f32>() * share,
            })
        })
        .collect()
}

/// `outline` with the shader for wires.
pub fn as_wire(outline: &Outline) -> Outline {
    Outline {
        shader: WIRE_SHADER.to_owned(),
        ..outline.clone()
    }
}

/// Adds a wire along `points`, each with how far along the texture it is.
pub fn string(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    wire: &Wire,
    points: &[(Vec3, f32)],
) {
    let normal = match points {
        [(from, _), .., (to, _)] => {
            // The outline's right and up. A wire that goes straight up has neither.
            let along = (*to - *from).normalize_or_zero();
            let right = along.cross(-Vec3::Y).normalize_or_zero();
            right * wire.normal[0] + along.cross(right) * wire.normal[1]
        }
        _ => Vec3::ZERO,
    };
    let points: Vec<_> = points
        .iter()
        .map(|&(place, v)| Point {
            place,
            radius: wire.radius,
            uv: [wire.u, v],
            normal,
            outwards: wire.outwards,
        })
        .collect();
    strip(vertices, indices, &points);
}

/// A point on the middle line of a wire.
struct Point {
    place: Vec3,
    radius: f32,
    uv: [f32; 2],
    /// Which way the surfaces around it face on average. Short if they go all round.
    normal: Vec3,
    outwards: f32,
}

fn strip(vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>, points: &[Point]) {
    let first = vertices.len() as u32;
    for (index, point) in points.iter().enumerate() {
        let before = points[index.saturating_sub(1)].place;
        let after = points[(index + 1).min(points.len() - 1)].place;
        let along = (after - before).normalize_or_zero().to_array();
        for side in [-point.radius, point.radius] {
            vertices.push(Vertex {
                position: point.place.to_array(),
                normal: along,
                uv: [point.uv, [side, point.outwards], [0.0; 2], [0.0; 2]],
                tangent: point.normal.to_array(),
                colour: [255; 4],
            });
        }
    }
    for step in 0..(points.len() as u32).saturating_sub(1) {
        let a = first + step * 2;
        indices.extend([a, a + 2, a + 1, a + 1, a + 2, a + 3]);
    }
}

/// Turns the long thin parts of solid surfaces into wires.
pub fn take_from(model: &mut Model) {
    let (mut vertices, mut draws, mut gone) = (Vec::new(), Vec::new(), Vec::new());
    let mut wire_indices = Vec::new();
    for (number, draw) in model.draws.iter().enumerate() {
        let material = &model.materials[draw.material];
        let plain = matches!(material.blend, AlphaBlend::None) && material.alpha_test.is_none();
        let still = material.frames.is_none() && material.scroll == [0.0; 2];
        // Light maps do not fit on a wire, and are for buildings.
        let shader = material
            .shader
            .eq_ignore_ascii_case("TrainBasicObjectDiffuse.fx");
        if !(plain && still && shader && draw.sort.is_none() && draw.bones.is_empty()) {
            continue;
        }
        let source = &model.vertex_buffers[draw.vertex_buffer].vertices;
        let range = draw.first_index as usize..(draw.first_index + draw.index_count) as usize;
        let from = wire_indices.len();
        let corners = Corners::new(source, &model.indices[range.clone()], draw.base_vertex);
        for part in corners.parts() {
            let mut take = |part: &[usize]| {
                let points = corners.middle_line(part);
                if let Some(points) = &points {
                    strip(&mut vertices, &mut wire_indices, points);
                    gone.extend(part.iter().map(|triangle| range.start + triangle * 3));
                }
                points.is_some()
            };
            if !take(&part) {
                // Wires that meet, as droppers do with what they hang from.
                for run in corners.runs(&part) {
                    take(&run);
                }
            }
        }
        if wire_indices.len() > from {
            draws.push((number, from, wire_indices.len() - from));
        }
    }
    if draws.is_empty() {
        return;
    }
    // Triangles without a size draw nothing.
    for at in gone {
        let corner = model.indices[at];
        model.indices[at..at + 3].fill(corner);
    }
    let buffer = model.vertex_buffers.len();
    model.vertex_buffers.push(assets::VertexBuffer {
        vertices,
        skin: Vec::new(),
    });
    let start = model.indices.len() as u32;
    model.indices.extend(wire_indices);
    for (number, from, count) in draws {
        let source = model.draws[number].clone();
        let material = Material {
            shader: WIRE_SHADER.to_owned(),
            ..model.materials[source.material].clone()
        };
        model.materials.push(material);
        model.draws.push(Draw {
            material: model.materials.len() - 1,
            vertex_buffer: buffer,
            base_vertex: 0,
            first_index: start + from as u32,
            index_count: count as u32,
            ..source
        });
    }
}

/// Things that hang together, as a tree for each group.
struct Groups(Vec<usize>);

impl Groups {
    fn root(&mut self, mut at: usize) -> usize {
        while self.0[at] != at {
            self.0[at] = self.0[self.0[at]];
            at = self.0[at];
        }
        at
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.0[a] = b;
    }
}

/// The triangles of a draw.
struct Corners<'a> {
    /// Three for each triangle.
    vertices: Vec<&'a Vertex>,
    /// Numbers for their places. Corners in one place are one, whatever their normals are.
    places: Vec<usize>,
}

impl<'a> Corners<'a> {
    fn new(vertices: &'a [Vertex], indices: &[u32], base: u32) -> Self {
        let vertices: Vec<_> = indices
            .iter()
            .map(|index| &vertices[(index + base) as usize])
            .collect();
        let mut numbers = HashMap::new();
        let places = vertices
            .iter()
            .map(|vertex| {
                let next = numbers.len();
                let place = vertex.position.map(|v| (v / TOUCHING).round() as i64);
                *numbers.entry(place).or_insert(next)
            })
            .collect();
        Self { vertices, places }
    }

    fn place(&self, corner: usize) -> Vec3 {
        self.vertices[corner].position.into()
    }

    /// Triangles by the group that `of` says they are in, in the order they come in.
    fn grouped(
        triangles: impl Iterator<Item = usize>,
        mut of: impl FnMut(usize) -> usize,
    ) -> Vec<Vec<usize>> {
        let mut found: Vec<Vec<usize>> = Vec::new();
        let mut numbers = HashMap::new();
        for triangle in triangles {
            let next = found.len();
            let number = *numbers.entry(of(triangle)).or_insert(next);
            if number == next {
                found.push(Vec::new());
            }
            found[number].push(triangle);
        }
        found
    }

    /// The triangles that hang together, by number.
    fn parts(&self) -> Vec<Vec<usize>> {
        let mut groups = Groups((0..self.places.len()).collect());
        for triangle in self.places.as_chunks::<3>().0 {
            groups.join(triangle[0], triangle[1]);
            groups.join(triangle[0], triangle[2]);
        }
        Self::grouped(0..self.places.len() / 3, |triangle| {
            groups.root(self.places[triangle * 3])
        })
    }

    /// The straight thin pieces of a part: triangles side by side that are long the same way.
    fn runs(&self, part: &[usize]) -> Vec<Vec<usize>> {
        let edges = |triangle: usize| {
            [(0, 1), (1, 2), (2, 0)].map(|(a, b)| (triangle * 3 + a, triangle * 3 + b))
        };
        let between = |(a, b): (usize, usize)| self.place(b) - self.place(a);
        let along: Vec<Vec3> = part
            .iter()
            .map(|&triangle| {
                let sides = edges(triangle).map(between);
                let longest = sides
                    .into_iter()
                    .max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()));
                longest.unwrap_or_default().normalize_or_zero()
            })
            .collect();
        let mut sharing: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        for (index, &triangle) in part.iter().enumerate() {
            for (a, b) in edges(triangle) {
                let (a, b) = (self.places[a], self.places[b]);
                sharing.entry((a.min(b), a.max(b))).or_default().push(index);
            }
        }
        let mut groups = Groups((0..part.len()).collect());
        for beside in sharing.values() {
            for pair in beside.windows(2) {
                if along[pair[0]].dot(along[pair[1]]).abs() > PARALLEL {
                    groups.join(pair[0], pair[1]);
                }
            }
        }
        // A long edge to anything else makes it one side of something thicker.
        let mut sides = std::collections::HashSet::new();
        for (index, &triangle) in part.iter().enumerate() {
            for (a, b) in edges(triangle) {
                if between((a, b)).length() < 4.0 * THICKEST_PART {
                    continue;
                }
                let (a, b) = (self.places[a], self.places[b]);
                let own = groups.root(index);
                for &other in &sharing[&(a.min(b), a.max(b))] {
                    if groups.root(other) != own {
                        sides.insert(own);
                    }
                }
            }
        }
        let runs = Self::grouped(0..part.len(), |index| groups.root(index));
        runs.into_iter()
            .filter(|run| !sides.contains(&groups.root(run[0])))
            .map(|run| run.into_iter().map(|index| part[index]).collect())
            .collect()
    }

    /// The middle line of a part that is thin all along. `None` if it is anything else.
    fn middle_line(&self, part: &[usize]) -> Option<Vec<Point>> {
        let corners = || part.iter().flat_map(|t| t * 3..t * 3 + 3);
        // Its two ends: the furthest from any corner, and the furthest from that.
        let furthest = |from: Vec3| {
            corners().map(|corner| self.place(corner)).max_by(|a, b| {
                a.distance_squared(from)
                    .total_cmp(&b.distance_squared(from))
            })
        };
        let start = furthest(self.place(corners().next()?))?;
        let end = furthest(start)?;
        let length = start.distance(end);
        if length < SHORTEST_PART {
            return None;
        }
        let along = (end - start) / length;
        let at = |corner: usize| (self.place(corner) - start).dot(along);
        let mut found: Vec<(f32, usize)> = corners().map(|corner| (at(corner), corner)).collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Corners at about the same distance along are one ring.
        let mut points: Vec<Point> = Vec::new();
        let mut ends = Vec::new();
        for ring in found.chunk_by(|a, b| b.0 - a.0 < THICKEST_PART) {
            let (first, last) = (ring[0].0, ring[ring.len() - 1].0);
            let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
            let (mut uv, mut normal) = (Vec2::ZERO, Vec3::ZERO);
            for &(_, corner) in ring {
                low = low.min(self.place(corner));
                high = high.max(self.place(corner));
                uv += Vec2::from(self.vertices[corner].uv[0]);
                normal += Vec3::from(self.vertices[corner].normal);
            }
            let middle = (low + high) / 2.0;
            let radius = ring
                .iter()
                .map(|&(_, corner)| (self.place(corner) - middle).reject_from(along).length())
                .fold(0.0, f32::max);
            if radius > THICKEST_PART || last - first > 2.0 * THICKEST_PART {
                return None;
            }
            let normal = normal / ring.len() as f32;
            let outwards = ring.iter().map(|&(_, corner)| {
                let out = (self.place(corner) - middle).reject_from(along);
                (Vec3::from(self.vertices[corner].normal) - normal).dot(out.normalize_or_zero())
            });
            points.push(Point {
                outwards: outwards.sum::<f32>() / ring.len() as f32,
                place: middle,
                radius,
                uv: (uv / ring.len() as f32).to_array(),
                normal,
            });
            ends.push(last);
        }
        // Each triangle runs from one ring to the next at most, or the part is no single line.
        let single = part.iter().all(|triangle| {
            let [a, b, c] = [0, 1, 2]
                .map(|corner| ends.partition_point(|end| *end < at(triangle * 3 + corner)));
            a.max(b).max(c) - a.min(b).min(c) <= 1
        });
        let radii = || points.iter().map(|point| point.radius);
        let thickest = radii().fold(0.0, f32::max);
        let even = radii().all(|radius| radius > TOUCHING && thickest < 2.0 * radius);
        (points.len() > 1 && single && even && length > SLENDER * thickest).then_some(points)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outline(lines: &[[[f32; 2]; 2]]) -> Outline {
        Outline {
            name: String::new(),
            shader: "LoftTexDiff.fx".to_owned(),
            textures: Vec::new(),
            stride: 0.0,
            visible: [0.0, 100.0],
            two_sided: true,
            segments: lines
                .iter()
                .map(|&points| Segment {
                    points,
                    normals: [[0.0, 1.0]; 2],
                    u: [0.0, 1.0],
                })
                .collect(),
        }
    }

    #[test]
    fn finds_each_wire_of_a_pair() {
        // Two V shapes, side by side.
        let v = |x: f32| {
            [
                [[x - 0.01, 0.01], [x, -0.01]],
                [[x, -0.01], [x + 0.01, 0.01]],
            ]
        };
        let found = wires(&outline(&[v(-0.3), v(0.3)].concat())).unwrap();
        assert_eq!(found.len(), 2);
        for (wire, x) in found.iter().zip([-0.3, 0.3]) {
            assert!((wire.middle[0] - x).abs() < 1e-6 && wire.middle[1].abs() < 1e-6);
            assert!((wire.radius - 0.01).abs() < 1e-6);
        }
    }

    #[test]
    fn knows_which_way_its_sides_face() {
        // A square, with its normals out and then in.
        let corners = [[-0.01, -0.01], [0.01, -0.01], [0.01, 0.01], [-0.01, 0.01]];
        let out = [[0.0, -1.0], [1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]];
        let mut square = outline(&[0, 1, 2, 3].map(|i| [corners[i], corners[(i + 1) % 4]]));
        for sign in [1.0, -1.0] {
            for (segment, out) in square.segments.iter_mut().zip(out) {
                segment.normals = [out.map(|v| v * sign); 2];
            }
            let wire = wires(&square).unwrap()[0];
            assert!((wire.outwards - sign).abs() < 1e-6 && wire.normal == [0.0; 2]);
        }
    }

    #[test]
    fn a_cross_is_one_wire_and_a_beam_is_none() {
        let cross = [[[-0.01, 0.0], [0.01, 0.0]], [[0.0, 0.01], [0.0, -0.01]]];
        assert_eq!(wires(&outline(&cross)).unwrap().len(), 1);
        assert_eq!(wires(&outline(&[[[-0.2, 0.0], [0.2, 0.0]]])), None);
    }

    #[test]
    fn a_string_is_one_strip() {
        let wire = wires(&outline(&[[[-0.01, 0.0], [0.01, 0.0]]])).unwrap()[0];
        let points = [0.0, 5.0, 10.0].map(|x| (Vec3::X * x, x));
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        string(&mut vertices, &mut indices, &wire, &points);
        assert_eq!((vertices.len(), indices.len()), (6, 12));
        assert!(
            vertices
                .iter()
                .all(|vertex| vertex.normal == [1.0, 0.0, 0.0])
        );
        assert_eq!(vertices[0].uv[1][0], -vertices[1].uv[1][0]);
    }

    /// Square bars along x, each from 0 to a length and with a radius.
    fn bars(bars: &[(f32, f32)]) -> Model {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        for (row, &(length, radius)) in bars.iter().enumerate() {
            let first = vertices.len() as u32;
            for x in [0.0, length] {
                for [y, z] in [[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0]] {
                    vertices.push(Vertex {
                        position: [x, y * radius + row as f32, z * radius],
                        normal: [0.0, y, z],
                        uv: [[0.0; 2]; assets::UV_SETS],
                        tangent: [0.0; 3],
                        colour: [255; 4],
                    });
                }
            }
            for side in 0..4 {
                let next = (side + 1) % 4;
                indices.extend([side, side + 4, next, next, side + 4, next + 4].map(|i| first + i));
            }
        }
        Model {
            materials: vec![Material {
                name: String::new(),
                shader: "TrainBasicObjectDiffuse.fx".to_owned(),
                textures: Vec::new(),
                blend: AlphaBlend::None,
                alpha_test: None,
                two_sided: false,
                depth_write: true,
                visible: true,
                specular_power: 0.0,
                custom: [0.0; 6],
                scroll: [0.0; 2],
                frames: None,
                animated: false,
            }],
            transforms: Vec::new(),
            vertex_buffers: vec![assets::VertexBuffer {
                vertices,
                skin: Vec::new(),
            }],
            draws: vec![Draw {
                material: 0,
                transform: None,
                bones: Vec::new(),
                vertex_buffer: 0,
                base_vertex: 0,
                first_index: 0,
                index_count: indices.len() as u32,
                lod: Vec::new(),
                sort: None,
                collidable: true,
            }],
            indices,
            min: [0.0; 3],
            max: [0.0; 3],
        }
    }

    #[test]
    fn only_the_long_thin_bar_of_a_model_is_a_wire() {
        let mut model = bars(&[(20.0, 0.02), (20.0, 0.2), (0.5, 0.01)]);
        take_from(&mut model);
        assert_eq!((model.draws.len(), model.materials.len()), (2, 2));
        assert_eq!(model.materials[1].shader, WIRE_SHADER);
        assert_eq!(model.draws[1].index_count, 6);
        let wire = &model.vertex_buffers[1].vertices;
        assert_eq!(wire.len(), 4);
        assert!((wire[1].uv[1][0] - 0.02).abs() < 1e-5);
        assert!(wire[0].position[1].abs() < 1e-5 && wire[0].tangent == [0.0; 3]);
        // Its own triangles are gone, the others are not.
        let flat = model.indices[..72].chunks(3).filter(|t| t[0] == t[1]);
        assert_eq!(flat.count(), 8);
    }

    #[test]
    fn wires_that_meet_are_taken_apart() {
        // A flat wire along x with one hanging from the middle of it.
        let mut model = bars(&[(20.0, 0.01)]);
        let corners = [
            [0.0, 0.0],
            [0.0, 0.02],
            [10.0, 0.0],
            [10.0, 0.02],
            [20.0, 0.0],
            [20.0, 0.02],
            [10.02, 0.0],
            [10.0, -5.0],
            [10.02, -5.0],
        ];
        let plain = model.vertex_buffers[0].vertices[0];
        model.vertex_buffers[0].vertices = corners
            .map(|[x, y]| Vertex {
                position: [x, y, 0.0],
                normal: [0.0, 0.0, 1.0],
                ..plain
            })
            .to_vec();
        model.indices = vec![0, 2, 1, 1, 2, 3, 2, 4, 3, 3, 4, 5, 2, 7, 6, 6, 7, 8];
        model.draws[0].index_count = 18;
        take_from(&mut model);
        // Two steps along the one, and one down the other.
        assert_eq!(model.draws[1].index_count, 18);
        let wire = &model.vertex_buffers[1].vertices;
        assert!(wire.iter().all(|vertex| vertex.tangent == [0.0, 0.0, 1.0]));
    }

    #[test]
    fn the_strip_brings_the_normal_of_the_outline() {
        // Facing up, along z, then along x.
        let wire = wires(&outline(&[[[-0.01, 0.0], [0.01, 0.0]]])).unwrap()[0];
        for along in [Vec3::Z, Vec3::X] {
            let (mut vertices, mut indices) = (Vec::new(), Vec::new());
            let points = [(Vec3::ZERO, 0.0), (along, 1.0)];
            string(&mut vertices, &mut indices, &wire, &points);
            assert!(Vec3::from(vertices[0].tangent).distance(Vec3::Y) < 1e-6);
        }
    }

    #[test]
    fn a_model_without_wires_stays_as_it_is() {
        let mut model = bars(&[(20.0, 0.2)]);
        let before = model.clone();
        take_from(&mut model);
        assert_eq!(model, before);
    }
}
