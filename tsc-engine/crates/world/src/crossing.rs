//! Level crossings (spec: `level-crossings.md`).

use crate::Error;
use crate::blueprint::ObjectBlueprint;
use crate::view::{View, read};

/// A level crossing's blueprint.
#[derive(Debug, Clone, PartialEq)]
pub struct CrossingBlueprint {
    /// The script, relative to `Assets`.
    pub script: Option<String>,
    /// The barriers, lamps and ramps, as children.
    pub object: ObjectBlueprint,
}

impl CrossingBlueprint {
    /// `None` inside if the blueprint is of something that is not a level crossing.
    pub fn read(bytes: &[u8]) -> Result<Option<Self>, Error> {
        let object = ObjectBlueprint::read(bytes)?;
        read(bytes, |root| {
            let blueprint = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            let parts = || blueprint.direct_objects().flat_map(View::direct_objects);
            if !parts().any(|part| part.class() == "cLevelCrossingComponentBlueprint") {
                return Ok(Crossing(None));
            }
            let script = parts()
                .find(|part| part.class() == "cScriptComponentBlueprint")
                .and_then(|part| part.find_text("Name"))
                .filter(|name| !name.is_empty())
                .map(str::to_owned);
            Ok(Crossing(Some(Self {
                script,
                object: object.clone(),
            })))
        })
        .map(|Crossing(crossing)| crossing)
    }
}

#[derive(Default)]
struct Crossing(Option<CrossingBlueprint>);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crossing_has_a_script_and_no_model_of_its_own() {
        let xml = r#"<cBlueprintLoader><Blueprint><cLevelCrossingBlueprint>
            <SceneryComponentBP><cEditorSceneryRenderBlueprint>
            <GeometryID>Editor\Marker</GeometryID></cEditorSceneryRenderBlueprint></SceneryComponentBP>
            <LevelCrossingComponentBP><cLevelCrossingComponentBlueprint/></LevelCrossingComponentBP>
            <ScriptComponentBP><cScriptComponentBlueprint><Name>P\lc</Name>
            </cScriptComponentBlueprint></ScriptComponentBP>
            </cLevelCrossingBlueprint></Blueprint></cBlueprintLoader>"#;
        let crossing = CrossingBlueprint::read(xml.as_bytes()).unwrap().unwrap();
        assert_eq!(crossing.script.as_deref(), Some(r"P\lc"));
        assert_eq!(crossing.object.geometry, None);
    }
}
