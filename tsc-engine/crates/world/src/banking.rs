//! The banking of curves, from the track rules (spec: `track.md`, "Banking").

use std::collections::HashMap;

use crate::{BlueprintId, Curve, Guid, Network, PropertyKind, TrackGraph, signed_curvature_at};

/// How far the curves of a ribbon are banked (`DefaultSuperelevation`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Cant {
    /// Radians; 0 for track that is not banked.
    pub max: f32,
    /// Radians for each 1 / radius (`CurveToAnglePercent`, used as it stands).
    pub per_curvature: f32,
}

impl Cant {
    /// Radians the track is banked `at` metres along `curves`, positive with the right rail low
    /// going towards higher distances: into a bend to the right.
    pub fn at(&self, curves: &[Curve], at: f32) -> f32 {
        if self.max <= 0.0 {
            return 0.0;
        }
        (self.per_curvature * signed_curvature_at(curves, at)).clamp(-self.max, self.max)
    }
}

impl TrackGraph {
    /// Banks each superelevated ribbon as the track rules at its start say.
    pub fn bank(&mut self, network: &Network, mut rules: impl FnMut(&BlueprintId) -> Option<Cant>) {
        self.cants = HashMap::new();
        for ribbon in network.ribbons.iter().filter(|r| r.superelevated) {
            let cant = ribbon
                .properties
                .iter()
                .filter(|property| property.from <= 0.0)
                .find_map(|property| match &property.kind {
                    PropertyKind::TrackRule(Some(id)) => rules(id),
                    _ => None,
                });
            if let Some(cant) = cant.filter(|cant| cant.max > 0.0) {
                self.cants.insert(ribbon.id, cant);
            }
        }
    }

    /// The banking of a ribbon; none until [`Self::bank`] has read it.
    pub fn cant(&self, ribbon: Guid) -> Cant {
        self.cants.get(&ribbon).copied().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CurveShape, Position, Property, Ribbon};

    fn arc(radius: f32, sign: f32) -> Curve {
        Curve {
            start: Position {
                tile: [0; 2],
                offset: [0.0; 2],
            },
            direction: [0.0, 1.0],
            length: 100.0,
            shape: CurveShape::Arc {
                curvature: 1.0 / radius,
                sign,
            },
        }
    }

    #[test]
    fn a_curve_banks_by_its_sharpness_up_to_the_limit() {
        let cant = Cant {
            max: 6.0_f32.to_radians(),
            per_curvature: 50.0,
        };
        assert_eq!(cant.at(&[arc(1000.0, 1.0)], 50.0), 0.05);
        assert_eq!(cant.at(&[arc(1000.0, -1.0)], 50.0), -0.05);
        assert_eq!(cant.at(&[arc(100.0, 1.0)], 50.0), cant.max);
        assert_eq!(Cant::default().at(&[arc(100.0, 1.0)], 50.0), 0.0);
    }

    #[test]
    fn only_superelevated_ribbons_are_banked() {
        let id = BlueprintId {
            provider: "P".into(),
            product: "Q".into(),
            path: "rules.xml".into(),
        };
        let ribbon = |number, superelevated| Ribbon {
            id: Guid([number, 0]),
            length: 100.0,
            heights: vec![],
            properties: vec![Property {
                from: 0.0,
                to: 100.0,
                kind: PropertyKind::TrackRule(Some(id.clone())),
            }],
            curves: vec![],
            superelevated,
            one_way: None,
            edits: 0,
        };
        let network = Network {
            ribbons: vec![ribbon(1, true), ribbon(2, false)],
            ..Network::default()
        };
        let rules = Cant {
            max: 0.1,
            per_curvature: 50.0,
        };
        let mut graph = TrackGraph::new(&network);
        graph.bank(&network, |_| Some(rules));
        assert_eq!(graph.cant(Guid([1, 0])), rules);
        assert_eq!(graph.cant(Guid([2, 0])), Cant::default());
    }
}
