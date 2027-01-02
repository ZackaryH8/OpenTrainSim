//! What speed signs show (the limits of the track where they stand, signalling.md "Plate text")
//! and what mileposts show: their numbers.

use super::*;
use crate::track_ahead::SignBeside;

/// Metres either side of a place that still count as at it.
const NEAR: f32 = 1e-4;

/// The primary and secondary limit, in the route's unit and unchanged, that a sign `at` metres
/// along a ribbon with these properties shows. The ribbon's track rules are those at its start;
/// a ribbon without them shows 0 and 0. A limit laid on the track gives both of its values,
/// either of which may be 0; else the rules' defaults do.
pub(super) fn sign_limits(properties: &[Property], rules: &Rules, at: f32) -> (i32, i32) {
    let covering = |place: f32| {
        properties
            .iter()
            .filter(move |p| p.from - NEAR <= place && place <= p.to + NEAR)
    };
    let rule = covering(0.0).find_map(|property| match &property.kind {
        PropertyKind::TrackRule(id) => Some(id.as_ref().and_then(|id| rules.get(id))),
        _ => None,
    });
    let Some(Some(rule)) = rule else {
        return (0, 0);
    };
    covering(at)
        .find_map(|property| match property.kind {
            PropertyKind::SpeedLimit { primary, secondary } => Some((primary, secondary)),
            _ => None,
        })
        .unwrap_or((rule.primary, rule.secondary))
}

/// The primary and secondary text of every speed sign on the track, by the sign's object.
pub(super) fn sign_texts(
    properties: &Properties,
    rules: &Rules,
) -> HashMap<Guid, (String, String)> {
    let mut texts = HashMap::new();
    for ribbon in properties.values() {
        for property in ribbon {
            if let PropertyKind::Item { class, entity, .. } = &property.kind
                && class == "SpeedLimitSign"
            {
                let (primary, secondary) = sign_limits(ribbon, rules, property.from);
                texts.insert(entity.id, (primary.to_string(), secondary.to_string()));
            }
        }
    }
    texts
}

/// The text of every milepost on the track that has a number, by the milepost's object: its board
/// shows the number and nothing beside it. A milepost without a number keeps what it had.
pub(super) fn milepost_texts(properties: &Properties) -> HashMap<Guid, (String, String)> {
    let mut texts = HashMap::new();
    for ribbon in properties.values() {
        for property in ribbon {
            if let PropertyKind::Item {
                class,
                entity,
                distance: Some(distance),
                ..
            } = &property.kind
                && class == "Milepost"
            {
                texts.insert(entity.id, (distance.to_string(), String::new()));
            }
        }
    }
    texts
}

/// How far a sign may stand from its place on the track, metres, squared.
const FARTHEST: f64 = 100_000.0;

/// The speed signs as trains meet them. A sign is for trains going the way its own Z points.
pub(super) fn signs_beside(properties: &Properties, rules: &Rules, shapes: &Shapes) -> Signs {
    let beside = |ribbon: &Guid, list: &[Property]| {
        let (curves, heights) = shapes.get(ribbon)?;
        let signs = list.iter().filter_map(|property| {
            let PropertyKind::Item { class, entity, .. } = &property.kind else {
                return None;
            };
            let stands = entity.placement.as_ref()?;
            if class != "SpeedLimitSign" {
                return None;
            }
            let track = world::point_at(curves, heights, property.from)?;
            let [x, z] = stands.position.metres();
            let off = DVec3::new(x, stands.height.into(), z) - DVec3::from(track.position);
            let [_, _, ahead] = stands.axes;
            let along = ahead[0] * track.direction[0] + ahead[2] * track.direction[1];
            let (primary, secondary) = sign_limits(list, rules, property.from);
            let place = TrackFollower {
                ribbon: *ribbon,
                at: property.from,
                forward: true,
            };
            let unit = unit_at(properties, rules, &place);
            (off.length_squared() < FARTHEST && along != 0.0).then_some(SignBeside {
                at: property.from,
                towards_finish: along > 0.0,
                limits: [primary, secondary].map(|limit| limit as f32 * unit),
            })
        });
        let signs: Vec<_> = signs.collect();
        (!signs.is_empty()).then_some((*ribbon, signs))
    };
    properties
        .iter()
        .filter_map(|(ribbon, list)| beside(ribbon, list))
        .collect()
}

