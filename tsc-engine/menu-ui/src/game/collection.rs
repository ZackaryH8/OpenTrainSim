//! The Profile screen's Locos and Routes: the movie lists add-ons, so each installed route and
//! loco group is presented as one the player owns. Nothing about the store is real.

use ruffle_core::external::Value;

use super::values::{integer, list, number, text};
use super::{Game, pictures};

/// The movie's add-on types.
const ROUTE: i64 = 1;
const LOCO: i64 = 2;
/// Routes are numbered from 1 and loco groups from here.
const LOCOS_FROM: usize = 100_000;

impl Game {
    /// Answers a call about add-ons; `None` for any other.
    pub(super) fn collection(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        Some(match name {
            // Type, then filters that are not applied.
            "QueryDLCList" | "GetDLCList" => self.add_ons(integer(args.first(), 0), ""),
            "SearchDLCList" => self.add_ons(0, &text(args.first()).to_lowercase()),
            "GetDLCDetails" => self.add_on(integer(args.first(), 0).max(0) as usize),
            "GetDLCType" => number(if integer(args.first(), 0) >= LOCOS_FROM as i64 {
                LOCO
            } else {
                ROUTE
            } as usize),
            "GetDLCDependancies" | "GetDLCStats" | "GetDLCMedals" | "GetScenarioTypes" => list([]),
            "CanPerformDefaultDLCAction" => false.into(),
            _ => return None,
        })
    }

    /// The first train of each loco group. `fleet::list` sorts by group.
    pub(super) fn groups(&self) -> Vec<usize> {
        let mut found: Vec<usize> = Vec::new();
        for (i, train) in self.trains[..self.shipped].iter().enumerate() {
            let new = found
                .last()
                .is_none_or(|&last| !self.trains[last].group.eq_ignore_ascii_case(&train.group));
            if new {
                found.push(i);
            }
        }
        found
    }

    /// The numbers of the add-ons of a type, or of both for 0, whose name holds `wanted`.
    fn add_ons(&self, kind: i64, wanted: &str) -> Value {
        let holds = |name: &str| name.to_lowercase().contains(wanted);
        let mut found = Vec::new();
        if kind != LOCO {
            let routes = self.routes.iter().enumerate();
            found.extend(
                routes
                    .filter(|(_, r)| holds(&r.name))
                    .map(|(i, _)| number(i + 1)),
            );
        }
        if kind != ROUTE {
            let groups = self.groups().into_iter().enumerate();
            found.extend(
                groups
                    .filter(|&(_, train)| holds(&self.trains[train].group))
                    .map(|(i, _)| number(LOCOS_FROM + i)),
            );
        }
        list(found)
    }

    fn add_on(&mut self, id: usize) -> Value {
        let found = if id >= LOCOS_FROM {
            self.groups()
                .get(id - LOCOS_FROM)
                .copied()
                .map(|train| (self.trains[train].group.clone(), self.train_image(train)))
        } else {
            id.checked_sub(1)
                .and_then(|i| self.routes.get(i))
                .map(|route| (route.name.clone(), pictures::route(&route.folder)))
        };
        let Some((name, picture)) = found else {
            return Value::Null;
        };
        // Title, picture, flags, tag, both prices, discount, owned, promotion, invisible,
        // buyable, related, and the promotion's colours.
        list([
            name.into(),
            picture.into(),
            number(0),
            "".into(),
            number(0),
            number(0),
            number(0),
            true.into(),
            "".into(),
            false.into(),
            false.into(),
            list([]),
            number(0),
            number(0),
        ])
    }
}
