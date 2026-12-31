//! Flat stretches of water, which have no model: only a size, a colour and how deep one can look
//! (`cWaterComponent` and `cWaterBlueprint`; spec: `tsc-spec/specs/water.md`).

use crate::Error;
use crate::view::{View, read};
use crate::weather::is_true;

/// What a placed stretch of water has of its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Water {
    /// Metres along its X and Z, with its place in the middle.
    pub size: [f32; 2],
    pub look: WaterLook,
}

/// What is seen below the surface.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WaterLook {
    pub colour: [f32; 3],
    /// How deep it has to be, in metres, for only its colour to be seen. With 0 it always is.
    pub murk_depth: f32,
}

impl WaterLook {
    fn read(view: View) -> Self {
        let colour = view.find("Colour").map(|colour| {
            let colour = colour.direct_objects().next().unwrap_or(colour);
            ["Red", "Green", "Blue"].map(|part| colour.find_f32(part).unwrap_or_default())
        });
        Self {
            colour: colour.unwrap_or_default(),
            murk_depth: view.find_f32("MurkDepth").unwrap_or_default(),
        }
    }
}

/// The water that an object is, by its components. `None` inside if it was saved without a size:
/// it is then as its blueprint has it.
pub(crate) fn saved_water(view: View) -> Option<Option<Water>> {
    let mut parts = view.objects("Component");
    let water = parts.find(|part| part.class() == "cWaterComponent")?;
    // The game marks a size that was never set with the largest number there is.
    let side = |name| water.find_f32(name).filter(|&side| side < f32::MAX);
    let size = side("Width").zip(side("Length"));
    Some(size.map(|(width, length)| Water {
        size: [width, length],
        look: WaterLook::read(water),
    }))
}

/// The blueprint of a stretch of water.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaterBlueprint {
    /// Whether it mirrors what is around it.
    pub reflects: bool,
    pub look: WaterLook,
}

impl WaterBlueprint {
    /// The size of water that was saved without one.
    const SIZE: [f32; 2] = [10.0; 2];

    /// Reads a blueprint file. `None` if it is of something else.
    pub fn read(bytes: &[u8]) -> Result<Option<Self>, Error> {
        read(bytes, |root| {
            let object = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            let mut parts = object.direct_objects().flat_map(View::direct_objects);
            let water = parts.find(|part| part.class() == "cWaterComponentBlueprint");
            Ok(water.map(|water| Self {
                reflects: is_true(water, "Reflections"),
                look: WaterLook::read(water),
            }))
        })
    }

    /// The water that is placed, from what was saved of it.
    pub fn placed(&self, saved: Option<Water>) -> Water {
        saved.unwrap_or(Water {
            size: Self::SIZE,
            look: self.look,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOK: &str = r#"<Colour><cHcColour><Red d:type="sFloat32">0</Red>
        <Green d:type="sFloat32">0.25</Green><Blue d:type="sFloat32">0.5</Blue>
        <Alpha d:type="sFloat32">1</Alpha></cHcColour></Colour>
        <MurkDepth d:type="sFloat32">10</MurkDepth>"#;
    const READ: WaterLook = WaterLook {
        colour: [0.0, 0.25, 0.5],
        murk_depth: 10.0,
    };

    fn saved(width: f32) -> Option<Option<Water>> {
        let water = format!(
            r#"<cWaterComponent><Width d:type="sFloat32">{width}</Width>
            <Length d:type="sFloat32">617</Length>{LOOK}</cWaterComponent>"#
        );
        let xml = crate::testing::records(&crate::testing::entity(&water));
        let entities = crate::view::read_records(xml.as_bytes(), crate::Entity::read).unwrap();
        entities[0].water
    }

    #[test]
    fn placed_water_has_its_own_size_and_look() {
        let water = Water {
            size: [1000.0, 617.0],
            look: READ,
        };
        assert_eq!(saved(1000.0), Some(Some(water)));
        assert_eq!(saved(f32::MAX), Some(None));
    }

    #[test]
    fn water_without_a_size_is_as_its_blueprint_has_it() {
        let text = format!(
            r#"<cBlueprintLoader xmlns:d="http://www.kuju.com/TnT/2003/Delta" d:version="1.0"><Blueprint>
            <cWaterBlueprint><WaterComponent><cWaterComponentBlueprint>
            <Reflections d:type="cDeltaString">eTrue</Reflections>{LOOK}
            </cWaterComponentBlueprint></WaterComponent></cWaterBlueprint></Blueprint></cBlueprintLoader>"#
        );
        let blueprint = WaterBlueprint::read(text.as_bytes()).unwrap().unwrap();
        assert!(blueprint.reflects);
        let water = Water {
            size: [10.0, 10.0],
            look: READ,
        };
        assert_eq!(blueprint.placed(None), water);
    }
}
