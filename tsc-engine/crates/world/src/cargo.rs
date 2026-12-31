//! Freight and fuel: what vehicles hold, and the places that load and unload it.
//!
//! Spec: `scenarios.md`, "Freight and fuel".

use crate::Error;
use crate::view::{View, read};

/// What is taken on or put off at a transfer point (`CargoType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cargo {
    Container,
    Bulk,
    Coal,
    Diesel,
    Water,
}

impl Cargo {
    /// From the name a transfer point has for it, or a vehicle's hold.
    fn of_name(name: &str) -> Option<Self> {
        Some(match name {
            "FreightContainer" => Self::Container,
            "FreightBulk" | "BulkFreight" => Self::Bulk,
            "FreightFuelCoal" | "CoalFuel" => Self::Coal,
            "FreightFuelDiesel" | "DieselFuel" => Self::Diesel,
            "FreightFuelWater" | "WaterFuel" => Self::Water,
            _ => return None,
        })
    }
}

/// Room for one kind of cargo on a vehicle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hold {
    pub cargo: Cargo,
    /// Tonnes when full.
    pub capacity: f32,
}

impl Hold {
    /// The holds of the vehicle in this blueprint file, as the file lists them. Empty for one
    /// that carries nothing, or passengers.
    pub fn read_all(bytes: &[u8]) -> Result<Vec<Self>, Error> {
        read(bytes, |root| {
            let vehicle = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            let component = vehicle.find("CargoComponent");
            let defs = component.map(|component| component.objects("CargoDef"));
            Ok(defs.into_iter().flatten().filter_map(hold).collect())
        })
    }
}

fn hold(def: View) -> Option<Hold> {
    if let Some(mass) = def.find_f32("MassInKg") {
        return Some(Hold {
            cargo: Cargo::Container,
            capacity: mass / 1000.0,
        });
    }
    Some(Hold {
        cargo: Cargo::of_name(def.find_text("BulkFreightType")?)?,
        capacity: def.find_f32("Capacity")?,
    })
}

/// A place that loads or unloads vehicles under it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransferPoint {
    pub cargo: Cargo,
    /// Tonnes a second.
    pub rate: f32,
    pub loads: bool,
    pub unloads: bool,
}

/// Tonnes that count as nothing.
const CRUMBS: f32 = 0.001;

impl Hold {
    /// Whether nothing more goes in with `level` tonnes in it.
    pub fn is_full(&self, level: f32) -> bool {
        level >= self.capacity - CRUMBS
    }
}

impl TransferPoint {
    /// Reads it from its blueprint. `None` if it says nothing known.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let point = read(bytes, |root| {
            let object = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            let component = object.object("TransferPointComponent")?;
            let direction = component.find_text("TransferDirection").unwrap_or_default();
            Ok(
                Cargo::of_name(component.text("CargoType")?).map(|cargo| Self {
                    cargo,
                    rate: component.find_f32("TransferRate").unwrap_or_default(),
                    loads: direction != "TransferUnloadOnly",
                    unloads: direction != "TransferLoadOnly",
                }),
            )
        });
        point.ok().flatten()
    }

    /// Whether it can fill (or with `loading` false, empty) a hold with `level` tonnes in it.
    pub fn serves(&self, hold: &Hold, level: f32, loading: bool) -> bool {
        self.cargo == hold.cargo
            && if loading {
                self.loads && !hold.is_full(level)
            } else {
                self.unloads && level > CRUMBS
            }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blueprint(class: &str, parts: &str) -> String {
        format!(
            r#"<cBlueprintLoader xmlns:d="http://www.kuju.com/TnT/2003/Delta"><Blueprint>
            <{class}>{parts}</{class}></Blueprint></cBlueprintLoader>"#
        )
    }

    fn transfer(cargo: &str, direction: &str) -> Option<TransferPoint> {
        let parts = format!(
            r#"<TransferPointComponent><cTransferPointComponentBlueprint>
            <CargoType d:type="cDeltaString">{cargo}</CargoType>
            <TransferRate d:type="sFloat32">4</TransferRate>
            <TransferDirection d:type="cDeltaString">{direction}</TransferDirection>
            </cTransferPointComponentBlueprint></TransferPointComponent>"#
        );
        TransferPoint::read(blueprint("cTransferPointBlueprint", &parts).as_bytes())
    }

    #[test]
    fn reads_what_a_transfer_point_is_for() {
        let point = transfer("FreightFuelDiesel", "TransferLoadOnly").unwrap();
        assert_eq!((point.cargo, point.rate), (Cargo::Diesel, 4.0));
        assert!(point.loads && !point.unloads);
        assert_eq!(transfer("Passengers", "TransferLoadOnly"), None);
        assert_eq!(TransferPoint::read(b""), None);
    }

    #[test]
    fn reads_the_holds_of_a_vehicle() {
        let parts = r#"<CargoComponent><cCargoComponentBlueprint><CargoDef>
            <cBulkCargoDef><Capacity d:type="sFloat32">52.5</Capacity>
            <BulkFreightType d:type="cDeltaString">BulkFreight</BulkFreightType></cBulkCargoDef>
            <cContainerCargoDef><MassInKg d:type="sFloat32">12000</MassInKg></cContainerCargoDef>
            <cCargoDef/></CargoDef></cCargoComponentBlueprint></CargoComponent>"#;
        let holds = Hold::read_all(blueprint("cWagonBlueprint", parts).as_bytes()).unwrap();
        let holds: Vec<_> = holds.iter().map(|h| (h.cargo, h.capacity)).collect();
        assert_eq!(holds, [(Cargo::Bulk, 52.5), (Cargo::Container, 12.0)]);
        let empty = blueprint("cWagonBlueprint", "");
        assert_eq!(Hold::read_all(empty.as_bytes()).unwrap(), []);
        assert!(Hold::read_all(b"<cBlueprintLoader/>").is_err());
    }

    #[test]
    fn a_full_hold_takes_no_more() {
        let hold = Hold {
            cargo: Cargo::Bulk,
            capacity: 50.0,
        };
        let both = transfer("FreightBulk", "TransferLoadAndUnload").unwrap();
        assert!(both.serves(&hold, 20.0, true) && both.serves(&hold, 20.0, false));
        assert!(!both.serves(&hold, 50.0, true) && !both.serves(&hold, 0.0, false));
        let coal = transfer("FreightFuelCoal", "TransferLoadAndUnload").unwrap();
        assert!(!coal.serves(&hold, 20.0, true));
        let loads = transfer("FreightBulk", "TransferLoadOnly").unwrap();
        assert!(!loads.serves(&hold, 20.0, false));
    }
}
