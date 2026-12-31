//! Moving along the track (spec: `track.md`, "Behaviour (follower)").

use std::collections::{HashMap, HashSet};

use crate::{Cant, Curve, End, Guid, IdMap, JunctionSave, Network, SavedState, point_at};

/// Which ribbon comes next at each end of each ribbon.
#[derive(Debug, Clone, Default)]
pub struct TrackGraph {
    lengths: IdMap<Guid, f32>,
    joins: IdMap<(Guid, End), Join>,
    /// The ribbon ends on a node where more than two ribbons meet, and which place that is.
    branching: IdMap<(Guid, End), usize>,
    /// Per junction, the state of its points (spec `track.md`, G03).
    states: Vec<u8>,
    /// Per junction, how many states it has. 0 for kinds that are not decoded.
    state_counts: Vec<u8>,
    /// Per junction, whether its points are worked by hand (`Manual`).
    manual: Vec<bool>,
    /// Per junction of a turnout or three-way, the ribbon each state leads to from the toe.
    branches: Vec<Vec<Guid>>,
    /// The ribbons trains are only routed one way over: whether that is towards the finish.
    one_way: IdMap<Guid, bool>,
    /// The banked ribbons.
    pub(crate) cants: HashMap<Guid, Cant>,
}

/// What lies beyond one end of a ribbon.
#[derive(Debug, Clone)]
enum Join {
    /// The ribbons this end can go on to, tried in order.
    Fixed(Vec<(Guid, End)>),
    /// The toe of points: the exit taken is the one the state of `junction` selects.
    Points {
        junction: usize,
        /// Indexed by state.
        exits: Vec<(Guid, End)>,
    },
}

/// How a node of a pattern leads on, for a vehicle (follower flag 0), from the game's
/// `getNextRibbon` of each pattern (spec `track.md`, G03).
enum Rule {
    /// Connection 0 is the toe. From it, the state picks the connection in `by_state`;
    /// from any other connection the way is always to the toe.
    Toe { by_state: &'static [usize] },
    /// Four connections, straight across: the one two further on, whatever the state.
    Across,
}

fn rule(kind: &str, node_index: i32, connections: usize) -> Option<Rule> {
    Some(match (kind, node_index, connections) {
        ("cTurnoutPattern", _, 3) => Rule::Toe { by_state: &[1, 2] },
        ("c3WayPattern", _, 4) => Rule::Toe {
            by_state: &[1, 2, 3],
        },
        // Slipping, crossing line, main line.
        ("cSingleSlipPattern", 0 | 1, 3) => Rule::Toe {
            by_state: &[2, 1, 1],
        },
        // Slipping 1, slipping 2, main line, crossing line.
        ("cDoubleSlipPattern", 0..=3, 3) => Rule::Toe {
            by_state: &[2, 2, 1, 1],
        },
        ("cSingleSlipPattern", 2, 4)
        | ("cDoubleSlipPattern", 4, 4)
        | ("cCrossingPattern", _, 4) => Rule::Across,
        _ => return None,
    })
}

impl TrackGraph {
    pub fn new(network: &Network) -> Self {
        let lengths = network.ribbons.iter().map(|r| (r.id, r.length)).collect();
        let mut joins: IdMap<(Guid, End), Join> = IdMap::default();
        let count = network.junctions.len();
        let mut state_counts = vec![0u8; count];
        let mut branches = vec![Vec::new(); count];
        let mut branching = IdMap::default();
        for (number, node) in network.nodes.iter().enumerate() {
            if node.connections.len() > 2 {
                let place = node
                    .junction
                    .map_or(count + number, |(junction, _)| junction);
                branching.extend(node.connections.iter().map(|c| ((c.ribbon, c.end), place)));
            }
            // The game appends connections in file order when it loads a node, so the file's
            // order is the index the patterns use (IDA, G03).
            let all = &node.connections;
            let target = |c: &crate::Connection| (c.ribbon, c.end);
            let pattern = node.junction.and_then(|(index, node_index)| {
                Some((index, node_index, network.junctions.get(index)?))
            });
            let decoded = pattern.and_then(|(index, node_index, junction)| {
                Some((index, rule(&junction.kind, node_index, all.len())?))
            });
            match decoded {
                Some((index, Rule::Toe { by_state })) => {
                    state_counts[index] = by_state.len() as u8;
                    if pattern.is_some_and(|(_, _, j)| {
                        matches!(j.kind.as_str(), "cTurnoutPattern" | "c3WayPattern")
                    }) {
                        branches[index] = by_state.iter().map(|&i| all[i].ribbon).collect();
                    }
                    joins.insert(
                        (all[0].ribbon, all[0].end),
                        Join::Points {
                            junction: index,
                            exits: by_state.iter().map(|&i| target(&all[i])).collect(),
                        },
                    );
                    for branch in &all[1..] {
                        joins.insert(
                            (branch.ribbon, branch.end),
                            Join::Fixed(vec![target(&all[0])]),
                        );
                    }
                }
                Some((_, Rule::Across)) => {
                    for (i, from) in all.iter().enumerate() {
                        joins.insert(
                            (from.ribbon, from.end),
                            Join::Fixed(vec![target(&all[(i + 2) % all.len()])]),
                        );
                    }
                }
                None => {
                    for from in all {
                        let others: Vec<_> = all
                            .iter()
                            .filter(|other| *other != from)
                            .map(target)
                            .collect();
                        // Without a pattern only a plain join of two goes anywhere: three or
                        // more is a dead end (IDA, G03). ASSUMPTION(Q10): a pattern the game
                        // has but that is not decoded (traverser, turntable, road patterns)
                        // takes the first other connection.
                        let others = if pattern.is_none() && all.len() != 2 {
                            Vec::new()
                        } else {
                            others
                        };
                        if let Join::Fixed(list) = joins
                            .entry((from.ribbon, from.end))
                            .or_insert_with(|| Join::Fixed(Vec::new()))
                        {
                            list.extend(others);
                        }
                    }
                }
            }
        }
        let states = network
            .junctions
            .iter()
            .map(|junction| initial_state(&junction.kind, &junction.state))
            .collect();
        let one_way = network.ribbons.iter();
        Self {
            one_way: one_way.filter_map(|r| Some((r.id, r.one_way?))).collect(),
            lengths,
            joins,
            branching,
            states,
            state_counts,
            manual: network.junctions.iter().map(|j| j.manual).collect(),
            branches,
            cants: HashMap::new(),
        }
    }

