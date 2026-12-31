//! What people walk on: the platform's line, its outline, what stands in the way, and a grid to
//! find ways over.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use glam::Vec2;

/// Metres from one node of the grid to the next, along and across.
const STEP: f32 = 0.25;
/// Nodes across the platform. The middle one is on its line.
const COLUMNS: usize = 19;

/// A point on the platform's line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinePoint {
    /// Metres from the start.
    pub at: f32,
    pub place: Vec2,
    /// Metres above the line's start.
    pub height: f32,
    /// Where the line goes, a unit vector.
    pub ahead: Vec2,
}

impl LinePoint {
    /// To the right of where the line goes.
    pub fn right(&self) -> Vec2 {
        -self.ahead.perp()
    }
}

/// Something people cannot walk through: a rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Obstacle {
    pub middle: Vec2,
    /// Unit vector along its first side.
    pub along: Vec2,
    /// Half the length of each side.
    pub half: Vec2,
    /// Where the object it belongs to is, which need not be inside.
    pub origin: Vec2,
}

impl Obstacle {
    /// Whether the original takes `place` for inside: the straight line to the object's origin
    /// crosses no side. With the origin outside the rectangle nearly every place counts, and
    /// nobody comes to such a platform.
    fn covers(&self, place: Vec2) -> bool {
        !self.is_met(place, self.origin - place)
    }

    /// Whether someone who walks `path` from `place` goes over one of its sides.
    pub(crate) fn is_met(&self, place: Vec2, path: Vec2) -> bool {
        let turned = |v: Vec2| Vec2::new(v.dot(self.along), v.dot(self.along.perp()));
        let (from, path) = (turned(place - self.middle), turned(path));
        // How far along the path each pair of sides is passed.
        let mut inside = [f32::NEG_INFINITY, f32::INFINITY];
        for axis in 0..2 {
            if path[axis].abs() < 1e-6 {
                if from[axis].abs() > self.half[axis] {
                    return false;
                }
                continue;
            }
            let [a, b] = [-1.0, 1.0].map(|side| (side * self.half[axis] - from[axis]) / path[axis]);
            inside = [inside[0].max(a.min(b)), inside[1].min(a.max(b))];
        }
        let [first, last] = inside;
        let on_path = |part: f32| (0.0..=1.0).contains(&part);
        first <= last && (on_path(first) || on_path(last))
    }
}

/// A node of the grid: its row along the platform and its column across it.
pub(crate) type Node = (usize, usize);

/// Where people of one platform can be.
#[derive(Debug, Clone, Default)]
pub struct Ground {
    line: Vec<LinePoint>,
    /// The corners of the outline, anticlockwise as seen from above.
    outline: Vec<Vec2>,
    pub(crate) obstacles: Vec<Obstacle>,
    nodes: Vec<Vec2>,
    free: Vec<bool>,
}

impl Ground {
    /// `line` has points close together from the start of the platform to its end. `edges` has
    /// the outline in pairs of points, one on each side. With fewer than two pairs it is `width`
    /// across all along.
    pub fn new(line: Vec<LinePoint>, width: f32, edges: &[Vec2], obstacles: Vec<Obstacle>) -> Self {
        /// Metres between the corners of an outline that is not given.
        const CORNERS: f32 = 10.0;
        let mut ground = Self {
            line,
            obstacles,
            ..Self::default()
        };
        let pairs: Vec<[Vec2; 2]> = if edges.len() >= 4 {
            edges.as_chunks().0.to_vec()
        } else {
            let length = ground.length();
            let steps = (length / CORNERS).ceil() as usize;
            let points = (0..=steps).map(|step| ground.at((step as f32 * CORNERS).min(length)));
            points
                .map(|point| {
                    let side = point.right() * width / 2.0;
                    [point.place - side, point.place + side]
                })
                .collect()
        };
        let near = pairs.iter().map(|pair| pair[0]);
        ground.outline = near.chain(pairs.iter().rev().map(|pair| pair[1])).collect();
        if ground.edges().map(|[a, b]| a.perp_dot(b)).sum::<f32>() < 0.0 {
            ground.outline.reverse();
        }
        let rows = (ground.length() / STEP) as usize + 1;
        for row in 0..rows {
            let point = ground.at(row as f32 * STEP);
            for column in 0..COLUMNS {
                let side = (column as f32 - (COLUMNS / 2) as f32) * STEP;
                let place = point.place + point.right() * side;
                ground.nodes.push(place);
                let free = !ground.is_blocked(place) && ground.holds(place);
                ground.free.push(free);
            }
        }
        ground
    }

    /// Whether a place is in what stands on the platform.
    pub(crate) fn is_blocked(&self, place: Vec2) -> bool {
        self.obstacles.iter().any(|one| one.covers(place))
    }

    /// Metres from one end to the other.
    pub fn length(&self) -> f32 {
        self.line.last().map_or(0.0, |point| point.at)
    }

