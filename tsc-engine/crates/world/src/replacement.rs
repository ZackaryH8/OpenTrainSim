//! The plain track values a scenario lays in place of a route's own (spec: `formats/bin-scenario.md`).

use std::collections::HashMap;

use crate::network::{read_one_way, read_property};
use crate::view::View;
use crate::{Error, Guid, Network, Property};

/// All the plain values of one ribbon as a scenario has them: speed limits, electrification and
/// so on.
#[derive(Debug, Clone, PartialEq)]
pub struct RibbonReplacement {
    pub ribbon: Guid,
    /// The ribbon's own [`edits`](crate::Ribbon::edits) when the scenario was saved.
    pub edits: u32,
    /// The ribbon's length then, metres.
    pub length: f32,
    pub one_way: Option<bool>,
    pub properties: Vec<Property>,
}

impl RibbonReplacement {
    /// Metres the ribbon's length may have changed by.
    const SAME_LENGTH: f32 = 0.001;

    pub(crate) fn read(record: View) -> Result<Self, Error> {
        Ok(Self {
            ribbon: Guid::read(record, "ID")?,
            edits: record
                .find_i32("SimpleValuePropertyEditFlag")
                .and_then(|edits| edits.try_into().ok())
                .unwrap_or_default(),
            length: record.f32("RibbonLength")?,
            one_way: read_one_way(record, "RibbonExplicitDirection"),
            properties: record
                .objects("Property")
                .map(read_property)
                .collect::<Result<_, _>>()?,
        })
    }
}

impl Network {
    /// Lays a scenario's values on the ribbons. What stands beside them stays. A ribbon the route
    /// has changed since the scenario was saved keeps its own values.
    pub fn replace(&mut self, replacements: &[RibbonReplacement]) {
        let new: HashMap<_, _> = replacements.iter().map(|new| (new.ribbon, new)).collect();
        for ribbon in &mut self.ribbons {
            let Some(new) = new.get(&ribbon.id) else {
                continue;
            };
            let moved = (new.length - ribbon.length).abs() >= RibbonReplacement::SAME_LENGTH;
            if ribbon.edits > new.edits || moved {
                continue;
            }
            ribbon.properties.retain(|own| !own.kind.is_plain());
            ribbon.properties.extend(new.properties.iter().cloned());
            ribbon.one_way = new.one_way;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PropertyKind, Ribbon};

    fn limit(primary: i32, from: f32, to: f32) -> Property {
        let kind = PropertyKind::SpeedLimit {
            primary,
            secondary: 250,
        };
        Property { from, to, kind }
    }

    fn sign() -> Property {
        Property {
            from: 5.0,
            to: 5.0,
            kind: PropertyKind::Other("cSpeedLimitSignProperty".into()),
        }
    }

    /// The ribbon after a scenario saved at `edits` and `length` has laid 500 on its second half.
    fn replaced(edits: u32, length: f32) -> Ribbon {
        let ribbon = Ribbon {
            id: Guid([1, 0]),
            length: 100.0,
            heights: Vec::new(),
            properties: vec![limit(350, 0.0, 100.0), sign()],
            curves: Vec::new(),
            superelevated: false,
            one_way: None,
            edits: 16,
        };
        let mut network = Network {
            ribbons: vec![ribbon],
            ..Network::default()
        };
        network.replace(&[RibbonReplacement {
            ribbon: Guid([1, 0]),
            edits,
            length,
            one_way: Some(false),
            properties: vec![limit(350, 0.0, 50.0), limit(500, 50.0, 100.0)],
        }]);
        network.ribbons.remove(0)
    }

    #[test]
    fn a_scenario_lays_its_own_limits() {
        for edits in [16, 17] {
            let ribbon = replaced(edits, 100.0005);
            let expected = [sign(), limit(350, 0.0, 50.0), limit(500, 50.0, 100.0)];
            assert_eq!(ribbon.properties, expected);
            assert_eq!(ribbon.one_way, Some(false));
        }
    }

    #[test]
    fn a_ribbon_changed_since_keeps_its_own() {
        for ribbon in [replaced(15, 100.0), replaced(16, 100.01)] {
            assert_eq!(ribbon.properties, [limit(350, 0.0, 100.0), sign()]);
            assert_eq!(ribbon.one_way, None);
        }
    }
}