    /// Sets the points as a scenario saved them, found by the place of their node. Returns how
    /// many junctions were set. `network` and `curves` are the route's, which `self` is of.
    pub fn apply_saves(
        &mut self,
        network: &Network,
        curves: &HashMap<Guid, Vec<Curve>>,
        saves: &[JunctionSave],
    ) -> usize {
        // Nodes and saves name the same point, to well within a metre.
        let key = |x: f64, z: f64| [x.round() as i64, z.round() as i64];
        let mut nodes = HashMap::new();
        for node in &network.nodes {
            let Some(((junction, _), connection)) = node.junction.zip(node.connections.first())
            else {
                continue;
            };
            let at = match connection.end {
                End::Start => Some(0.0),
                End::Finish => self.length(connection.ribbon),
            };
            let point = at.and_then(|at| point_at(curves.get(&connection.ribbon)?, &[], at));
            if let Some(point) = point {
                nodes.insert(key(point.position[0], point.position[2]), junction);
            }
        }
        let mut set = 0;
        for save in saves {
            let SavedState::Points { state, .. } = &save.state else {
                continue;
            };
            let [x, z] = key(save.position[0].into(), save.position[2].into());
            // Either side of a rounding boundary.
            let near = [0, -1, 1];
            let found = near
                .iter()
                .flat_map(|dx| near.iter().map(move |dz| [x + dx, z + dz]))
                .find_map(|at| nodes.get(&at).copied());
            if let Some(junction) = found
                && let Some(kind) = network.junctions.get(junction).map(|j| j.kind.as_str())
                && self.set_state(junction, initial_state(kind, state))
            {
                set += 1;
            }
        }
        set
    }

    /// The ribbons from `back` to the one `front` is on, going back from `front` no further
    /// than `distance` metres, whichever way the points are set. Just the ribbon of `front`
    /// if there is no way. A train standing there goes over these.
    pub fn way_behind(&self, front: TrackFollower, back: Guid, distance: f32) -> Vec<Guid> {
        let end = if front.forward {
            End::Start
        } else {
            End::Finish
        };
        let behind = match (end, self.length(front.ribbon)) {
            (End::Start, _) => front.at,
            (End::Finish, length) => length.unwrap_or(0.0) - front.at,
        };
        let mut way = vec![front.ribbon];
        if !self.search(end, distance - behind, back, &mut way) {
            way.truncate(1);
        }
        way.reverse();
        way
    }