    /// The point this far along the line, or its nearer end.
    pub fn at(&self, at: f32) -> LinePoint {
        let next = self.line.partition_point(|point| point.at < at);
        let after = self.line.get(next).or(self.line.last());
        let before = self.line.get(next.saturating_sub(1)).or(after);
        let (Some(before), Some(after)) = (before, after) else {
            return LinePoint {
                at: 0.0,
                place: Vec2::ZERO,
                height: 0.0,
                ahead: Vec2::Y,
            };
        };
        let long = after.at - before.at;
        let part = if long > 0.0 {
            ((at - before.at) / long).clamp(0.0, 1.0)
        } else {
            0.0
        };
        LinePoint {
            at: before.at + long * part,
            place: before.place.lerp(after.place, part),
            height: before.height + (after.height - before.height) * part,
            ahead: before
                .ahead
                .lerp(after.ahead, part)
                .try_normalize()
                .unwrap_or(before.ahead),
        }
    }

    /// The point of the line beside `place`, looked for from the one `near` it.
    pub fn beside(&self, place: Vec2, near: f32) -> LinePoint {
        let mut point = self.at(near);
        for _ in 0..3 {
            point = self.at(point.at + (place - point.place).dot(point.ahead));
        }
        point
    }

    /// The point of the line nearest to `place`.
    pub fn nearest(&self, place: Vec2) -> LinePoint {
        let away = |point: &&LinePoint| point.place.distance_squared(place);
        let mut points = self.line.iter();
        let first = points.next();
        let near = first.map(|first| {
            points.fold(first, |best, point| {
                if away(&point) < away(&best) {
                    point
                } else {
                    best
                }
            })
        });
        self.beside(place, near.map_or(0.0, |point| point.at))
    }