#[cfg(test)]
mod tests {
    use world::{BlueprintId, TrackRules};

    use super::*;

    fn rule() -> BlueprintId {
        BlueprintId {
            provider: "P".into(),
            product: "Q".into(),
            path: "rules.xml".into(),
        }
    }

    fn rules() -> Rules {
        let defaults = TrackRules {
            primary: 75,
            secondary: 50,
            metric: false,
            manual_seconds: 0.0,
            automatic_seconds: 0.0,
            ..TrackRules::default()
        };
        HashMap::from([(rule(), defaults)])
    }

    fn range(from: f32, to: f32, kind: PropertyKind) -> Property {
        Property { from, to, kind }
    }

    fn limit(primary: i32, secondary: i32) -> PropertyKind {
        PropertyKind::SpeedLimit { primary, secondary }
    }

    #[test]
    fn a_sign_shows_the_limit_laid_where_it_stands() {
        let ribbon = [
            range(0.0, 200.0, PropertyKind::TrackRule(Some(rule()))),
            range(0.0, 100.0, limit(60, 0)),
            range(100.0, 200.0, limit(90, 45)),
        ];
        assert_eq!(sign_limits(&ribbon, &rules(), 50.0), (60, 0));
        assert_eq!(sign_limits(&ribbon, &rules(), 150.0), (90, 45));
        // At the meeting point the first range in the file wins, as do places just past its end.
        assert_eq!(sign_limits(&ribbon, &rules(), 100.0), (60, 0));
        assert_eq!(sign_limits(&ribbon, &rules(), 100.000_05), (60, 0));
    }

    #[test]
    fn without_a_laid_limit_the_rules_defaults_show() {
        let ribbon = [
            range(0.0, 200.0, PropertyKind::TrackRule(Some(rule()))),
            range(150.0, 200.0, limit(30, 30)),
        ];
        assert_eq!(sign_limits(&ribbon, &rules(), 20.0), (75, 50));
    }

    #[test]
    fn without_track_rules_a_sign_shows_zero() {
        let ribbon = [range(0.0, 200.0, limit(60, 0))];
        assert_eq!(sign_limits(&ribbon, &rules(), 20.0), (0, 0));
        // Rules that start further along do not count: they are looked for at the start.
        let ribbon = [
            range(10.0, 200.0, PropertyKind::TrackRule(Some(rule()))),
            range(0.0, 200.0, limit(60, 0)),
        ];
        assert_eq!(sign_limits(&ribbon, &rules(), 20.0), (0, 0));
    }

    fn entity(id: u64) -> world::Entity {
        world::Entity {
            id: Guid([id, 0]),
            name: String::new(),
            blueprint: None,
            reskin: None,
            placement: None,
            child_matrices: vec![],
            saved_light: None,
            planting: None,
            volume: None,
            darkness: None,
            tunnel: None,
            palettes: None,
            water: None,
        }
    }

    fn item(class: &str, id: u64, distance: Option<i32>) -> Property {
        Property {
            from: 50.0,
            to: 50.0,
            kind: PropertyKind::Item {
                class: class.into(),
                entity: Box::new(entity(id)),
                link: None,
                label: None,
                title: Box::default(),
                distance,
                wait_time: 0,
                forward: true,
                signal: None,
            },
        }
    }

    #[test]
    fn a_milepost_shows_its_number_and_nothing_beside_it() {
        let ribbon = [
            item("Milepost", 1, Some(12)),
            item("Milepost", 2, None),
            item("SpeedLimitSign", 3, Some(99)),
            item("Milepost", 4, Some(0)),
        ];
        let properties: Properties = HashMap::from([(Guid([9, 0]), ribbon.to_vec())]);
        let texts = milepost_texts(&properties);
        assert_eq!(texts.len(), 2);
        assert_eq!(texts[&Guid([1, 0])], ("12".to_owned(), String::new()));
        // A number of 0 is still a number: it is written, not left as the blank board's "0".
        assert_eq!(texts[&Guid([4, 0])], ("0".to_owned(), String::new()));
        assert!(!texts.contains_key(&Guid([2, 0])));
        assert!(!texts.contains_key(&Guid([3, 0])));
    }
}
