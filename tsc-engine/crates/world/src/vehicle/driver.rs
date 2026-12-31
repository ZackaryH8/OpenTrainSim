//! Reading a vehicle's script and its cab controls: levers, notches and settings.

use super::*;
use crate::LocalisedText;
use controls::Notch;

/// The script a blueprint names, if any.
pub(super) fn read_script(blueprint: View) -> Option<String> {
    blueprint
        .find("ScriptComponent")
        .and_then(|component| component.find_text("Name"))
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

/// The HUD layouts in a `ControlContainerComponent`.
pub(super) fn read_hud(container: View) -> HudFiles {
    let text = |field| container.find_text(field).unwrap_or_default().to_owned();
    HudFiles {
        full: text("HUDControlsPath"),
        minimal: text("MinimalHUDControlsPath"),
        picture: text("HUDControlsTexturePath"),
        controls: container
            .objects("ControlValues")
            .filter_map(|value| {
                let id = u32::try_from(value.find_i32("HUDControlID")?).ok()?;
                let name = value.find_text("ControlName")?.to_owned();
                (id >= 500).then_some((id, name))
            })
            .collect(),
    }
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
            setting.shown = read_shown_notches(value, crate::game_language());
            Some(setting)
        })
        .collect()
}

/// The names the HUD shows for a control's notches (spec: dlg.md, "Lever readouts"): those of
/// its first irregular notched lever, if that rests in notches and displays their names, and
/// there is no evenly notched lever. An extended notch is called by its localised name, a
/// plain one by its identifier. Only the extended ones have a colour.
pub(super) fn read_shown_notches(value: View, language: &str) -> Vec<Notch> {
    let of = |class| {
        value
            .objects("InterfaceElements")
            .find(move |element| element.class() == class)
    };
    if of("cControlContainerBlueprint::cInteriorNotchedLever").is_some() {
        return Vec::new();
    }
    let Some(lever) = of("cControlContainerBlueprint::cInteriorIrregularNotchedLever") else {
        return Vec::new();
    };
    let is_true = |field| lever.find_text(field) == Some("eTrue");
    if !(is_true("RestInNotchedPosition") && is_true("DisplayNotchName")) {
        return Vec::new();
    }
    lever
        .objects("Notch")
        .filter_map(|notch| {
            let mut colour = [0.0; 4];
            let name = if notch.class().ends_with("::cExtendedNotchData") {
                if let Some(of) = notch.find("Colour") {
                    colour = ["Red", "Green", "Blue", "Alpha"]
                        .map(|part| of.find_f32(part).unwrap_or(0.0));
                }
                let text = LocalisedText::read(notch, "LocalisedNotchName");
                text.in_language(language)
                    .unwrap_or_else(|| text.any())
                    .to_owned()
            } else {
                notch.find_text("Identifier")?.to_owned()
            };
            Some(Notch {
                name,
                value: notch.find_f32("Value")?,
                colour,
            })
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
        button: element.class() == "cControlContainerBlueprint::cInteriorPushButton",
        auto_release: is_true("AutoRelease"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names read for a control with these interface elements.
    fn shown(elements: &str) -> Vec<Notch> {
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<Root xmlns:d="http://www.kuju.com/TnT/2003/Delta" d:version="1.0">
<InterfaceElements>{elements}</InterfaceElements></Root>"#
        );
        let names = crate::view::read(xml.as_bytes(), |root| {
            Ok(read_shown_notches(root.expect("Root")?, "German"))
        });
        names.unwrap()
    }

    fn lever(rest: &str, display: &str) -> String {
        format!(
            r#"<cControlContainerBlueprint-cInteriorIrregularNotchedLever d:id="1">
<RestInNotchedPosition d:type="cDeltaString">{rest}</RestInNotchedPosition>
<DisplayNotchName d:type="cDeltaString">{display}</DisplayNotchName>
<Notch>
<cControlContainerBlueprint-cInteriorIrregularNotchedLever-cExtendedNotchData d:id="2">
<Identifier d:type="cDeltaString">ident</Identifier><Value d:type="sFloat32">0</Value>
<LocalisedNotchName><Localisation-cUserLocalisedString>
<English d:type="cDeltaString">Off</English><German d:type="cDeltaString">Aus</German>
</Localisation-cUserLocalisedString></LocalisedNotchName>
<Colour><cHcColour><Red d:type="sFloat32">0.5</Red><Green d:type="sFloat32">0.25</Green>
<Blue d:type="sFloat32">0</Blue><Alpha d:type="sFloat32">1</Alpha></cHcColour></Colour>
</cControlContainerBlueprint-cInteriorIrregularNotchedLever-cExtendedNotchData>
<cControlContainerBlueprint-cInteriorIrregularNotchedLever-cNotchData d:id="3">
<Identifier d:type="cDeltaString">7</Identifier><Value d:type="sFloat32">1</Value>
</cControlContainerBlueprint-cInteriorIrregularNotchedLever-cNotchData>
</Notch></cControlContainerBlueprint-cInteriorIrregularNotchedLever>"#
        )
    }

    #[test]
    fn notch_names_show_only_where_the_blueprint_says_so() {
        let read = shown(&lever("eTrue", "eTrue"));
        let seen: Vec<_> = read.iter().map(|n| (n.name.as_str(), n.colour)).collect();
        assert_eq!(seen, [("Aus", [0.5, 0.25, 0.0, 1.0]), ("7", [0.0; 4])]);
        assert!(shown(&lever("eFalse", "eTrue")).is_empty());
        assert!(shown(&lever("eTrue", "eFalse")).is_empty());
        let even = r#"<cControlContainerBlueprint-cInteriorNotchedLever d:id="4"/>"#;
        assert!(shown(&format!("{}{even}", lever("eTrue", "eTrue"))).is_empty());
    }
}
