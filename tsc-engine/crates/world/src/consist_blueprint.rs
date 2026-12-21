//! Ready-made trains: `PreLoad/*.bin` in a pack (formats: `bin-blueprint.md`).

use crate::view::read;
use crate::{BlueprintId, Error, LocalisedText};

/// A train a player can pick, or a piece of one.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ConsistBlueprint {
    /// What a menu shows. Empty for a fragment.
    pub name: String,
    /// The loco group the train is listed under (`LocoName`), e.g. a class. Empty for a fragment.
    pub loco_name: String,
    /// Fragments have their own name instead; this is that.
    pub fragment_name: String,
    /// `Electric`, `Diesel`, `Steam`; empty for a fragment.
    pub engine_type: String,
    /// Index into the vehicles once fragments are expanded.
    pub driving_engine: usize,
    /// Front to back. A fragment is itself an entry's blueprint.
    pub entries: Vec<ConsistEntry>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConsistEntry {
    /// A vehicle's blueprint, or a fragment's.
    pub blueprint: BlueprintId,
    /// The vehicle (or the whole fragment) faces backwards.
    pub flipped: bool,
}

impl ConsistBlueprint {
    /// Reads a `cConsistBlueprint` or a `cConsistFragmentBlueprint`.
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let consist = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            if !matches!(
                consist.class(),
                "cConsistBlueprint" | "cConsistFragmentBlueprint"
            ) {
                return Err(Error::WrongRoot(consist.class().to_owned()));
            }
            Ok(Self {
                name: LocalisedText::read(consist, "DisplayName").any().to_owned(),
                loco_name: LocalisedText::read(consist, "LocoName").any().to_owned(),
                fragment_name: consist.find_text("Name").unwrap_or_default().to_owned(),
                engine_type: consist
                    .find_text("EngineType")
                    .unwrap_or_default()
                    .to_owned(),
                driving_engine: consist.find_i32("DrivingEngineIndex").unwrap_or(0).max(0) as usize,
                entries: consist
                    .objects("ConsistEntry")
                    .filter_map(|entry| {
                        Some(ConsistEntry {
                            blueprint: BlueprintId::find(entry, "BlueprintName")?,
                            flipped: entry.find_text("Flipped") == Some("eTrue"),
                        })
                    })
                    .collect(),
            })
        })
    }
}
