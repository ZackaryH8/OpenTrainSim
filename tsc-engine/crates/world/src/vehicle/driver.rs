//! Reading a vehicle's script and its cab controls: levers, notches and settings.

use super::*;

/// The script a blueprint names, if any.
pub(super) fn read_script(blueprint: View) -> Option<String> {
    blueprint
        .find("ScriptComponent")
        .and_then(|component| component.find_text("Name"))
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

/// The controls in a `ControlContainerComponent`.
pub(super) fn read_controls(container: View) -> Vec<Setting> {
    container
        .objects("ControlValues")
        .filter_map(|value| {
            let mut setting = Setting::new(
                value.find_text("ControlName")?,
                value.find_f32("MinimumValue")?,
                value.find_f32("MaximumValue")?,
                value.find_f32("DefaultValue").unwrap_or(0.0),
            );
            setting.apply_to_consist = value.find_text("ApplyToConsist") == Some("eTrue");
            let mut linking = value.objects("InterfaceElements").filter(|element| {
                element.class() == "cControlContainerBlueprint::cInteriorMultiRefLever"
            });
            let links = |element: View| -> Vec<Link> {
                element
                    .objects("ControlReference")
                    .filter_map(read_link)
                    .collect()
            };
            setting.links = linking.next().map(links).unwrap_or_default();
            setting.lending = setting.links.len();
            setting.links.extend(linking.flat_map(links));
            setting.levers = value
                .objects("InterfaceElements")
                .filter_map(read_lever)
                .collect();
            // The engine takes the first irregular notched element of the control, whatever its
            // difficulty (IDA: the notch finder at 0x180c42b00).
            setting.identifiers = value
                .objects("InterfaceElements")
                .find(|element| {
                    element.class() == "cControlContainerBlueprint::cInteriorIrregularNotchedLever"
                })
                .map(|element| {
                    element
                        .objects("Notch")
                        .filter_map(|notch| {
                            Some((
                                notch.find_text("Identifier")?.to_owned(),
                                notch.find_f32("Value")?,
                            ))
                        })
                        .collect()
                })
                .unwrap_or_default();
            Some(setting)
        })
        .collect()
}

/// A control that a multi-reference lever drives.
fn read_link(reference: View) -> Option<Link> {
    Some(Link {
        control: reference
            .find_text("ReferenceName")
            .filter(|name| !name.is_empty())?
            .to_owned(),
        minimum: reference.find_f32("MinimumValue").unwrap_or(0.0),
        maximum: reference.find_f32("MaximumValue").unwrap_or(1.0),
        output_at_min: reference.find_f32("OutputAtMin").unwrap_or(0.0),
        output_at_max: reference.find_f32("OutputAtMax").unwrap_or(1.0),
        disable_input: reference.flag("DisableInput"),
    })
}

/// A lever, button or dial a player can move. Gauges and slave outputs are not levers.
pub(super) fn read_lever(element: View) -> Option<Lever> {
    let is_true = |field| element.find_text(field) == Some("eTrue");
    let notches = match element.class() {
        "cControlContainerBlueprint::cInteriorLever"
        | "cControlContainerBlueprint::cInteriorPushButton"
        | "cControlContainerBlueprint::cInteriorDuoSwitch"
        | "cControlContainerBlueprint::cInteriorTriSwitch"
        | "cControlContainerBlueprint::cInteriorMultiRefLever" => Notches::None,
        "cControlContainerBlueprint::cInteriorNotchedLever" => {
            Notches::Even(element.find_f32("NumberOfNotches").unwrap_or(0.0).max(0.0) as u32)
        }
        "cControlContainerBlueprint::cInteriorIrregularNotchedLever" => Notches::Listed(
            element
                .objects("Notch")
                .filter_map(|notch| notch.find_f32("Value"))
                .collect(),
        ),
        _ => return None,
    };
    Some(Lever {
        difficulty: element
            .find_text("DifficultyType")
            .and_then(Difficulty::parse)?,
        speed: element.find_f32("DigitalInputSensitivity").unwrap_or(0.0),
        notches,
        rest_in_notch: is_true("RestInNotchedPosition"),
        auto_release: is_true("AutoRelease"),
    })
}
