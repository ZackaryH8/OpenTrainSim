//! Track, roads and lofts: the outline of a section swept along a ribbon.
//!
//! The result is cut into squares, each an object of its own, so that what is out of sight is not
//! drawn and each distance gets the level of detail the section has for it.

use std::collections::{BTreeMap, HashMap};

use assets::{AlphaBlend, LodRange, Material, Model, Outline};
use glam::{DVec3, Vec3};
use world::{
    Cant, Curve, CurveShape, End, Guid, HeightPoint, Overlap, PathPoint, Property, PropertyKind,
    Ribbon, TILE_SIZE, TrackGraph, WireKind, height_at, path_points, path_points_of, point_at,
};

use crate::points::{Blade, Closes, Points, Throw};
use crate::scenery::{JunctionKit, Loader, Object, Section};
use crate::timbers;
use crate::wires::{self, Wire};

/// How far the straight lines of the sweep may stray from the curve close up, as in the original,
/// and in levels of detail that only show from further off. Metres.
const NEAR_TOLERANCE: f32 = 0.007;
const FAR_TOLERANCE: f32 = 0.05;
/// Levels of detail that start this far off use [`FAR_TOLERANCE`].
const FAR: f32 = 100.0;

/// Side of a square. Smaller ones cull better, but each costs draw calls, which tell more than
/// triangles do.
const CELL: f64 = 256.0;
/// A square's distance is measured from its middle, so each level of detail starts half a diagonal
/// further off than the section says. Nothing is then drawn in less detail than in the original.
const SLACK: f32 = 181.0;

/// Timbers are too thin to tell from the ballast beyond this.
const TIMBERS_SEEN: f32 = 300.0;

/// Blades are too small to tell apart from the rail beyond this.
const BLADES_SEEN: f32 = 400.0;

/// The junctions of a route.
#[derive(Default)]
pub struct Junctions {
    /// What differs from plain track, by ribbon.
    pub overlaps: HashMap<Guid, Overlap>,
    /// From the centre line to the middle of each rail, by ribbon.
    pub halves: HashMap<Guid, f32>,
    /// The points and exit of each exit of each switch, by the numbers [`world::Blade`] has.
    pub switches: Vec<(Points, Vec<(Guid, End)>)>,
    /// The points each lever's scenery object stands for.
    pub levers: HashMap<Guid, (Points, Throw)>,
}

/// A blade still to be put on the GPU.
struct Loose {
    mesh: Mesh,
    heel: DVec3,
    points: Points,
    closes: Closes,
    swing: f32,
}

/// A ribbon whose curves are in the tile being built.
pub struct Piece<'a> {
    pub curves: &'a [Curve],
    pub heights: &'a [HeightPoint],
    pub properties: &'a [Property],
    /// Where it runs into other track.
    pub overlap: Option<&'a Overlap>,
    /// From its centre line to the middle of each rail in junctions; 0 where it has no `overlap`.
    pub half: f32,
    /// How its curves are banked.
    pub cant: Cant,
    /// Whether its start and its finish are at a node where nothing else goes on.
    pub open: [bool; 2],
}

impl<'a> Piece<'a> {
    pub fn new(ribbon: &'a Ribbon, curves: &'a [Curve]) -> Self {
        Self {
            curves,
            heights: &ribbon.heights,
            properties: &ribbon.properties,
            overlap: None,
            half: 0.0,
            cant: Cant::default(),
            open: [false; 2],
        }
    }
}