    /// Carries `way` on past `end` of its last ribbon until it reaches `back`.
    fn search(&self, end: End, left: f32, back: Guid, way: &mut Vec<Guid>) -> bool {
        let Some(&ribbon) = way.last() else {
            return false;
        };
        if ribbon == back {
            return true;
        }
        if left <= 0.0 {
            return false;
        }
        let next = match self.joins.get(&(ribbon, end)) {
            Some(Join::Fixed(joins)) => joins,
            Some(Join::Points { exits, .. }) => exits,
            None => return false,
        };
        for &(next, entered) in next {
            let Some(length) = self.length(next) else {
                continue;
            };
            let out = match entered {
                End::Start => End::Finish,
                End::Finish => End::Start,
            };
            way.push(next);
            if self.search(out, left - length, back, way) {
                return true;
            }
            way.pop();
        }
        false
    }

    /// Every ribbon end this one can lead on to, however the points are set.
    pub fn ways_on(&self, from: (Guid, End)) -> &[(Guid, End)] {
        match self.joins.get(&from) {
            Some(Join::Fixed(ways) | Join::Points { exits: ways, .. }) => ways,
            None => &[],
        }
    }

    /// Whether trains are routed over a ribbon this way.
    pub fn is_open(&self, ribbon: Guid, forward: bool) -> bool {
        self.one_way.get(&ribbon).is_none_or(|way| *way == forward)
    }

    /// The points between two ribbon ends that meet, from either side, and the states of them
    /// that join the two. `None` if there are no points between them.
    pub fn joining(&self, from: (Guid, End), to: (Guid, End)) -> Option<(usize, Vec<u8>)> {
        [(from, to), (to, from)]
            .into_iter()
            .find_map(|(toe, branch)| {
                let Join::Points { junction, exits } = self.joins.get(&toe)? else {
                    return None;
                };
                let states = (0u8..).zip(exits).filter(|(_, exit)| **exit == branch);
                let states: Vec<u8> = states.map(|(state, _)| state).collect();
                (!states.is_empty()).then_some((*junction, states))
            })
    }

    /// The points between two ribbon ends that meet, from either side, and whether they are set to
    /// join the two. `None` if there are no points between them.
    pub fn set_between(&self, from: (Guid, End), to: (Guid, End)) -> Option<(usize, bool)> {
        [(from, to), (to, from)]
            .into_iter()
            .find_map(|(toe, branch)| {
                let Join::Points { junction, exits } = self.joins.get(&toe)? else {
                    return None;
                };
                let set = exits.get(usize::from(self.states[*junction])) == Some(&branch);
                exits.contains(&branch).then_some((*junction, set))
            })
    }

    /// Whether more than two ribbons meet at this end.
    pub fn branches_at(&self, ribbon: Guid, end: End) -> bool {
        self.branching.contains_key(&(ribbon, end))
    }

    /// Which place where lines meet or cross this end is at, if it is at one. All the nodes of one
    /// set of points or one crossing are the same place.
    pub fn meeting_at(&self, ribbon: Guid, end: End) -> Option<usize> {
        self.branching.get(&(ribbon, end)).copied()
    }

    pub fn length(&self, ribbon: Guid) -> Option<f32> {
        self.lengths.get(&ribbon).copied()
    }

    /// The state of the points of junction `index` (a position in `Network::junctions`).
    pub fn state(&self, junction: usize) -> Option<u8> {
        self.states.get(junction).copied()
    }

    /// Sets the points of a junction. Returns false if it is unknown, a kind with no state
    /// that moves traffic, or the state is out of range for it.
    pub fn set_state(&mut self, junction: usize, state: u8) -> bool {
        match (
            self.states.get_mut(junction),
            self.state_counts.get(junction),
        ) {
            (Some(slot), Some(&count)) if state < count => {
                *slot = state;
                true
            }
            _ => false,
        }
    }

    /// Every toe of a set of points: the junction, the toe, and the exit for each state.
    pub fn points(&self) -> impl Iterator<Item = (usize, (Guid, End), &[(Guid, End)])> {
        self.joins.iter().filter_map(|(&toe, join)| match join {
            Join::Points { junction, exits } => Some((*junction, toe, exits.as_slice())),
            Join::Fixed(_) => None,
        })
    }

