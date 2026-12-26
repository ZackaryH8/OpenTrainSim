//! The medals and scenario results in the game's scenario database, `Content/SDBCache.bin`.

use std::collections::HashMap;
use std::path::Path;

use serz::lookup::{self, elements};
use serz::{Element, Value};

/// How the player's last go at a scenario went.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Outcome {
    pub played: bool,
    pub succeeded: bool,
    pub medals: u8,
    pub score: u32,
}

impl Outcome {
    /// The number the movies show it by: not played, failed, or succeeded with its medals.
    pub fn code(self) -> usize {
        match (self.played, self.succeeded) {
            (false, _) => 0,
            (true, false) => 1,
            (true, true) => 3 + usize::from(self.medals.min(3)),
        }
    }
}

#[derive(Default)]
pub struct Record {
    /// Bronze, silver and gold.
    pub medals: [u32; 3],
    /// By scenario GUID, in lower case.
    pub outcomes: HashMap<String, Outcome>,
}

impl Record {
    pub fn load(game: &Path) -> Self {
        let mut record = Self::default();
        let read = assets::read_file(game.join("Content/SDBCache.bin"))
            .ok()
            .and_then(|bytes| serz::read(&bytes).ok().flatten());
        if let Some(document) = read {
            record.visit(&document.root);
        }
        record
    }

    pub fn outcome(&self, scenario: &str) -> Outcome {
        let found = self.outcomes.get(&scenario.to_ascii_lowercase());
        found.copied().unwrap_or_default()
    }

    /// Scenarios played, and succeeded at.
    pub fn played(&self) -> (usize, usize) {
        let played = self.outcomes.values().filter(|o| o.played).count();
        let succeeded = self.outcomes.values().filter(|o| o.succeeded).count();
        (played, succeeded)
    }

    fn visit(&mut self, element: &Element) {
        let number = |name| {
            let value = lookup::value(element, name).and_then(lookup::integer);
            value.and_then(|v| u32::try_from(v).ok()).unwrap_or(0)
        };
        match &*element.name {
            "cScenarioDatabase" => {
                self.medals = ["BronzeMedals", "SilverMedals", "GoldMedals"].map(number);
            }
            "sSDScenario" => {
                let id = lookup::list(element, "ScenarioID")
                    .and_then(|field| elements(field).next())
                    .and_then(|guid| lookup::text(guid, "DevString"));
                let completion = lookup::value(element, "Completion");
                let completion = completion.and_then(|v: &Value| lookup::string(v));
                if let (Some(id), Some(completion)) = (id, completion) {
                    let outcome = Outcome {
                        played: completion != "NotCompleted",
                        succeeded: completion == "CompletedSuccessfully",
                        medals: number("MedalsAwarded") as u8,
                        score: number("Score"),
                    };
                    self.outcomes.insert(id.to_ascii_lowercase(), outcome);
                }
                return;
            }
            _ => {}
        }
        for child in elements(element) {
            self.visit(child);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_results_and_medals() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<cScenarioDatabase xmlns:d="http://www.kuju.com/TnT/2003/Delta" d:version="1.0">
  <GoldMedals d:type="sInt32">4</GoldMedals>
  <Scenario><sSDScenario d:id="1">
    <ScenarioID><cGUID><DevString d:type="cDeltaString">AB-1</DevString></cGUID></ScenarioID>
    <Score d:type="sUInt32">955</Score>
    <Completion d:type="cDeltaString">CompletedSuccessfully</Completion>
    <MedalsAwarded d:type="sUInt8">3</MedalsAwarded>
  </sSDScenario></Scenario>
</cScenarioDatabase>"#;
        let mut record = Record::default();
        record.visit(&serz::read_xml(xml).unwrap().unwrap().root);
        assert_eq!(record.medals, [0, 0, 4]);
        assert_eq!(record.outcome("ab-1").score, 955);
        assert_eq!(record.outcome("ab-1").code(), 6);
        assert_eq!(record.outcome("other").code(), 0);
        assert_eq!(record.played(), (1, 1));
    }
}
