//! What a menu shows of a vehicle, read from the same blueprint the physics uses.

use super::*;
use crate::LocalisedText;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct VehicleCard {
    pub name: String,
    /// The loco group (`EngineName`), such as a class. May be empty.
    pub group: String,
    /// `Electric`, `Diesel`, `Steam`; `None` for a wagon or a tender.
    pub engine_type: Option<String>,
    /// Tonnes.
    pub mass: f32,
    /// Metres between its couplers.
    pub length: f32,
    /// The files of the couplings at the front and at the back.
    pub couplings: [Option<BlueprintId>; 2],
}

impl VehicleCard {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let vehicle = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            let body = vehicle.object("RailVehicleComponent")?;
            let shown = vehicle
                .find("BrowseInformation")
                .map(|browse| LocalisedText::read(browse, "DisplayName"));
            let name = shown.as_ref().map_or("", |name| name.any().trim());
            let pivot = |field| body.find_f32(field).unwrap_or(0.0);
            Ok(Self {
                name: if name.is_empty() {
                    vehicle.find_text("Name").unwrap_or_default().to_owned()
                } else {
                    name.to_owned()
                },
                group: body.find_text("EngineName").unwrap_or_default().to_owned(),
                engine_type: (vehicle.class() == "cEngineBlueprint").then(|| {
                    let kind = body.find_text("EngineType");
                    kind.unwrap_or_default().to_owned()
                }),
                mass: body.f32("Mass")?,
                length: (pivot("FrontPivotX") - pivot("BackPivotX")).abs(),
                couplings: ["FrontCouplingBlueprintID", "RearCouplingBlueprintID"]
                    .map(|field| BlueprintId::find(body, field)),
            })
        })
    }
}
