//! Text on models: numbers, destinations and clocks. Every text on a model shares its triangles.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use assets::{Material, Model};
use render::{GpuModel, GpuTexture, Uploader};

/// What either named texture set shows until something writes on the model (lua-api/SetText,
/// "Nothing written").
pub const UNWRITTEN: &str = "0";

/// One named texture set's text on a model.
pub struct Text<'a> {
    pub text: &'a str,
    /// Written with the secondary set, not the primary one.
    pub secondary: bool,
    /// The texture of each character in the set.
    pub digits: &'a HashMap<String, String>,
}

/// A model that text can be written on, as its file has it.
pub struct Lettered {
    model: Arc<GpuModel>,
    materials: Vec<Material>,
    /// The name and the parent of each node.
    nodes: Vec<(String, Option<usize>)>,
    /// The textures of characters written so far. They are small and come back all the time.
    characters: Mutex<HashMap<String, Option<GpuTexture>>>,
}

impl Lettered {
    /// `source` is what `model` was made from.
    pub fn new(model: GpuModel, source: Model) -> Self {
        let nodes = source.transforms.into_iter();
        Self {
            model: Arc::new(model),
            materials: source.materials,
            nodes: nodes.map(|node| (node.name, node.parent)).collect(),
            characters: Mutex::default(),
        }
    }

    /// The model without text.
    pub fn model(&self) -> &Arc<GpuModel> {
        &self.model
    }

    /// Loads the textures of the characters of `sets` ahead of their first use, which is in the
    /// middle of a frame. One that `load_texture` does not give is asked for again then.
    pub fn learn<'a>(
        &self,
        sets: impl IntoIterator<Item = &'a HashMap<String, String>>,
        mut load_texture: impl FnMut(&str) -> Option<GpuTexture>,
    ) {
        let mut textures = self.materials.iter().flat_map(|of| &of.textures);
        if !textures.any(|name| name.to_ascii_lowercase().contains("number_")) {
            return;
        }
        for name in sets.into_iter().flat_map(HashMap::values) {
            // Not locked while loading.
            let known = |characters: &HashMap<_, _>| characters.contains_key(name);
            if !known(&self.characters())
                && let Some(texture) = load_texture(name)
            {
                self.characters().insert(name.clone(), Some(texture));
            }
        }
    }

    fn characters(&self) -> MutexGuard<'_, HashMap<String, Option<GpuTexture>>> {
        self.characters
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The model with `texts` on it.
    pub fn write(
        &self,
        uploader: &Uploader,
        texts: &[Text],
        mut load_texture: impl FnMut(&str) -> Option<GpuTexture>,
    ) -> GpuModel {
        let mut materials = self.materials.clone();
        for text in texts {
            name_characters(&mut materials, text);
        }
        let mut characters = self.characters();
        self.model.dressed(
            uploader,
            &self.materials,
            &materials,
            |node| texts.iter().all(|text| is_shown(&self.nodes, node, text)),
            |name| {
                let known = characters.entry(name.to_owned());
                known.or_insert_with(|| load_texture(name)).clone()
            },
        )
    }
}

fn set_name(text: &Text) -> &'static str {
    if text.secondary {
        "secondary"
    } else {
        "primary"
    }
}

/// Gives the materials the textures of the characters of `text`, as the game does
/// (lua-api/SetText): the `primarynumber_N` textures take the N-th character counted from the end.
fn name_characters(materials: &mut [Material], text: &Text) {
    let characters: Vec<char> = text.text.chars().rev().collect();
    let slot = format!("{}number_", set_name(text));
    // The slot is named by the end of the texture's name, whatever the material is called.
    for texture in materials.iter_mut().flat_map(|m| &mut m.textures) {
        let name = texture.to_ascii_lowercase();
        let character = name
            .rfind(&slot)
            .and_then(|at| name[at + slot.len()..].parse().ok())
            .and_then(|position: usize| characters.get(position));
        let Some(character) = character else { continue };
        let character = character.to_string();
        let drawn = text.digits.get(&character).or_else(|| {
            text.digits
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(&character))
                .map(|(_, drawn)| drawn)
        });
        // A character the set lacks leaves the model's own texture.
        if let Some(drawn) = drawn {
            texture.clone_from(drawn);
        }
    }
}

/// Whether what hangs from `node` shows with `text`: of the nodes `primarydigits_<count>` only the
/// one for the text's length does.
fn is_shown(nodes: &[(String, Option<usize>)], node: Option<usize>, text: &Text) -> bool {
    let digits = format!("{}digits_", set_name(text));
    let decal = format!("decal_{digits}");
    let length = text.text.chars().count();
    let mut at = node;
    while let Some((name, parent)) = at.and_then(|at| nodes.get(at)) {
        let count = lower_suffix(name, &digits).or_else(|| lower_suffix(name, &decal));
        if count.is_some_and(|count| count != length) {
            return false;
        }
        at = *parent;
    }
    true
}

/// The number that follows `prefix` (given in lower case) in a name, whatever its case.
fn lower_suffix(name: &str, prefix: &str) -> Option<usize> {
    name.to_ascii_lowercase().strip_prefix(prefix)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text<'a>(text: &'a str, digits: &'a HashMap<String, String>) -> Text<'a> {
        Text {
            text,
            secondary: false,
            digits,
        }
    }

    #[test]
    fn characters_count_from_the_end() {
        let material = |texture: &str| Material {
            name: String::new(),
            shader: String::new(),
            textures: vec![texture.to_owned()],
            blend: assets::AlphaBlend::None,
            alpha_test: None,
            two_sided: false,
            depth_write: true,
            visible: true,
            specular_power: 0.0,
            custom: [0.0; 6],
            scroll: [0.0; 2],
            frames: None,
            animated: false,
        };
        let digits = [("4", "four"), ("a", "letter")];
        let digits = digits.map(|(name, drawn)| (name.to_owned(), drawn.to_owned()));
        let digits = HashMap::from(digits);
        let names = ["x\\PrimaryNumber_0", "primarynumber_1", "primarynumber_2"];
        let mut materials = [names[0], names[1], names[2], "secondarynumber_0"].map(material);
        name_characters(&mut materials, &text("A74", &digits));
        let named = materials.map(|material| material.textures[0].clone());
        // The set has no 7.
        let expected = ["four", "primarynumber_1", "letter", "secondarynumber_0"];
        assert_eq!(named, expected);
    }

    #[test]
    fn only_the_digits_for_the_length_show() {
        let digits = HashMap::new();
        let nodes = [
            ("body", None),
            ("PrimaryDigits_3", Some(0)),
            ("decal_primarydigits_4", Some(0)),
            ("plate", Some(1)),
            ("secondarydigits_9", Some(0)),
        ];
        let nodes = nodes.map(|(name, parent)| (name.to_owned(), parent));
        let shown = |of: &str| {
            let text = text(of, &digits);
            [None, Some(0), Some(1), Some(2), Some(3), Some(4)]
                .map(|node| is_shown(&nodes, node, &text))
        };
        assert_eq!(shown("123"), [true, true, true, false, true, true]);
        assert_eq!(shown("1234"), [true, true, false, true, false, true]);
        assert_eq!(shown(""), [true, true, false, false, false, true]);
    }

    #[test]
    fn an_unwritten_model_shows_the_group_for_one_digit() {
        let digits = HashMap::new();
        let nodes = ["primarydigits_1", "primarydigits_6"].map(|name| (name.to_owned(), None));
        let text = text(UNWRITTEN, &digits);
        let shown = [Some(0), Some(1)].map(|node| is_shown(&nodes, node, &text));
        assert_eq!(shown, [true, false]);
    }
}