    /// The state of the points at `toe`.
    pub fn state_at(&self, toe: (Guid, End)) -> Option<u8> {
        match self.joins.get(&toe)? {
            Join::Points { junction, .. } => self.state(*junction),
            Join::Fixed(_) => None,
        }
    }

    /// The way the points at `toe` are set to lead.
    pub fn exit(&self, toe: (Guid, End)) -> Option<(Guid, End)> {
        match self.joins.get(&toe)? {
            Join::Points { junction, exits } => {
                exits.get(usize::from(self.state(*junction)?)).copied()
            }
            Join::Fixed(_) => None,
        }
    }

    /// The first points met going on from `from` within `distance` metres, from either side: the
    /// junction, and the ribbon reached just before them.
    pub fn next_points(&self, from: TrackFollower, distance: f32) -> Option<(usize, Guid)> {
        self.next_points_where(from, distance, |_| true)
    }

    /// `next_points`, going on past the junctions `take` does not accept.
    pub fn next_points_where(
        &self,
        from: TrackFollower,
        distance: f32,
        take: impl Fn(usize) -> bool,
    ) -> Option<(usize, Guid)> {
        // A loop with nothing to take on it must end.
        let mut met = HashSet::new();
        let mut ribbon = from.ribbon;
        let mut end = if from.forward {
            End::Finish
        } else {
            End::Start
        };
        let mut gone = match end {
            End::Finish => self.length(ribbon)? - from.at,
            End::Start => from.at,
        };
        while gone <= distance && met.insert((ribbon, end)) {
            // Facing them.
            if let Some(Join::Points { junction, .. }) = self.joins.get(&(ribbon, end))
                && take(*junction)
            {
                return Some((*junction, ribbon));
            }
            let (next, entered) = self.next(ribbon, end).or_else(|| {
                // Trailing into points set against: they can still be thrown.
                match self.joins.get(&(ribbon, end))? {
                    Join::Fixed(joins) => joins.first().copied(),
                    Join::Points { .. } => None,
                }
            })?;
            if let Some(Join::Points { junction, exits }) = self.joins.get(&(next, entered))
                && exits.contains(&(ribbon, end))
                && take(*junction)
            {
                return Some((*junction, ribbon));
            }
            ribbon = next;
            end = match entered {
                End::Start => End::Finish,
                End::Finish => End::Start,
            };
            gone += self.length(ribbon)?.max(0.01);
        }
        None
    }

    /// Whether the points of a junction are worked by hand.
    pub fn is_manual(&self, junction: usize) -> bool {
        self.manual.get(junction) == Some(&true)
    }

    /// Whether a stretch of track reaches into the points of a junction: to the end of a ribbon
    /// that joins there.
    pub fn is_on_points(&self, junction: usize, stretch: (Guid, f32, f32)) -> bool {
        let (ribbon, from, to) = stretch;
        let Some(length) = self.length(ribbon) else {
            return false;
        };
        let touches = |end| {
            let reaches = match end {
                End::Start => from <= 0.0,
                End::Finish => to >= length,
            };
            reaches && self.branching.get(&(ribbon, end)) == Some(&junction)
        };
        touches(End::Start) || touches(End::Finish)
    }

    /// Moves the points of a junction on to their next state. Returns it.
    pub fn throw(&mut self, junction: usize) -> Option<u8> {
        let count = *self.state_counts.get(junction)?;
        let state = self.state(junction)?.checked_add(1)?.checked_rem(count)?;
        self.set_state(junction, state).then_some(state)
    }

    /// Sets the turnout or three-way so that the toe leads to the branch starting with
    /// `branch` (the game sets the state to that connection's index minus one).
    pub fn set_points_towards(&mut self, junction: usize, branch: Guid) -> bool {
        let Some(state) = self
            .branches
            .get(junction)
            .and_then(|branches| branches.iter().position(|id| *id == branch))
        else {
            return false;
        };
        self.set_state(junction, state as u8)
    }

    /// The ribbon to carry on along after `end` of `ribbon`, and the end it is entered at.
    ///
    /// Ribbons that are not in the network are skipped.
    pub fn next(&self, ribbon: Guid, end: End) -> Option<(Guid, End)> {
        self.next_preferring(ribbon, end, |_| true)
    }

