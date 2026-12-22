//! Track rules blueprints: what the track does where nothing else says (spec: `track.md`).

use crate::Error;
use crate::view::{View, read};

/// The parts of a `cTrackRulesBlueprint` for the line's speed limit and its points.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TrackRules {
    /// `DefaultSpeedLimit`, in `metric`'s unit; 0 for none. Secondary is for slower kinds of train.
    pub primary: i32,
    pub secondary: i32,
    /// `SpeedUnitValue`: km/h rather than mph. It is also the unit of the speed limits laid on
    /// the track.
    pub metric: bool,
    /// Seconds for points to move over, by hand and by motor; 0 where not said.
    pub manual_seconds: f32,
    pub automatic_seconds: f32,
}

impl TrackRules {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            Self::from_blueprint(root.expect("cBlueprintLoader")?.object("Blueprint")?)
        })
    }

    fn from_blueprint(blueprint: View) -> Result<Self, Error> {
        let limit = blueprint.object("DefaultSpeedLimit")?;
        let seconds = |field| {
            let mut entity = blueprint.find(field).into_iter();
            entity
                .find_map(|entity| entity.find_f32("TransitionTime"))
                .unwrap_or(0.0)
        };
        Ok(Self {
            manual_seconds: seconds("ManualJunctionEntity"),
            automatic_seconds: seconds("AutomaticJunctionEntity"),
            primary: limit.i32("Primary")?,
            secondary: limit.i32("Secondary")?,
            metric: !blueprint
                .text("SpeedUnitValue")?
                .eq_ignore_ascii_case("mph"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_default_limit_and_unit() {
        let text = r#"<cBlueprintLoader><Blueprint><cTrackRulesBlueprint>
            <DefaultSpeedLimit><Network-iTrackNetworkSpeedLimit-cPropertyValue>
                <Primary d:type="sInt32">15</Primary><Secondary d:type="sInt32">10</Secondary>
            </Network-iTrackNetworkSpeedLimit-cPropertyValue></DefaultSpeedLimit>
            <SpeedUnitValue d:type="cDeltaString">MPH</SpeedUnitValue>
            <ManualJunctionEntity><iTrackRulesBlueprint-sPatternEntityDesc>
                <TransitionTime d:type="sFloat32">2</TransitionTime>
            </iTrackRulesBlueprint-sPatternEntityDesc></ManualJunctionEntity>
        </cTrackRulesBlueprint></Blueprint></cBlueprintLoader>"#;
        let text = text.replacen(
            "<cBlueprintLoader>",
            r#"<cBlueprintLoader xmlns:d="http://www.kuju.com/TnT/2003/Delta">"#,
            1,
        );
        let rules = TrackRules::read(text.as_bytes()).unwrap();
        assert_eq!(
            rules,
            TrackRules {
                primary: 15,
                secondary: 10,
                metric: false,
                manual_seconds: 2.0,
                automatic_seconds: 0.0,
            }
        );
    }
}
