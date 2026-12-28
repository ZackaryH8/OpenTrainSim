//! Models that show text or a clock: the digits are written into a model each time they change.

use super::*;

impl Loader {
    pub(super) fn digits(&self, geometry: &str, blueprint: &[u8]) -> Result<Digits> {
        let (path, folder) = self.library.find_model(geometry).ok_or("not found")?;
        let key = self.library.model_key(geometry);
        let set =
            |field| named_texture_set(&self.library, blueprint, field).ok_or("no digit textures");
        Ok(Digits {
            model: assets::read_model_with_key(&assets::read_file(path)?, key.as_deref())?,
            folder: folder.to_owned(),
            primary: set("PrimaryNamedTextureSet")?,
            secondary: set("SecondaryNamedTextureSet").unwrap_or_default(),
        })
    }

    /// The model with `primary` and `secondary` written on it.
    pub(super) fn write(&self, digits: &Digits, primary: &str, secondary: &str) -> GpuModel {
        let mut model = digits.model.clone();
        set_text(&mut model, primary, false, &digits.primary);
        set_text(&mut model, secondary, true, &digits.secondary);
        GpuModel::new(&self.uploader, &model, |texture| {
            self.texture(&digits.folder, texture)
        })
    }

    /// The characters a model can be written with, from its blueprint.
    pub(super) fn text_face(&self, source: &(String, Vec<u8>)) -> Option<Digits> {
        self.digits(&source.0, &source.1).ok()
    }

    /// A model with `primary` and `secondary` written on it, made once however often it is
    /// asked for. `None` if it has no characters to write with.
    pub(super) fn written_model(
        &self,
        source: &(String, Vec<u8>),
        primary: &str,
        secondary: &str,
    ) -> Option<Arc<GpuModel>> {
        let (geometry, blueprint) = source.clone();
        let key = (
            geometry,
            blueprint,
            primary.to_owned(),
            secondary.to_owned(),
        );
        self.written.get(key, || {
            let face = self.text_face(source)?;
            Some(Arc::new(self.write(&face, primary, secondary)))
        })
    }

    /// The object with `primary` and `secondary` written on its own model for good, as the
    /// game writes a speed sign's limits at load.
    pub fn written(&self, mut object: Object, primary: &str, secondary: &str) -> Object {
        let parts = object.parts.iter().map(|part| {
            let mut part = part.clone();
            if let Some(source) = part.text.as_ref().filter(|_| part.slots.is_empty())
                && let Some(model) = self.written_model(source, primary, secondary)
            {
                part.model = model;
            }
            part
        });
        object.parts = Arc::new(parts.collect());
        object
    }

    /// The clock's model showing `second` of the day (bin-blueprint.md "Clocks").
    pub(super) fn show(&self, digits: &Digits, second: u32) -> GpuModel {
        let mut model = digits.model.clone();
        let [primary, secondary] = clock_texts(second);
        set_text(&mut model, &primary, false, &digits.primary);
        set_text(&mut model, &secondary, true, &digits.secondary);
        GpuModel::new(&self.uploader, &model, |texture| {
            self.texture(&digits.folder, texture)
        })
    }
}

/// The primary and secondary text of a digital clock at `second` of the day: hours with minutes,
/// and seconds (bin-blueprint.md "Clocks").
pub(crate) fn clock_texts(second: u32) -> [String; 2] {
    let (hours, minutes) = (second / 3600 % 24, second / 60 % 60);
    [
        format!("{hours:02}{minutes:02}"),
        format!("{:02}", second % 60),
    ]
}