/// Everything in the pieces of one tile: what stands still, and the switch blades.
pub fn tile_objects<'a>(
    loader: &Loader,
    tile: [i32; 2],
    junctions: &Junctions,
    graph: &TrackGraph,
    pieces: impl IntoIterator<Item = Piece<'a>>,
) -> (Vec<Object>, Vec<Blade>) {
    let corner = DVec3::new(
        f64::from(tile[0]) * f64::from(TILE_SIZE),
        0.0,
        f64::from(tile[1]) * f64::from(TILE_SIZE),
    );
    let mut track = Track {
        corner,
        cells: BTreeMap::new(),
        junctions,
        blades: Vec::new(),
        wire: WireKind::Hanging,
        cant: Cant::default(),
        scale: 1.0,
    };
    let mut standing = Vec::new();
    for piece in pieces {
        standing.extend(standing::along(loader, &piece));
        for property in piece.properties {
            let PropertyKind::Section {
                blueprint,
                secondary,
                electrification,
                scale,
            } = &property.kind
            else {
                continue;
            };
            track.scale = *scale;
            if let Some(section) = blueprint.as_ref().and_then(|id| loader.section(id)) {
                track.wire = section.wire;
                // The running rails and what lies under them are banked; wires, third rails
                // and junction pieces stay upright, as in the original.
                track.cant = piece.cant;
                track.primary(&section, &piece, [property.from, property.to]);
                track.cant = Cant::default();
                if section.wire == WireKind::Contact {
                    // The hanging wire and its droppers belong to the contact wire's section.
                    track.wire = WireKind::OverContact;
                    for outline in &section.outlines {
                        let span = [property.from, property.to];
                        track.sweep(outline, &section.folder, &piece, span, Shift::NONE);
                        track.droppers(outline, &section.folder, &piece, span);
                    }
                }
            }
            for (id, cant) in [(secondary, piece.cant), (electrification, Cant::default())] {
                if let Some(section) = id.as_ref().and_then(|id| loader.section(id)) {
                    track.wire = section.wire;
                    track.cant = cant;
                    for outline in &section.outlines {
                        let span = [property.from, property.to];
                        track.sweep(outline, &section.folder, &piece, span, Shift::NONE);
                    }
                }
            }
        }
    }
    let blades = std::mem::take(&mut track.blades);
    let blades = blades
        .into_iter()
        .filter_map(|loose| {
            let (model, folders) = loose.mesh.finish()?;
            let object = loader.mesh(&model, loose.heel, &folders)?;
            let (model, placed) = object.into_model()?;
            let Loose {
                points,
                closes,
                swing,
                ..
            } = loose;
            Some(Blade::new(model, placed, points, closes, swing, graph))
        })
        .collect();
    let cells = std::mem::take(&mut track.cells);
    let swept = cells.into_iter().filter_map(|(cell, mesh)| {
        let (model, folders) = mesh.finish()?;
        loader.mesh(&model, track.origin(cell), &folders)
    });
    (swept.chain(standing).collect(), blades)
}

/// Where an outline is put relative to the line it is swept along: to the right and up.
#[derive(Clone, Copy)]
struct Shift {
    right: f32,
    up: f32,
}

impl Shift {
    const NONE: Self = Self {
        right: 0.0,
        up: 0.0,
    };
}

struct Track<'a> {
    junctions: &'a Junctions,
    blades: Vec<Loose>,
    /// The tile's corner.
    corner: DVec3,
    /// The meshes, by square.
    cells: BTreeMap<[i32; 2], Mesh>,
    /// What the wires of the section being built are.
    wire: WireKind,
    /// How what is being swept is banked.
    cant: Cant,
    /// How many times as wide as its outline what is being swept is (`LoftScaleFactor`).
    scale: f32,
}