    /// Like `next`, but a ribbon `wanted` accepts is taken before any other. At the toe of
    /// points the exit the state selects counts as first, so `|_| true` follows the state.
    pub fn next_preferring(
        &self,
        ribbon: Guid,
        end: End,
        wanted: impl Fn(Guid) -> bool,
    ) -> Option<(Guid, End)> {
        let known = |id: &Guid| self.lengths.contains_key(id);
        match self.joins.get(&(ribbon, end))? {
            Join::Fixed(joins) => {
                let mut known = joins.iter().copied().filter(|(id, _)| known(id));
                let first = known.clone().next();
                known.find(|(id, _)| wanted(*id)).or(first)
            }
            Join::Points { junction, exits } => {
                let chosen = *exits.get(usize::from(self.states[*junction]))?;
                if !known(&chosen.0) {
                    return None;
                }
                if wanted(chosen.0) {
                    return Some(chosen);
                }
                exits
                    .iter()
                    .copied()
                    .find(|(id, _)| known(id) && wanted(*id))
                    .or(Some(chosen))
            }
        }
    }
}

/// The state in the file's words, as the game's enum tables give them (IDA, G03).
/// Every pattern constructor starts at 0.
fn initial_state(kind: &str, name: &str) -> u8 {
    match (kind, name) {
        ("cTurnoutPattern", "turnOutState") => 1,
        ("c3WayPattern", "turnOutLeftState") => 1,
        ("c3WayPattern", "turnOutRightState") => 2,
        ("cSingleSlipPattern", "crossingLineState") => 1,
        ("cSingleSlipPattern", "mainLineState") => 2,
        ("cDoubleSlipPattern", "slippingState2") => 1,
        ("cDoubleSlipPattern", "mainLineState") => 2,
        ("cDoubleSlipPattern", "crossingLineState") => 3,
        ("cCrossingPattern", "crossing") => 1,
        _ => 0,
    }
}

/// A place on the track that faces one way along it, like a bogie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackFollower {
    pub ribbon: Guid,
    /// Metres from the ribbon's start.
    pub at: f32,
    /// Facing towards the ribbon's finish.
    pub forward: bool,
}

impl TrackFollower {
    /// Moves `distance` metres the way the follower faces (negative goes backwards), across
    /// as many ribbons as that takes. Returns how much could not be travelled because the
    /// track ends, always positive or zero.
    pub fn advance(&mut self, graph: &TrackGraph, distance: f32) -> f32 {
        self.advance_preferring(graph, distance, |_| true)
    }

    /// `advance`, taking a ribbon `wanted` accepts where the track branches. Cars use it to
    /// follow the ribbons the front of the train went over.
    pub fn advance_preferring(
        &mut self,
        graph: &TrackGraph,
        distance: f32,
        wanted: impl Fn(Guid) -> bool,
    ) -> f32 {
        self.advance_over(graph, distance, wanted, |_, _, _| ())
    }

    /// `advance_preferring`, handing each stretch of ribbon gone over to `visit`: where on it
    /// from and to.
    pub fn advance_over(
        &mut self,
        graph: &TrackGraph,
        distance: f32,
        wanted: impl Fn(Guid) -> bool,
        mut visit: impl FnMut(Guid, f32, f32),
    ) -> f32 {
        if distance.is_nan() {
            return 0.0;
        }
        let Some(mut length) = graph.length(self.ribbon) else {
            return distance.abs();
        };
        // Going backwards the follower moves against the way it faces, and keeps facing the
        // same way round a node: only the direction of travel follows the ribbon entered.
        let reversing = distance < 0.0;
        let mut left = if self.forward { distance } else { -distance };
        // Each pass crosses a node, so a bound keeps a loop of tiny ribbons from spinning.
        for _ in 0..10_000 {
            let position = self.at + left;
            if (0.0..=length).contains(&position) {
                visit(self.ribbon, self.at, position);
                self.at = position;
                return 0.0;
            }
            let (end, excess) = if position > length {
                (End::Finish, position - length)
            } else {
                (End::Start, -position)
            };
            let edge = if end == End::Finish { length } else { 0.0 };
            visit(self.ribbon, self.at, edge);
            self.at = edge;
            let Some((next, entered)) = graph.next_preferring(self.ribbon, end, &wanted) else {
                return excess;
            };
            self.ribbon = next;
            length = graph.length(next).unwrap_or(0.0);
            // Entered at the start we travel towards the finish, and the other way round.
            let towards_finish = entered == End::Start;
            self.forward = towards_finish != reversing;
            self.at = if towards_finish { 0.0 } else { length };
            left = if towards_finish { excess } else { -excess };
        }
        left.abs()
    }

