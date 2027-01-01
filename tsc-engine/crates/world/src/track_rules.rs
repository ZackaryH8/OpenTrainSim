//! Track rules blueprints: what the track does where nothing else says (spec: `track.md`).

use crate::Cant;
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
    /// `DefaultLineType`, such as `Yard`.
    pub line: LineType,
    /// `DefaultElectrification` is some kind of wire or rail.
    pub electrified: bool,
    /// `DefaultRideQuality`'s `LineUnevenness`; 0 where not said.
    pub ride_quality: f32,
    /// `DefaultSuperelevation`; none where not said.
    pub cant: Cant,
    /// `TrackGauge` as written; [`Self::gauge`] is the one to build with.
    pub track_gauge: f32,
    /// `GradientValue`: how gradients are told.
    pub gradient: GradientUnit,
}

/// How a gradient is told (`eGradientValue`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GradientUnit {
    #[default]
    Percent,
    /// 1 in so many.
    OneInX,
    PerMill,
}

impl GradientUnit {
    fn named(name: &str) -> Self {
        match name {
            "OneInX" => Self::OneInX,
            "PerMill" => Self::PerMill,
            _ => Self::Percent,
        }
    }
}

/// Which trains a line is meant for (`eLineType`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LineType {
    /// Any: a main line or a yard.
    #[default]
    Any,
    Passenger,
    Freight,
}

impl LineType {
    pub fn named(name: &str) -> Self {
        match name {
            "Passenger" => Self::Passenger,
            "Freight" => Self::Freight,
            _ => Self::Any,
        }
    }
}

impl TrackRules {
    /// Metres between the rails' inner faces where the rules give nothing sensible.
    const STANDARD_GAUGE: f32 = 1.435;

    /// Metres between the rails' inner faces in junctions.
    pub fn gauge(&self) -> f32 {
        if (0.001..=10.0).contains(&self.track_gauge) {
            self.track_gauge
        } else {
            Self::STANDARD_GAUGE
        }
    }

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
        let word = |container, field| {
            let value: Option<View> = blueprint.find(container);
            value.and_then(|value| value.find_text(field))
        };
        let superelevation: Option<View> = blueprint.find("DefaultSuperelevation");
        let number = |field| {
            superelevation
                .and_then(|value| value.find_f32(field))
                .unwrap_or(0.0)
        };
        Ok(Self {
            cant: Cant {
                max: number("MaxCantAngleDegrees").to_radians(),
                per_curvature: number("CurveToAnglePercent"),
            },
            track_gauge: blueprint.find_f32("TrackGauge").unwrap_or(0.0),
            ride_quality: blueprint
                .find("DefaultRideQuality")
                .and_then(|value| value.find_f32("LineUnevenness"))
                .unwrap_or(0.0),
            line: LineType::named(word("DefaultLineType", "LineType").unwrap_or_default()),
            electrified: word("DefaultElectrification", "Electrification")
                .is_some_and(|kind| kind != "None"),
            manual_seconds: seconds("ManualJunctionEntity"),
            automatic_seconds: seconds("AutomaticJunctionEntity"),
            primary: limit.i32("Primary")?,
            secondary: limit.i32("Secondary")?,
            gradient: GradientUnit::named(blueprint.find_text("GradientValue").unwrap_or_default()),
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
            <DefaultLineType><Network-iTrackNetworkLineType-cPropertyValue>
                <LineType d:type="cDeltaString">Freight</LineType>
            </Network-iTrackNetworkLineType-cPropertyValue></DefaultLineType>
            <DefaultElectrification><Network-iTrackNetworkElectrification-cPropertyValue>
                <Electrification d:type="cDeltaString">ThirdRail</Electrification>
            </Network-iTrackNetworkElectrification-cPropertyValue></DefaultElectrification>
            <DefaultSuperelevation><Network-iTrackNetworkSuperelevation-cPropertyValue>
                <MaxCantAngleDegrees d:type="sFloat32">6</MaxCantAngleDegrees>
                <CurveToAnglePercent d:type="sFloat32">50</CurveToAnglePercent>
            </Network-iTrackNetworkSuperelevation-cPropertyValue></DefaultSuperelevation>
            <DefaultRideQuality><Network-iTrackNetworkRideQuality-cPropertyValue>
                <LineUnevenness d:type="sFloat32">7</LineUnevenness>
            </Network-iTrackNetworkRideQuality-cPropertyValue></DefaultRideQuality>
            <GradientValue d:type="cDeltaString">OneInX</GradientValue>
            <SpeedUnitValue d:type="cDeltaString">MPH</SpeedUnitValue>
            <ManualJunctionEntity><iTrackRulesBlueprint-sPatternEntityDesc>
                <TransitionTime d:type="sFloat32">2</TransitionTime>
            </iTrackRulesBlueprint-sPatternEntityDesc></ManualJunctionEntity>
            <TrackGauge d:type="sFloat32">1</TrackGauge>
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
                ride_quality: 7.0,
                cant: Cant {
                    max: 6.0_f32.to_radians(),
                    per_curvature: 50.0,
                },
                primary: 15,
                secondary: 10,
                metric: false,
                manual_seconds: 2.0,
                automatic_seconds: 0.0,
                line: LineType::Freight,
                electrified: true,
                track_gauge: 1.0,
                gradient: GradientUnit::OneInX,
            }
        );
    }

    #[test]
    fn a_gauge_out_of_range_is_the_standard_one() {
        let gauge = |track_gauge| {
            let rules = TrackRules {
                track_gauge,
                ..TrackRules::default()
            };
            rules.gauge()
        };
        assert_eq!(gauge(1.0), 1.0);
        // The stock loft rules say 100.
        for wrong in [0.0, -1.0, 0.0005, 100.0, f32::NAN] {
            assert_eq!(gauge(wrong), 1.435);
        }
    }
}