impl Track<'_> {
    fn cell(&self, [x, _, z]: [f64; 3]) -> [i32; 2] {
        [x - self.corner.x, z - self.corner.z].map(|v| (v / CELL).floor() as i32)
    }

    fn origin(&self, [x, z]: [i32; 2]) -> DVec3 {
        self.corner + DVec3::new(f64::from(x) * CELL, 0.0, f64::from(z) * CELL)
    }

    /// A ribbon's own section, which junctions change.
    fn primary(&mut self, section: &Section, piece: &Piece, [from, to]: [f32; 2]) {
        let overlap = section.junction.as_ref().zip(piece.overlap);
        // Inside a junction the dressed junction is drawn instead of the whole plain section.
        let spans = match overlap {
            Some((_, overlap)) => without([from, to], &overlap.ranges),
            None => vec![[from, to]],
        };
        for outline in &section.outlines {
            for &span in &spans {
                self.sweep(outline, &section.folder, piece, span, Shift::NONE);
            }
        }
        if let Some((kit, overlap)) = overlap {
            self.cant = Cant::default();
            self.junction(kit, overlap, piece, [from, to]);
        }
    }

    /// What stands in for the plain track where lines run into each other.
    fn junction(&mut self, kit: &JunctionKit, overlap: &Overlap, piece: &Piece, span: [f32; 2]) {
        let within = |[a, b]: [f32; 2]| [a.max(span[0]), b.min(span[1])];
        // Surfaces of lines that share a junction must not be level with each other: ballast, rails
        // and timbers all sink with the rank.
        let sunk = Shift {
            right: 0.0,
            up: -0.003 * f32::from(overlap.rank),
        };
        for &range in &overlap.ranges {
            let range = within(range);
            for outline in &kit.ballast {
                self.sweep(outline, &kit.folder, piece, range, sunk);
            }
            for (side, right) in [(0, -piece.half), (1, piece.half)] {
                for part in without(range, &overlap.cuts[side]) {
                    for outline in &kit.rail {
                        let shift = Shift { right, ..sunk };
                        self.sweep(outline, &kit.folder, piece, part, shift);
                    }
                }
            }
        }
        let inside = |at: f32| at >= span[0] && at < span[1];
        for check in overlap.checks.iter().filter(|c| inside(c.points[1][0])) {
            for outline in &kit.rail {
                for leg in check.points.windows(2) {
                    let [[from, start], [to, end]] = [leg[0], leg[1]];
                    let across =
                        |at: f32, x: f32| x + start + (end - start) * (at - from) / (to - from);
                    self.strip(outline, &kit.folder, piece, [from, to], across, sunk.up);
                }
            }
        }
        for leg in overlap.legs.iter().filter(|l| inside(l.from)) {
            for outline in &kit.rail {
                let [start, end] = leg.across;
                let across = |at: f32, x: f32| {
                    x + start + (end - start) * (at - leg.from) / (leg.to - leg.from)
                };
                self.strip(
                    outline,
                    &kit.folder,
                    piece,
                    [leg.from, leg.to],
                    across,
                    sunk.up,
                );
            }
        }
        for blade in overlap
            .blades
            .iter()
            .filter(|b| inside((b.tip + b.heel) / 2.0))
        {
            self.blade(kit, piece, blade);
        }
        for timber in overlap.timbers.iter().filter(|t| inside(t.at)) {
            self.timber(kit, piece, *timber, sunk.up);
        }
    }

    /// A moving rail, as a model with its heel at the origin.
    fn blade(&mut self, kit: &JunctionKit, piece: &Piece, blade: &world::Blade) {
        let Some((points, exits)) = self.junctions.switches.get(blade.switch) else {
            return;
        };
        let closes = match (blade.open, exits.get(blade.exit)) {
            (Some(states), _) => Closes::Except(states),
            (None, Some(&exit)) => Closes::For(exit),
            (None, None) => return,
        };
        let right = if blade.side == 0 {
            -piece.half
        } else {
            piece.half
        };
        let at = |at: f32| point_at(piece.curves, piece.heights, at);
        let (Some(tip), Some(heel)) = (at(blade.tip), at(blade.heel)) else {
            return;
        };
        let beside = |point: &PathPoint| {
            let [x, y, z] = point.position;
            let [dx, dz] = point.direction;
            DVec3::new(x, y, z) + (Vec3::new(dz, 0.0, -dx) * right).as_dvec3()
        };
        let hinge = beside(&heel);
        // Opening moves the tip a rail's width towards the middle of its own line. Which way round
        // the heel that is follows from where the tip is.
        let arm = (beside(&tip) - hinge).as_vec3();
        let [dx, dz] = tip.direction;
        let towards = Vec3::new(dz, 0.0, -dx) * -right.signum();
        let throw = kit.properties.rail_width;
        let swing = throw * Vec3::Y.cross(arm).dot(towards) / arm.length_squared().max(1.0);

        // It narrows evenly from the heel to one line at the tip, which `lean` places in its section.
        let rails = || kit.rail.iter().filter(|rail| rail.visible[0] <= 0.0);
        let [low, high] = rails()
            .flat_map(|rail| &rail.segments)
            .flat_map(|segment| segment.points)
            .fold([f32::MAX, f32::MIN], |[low, high], [x, _]| {
                [low.min(x), high.max(x)]
            });
        let edge = ((blade.lean + 1.0) * high + (1.0 - blade.lean) * low) / 2.0;
        let long = (blade.heel - blade.tip).abs().max(0.01);
        let across = |at: f32, x: f32| {
            let left = ((at - blade.tip).abs() / long).min(1.0);
            right + edge + (x - edge) * left
        };
        let span = [blade.tip.min(blade.heel), blade.tip.max(blade.heel)];
        let points_along = path_points(
            piece.curves,
            piece.heights,
            span[0],
            span[1],
            NEAR_TOLERANCE,
        );
        if points_along.len() < 2 {
            return;
        }
        let mut mesh = Mesh::default();
        for outline in rails() {
            let visible = [0.0, BLADES_SEEN - SLACK];
            let part = mesh.part(outline, &kit.folder, visible, Vec3::ZERO);
            part.point = Vec3::ZERO;
            // A shade low, so that the stock rail shows where the two lie together.
            extrude(part, outline, &points_along, hinge, across, -0.001, |_| 0.0);
        }
        self.blades.push(Loose {
            mesh,
            heel: hinge,
            points: *points,
            closes,
            swing,
        });
    }

    fn timber(&mut self, kit: &JunctionKit, piece: &Piece, timber: world::Timber, up: f32) {
        let Some(point) = point_at(piece.curves, piece.heights, timber.at) else {
            return;
        };
        let cell = self.cell(point.position);
        let origin = self.origin(cell);
        let [dx, dz] = point.direction;
        let right = Vec3::new(dz, 0.0, -dx);
        let ahead = Vec3::new(dx, 0.0, dz);
        let [x, y, z] = point.position;
        let centre = (DVec3::new(x, y, z) - origin).as_vec3() + Vec3::Y * (kit.timber_top + up);
        let rules = &kit.properties;
        let part =
            self.cells
                .entry(cell)
                .or_default()
                .part(&kit.timber, "", [0.0, TIMBERS_SEEN], centre);
        let first = part.vertices.len() as u32;
        let u = rules.sleeper_u;
        let rungs = timbers::rungs(
            timber.left,
            timber.right,
            piece.half,
            rules.sleeper_overhang,
            u,
        );
        for &(across, u) in &rungs {
            for (along, v) in [
                (-rules.sleeper_width, rules.sleeper_v[0]),
                (rules.sleeper_width, rules.sleeper_v[1]),
            ] {
                let position = centre + right * across + ahead * along;
                part.vertices.push(vertex(position, Vec3::Y, [u, v], right));
            }
        }
        for rung in 0..rungs.len() as u32 - 1 {
            let corner = first + 2 * rung;
            part.indices
                .extend([0, 2, 1, 1, 2, 3].map(|offset| corner + offset));
        }
    }

    fn sweep(
        &mut self,
        outline: &Outline,
        folder: &str,
        piece: &Piece,
        span: [f32; 2],
        shift: Shift,
    ) {
        let hangs = |curve: &Curve| matches!(curve.shape, CurveShape::Catenary { .. });
        // The original does not widen wires.
        let scale = if piece.curves.iter().all(hangs) {
            1.0
        } else {
            self.scale
        };
        let across = |_, x| x * scale + shift.right;
        self.strip(outline, folder, piece, span, across, shift.up);
    }

    /// The wires that hold a hanging wire up from a contact wire, drawn as the outline swept
    /// upwards, across the line and along it.
    fn droppers(&mut self, outline: &Outline, folder: &str, piece: &Piece, [from, to]: [f32; 2]) {
        let wires = wires::wires(outline);
        let outline = &match wires {
            Some(_) => wires::as_wire(outline),
            None => outline.clone(),
        };
        let mut start = 0.0;
        for curve in piece.curves {
            let end = start + curve.length;
            if matches!(curve.shape, CurveShape::Catenary { .. }) {
                for dropper in curve.droppers() {
                    let at = start + dropper.at;
                    if at < from || at >= to {
                        continue;
                    }
                    let point = curve.at(dropper.at);
                    let ground = f64::from(height_at(piece.heights, at));
                    let [dx, dz] = point.direction;
                    let (side, ahead) = (Vec3::new(dz, 0.0, -dx), Vec3::new(dx, 0.0, dz));
                    let [x, z] = point.position;
                    let [ox, oy, oz] = dropper.bottom;
                    let foot =
                        DVec3::new(x + f64::from(ox), ground + f64::from(oy), z + f64::from(oz));
                    let cell = self.cell([foot.x, foot.y, foot.z]);
                    let origin = self.origin(cell);
                    let near = (foot - origin).as_vec3();
                    let rise = dropper.top - oy;
                    let part = self.cells.entry(cell).or_default().part(
                        outline,
                        folder,
                        outline.visible,
                        near,
                    );
                    if let Some(wires) = &wires {
                        for wire in wires {
                            let [across, height] = wire.middle;
                            let bottom = near + side * across + ahead * height;
                            let points = [(bottom, 0.0), (bottom + Vec3::Y * rise, rise)];
                            wires::string(&mut part.vertices, &mut part.indices, wire, &points);
                        }
                        continue;
                    }
                    for segment in &outline.segments {
                        let first = part.vertices.len() as u32;
                        for end in 0..2 {
                            let [across, height] = segment.points[end];
                            let [normal_across, normal_up] = segment.normals[end];
                            // The outline lies flat, so that it can be seen from every side.
                            let bottom = near + side * across + ahead * height;
                            let normal = side * normal_across + ahead * normal_up;
                            for (rise, v) in [(0.0, 0.0), (rise, rise)] {
                                let uv = [segment.u[end], v];
                                let position = bottom + Vec3::Y * rise;
                                part.vertices.push(vertex(position, normal, uv, Vec3::Y));
                            }
                        }
                        // Vertices go bottom, top for the first end, then for the second.
                        part.indices
                            .extend([0, 2, 1, 1, 2, 3].map(|corner| first + corner));
                    }
                }
            }
            start = end;
        }
    }

    /// One level of detail of an outline, swept from `from` to `to`. `across(at, x)` says how
    /// far right of the line the outline's `x` is put.
    fn strip(
        &mut self,
        outline: &Outline,
        folder: &str,
        piece: &Piece,
        [from, to]: [f32; 2],
        across: impl Fn(f32, f32) -> f32,
        up: f32,
    ) {
        let tolerance = if outline.visible[0] >= FAR {
            FAR_TOLERANCE
        } else {
            NEAR_TOLERANCE
        };
        let hangs = |curve: &Curve| matches!(curve.shape, CurveShape::Catenary { .. });
        let all_hang = piece.curves.iter().all(hangs);
        let wires = all_hang.then_some(outline).and_then(wires::wires);
        let outline = &match wires {
            Some(_) => wires::as_wire(outline),
            None => outline.clone(),
        };
        let wire = self.wire;
        let mut points = path_points_of(piece.curves, piece.heights, from, to, tolerance, wire);
        let daylight = if outline.shader.to_lowercase().contains("tunnel") {
            let near = path_points_of(piece.curves, piece.heights, from, to, NEAR_TOLERANCE, wire);
            let rings: Vec<f32> = near.iter().map(|point| point.at).collect();
            let daylight = Daylight::of_tunnel(&rings);
            daylight.add_rings(&mut points, piece);
            daylight
        } else {
            Daylight::Everywhere
        };
        let mut start = 0;
        while start + 1 < points.len() {
            // The run of steps that start in one square.
            let cell = self.cell(points[start].position);
            let mut end = start + 1;
            while end + 1 < points.len() && self.cell(points[end].position) == cell {
                end += 1;
            }
            let origin = self.origin(cell);
            let run = &points[start..=end];
            let [x, y, z] = run[0].position;
            let near = (DVec3::new(x, y, z) - origin).as_vec3();
            let mesh = self.cells.entry(cell).or_default();
            let part = mesh.part(outline, folder, outline.visible, near);
            match &wires {
                Some(wires) => {
                    for wire in wires {
                        let points = middle(outline, wire, run, origin, &across, up);
                        wires::string(&mut part.vertices, &mut part.indices, wire, &points);
                    }
                }
                None => {
                    let cant = |at| self.cant.at(piece.curves, at);
                    let first = part.vertices.len();
                    extrude(part, outline, run, origin, &across, up, cant);
                    // Each segment has two corners at every point of the run.
                    let places = run.iter().flat_map(|point| [point.at; 2]).cycle();
                    for (corner, at) in part.vertices[first..].iter_mut().zip(places) {
                        corner.colour[0] = (daylight.at(at) * 255.0).round() as u8;
                    }
                }
            }
            start = end;
        }
    }
}

