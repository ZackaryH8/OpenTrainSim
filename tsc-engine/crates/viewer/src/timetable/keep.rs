//! Saving how far the timetable has got.

use saves::Archive;

use super::*;

const STAGES: [Stage; 4] = [
    Stage::Approaching,
    Stage::Arrived,
    Stage::Stopped,
    Stage::Loading,
];

impl Timetable {
    /// Saves how far it has got, or puts it back. The scenario's instructions have to be there.
    pub fn keep(&mut self, archive: &mut Archive) {
        archive.each("instruction", &mut self.over, |archive, over| {
            archive.value("over", over);
        });
        archive.each("results", &mut self.results, |archive, results| {
            archive.each("target", results, |archive, result| {
                archive.value("result", result);
            });
        });
        // Scripts show targets that the scenario hides.
        let targets = self.instructions.iter_mut().flat_map(|i| &mut i.targets);
        archive.each("shown", targets, |archive, target| {
            archive.value("hidden", &mut target.hidden);
        });
        archive.value("current", &mut self.current);
        archive.value("target", &mut self.target);
        // A place this timetable has.
        self.current = self.current.min(self.instructions.len());
        let instruction = self.instructions.get(self.current);
        let targets = instruction.map_or(0, |instruction| instruction.targets.len());
        self.target = self.target.min(targets.saturating_sub(1));
        archive.value("waited", &mut self.waited);
        archive.values("served", &mut self.served);
        let mut stage = STAGES.iter().position(|stage| *stage == self.stage);
        archive.value("stage", &mut stage);
        let stage = stage.and_then(|stage| STAGES.get(stage));
        self.stage = stage.copied().unwrap_or(Stage::Approaching);
        archive.value("stood", &mut self.stood);
        archive.value("ticked", &mut self.ticked);
        archive.values("settled", &mut self.settled);
        let mut last: Vec<_> = self.last.take().into_iter().collect();
        archive.list("last", &mut last, Default::default, |archive, last| {
            archive.value("place", &mut last.0);
            archive.value("instruction", &mut last.1);
        });
        let count = self.instructions.len();
        self.last = last.pop().filter(|&(_, at)| at < count);
        archive.value("ended", &mut self.ended);
    }
}