    /// The sides of the outline.
    pub(crate) fn edges(&self) -> impl Iterator<Item = [Vec2; 2]> + '_ {
        let next = self.outline.iter().cycle().skip(1);
        self.outline.iter().zip(next).map(|(&a, &b)| [a, b])
    }

    /// Whether a place is inside the outline.
    pub fn holds(&self, place: Vec2) -> bool {
        let crossed = self.edges().filter(|[a, b]| {
            (a.y > place.y) != (b.y > place.y)
                && place.x < a.x + (b.x - a.x) * (place.y - a.y) / (b.y - a.y)
        });
        crossed.count() % 2 == 1
    }

    pub(crate) fn rows(&self) -> usize {
        self.nodes.len() / COLUMNS
    }

    pub(crate) fn place(&self, (row, column): Node) -> Vec2 {
        self.nodes[row * COLUMNS + column]
    }

    pub(crate) fn is_free(&self, (row, column): Node) -> bool {
        self.free[row * COLUMNS + column]
    }

    /// The free node nearest to a place.
    pub(crate) fn free_near(&self, place: Vec2) -> Option<Node> {
        let nodes = self.nodes.iter().zip(&self.free).enumerate();
        let free = nodes.filter(|(_, (_, free))| **free);
        let away = |node: &Vec2| node.distance_squared(place);
        let (index, _) = free.min_by(|(_, (a, _)), (_, (b, _))| away(a).total_cmp(&away(b)))?;
        Some((index / COLUMNS, index % COLUMNS))
    }

    /// The shortest way from node to node round what is in the way, by its corners. `None` if
    /// there is no way.
    pub(crate) fn way(&self, from: Node, to: Node) -> Option<Vec<Vec2>> {
        if !self.is_free(from) || !self.is_free(to) {
            return None;
        }
        let index = |(row, column): Node| row * COLUMNS + column;
        let left = |(row, column): Node| row.abs_diff(to.0) + column.abs_diff(to.1);
        let mut came: Vec<Option<Node>> = vec![None; self.nodes.len()];
        let mut steps = vec![usize::MAX; self.nodes.len()];
        steps[index(from)] = 0;
        // Of ways as long as each other, the one that is furthest on goes first.
        let mut open = BinaryHeap::from([(Reverse(left(from)), 0, from)]);
        while let Some((_, taken, node)) = open.pop() {
            if node == to {
                break;
            }
            if taken > steps[index(node)] {
                continue;
            }
            let (row, column) = node;
            let around = [
                (row + 1 < self.rows()).then_some((row + 1, column)),
                row.checked_sub(1).map(|row| (row, column)),
                (column + 1 < COLUMNS).then_some((row, column + 1)),
                column.checked_sub(1).map(|column| (row, column)),
            ];
            for next in around.into_iter().flatten() {
                if self.is_free(next) && taken + 1 < steps[index(next)] {
                    steps[index(next)] = taken + 1;
                    came[index(next)] = Some(node);
                    open.push((Reverse(taken + 1 + left(next)), taken + 1, next));
                }
            }
        }
        if steps[index(to)] == usize::MAX {
            return None;
        }
        let mut nodes = vec![to];
        while let Some(before) = nodes.last().and_then(|&node| came[index(node)]) {
            nodes.push(before);
        }
        nodes.reverse();
        Some(self.corners(&nodes))
    }

    /// Leaves out the nodes that can be walked past in a straight line.
    fn corners(&self, nodes: &[Node]) -> Vec<Vec2> {
        let mut kept = vec![self.place(nodes[0])];
        let mut from = nodes[0];
        for pair in nodes.windows(2) {
            if !self.is_clear(from, pair[1]) {
                from = pair[0];
                kept.push(self.place(from));
            }
        }
        kept.push(self.place(nodes[nodes.len() - 1]));
        kept
    }

    /// Whether every node by the straight line between two is free.
    fn is_clear(&self, from: Node, to: Node) -> bool {
        let steps = (from.0.abs_diff(to.0)).max(from.1.abs_diff(to.1)) * 2;
        let between = |a: usize, b: usize, part: f32| {
            (a as f32 + (b as f32 - a as f32) * part).round() as usize
        };
        (0..=steps).all(|step| {
            let part = step as f32 / steps.max(1) as f32;
            self.is_free((between(from.0, to.0, part), between(from.1, to.1, part)))
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A line going north.
    pub(crate) fn line(length: usize) -> Vec<LinePoint> {
        (0..=length)
            .map(|at| LinePoint {
                at: at as f32,
                place: Vec2::new(0.0, at as f32),
                height: at as f32 * 0.01,
                ahead: Vec2::Y,
            })
            .collect()
    }

    fn wall(middle: Vec2, half: Vec2) -> Obstacle {
        Obstacle {
            middle,
            along: Vec2::X,
            half,
            origin: middle,
        }
    }

    #[test]
    fn the_line_is_read_between_its_points() {
        let ground = Ground::new(line(40), 4.0, &[], Vec::new());
        assert_eq!(ground.length(), 40.0);
        let point = ground.at(10.5);
        assert_eq!(
            (point.place, point.right()),
            (Vec2::new(0.0, 10.5), Vec2::X)
        );
        assert!((point.height - 0.105).abs() < 1e-5);
        assert_eq!(ground.at(99.0).place.y, 40.0);
        assert_eq!(ground.nearest(Vec2::new(3.0, 22.3)).at, 22.3);
        // Nothing to stand on is no reason to fail.
        assert_eq!(Ground::default().at(5.0).place, Vec2::ZERO);
    }

    #[test]
    fn nodes_outside_the_outline_are_not_free() {
        let ground = Ground::new(line(20), 2.0, &[], Vec::new());
        assert_eq!(ground.rows(), 81);
        assert!(ground.is_free((40, 9)));
        assert!(ground.is_free((40, 12)));
        assert!(!ground.is_free((40, 14)));
        // The outline given is used instead, here only on the right.
        let edges = [[0.1, 0.0], [2.0, 0.0], [0.1, 20.0], [2.0, 20.0]].map(Vec2::from);
        let ground = Ground::new(line(20), 2.0, &edges, Vec::new());
        assert!(!ground.is_free((40, 9)));
        assert!(ground.is_free((40, 14)));
        assert_eq!(ground.free_near(Vec2::new(-3.0, 10.0)), Some((40, 10)));
    }

    #[test]
    fn a_box_beside_its_objects_origin_blocks_everything() {
        let bench = |origin| Obstacle {
            origin,
            ..wall(Vec2::new(1.0, 10.0), Vec2::new(0.4, 0.4))
        };
        let free = |origin| {
            let ground = Ground::new(line(20), 4.0, &[], vec![bench(origin)]);
            ground.free.iter().filter(|free| **free).count()
        };
        assert!(free(Vec2::new(1.1, 10.1)) > 1000);
        // Only the few places behind the box are left.
        assert!(free(Vec2::new(2.0, 10.0)) < 400);
        // Two boxes with the origin between them leave none.
        let other = Obstacle {
            middle: Vec2::new(3.0, 10.0),
            ..bench(Vec2::new(2.0, 10.0))
        };
        let pair = vec![bench(Vec2::new(2.0, 10.0)), other];
        let ground = Ground::new(line(20), 4.0, &[], pair);
        assert!(!ground.free.contains(&true));
    }

    #[test]
    fn ways_go_round_what_stands_there() {
        let open = Ground::new(line(20), 4.0, &[], Vec::new());
        let straight = open.way((4, 9), (60, 12)).unwrap();
        assert_eq!(straight, [open.place((4, 9)), open.place((60, 12))]);

        // A gap is left on the right.
        let middle = Vec2::new(-0.6, 10.0);
        let one = vec![wall(middle, Vec2::new(1.6, 0.5))];
        let ground = Ground::new(line(20), 4.0, &[], one.clone());
        let way = ground.way((4, 9), (76, 9)).unwrap();
        assert!(way.len() > 2);
        for pair in way.windows(2) {
            for step in 0..=50 {
                let place = pair[0].lerp(pair[1], step as f32 / 50.0);
                let inside = (place - middle).abs();
                assert!(inside.x > 1.4 || inside.y > 0.3, "{place}");
            }
        }
        let shut = vec![wall(Vec2::new(0.0, 10.0), Vec2::new(3.0, 0.5))];
        let ground = Ground::new(line(20), 4.0, &[], shut);
        assert_eq!(ground.way((4, 9), (76, 9)), None);
        assert_eq!(ground.way((4, 9), (40, 9)), None);
    }
}
