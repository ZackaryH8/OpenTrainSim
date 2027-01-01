//! The signals and limits on the HUD's track profile (hud.md, "The track profile").

use super::*;

/// What the posts are read from.
pub(super) struct Lineside<'a> {
    pub graph: &'a TrackGraph,
    pub properties: &'a Properties,
    pub signs: &'a Signs,
    /// The secondary limits apply.
    pub secondary: bool,
}

/// A limit in metres per second as its sign has it, in the route's unit.
fn on_sign(limit: f32, metric: bool) -> i32 {
    (limit / if metric { 1.0 / 3.6 } else { 0.447_04 }).round() as i32
}

impl Lineside<'_> {
    /// The signals, and the signs that change the limit, for a train going the way `lead` faces:
    /// from the rear of the train, `length` behind there, to `reach` ahead. Metres from `lead`,
    /// negative beside the train. `signal` is the mark of a signal, if it
    /// has one. The train came over the ribbons that are `under` it.
    pub fn posts(
        &self,
        lead: TrackFollower,
        [length, reach]: [f32; 2],
        under: impl Fn(Guid) -> bool,
        metric: bool,
        signal: impl Fn(Guid) -> Option<hud::Mark>,
    ) -> Vec<(f32, hud::Mark)> {
        let mut posts = Vec::new();
        let mut look = |ribbon: Guid, a: f32, b: f32, covered: f32| {
            let forward = b >= a;
            let passed = |at: f32| {
                if forward {
                    a < at && at <= b
                } else {
                    b <= at && at < a
                }
            };
            for property in self.properties.get(&ribbon).into_iter().flatten() {
                if let PropertyKind::Item {
                    class,
                    entity,
                    link: Some(0),
                    forward: applies,
                    ..
                } = &property.kind
                    && class == "Signal"
                    && *applies == forward
                    && passed(property.from)
                    && let Some(mark) = signal(entity.id)
                {
                    posts.push((covered + (property.from - a).abs(), mark));
                }
            }
            for sign in self.signs.get(&ribbon).into_iter().flatten() {
                if sign.towards_finish == forward && passed(sign.at) {
                    let limit = on_sign(sign.limits[usize::from(self.secondary)], metric);
                    posts.push((covered + (sign.at - a).abs(), hud::Mark::Limit(limit)));
                }
            }
        };
        let mut rear = lead;
        let missing = rear.advance_preferring(self.graph, -length, &under).abs();
        let length = length - missing;
        walk(self.graph, rear, length, &under, |ribbon, a, b, covered| {
            look(ribbon, a, b, covered - length);
        });
        walk(self.graph, lead, reach, |_| false, &mut look);
        posts.sort_by(|a, b| a.0.total_cmp(&b.0));
        // A sign that repeats the one before it is left out.
        let mut last = None;
        posts.retain(|&(_, mark)| match mark {
            hud::Mark::Limit(limit) => last.replace(limit) != Some(limit),
            _ => true,
        });
        posts
    }
}

#[cfg(test)]
mod tests {
    use world::{Network, Ribbon};

    use super::*;
    use crate::track_ahead::SignBeside;

    #[test]
    fn signs_show_from_the_rear_of_the_train_unless_they_say_the_same_again() {
        let id = Guid([1, 0]);
        let graph = TrackGraph::new(&Network {
            ribbons: vec![Ribbon {
                id,
                length: 1000.0,
                heights: vec![],
                properties: vec![],
                curves: vec![],
                superelevated: false,
                one_way: None,
                edits: 0,
            }],
            ..Default::default()
        });
        let sign = |at, towards_finish, limit: f32| SignBeside {
            at,
            towards_finish,
            limits: [limit * 0.447_04, 0.0],
        };
        let beside = vec![
            sign(450.0, true, 25.0),
            sign(520.0, false, 60.0),
            sign(600.0, true, 25.0),
            sign(700.0, true, 90.0),
            sign(900.0, true, 50.0),
        ];
        let lineside = Lineside {
            graph: &graph,
            properties: &Properties::new(),
            signs: &HashMap::from([(id, beside)]),
            secondary: false,
        };
        let lead = TrackFollower {
            ribbon: id,
            at: 500.0,
            forward: true,
        };
        let posts = lineside.posts(lead, [100.0, 300.0], |_| true, false, |_| None);
        let near = |at: f32, wanted: f32| (at - wanted).abs() < 0.01;
        let [
            (first, hud::Mark::Limit(25)),
            (second, hud::Mark::Limit(90)),
        ] = posts[..]
        else {
            panic!("{posts:?}");
        };
        assert!(near(first, -50.0) && near(second, 200.0));
    }
}
