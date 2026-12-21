//! The animations a vehicle blueprint names (spec: `animation.md`).

use controls::Difficulty;

use crate::view::View;

/// How a control plays an exterior animation (`cExteriorAnimation::eAnimStyle`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AnimStyle {
    /// Plays forwards once when the control reaches 1.
    #[default]
    Once,
    /// Forwards when the control reaches 1, and backwards when it returns to 0.
    Toggle,
    /// Repeats from the start for as long as the control is not 0.
    Continuous,
    /// Forwards, then back, once.
    BackAndForthOnce,
    /// Forwards, then back, again and again while the control is not 0.
    BackAndForthContinuous,
}

impl AnimStyle {
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "Once" => Self::Once,
            "Toggle" => Self::Toggle,
            "Continuous" => Self::Continuous,
            "BackAndForthOnce" => Self::BackAndForthOnce,
            "BackAndForthContinuous" => Self::BackAndForthContinuous,
            _ => return None,
        })
    }
}

/// An animation of the vehicle's own model that a script can name (`AnimSet`).
#[derive(Debug, Clone, PartialEq)]
pub struct NamedAnimation {
    /// What scripts and controls call it.
    pub id: String,
    /// The `.ban` file, as named in blueprints, without its ending.
    pub path: String,
}

/// A control that plays one of the vehicle's animations by itself (`cExteriorAnimation`).
#[derive(Debug, Clone, PartialEq)]
pub struct ExteriorAnimation {
    pub control: String,
    /// The `id` of a [`NamedAnimation`].
    pub animation: String,
    pub style: AnimStyle,
    pub difficulty: Difficulty,
}

/// A cab animation that follows a control: a lever, switch or gauge needle. The time is the
/// clip's length times the control's position (`(value - minimum) / (maximum - minimum)`).
#[derive(Debug, Clone, PartialEq)]
pub struct CabAnimation {
    pub control: String,
    pub path: String,
    pub difficulty: Difficulty,
}

/// A node that shows while a control is within limits (`cInteriorVisibilityObject`).
#[derive(Debug, Clone, PartialEq)]
pub struct VisibilityObject {
    pub control: String,
    pub node: String,
    pub lower: f32,
    pub upper: f32,
    /// Follows the control's target value, not its value.
    pub by_target: bool,
    pub difficulty: Difficulty,
}

/// A lever that moves other controls (`cInteriorMultiRefLever`): while its value is within
/// `minimum` to `maximum`, the control it refers to is set to the matching point between
/// `output_at_min` and `output_at_max`; outside the range it is held at the nearer end.
#[derive(Debug, Clone, PartialEq)]
pub struct ControlReference {
    /// The lever's own control.
    pub control: String,
    pub reference: String,
    pub minimum: f32,
    pub maximum: f32,
    pub output_at_min: f32,
    pub output_at_max: f32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct VehicleAnimations {
    pub named: Vec<NamedAnimation>,
    pub exterior: Vec<ExteriorAnimation>,
    pub cab: Vec<CabAnimation>,
    pub visibility: Vec<VisibilityObject>,
    pub references: Vec<ControlReference>,
}

/// Reads the animation lists of a vehicle (`vehicle` is the blueprint, `container` its
/// `ControlContainerComponent`).
pub(crate) fn read(vehicle: View, container: Option<View>) -> VehicleAnimations {
    let mut result = VehicleAnimations {
        named: vehicle
            .find("RenderComponent")
            .into_iter()
            .flat_map(|render| render.objects("AnimSet"))
            .filter_map(|animation| {
                Some(NamedAnimation {
                    id: animation.find_text("AnimationID")?.to_owned(),
                    path: animation.find_text("AnimationName")?.to_owned(),
                })
            })
            .filter(|animation| !animation.id.is_empty() && !animation.path.is_empty())
            .collect(),
        ..VehicleAnimations::default()
    };
    let Some(container) = container else {
        return result;
    };
    for value in container.objects("ControlValues") {
        let Some(control) = value.find_text("ControlName") else {
            continue;
        };
        for element in value.objects("InterfaceElements") {
            let difficulty = element
                .find_text("DifficultyType")
                .and_then(Difficulty::parse)
                .unwrap_or_default();
            let text = |field| element.find_text(field).unwrap_or_default().to_owned();
            match element.class() {
                "cControlContainerBlueprint::cExteriorAnimation" => {
                    let Some(style) = element.find_text("AnimStyle").and_then(AnimStyle::parse)
                    else {
                        continue;
                    };
                    result.exterior.push(ExteriorAnimation {
                        control: control.to_owned(),
                        animation: text("AnimationID"),
                        style,
                        difficulty,
                    });
                }
                "cControlContainerBlueprint::cInteriorVisibilityObject" => {
                    if text("TransformName").is_empty() {
                        continue;
                    }
                    result.visibility.push(VisibilityObject {
                        control: control.to_owned(),
                        node: text("TransformName"),
                        lower: element.find_f32("LowerVisibilityThreshold").unwrap_or(0.0),
                        upper: element.find_f32("UpperVisibilityThreshold").unwrap_or(0.0),
                        by_target: element.find_text("ThresholdType") == Some("Target"),
                        difficulty,
                    });
                }
                class => {
                    if class == "cControlContainerBlueprint::cInteriorMultiRefLever" {
                        for reference in element.objects("ControlReference") {
                            result.references.push(ControlReference {
                                control: control.to_owned(),
                                reference: reference
                                    .find_text("ReferenceName")
                                    .unwrap_or_default()
                                    .to_owned(),
                                minimum: reference.find_f32("MinimumValue").unwrap_or(0.0),
                                maximum: reference.find_f32("MaximumValue").unwrap_or(1.0),
                                output_at_min: reference.find_f32("OutputAtMin").unwrap_or(0.0),
                                output_at_max: reference.find_f32("OutputAtMax").unwrap_or(1.0),
                            });
                        }
                    }
                    // Levers, buttons and the geometry outputs all carry a cab animation.
                    let path = text("AnimationName");
                    if class.starts_with("cControlContainerBlueprint::cInterior")
                        && !path.is_empty()
                    {
                        result.cab.push(CabAnimation {
                            control: control.to_owned(),
                            path,
                            difficulty,
                        });
                    }
                }
            }
        }
    }
    result
}
