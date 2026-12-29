//! What is drawn of the vehicles, sorted by model.

use super::*;

/// A model with where each copy stands and how its nodes are posed.
type Copies<'a> = (Arc<GpuModel>, Vec<Placement>, Vec<Option<&'a NodePose>>);

/// Models with where each copy stands and how its nodes are posed.
#[derive(Default)]
pub struct Drawn<'a> {
    models: Vec<Copies<'a>>,
    /// Where in `models` each is.
    known: HashMap<*const GpuModel, usize>,
}

impl<'a> Drawn<'a> {
    pub fn add(&mut self, model: Arc<GpuModel>, place: Placement, pose: Option<&'a NodePose>) {
        let models = &mut self.models;
        let at = *self.known.entry(Arc::as_ptr(&model)).or_insert_with(|| {
            models.push((model, Vec::new(), Vec::new()));
            models.len() - 1
        });
        models[at].1.push(place);
        models[at].2.push(pose);
    }

    pub fn batches(&self) -> impl Iterator<Item = Batch<'_>> {
        self.models.iter().map(|(model, placements, poses)| Batch {
            model,
            placements,
            poses,
        })
    }
}