    /// Moves a follower on a spawn point to the front of a train `length` metres long that is
    /// wanted `ahead` metres further on. Where the track ends within the train, it is moved along
    /// so that end is `SPAWN_CLEARANCE` from the end of the track. False if it then does not
    /// fit (`cScenarioManager::placeConsistAtSpawn`).
    pub fn stand_train(&mut self, graph: &TrackGraph, ahead: f32, length: f32) -> bool {
        let short = self.advance(graph, ahead);
        let mut probe = *self;
        if short > 0.0 {
            // From the end of the track ahead.
            self.advance(graph, -SPAWN_CLEARANCE);
            return probe.advance(graph, -(length + SPAWN_CLEARANCE)) <= 0.0;
        }
        let behind = probe.advance(graph, -length);
        if behind <= 0.0 {
            return true;
        }
        // `probe` is at the end of the track behind, and may face the other way round a node.
        let mut front = *self;
        front.advance(graph, behind + SPAWN_CLEARANCE);
        let fits = probe.advance(graph, length + SPAWN_CLEARANCE) <= 0.0;
        *self = front;
        fits
    }

    /// The direction of travel reversed.
    pub fn turn_round(&mut self) {
        self.forward = !self.forward;
    }
}

/// Metres left between a train and the end of the track it was moved off (0x18120E390).
const SPAWN_CLEARANCE: f32 = 5.0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Connection, Node, Ribbon};

    fn ribbon(id: u64, length: f32) -> Ribbon {
        Ribbon {
            id: Guid([id, 0]),
            length,
            heights: vec![],
            properties: vec![],
            curves: vec![],
            superelevated: false,
            one_way: None,
            edits: 0,
        }
    }

    fn join(a: (u64, End), b: (u64, End)) -> Node {
        let connection = |(id, end)| Connection {
            ribbon: Guid([id, 0]),
            end,
        };
        Node {
            connections: vec![connection(a), connection(b)],
            junction: None,
        }
    }

    /// 1 (100 m) → 2 (50 m), where 2 is drawn the other way round, so 1's finish meets 2's finish.
    fn graph() -> TrackGraph {
        TrackGraph::new(&Network {
            ribbons: vec![ribbon(1, 100.0), ribbon(2, 50.0), ribbon(3, 10.0)],
            nodes: vec![
                join((1, End::Finish), (2, End::Finish)),
                join((2, End::Start), (3, End::Start)),
            ],
            junctions: vec![],
        })
    }

    fn at(id: u64, at: f32, forward: bool) -> TrackFollower {
        TrackFollower {
            ribbon: Guid([id, 0]),
            at,
            forward,
        }
    }

    fn tee() -> Vec<Connection> {
        [(1, End::Finish), (2, End::Start), (3, End::Start)]
            .map(|(id, end)| Connection {
                ribbon: Guid([id, 0]),
                end,
            })
            .to_vec()
    }

    fn three_way(state: &str) -> TrackGraph {
        let node = Node {
            connections: tee(),
            junction: Some((0, 0)),
        };
        TrackGraph::new(&Network {
            ribbons: vec![ribbon(1, 10.0), ribbon(2, 10.0), ribbon(3, 10.0)],
            nodes: vec![node],
            junctions: vec![crate::Junction {
                kind: "cTurnoutPattern".into(),
                state: state.into(),
                manual: false,
                transition_time: 0.0,
                entities: vec![],
            }],
        })
    }

    #[test]
    fn the_next_points_are_found_from_both_sides() {
        let mut graph = three_way("straightOnState");
        // Facing from the toe, and trailing from the branch that is set against.
        assert_eq!(
            graph.next_points(at(1, 4.0, true), 100.0),
            Some((0, Guid([1, 0])))
        );
        assert_eq!(
            graph.next_points(at(3, 4.0, false), 100.0),
            Some((0, Guid([3, 0])))
        );
        assert_eq!(graph.next_points(at(1, 4.0, true), 5.0), None);
        assert_eq!(graph.next_points(at(1, 4.0, false), 100.0), None);
        assert_eq!([graph.throw(0), graph.throw(0)], [Some(1), Some(0)]);
    }

    #[test]
    fn turnout_toe_follows_the_state() {
        let mut graph = three_way("straightOnState");
        assert_eq!(
            graph.next(Guid([1, 0]), End::Finish),
            Some((Guid([2, 0]), End::Start))
        );
        assert!(graph.set_state(0, 1));
        assert_eq!(
            graph.next(Guid([1, 0]), End::Finish),
            Some((Guid([3, 0]), End::Start))
        );
        assert!(!graph.set_state(0, 2));
        assert!(graph.set_points_towards(0, Guid([2, 0])));
        assert_eq!(graph.state(0), Some(0));
        assert_eq!(three_way("turnOutState").state(0), Some(1));
    }

    #[test]
    fn points_join_the_toe_to_one_branch_at_a_time() {
        let mut graph = three_way("straightOnState");
        let (toe, main) = ((Guid([1, 0]), End::Finish), (Guid([2, 0]), End::Start));
        let turnout = (Guid([3, 0]), End::Start);
        assert_eq!(graph.set_between(toe, main), Some((0, true)));
        assert_eq!(graph.set_between(main, toe), Some((0, true)));
        assert_eq!(graph.set_between(turnout, toe), Some((0, false)));
        assert!(graph.set_state(0, 1));
        assert_eq!(graph.set_between(main, toe), Some((0, false)));
        assert_eq!(graph.set_between(turnout, toe), Some((0, true)));
        assert_eq!(graph.set_between(main, turnout), None);
    }

    #[test]
    fn turnout_branches_run_through_to_the_toe() {
        let mut graph = three_way("straightOnState");
        for state in 0..2 {
            graph.set_state(0, state);
            for branch in [2, 3] {
                assert_eq!(
                    graph.next(Guid([branch, 0]), End::Start),
                    Some((Guid([1, 0]), End::Finish))
                );
            }
        }
    }

    #[test]
    fn three_connections_without_points_end_the_track() {
        let mut network = Network {
            ribbons: vec![ribbon(1, 10.0), ribbon(2, 10.0), ribbon(3, 10.0)],
            ..Network::default()
        };
        network.nodes.push(Node {
            connections: tee(),
            junction: None,
        });
        let graph = TrackGraph::new(&network);
        assert_eq!(graph.next(Guid([1, 0]), End::Finish), None);
    }

    /// One node of `kind` as pattern node `index`, whose connections are ribbons 1.. (all
    /// entered at their start).
    fn pattern_graph(kind: &str, state: &str, index: i32, connections: u64) -> TrackGraph {
        TrackGraph::new(&Network {
            ribbons: (1..=connections).map(|id| ribbon(id, 10.0)).collect(),
            nodes: vec![Node {
                connections: (1..=connections)
                    .map(|id| Connection {
                        ribbon: Guid([id, 0]),
                        end: End::Start,
                    })
                    .collect(),
                junction: Some((0, index)),
            }],
            junctions: vec![crate::Junction {
                kind: kind.into(),
                state: state.into(),
                manual: false,
                transition_time: 0.0,
                entities: vec![],
            }],
        })
    }

    /// The connection (1-based, as the ribbon id) reached from connection `from`.
    fn leads(graph: &TrackGraph, from: u64) -> Option<u64> {
        graph
            .next(Guid([from, 0]), End::Start)
            .map(|(id, _)| id.0[0])
    }

    #[test]
    fn crossing_goes_straight_across() {
        let graph = pattern_graph("cCrossingPattern", "crossing", 0, 4);
        let across: Vec<_> = (1..=4).map(|from| leads(&graph, from)).collect();
        assert_eq!(across, [Some(3), Some(4), Some(1), Some(2)]);
    }

    #[test]
    fn single_slip_follows_its_state() {
        let mut graph = pattern_graph("cSingleSlipPattern", "slippingState", 0, 3);
        assert_eq!(leads(&graph, 1), Some(3));
        assert!(graph.set_state(0, 1));
        assert_eq!(leads(&graph, 1), Some(2));
        assert!(graph.set_state(0, 2));
        assert_eq!(leads(&graph, 1), Some(2));
        assert!(!graph.set_state(0, 3));
        assert_eq!((leads(&graph, 2), leads(&graph, 3)), (Some(1), Some(1)));
        let across = pattern_graph("cSingleSlipPattern", "mainLineState", 2, 4);
        assert_eq!(leads(&across, 1), Some(3));
        assert_eq!(across.state(0), Some(2));
    }

    #[test]
    fn double_slip_follows_its_state() {
        let names = [
            "slippingState1",
            "slippingState2",
            "mainLineState",
            "crossingLineState",
        ];
        for (state, name) in names.iter().enumerate() {
            let graph = pattern_graph("cDoubleSlipPattern", name, 3, 3);
            assert_eq!(graph.state(0), Some(state as u8));
            assert_eq!(leads(&graph, 1), Some(if state < 2 { 3 } else { 2 }));
            assert_eq!((leads(&graph, 2), leads(&graph, 3)), (Some(1), Some(1)));
        }
        let across = pattern_graph("cDoubleSlipPattern", "", 4, 4);
        assert_eq!(leads(&across, 2), Some(4));
    }

    #[test]
    fn patterns_not_decoded_take_the_first_other() {
        let graph = pattern_graph("cTurntablePattern", "", 0, 3);
        assert_eq!(leads(&graph, 2), Some(1));
    }

    #[test]
    fn stays_on_a_ribbon() {
        let mut follower = at(1, 10.0, true);
        assert_eq!(follower.advance(&graph(), 30.0), 0.0);
        assert_eq!(follower, at(1, 40.0, true));
        assert_eq!(follower.advance(&graph(), -15.0), 0.0);
        assert_eq!(follower, at(1, 25.0, true));
    }

    #[test]
    fn crosses_a_node_and_turns_round() {
        let mut follower = at(1, 90.0, true);
        assert_eq!(follower.advance(&graph(), 25.0), 0.0);
        // Entered 2 at its finish, so it now faces the start.
        assert_eq!(follower, at(2, 35.0, false));
    }

    #[test]
    fn keeps_going_over_several_ribbons() {
        let mut follower = at(1, 90.0, true);
        // 10 to the node, 50 over ribbon 2, 5 of ribbon 3.
        assert_eq!(follower.advance(&graph(), 65.0), 0.0);
        assert_eq!(follower, at(3, 5.0, true));
    }

    #[test]
    fn backwards_goes_the_other_way() {
        let mut follower = at(3, 5.0, true);
        assert_eq!(follower.advance(&graph(), -65.0), 0.0);
        // Still facing the way it did over the junctions: along 3, 2 and 1 it faced the
        // finish, the start, and the finish again.
        assert_eq!(follower, at(1, 90.0, true));
        assert_eq!(follower.advance(&graph(), -40.0), 0.0);
        assert_eq!(follower, at(1, 50.0, true));
    }

    #[test]
    fn a_car_behind_faces_the_way_the_front_does() {
        // The front is on 3 facing its finish; a car 65 m behind is on 1. Moving the
        // follower back and then forward again must bring it to the same place and facing.
        let graph = graph();
        let front = at(3, 5.0, true);
        let mut car = front;
        car.advance(&graph, -65.0);
        car.advance(&graph, 65.0);
        assert_eq!(car.ribbon, front.ribbon);
        assert_eq!(car.forward, front.forward);
        assert!((car.at - front.at).abs() < 1e-4);
    }

    #[test]
    fn stops_at_the_end_of_the_track() {
        let mut follower = at(3, 5.0, true);
        let left = follower.advance(&graph(), 20.0);
        assert!((left - 15.0).abs() < 1e-5);
        assert_eq!(follower, at(3, 10.0, true));

        let mut follower = at(1, 10.0, false);
        let left = follower.advance(&graph(), 15.0);
        assert!((left - 5.0).abs() < 1e-5);
        assert_eq!(follower, at(1, 0.0, false));
    }

    #[test]
    fn a_spawned_train_is_moved_off_the_end_of_the_track() {
        // 160 m of track from the start of 1 to the finish of 3.
        let graph = graph();
        let mut front = at(1, 1.0, true);
        assert!(front.stand_train(&graph, 0.0, 20.0));
        assert_eq!(front, at(1, 25.0, true));

        let mut front = at(1, 90.0, true);
        assert!(front.stand_train(&graph, 200.0, 20.0));
        assert_eq!(front, at(3, 5.0, true));

        assert!(!at(1, 1.0, true).stand_train(&graph, 0.0, 156.0));
    }

    #[test]
    fn points_passed_over_are_walked_through() {
        let graph = three_way("0");
        let from = at(1, 1.0, true);
        assert!(graph.next_points(from, f32::MAX).is_some());
        assert_eq!(graph.next_points_where(from, f32::MAX, |_| false), None);
    }

    #[test]
    fn unknown_ribbon_does_not_move() {
        let mut follower = at(9, 0.0, true);
        assert_eq!(follower.advance(&graph(), 5.0), 5.0);
        assert_eq!(follower.advance(&graph(), f32::NAN), 0.0);
    }
}
