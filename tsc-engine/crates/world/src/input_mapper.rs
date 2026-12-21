//! Which key does what in a vehicle (spec: `bin-blueprint.md`, input mapper files).

use crate::Error;
use crate::view::{View, read};

/// What a key does to a control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Move the control towards its maximum while the key is held.
    IncreaseStart,
    IncreaseStop,
    /// Move the control towards its minimum while the key is held.
    DecreaseStart,
    DecreaseStop,
    /// Flip an on/off control.
    Toggle,
}

/// The modifier keys an entry needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    pub shift: bool,
    pub control: bool,
}

/// One line of a mapper: a key press or release, and the action it sends to a control.
#[derive(Debug, Clone, PartialEq)]
pub struct MapEntry {
    /// The key as the file writes it, such as `Key_A` or `Key_Period`.
    pub button: String,
    pub modifiers: Modifiers,
    /// Whether the entry fires when the key goes down (else when it comes up).
    pub on_press: bool,
    pub action: Action,
    /// The control it acts on. A vehicle without such a control ignores the entry.
    pub control: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct InputMapper {
    pub name: String,
    pub entries: Vec<MapEntry>,
}

impl InputMapper {
    /// Reads a mapper file. Entries for other devices than the keyboard, with an axis, or with a
    /// state other than 0 (no stock file has one) are left out, as are actions that are not
    /// about a control (`DoEvent` ...).
    // ASSUMPTION(Q27): every entry for a key fires, each on its own control; one for a control the
    // vehicle lacks does nothing.
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let mapper = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            let entries = mapper.objects("Map").filter_map(read_entry).collect();
            Ok(Self {
                name: mapper
                    .find_text("RemapperName")
                    .unwrap_or_default()
                    .to_owned(),
                entries,
            })
        })
    }
}

fn read_entry(entry: View) -> Option<MapEntry> {
    if entry.find_text("Device")? != "Keyboard"
        || entry.find_text("Axis").is_some_and(|axis| axis != "NoAxis")
        || entry.find_i32("State").is_some_and(|state| state != 0)
    {
        return None;
    }
    let action = match entry.find_text("Name")? {
        "IncreaseControlStart" => Action::IncreaseStart,
        "IncreaseControlStop" => Action::IncreaseStop,
        "DecreaseControlStart" => Action::DecreaseStart,
        "DecreaseControlStop" => Action::DecreaseStop,
        "ToggleControl" => Action::Toggle,
        _ => return None,
    };
    let modifiers = match entry.find_text("ShiftButton")? {
        "NoShift" => Modifiers::default(),
        "Shift" => Modifiers {
            shift: true,
            control: false,
        },
        "Control" => Modifiers {
            shift: false,
            control: true,
        },
        "Shift_Control" => Modifiers {
            shift: true,
            control: true,
        },
        _ => return None,
    };
    Some(MapEntry {
        button: entry.find_text("Button")?.to_owned(),
        modifiers,
        on_press: entry.find_text("ButtonState")? == "ButtonDown",
        action,
        control: entry.find_text("Parameter")?.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(
        button: &str,
        shift: &str,
        state: &str,
        name: &str,
        control: &str,
        device: &str,
    ) -> String {
        format!(
            r#"<iInputMapper-cInputMapEntry><State d:type="sInt32">0</State>
            <Device d:type="cDeltaString">{device}</Device>
            <ButtonState d:type="cDeltaString">{state}</ButtonState>
            <Button d:type="cDeltaString">{button}</Button>
            <ShiftButton d:type="cDeltaString">{shift}</ShiftButton>
            <Axis d:type="cDeltaString">NoAxis</Axis>
            <Name d:type="cDeltaString">{name}</Name>
            <Parameter d:type="cDeltaString">{control}</Parameter>
            <NewState d:type="sInt32">0</NewState></iInputMapper-cInputMapEntry>"#
        )
    }

    #[test]
    fn reads_the_entries() {
        let xml = format!(
            r#"<cBlueprintLoader xmlns:d="http://www.kuju.com/TnT/2003/Delta"><Blueprint>
            <cInputMapperBlueprint><RemapperName d:type="cDeltaString">Cl</RemapperName><Map>{}{}{}{}</Map>
            </cInputMapperBlueprint></Blueprint></cBlueprintLoader>"#,
            entry(
                "Key_A",
                "NoShift",
                "ButtonDown",
                "IncreaseControlStart",
                "Regulator",
                "Keyboard"
            ),
            entry(
                "Key_A",
                "NoShift",
                "ButtonUp",
                "IncreaseControlStop",
                "Regulator",
                "Keyboard"
            ),
            entry(
                "Key_D",
                "Shift",
                "ButtonDown",
                "ToggleControl",
                "BrakeHold",
                "Keyboard"
            ),
            entry(
                "Key_A",
                "NoShift",
                "ButtonDown",
                "IncreaseControlStart",
                "Regulator",
                "Joystick"
            ),
        );
        let mapper = InputMapper::read(xml.as_bytes()).unwrap();
        assert_eq!(mapper.name, "Cl");
        assert_eq!(mapper.entries.len(), 3);
        assert_eq!(mapper.entries[0].action, Action::IncreaseStart);
        assert!(mapper.entries[0].on_press && !mapper.entries[1].on_press);
        assert_eq!(mapper.entries[2].control, "BrakeHold");
        assert!(mapper.entries[2].modifiers.shift && !mapper.entries[2].modifiers.control);
    }
}
