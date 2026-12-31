//! Where the signal links are on the track, and the walk from one place to the next of them
//! (spec: `signalling.md`, "Track walk").

use std::collections::HashSet;

use world::{End, Guid, IdMap, TrackFollower, TrackGraph};

/// One link of one signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LinkId {
    /// Which signal, by its number here.
    pub signal: usize,
    /// The link index: 0 is the signal's head.
    pub link: usize,
}

/// A link's place. `forward`: it applies to trains going towards the ribbon's finish.
pub type Place = TrackFollower;

#[derive(Debug, Clone, Copy)]
struct Entry {
    at: f32,
    id: LinkId,
    forward: bool,
}

/// The links along every ribbon.
#[derive(Debug, Default)]
pub struct Links {
    ribbons: IdMap<Guid, Vec<Entry>>,
    /// The junctions whose points are on the move, and so lead nowhere.
    pub moving: HashSet<usize>,
}

/// A link met on a walk.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found {
    pub id: LinkId,
    /// The link applies to trains going the way of the walk.
    pub same_way: bool,
    /// Metres walked to reach it.
    pub distance: f32,
}

/// The longest walk, metres, and the most ribbons: loops of track end here.
const FARTHEST: f32 = 500_000.0;
const MOST_RIBBONS: usize = 20_000;

impl Links {
    pub fn add(&mut self, id: LinkId, place: Place) {
        let entries = self.ribbons.entry(place.ribbon).or_default();
        let key = |entry: &Entry| (entry.at, entry.id);
        let at = entries.partition_point(|entry| {
            let (other, other_id) = key(entry);
            other.total_cmp(&place.at).then(other_id.cmp(&id)).is_lt()
        });
        entries.insert(
            at,
            Entry {
                at: place.at,
                id,
                forward: place.forward,
            },
        );
    }

    /// A walk from a place, going the way it faces, no further than `reach` metres. Links
    /// at the place itself are met.
    pub fn walk(&self, from: TrackFollower, reach: f32) -> Walk {
        let next = self.ribbons.get(&from.ribbon).map_or(0, |entries| {
            if from.forward {
                entries.partition_point(|entry| entry.at < from.at)
            } else {
                entries.partition_point(|entry| entry.at <= from.at)
            }
        });
        Walk {
            start: None,
            ribbon: from.ribbon,
            forward: from.forward,
            entry: from.at,
            next,
            walked: 0.0,
            reach: reach.min(FARTHEST),
            ribbons: 0,
            ran_out: false,
            heeds_points: false,
        }
    }

    /// A walk from just past a link: `ahead` goes the way the link applies, else the other
    /// way. The track ends for it at points set against it. Meeting the link again ends it. `None` if the link is not at `place`.
    pub fn walk_from(&self, id: LinkId, place: Place, ahead: bool) -> Option<Walk> {
        let entries = self.ribbons.get(&place.ribbon)?;
        let index = entries.iter().position(|entry| entry.id == id)?;
        let forward = place.forward == ahead;
        Some(Walk {
            start: Some(id),
            ribbon: place.ribbon,
            forward,
            entry: place.at,
            next: if forward { index + 1 } else { index },
            walked: 0.0,
            reach: FARTHEST,
            ribbons: 0,
            ran_out: false,
            heeds_points: true,
        })
    }
}

/// Where a walk has got to. It borrows nothing, so that scripts may run between its steps.
#[derive(Debug, Clone)]
pub struct Walk {
    start: Option<LinkId>,
    ribbon: Guid,
    forward: bool,
    /// Where the current ribbon was entered, or the walk began.
    entry: f32,
    /// Going forward, the index of the next entry; going back, one past it.
    next: usize,
    /// Metres walked before `entry`.
    walked: f32,
    reach: f32,
    ribbons: usize,
    ran_out: bool,
    /// The track ends at points not set for this way, or still moving, also from behind. A
    /// train runs through those.
    heeds_points: bool,
}

impl Walk {
    /// The same walk, ending at points that are not set for it.
    pub fn heeding_points(self) -> Self {
        Self {
            heeds_points: true,
            ..self
        }
    }

    /// Whether the walk stopped because the track did.
    pub fn ran_out(&self) -> bool {
        self.ran_out
    }

    /// The ribbon it has got to: the one of the last link found.
    pub fn ribbon(&self) -> Guid {
        self.ribbon
    }

