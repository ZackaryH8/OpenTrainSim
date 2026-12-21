//! The parts of a cab that the mouse can work (spec: `cab-input.md`).

use controls::Difficulty;

use crate::LocalisedText;
use crate::view::View;

/// What the mouse does to an element (`cInternalInteriorGeometryInput::eMovementType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Movement {
    /// Dragged: moving right raises the value.
    LeftRight,
    /// Dragged: moving left raises the value.
    RightLeft,
    /// Dragged: moving up raises the value.
    UpDown,
    /// Dragged: moving down raises the value.
    DownUp,
    /// A click toggles the control.
    PushButton,
    /// At the maximum while held, back to the minimum when let go.
    PushAndHold,
}

impl Movement {
    fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "MoveLeftRight" => Self::LeftRight,
            "MoveRightLeft" => Self::RightLeft,
            "MoveUpDown" => Self::UpDown,
            "MoveDownUp" => Self::DownUp,
            "PushButton" => Self::PushButton,
            "PushAndHoldButton" => Self::PushAndHold,
            _ => return None,
        })
    }
}

/// One element of the cab model that takes input.
#[derive(Debug, Clone, PartialEq)]
pub struct CabElement {
    pub control: String,
    /// The node of the cab model that is pointed at (`PickTransformName`). Never empty.
    pub node: String,
    pub movement: Movement,
    /// The most a drag moves the control, in shares of its range a second
    /// (`AnalogInputSensitivity`).
    pub drag_speed: f32,
    pub difficulty: Difficulty,
    /// The control's name for the tooltip; empty for none. Never its `ControlName`.
    pub hover: String,
}

/// The input elements of a `ControlContainerComponent`, in file order.
pub(crate) fn read_elements(container: View) -> Vec<CabElement> {
    let mut elements = Vec::new();
    for value in container.objects("ControlValues") {
        let Some(control) = value.find_text("ControlName") else {
            continue;
        };
        let localised = LocalisedText::read(value, "LocalisedControlName");
        let hover = [
            Some(localised.any()),
            value.find_text("BriefDescription"),
            value.find_text("DetailedDescription"),
        ]
        .into_iter()
        .flatten()
        .find(|text| !text.is_empty())
        .unwrap_or_default();
        for element in value.objects("InterfaceElements") {
            if !matches!(
                element.class().strip_prefix("cControlContainerBlueprint::"),
                Some(
                    "cInteriorLever"
                        | "cInteriorNotchedLever"
                        | "cInteriorIrregularNotchedLever"
                        | "cInteriorPushButton"
                        | "cInteriorDuoSwitch"
                        | "cInteriorTriSwitch"
                        | "cInteriorMultiRefLever"
                )
            ) {
                continue;
            }
            let node = element.find_text("PickTransformName").unwrap_or_default();
            let Some(movement) = element.find_text("MovementType").and_then(Movement::parse) else {
                continue;
            };
            if node.is_empty() {
                continue;
            }
            elements.push(CabElement {
                control: control.to_owned(),
                node: node.to_owned(),
                movement,
                drag_speed: element.find_f32("AnalogInputSensitivity").unwrap_or(0.0),
                difficulty: element
                    .find_text("DifficultyType")
                    .and_then(Difficulty::parse)
                    .unwrap_or_default(),
                hover: hover.to_owned(),
            });
        }
    }
    elements
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::read;

    #[test]
    fn reads_the_input_elements() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<Root d:version="1.0" xmlns:d="http://www.kuju.com/TnT/2003/Delta">
 <ControlValues>
  <cControlContainerBlueprint-cControlValue>
   <ControlName d:type="cDeltaString">Horn</ControlName>
   <BriefDescription d:type="cDeltaString"></BriefDescription>
   <DetailedDescription d:type="cDeltaString">Sound the horn</DetailedDescription>
   <InterfaceElements>
    <cControlContainerBlueprint-cInteriorGeometryOutput/>
    <cControlContainerBlueprint-cInteriorPushButton>
     <DifficultyType d:type="cDeltaString">Intermediate</DifficultyType>
     <PickTransformName d:type="cDeltaString">horn</PickTransformName>
     <MovementType d:type="cDeltaString">PushAndHoldButton</MovementType>
     <AnalogInputSensitivity d:type="sFloat32">2</AnalogInputSensitivity>
    </cControlContainerBlueprint-cInteriorPushButton>
    <cControlContainerBlueprint-cInteriorLever>
     <PickTransformName d:type="cDeltaString"></PickTransformName>
     <MovementType d:type="cDeltaString">MoveUpDown</MovementType>
    </cControlContainerBlueprint-cInteriorLever>
   </InterfaceElements>
  </cControlContainerBlueprint-cControlValue>
 </ControlValues>
</Root>"#;
        let elements = read(xml.as_bytes(), |root| Ok(read_elements(root))).unwrap();
        assert_eq!(
            elements,
            [CabElement {
                control: "Horn".to_owned(),
                node: "horn".to_owned(),
                movement: Movement::PushAndHold,
                drag_speed: 2.0,
                difficulty: Difficulty::Intermediate,
                hover: "Sound the horn".to_owned(),
            }]
        );
    }
}