/// Where a wire of the outline runs, relative to `origin`, and how far along its texture.
fn middle(
    outline: &Outline,
    wire: &Wire,
    points: &[PathPoint],
    origin: DVec3,
    across: impl Fn(f32, f32) -> f32,
    up: f32,
) -> Vec<(Vec3, f32)> {
    let [right, height] = wire.middle;
    let place = |point: &PathPoint| {
        let [x, y, z] = point.position;
        let [dx, dz] = point.direction;
        let side = Vec3::new(dz, 0.0, -dx);
        let place = (DVec3::new(x, y, z) - origin).as_vec3()
            + side * across(point.at, right)
            + Vec3::Y * (height + up);
        let v = if outline.stride > 0.0 {
            point.at / outline.stride
        } else {
            0.0
        };
        (place, v)
    };
    points.iter().map(place).collect()
}

/// Adds the outline swept through `points`, with vertices relative to `origin`.
fn extrude(
    part: &mut Part,
    outline: &Outline,
    points: &[PathPoint],
    origin: DVec3,
    across: impl Fn(f32, f32) -> f32,
    up: f32,
    cant: impl Fn(f32) -> f32,
) {
    for segment in &outline.segments {
        let first = part.vertices.len() as u32;
        for point in points {
            let [x, y, z] = point.position;
            let [dx, dz] = point.direction;
            // The right of the direction of travel, seen from above.
            let level = Vec3::new(dz, 0.0, -dx);
            let ahead = Vec3::new(dx, 0.0, dz);
            // Banked about the line: a positive angle lowers the right side.
            let (sin, cos) = cant(point.at).sin_cos();
            let side = level * cos - Vec3::Y * sin;
            let above = Vec3::Y * cos + level * sin;
            let centre = (DVec3::new(x, y, z) - origin).as_vec3() + Vec3::Y * up;
            let v = if outline.stride > 0.0 {
                point.at / outline.stride
            } else {
                0.0
            };
            for end in 0..2 {
                let [x, height] = segment.points[end];
                let [normal_across, normal_up] = segment.normals[end];
                let position = centre + side * across(point.at, x) + above * height;
                let normal = side * normal_across + above * normal_up;
                let uv = [segment.u[end], v];
                part.vertices.push(vertex(position, normal, uv, ahead));
            }
        }
        for step in 0..points.len() as u32 - 1 {
            let a = first + step * 2;
            // a, a + 1 are this point's ends; a + 2, a + 3 the next point's.
            part.indices.extend([a, a + 2, a + 1, a + 1, a + 2, a + 3]);
        }
    }
}

