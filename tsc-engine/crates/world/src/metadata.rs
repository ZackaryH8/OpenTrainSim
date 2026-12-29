//! What a pack says about its loco groups, for the menu's names and filters:
//! `cMetadataBlueprint` files in `PreLoad`. Spec: `tsc-spec/specs/menus.md`.

use crate::view::{View, read};
use crate::{BlueprintId, Error, LocalisedText};

/// The `BrowseFiltering` booleans with the bit the game gives each.
const FILTERS: [(&str, u32); 9] = [
    ("Africa", 0x1),
    ("Asia", 0x2),
    ("Australia", 0x4),
    ("Europe", 0x8),
    ("NorthAmerica", 0x10),
    ("SouthAmerica", 0x20),
    ("Historic", 0x400),
    ("Heritage", 0x800),
    ("Modern", 0x1000),
];
/// The three era bits.
const ERAS: u32 = 0x1C00;

/// One entry of a metadata blueprint.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupMetadata {
    /// The blueprints the entry is about: consists and vehicles.
    pub blueprints: Vec<BlueprintId>,
    /// What the menu calls its group; empty to keep the train's own.
    pub group: String,
    /// Continent and era bits. An entry with no era has all three.
    pub filters: u32,
}

/// Reads the entries of a `cMetadataBlueprint`.
pub fn read_group_metadata(bytes: &[u8]) -> Result<Vec<GroupMetadata>, Error> {
    read(bytes, |root| {
        let blueprint = root.expect("cBlueprintLoader")?.object("Blueprint")?;
        if blueprint.class() != "cMetadataBlueprint" {
            return Err(Error::WrongRoot(blueprint.class().to_owned()));
        }
        Ok(blueprint.objects("MetaData").filter_map(entry).collect())
    })
}

fn entry(entry: View) -> Option<GroupMetadata> {
    let flags = entry.find("BrowseFiltering");
    let mut filters = FILTERS
        .iter()
        .filter(|(name, _)| flags.and_then(|f| f.find_text(name)) == Some("eTrue"))
        .fold(0, |all, (_, bit)| all | bit);
    if filters & ERAS == 0 {
        filters |= ERAS;
    }
    let blueprints: Vec<_> = entry
        .objects("BlueprintID")
        .filter_map(BlueprintId::read)
        .collect();
    (!blueprints.is_empty()).then(|| GroupMetadata {
        blueprints,
        group: LocalisedText::read(entry, "GroupDisplayName")
            .any()
            .to_owned(),
        filters,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blueprint(flags: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<cBlueprintLoader xmlns:d="http://www.kuju.com/TnT/2003/Delta" d:version="1.0">
<Blueprint><cMetadataBlueprint><MetaData>
<cMetadataBlueprint-cBlueprintGroupMetaDataEntry d:id="1">
<BrowseFiltering><cBrowseFiltering>{flags}</cBrowseFiltering></BrowseFiltering>
<GroupDisplayName><Localisation-cUserLocalisedString>
<English d:type="cDeltaString">Class 1</English>
</Localisation-cUserLocalisedString></GroupDisplayName>
<BlueprintID><iBlueprintLibrary-cAbsoluteBlueprintID d:id="2">
<BlueprintSetID><iBlueprintLibrary-cBlueprintSetID>
<Provider d:type="cDeltaString">A</Provider><Product d:type="cDeltaString">B</Product>
</iBlueprintLibrary-cBlueprintSetID></BlueprintSetID>
<BlueprintID d:type="cDeltaString">RailVehicles\x.xml</BlueprintID>
</iBlueprintLibrary-cAbsoluteBlueprintID>
<iBlueprintLibrary-cAbsoluteBlueprintID d:id="3">
<BlueprintSetID><iBlueprintLibrary-cBlueprintSetID>
<Provider d:type="cDeltaString">A</Provider><Product d:type="cDeltaString">B</Product>
</iBlueprintLibrary-cBlueprintSetID></BlueprintSetID>
<BlueprintID d:type="cDeltaString">PreLoad\y.xml</BlueprintID>
</iBlueprintLibrary-cAbsoluteBlueprintID></BlueprintID>
</cMetadataBlueprint-cBlueprintGroupMetaDataEntry>
</MetaData></cMetadataBlueprint></Blueprint></cBlueprintLoader>"#
        )
    }

    fn filters(flags: &str) -> u32 {
        let found = read_group_metadata(blueprint(flags).as_bytes()).unwrap();
        assert_eq!(found[0].group, "Class 1");
        assert_eq!(found[0].blueprints.len(), 2);
        assert_eq!(found[0].blueprints[1].path, "PreLoad\\y.xml");
        found[0].filters
    }

    #[test]
    fn flags_become_bits() {
        let europe = r#"<Europe d:type="cDeltaString">eTrue</Europe>"#;
        let modern = r#"<Modern d:type="cDeltaString">eTrue</Modern>"#;
        let off = r#"<Asia d:type="cDeltaString">eFalse</Asia>"#;
        assert_eq!(filters(&format!("{europe}{modern}{off}")), 0x1008);
        // No era counts as all of them.
        assert_eq!(filters(europe), 0x1C08);
    }
}