    pub fn next(&mut self, links: &Links, graph: &TrackGraph) -> Option<Found> {
        loop {
            if self.reach < 0.0 {
                return None;
            }
            let entries = links.ribbons.get(&self.ribbon);
            let entry = if self.forward {
                entries.and_then(|entries| {
                    let entry = entries.get(self.next)?;
                    self.next += 1;
                    Some(*entry)
                })
            } else {
                entries.and_then(|entries| {
                    let index = self.next.checked_sub(1)?;
                    self.next = index;
                    entries.get(index).copied()
                })
            };
            if let Some(entry) = entry {
                let distance = self.walked + (entry.at - self.entry).abs();
                if distance > self.reach || Some(entry.id) == self.start {
                    self.reach = -1.0;
                    return None;
                }
                return Some(Found {
                    id: entry.id,
                    same_way: entry.forward == self.forward,
                    distance,
                });
            }
            let length = graph.length(self.ribbon)?;
            self.walked += if self.forward {
                (length - self.entry).max(0.0)
            } else {
                self.entry.max(0.0)
            };
            self.ribbons += 1;
            if self.walked > self.reach || self.ribbons > MOST_RIBBONS {
                return None;
            }
            let end = if self.forward {
                End::Finish
            } else {
                End::Start
            };
            let next = graph.next(self.ribbon, end).filter(|&next| {
                !self.heeds_points
                    || graph
                        .set_between((self.ribbon, end), next)
                        .is_none_or(|(junction, set)| set && !links.moving.contains(&junction))
            });
            let Some((ribbon, entered)) = next else {
                self.ran_out = true;
                self.reach = -1.0;
                return None;
            };
            self.ribbon = ribbon;
            self.forward = entered == End::Start;
            let count = links.ribbons.get(&ribbon).map_or(0, Vec::len);
            (self.entry, self.next) = if self.forward {
                (0.0, 0)
            } else {
                (graph.length(ribbon).unwrap_or(0.0), count)
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use world::{Connection, Network, Node, Ribbon};

    fn ribbon(id: u64) -> Ribbon {
        Ribbon {
            id: Guid([id, 0]),
            length: 100.0,
            heights: Vec::new(),
            properties: Vec::new(),
            curves: Vec::new(),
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

    /// Ribbon 1 runs into ribbon 2's finish, so 2 is travelled backwards.
    fn graph() -> TrackGraph {
        TrackGraph::new(&Network {
            ribbons: vec![ribbon(1), ribbon(2)],
            nodes: vec![join((1, End::Finish), (2, End::Finish))],
            junctions: Vec::new(),
        })
    }

    fn place(ribbon: u64, at: f32, forward: bool) -> Place {
        Place {
            ribbon: Guid([ribbon, 0]),
            at,
            forward,
        }
    }

    fn link(signal: usize, link: usize) -> LinkId {
        LinkId { signal, link }
    }

    fn met(mut walk: Walk, links: &Links) -> Vec<(usize, bool, f32)> {
        let graph = graph();
        std::iter::from_fn(|| walk.next(links, &graph))
            .map(|found| (found.id.signal, found.same_way, found.distance))
            .collect()
    }

    fn links() -> Links {
        let mut links = Links::default();
        links.add(link(0, 0), place(1, 20.0, true));
        links.add(link(1, 0), place(1, 60.0, false));
        // Applies going towards 2's start, which is the way a train from 1 goes.
        links.add(link(2, 0), place(2, 70.0, false));
        links
    }

    #[test]
    fn ahead_of_a_link() {
        let links = links();
        let walk = links.walk_from(link(0, 0), place(1, 20.0, true), true);
        let walk = walk.unwrap();
        assert_eq!(
            met(walk.clone(), &links),
            [(1, false, 40.0), (2, true, 110.0)]
        );
        let mut walk = walk;
        while walk.next(&links, &graph()).is_some() {}
        assert!(walk.ran_out());
    }

    #[test]
    fn behind_a_link_and_from_a_place() {
        let links = links();
        let walk = links.walk_from(link(2, 0), place(2, 70.0, false), false);
        assert_eq!(
            met(walk.unwrap(), &links),
            [(1, true, 70.0), (0, false, 110.0)]
        );
        assert_eq!(
            met(links.walk(place(1, 60.0, true), 50.0), &links),
            [(1, false, 0.0)]
        );
    }
}