fn vertex(position: Vec3, normal: Vec3, uv: [f32; 2], tangent: Vec3) -> assets::Vertex {
    assets::Vertex {
        position: position.to_array(),
        normal: normal.normalize_or_zero().to_array(),
        uv: [uv, uv, [0.0; 2], [0.0; 2]],
        tangent: tangent.to_array(),
        colour: [255; 4],
    }
}

/// What is left of `span` without the `holes`, which are in order and apart.
fn without([mut from, to]: [f32; 2], holes: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut left = Vec::new();
    for &[start, end] in holes {
        if start > from && from < to {
            left.push([from, start.min(to)]);
        }
        from = from.max(end);
    }
    if from < to {
        left.push([from, to]);
    }
    left
}

/// Triangles by material and distance.
#[derive(Default)]
struct Mesh {
    /// Shader, textures, whether it shows from behind and distances, to the index in `parts`.
    index: HashMap<(String, Vec<String>, bool, [u32; 2]), usize>,
    parts: Vec<Part>,
}

struct Part {
    material: Material,
    folder: String,
    /// Between which distances it shows.
    visible: [f32; 2],
    /// A point of it, to measure them from.
    point: Vec3,
    vertices: Vec<assets::Vertex>,
    indices: Vec<u32>,
}

impl Mesh {
    fn part(
        &mut self,
        outline: &Outline,
        folder: &str,
        visible: [f32; 2],
        point: Vec3,
    ) -> &mut Part {
        let key = (
            outline.shader.clone(),
            outline.textures.clone(),
            outline.two_sided,
            visible.map(f32::to_bits),
        );
        let next = self.parts.len();
        let at = *self.index.entry(key).or_insert(next);
        if at == next {
            self.parts.push(Part {
                material: material(outline),
                folder: folder.to_owned(),
                visible,
                // The middle of the square, at the height of the track there.
                point: Vec3::new(CELL as f32 / 2.0, point.y, CELL as f32 / 2.0),
                vertices: Vec::new(),
                indices: Vec::new(),
            });
        }
        &mut self.parts[at]
    }

    /// The model, and the folder to look for each texture in.
    fn finish(self) -> Option<(Model, HashMap<String, String>)> {
        let mut model = Model {
            materials: Vec::new(),
            transforms: Vec::new(),
            vertex_buffers: vec![assets::VertexBuffer {
                skin: Vec::new(),
                vertices: Vec::new(),
            }],
            indices: Vec::new(),
            draws: Vec::new(),
            min: [f32::MAX; 3],
            max: [f32::MIN; 3],
        };
        let mut folders = HashMap::new();
        for part in self
            .parts
            .into_iter()
            .filter(|part| !part.indices.is_empty())
        {
            let buffer = &mut model.vertex_buffers[0].vertices;
            let base = buffer.len() as u32;
            for vertex in &part.vertices {
                for axis in 0..3 {
                    model.min[axis] = model.min[axis].min(vertex.position[axis]);
                    model.max[axis] = model.max[axis].max(vertex.position[axis]);
                }
            }
            buffer.extend(&part.vertices);
            let [from, to] = part.visible;
            let lod = LodRange {
                point: part.point.to_array(),
                transform: None,
                further_than: (from > 0.0).then_some(from + SLACK),
                nearer_than: to + SLACK,
                // Rays are tested against this one, so take the level with every surface.
                coarsest: from <= 0.0,
            };
            model.draws.push(assets::Draw {
                material: model.materials.len(),
                transform: None,
                bones: Vec::new(),
                vertex_buffer: 0,
                base_vertex: base,
                first_index: model.indices.len() as u32,
                index_count: part.indices.len() as u32,
                lod: vec![lod],
                sort: None,
                collidable: true,
            });
            model.indices.extend(&part.indices);
            for name in &part.material.textures {
                folders.insert(name.to_lowercase(), part.folder.clone());
            }
            model.materials.push(part.material);
        }
        (!model.draws.is_empty()).then_some((model, folders))
    }
}

fn material(outline: &Outline) -> Material {
    let shader = outline.shader.to_lowercase();
    let see_through = shader.contains("trans");
    // Wires painted on a panel, with the sky between them. It has the shader's own alpha test.
    let painted_wires = shader.strip_suffix(".fx").unwrap_or(&shader) == "loftpostdpptexdiffspec";
    Material {
        name: outline.name.clone(),
        shader: outline.shader.clone(),
        textures: outline.textures.clone(),
        blend: if see_through {
            AlphaBlend::Blend
        } else {
            AlphaBlend::None
        },
        alpha_test: if painted_wires {
            Some(127)
        } else {
            see_through.then_some(8)
        },
        two_sided: outline.two_sided,
        depth_write: true,
        visible: true,
        specular_power: 0.0,
        custom: [0.0; 6],
        scroll: [0.0; 2],
        frames: None,
        animated: false,
    }
}

mod daylight;
mod standing;
use daylight::Daylight;
#[cfg(test)]
mod tests;
