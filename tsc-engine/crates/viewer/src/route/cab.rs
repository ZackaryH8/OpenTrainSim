//! The cab model and its parts, and text drawn on models.

use super::windscreen::Windscreens;
use super::*;
use crate::drive::CabChild;
use crate::loader::{read_model, texture_beside};
use crate::popup::Popup;

/// The inside of the cab looked from, if it has one.
pub(super) fn load_cab(
    library: &Library,
    drive: Option<&Drive>,
    renderer: &mut Renderer,
) -> Option<(GpuModel, PickMesh, Windscreens)> {
    let drive = drive?;
    let path = drive.cab_model()?;
    let mut model = read_model(path)
        .inspect_err(|error| eprintln!("{error}"))
        .ok()?;
    let uploader = renderer.uploader();
    let windows = Windscreens::new(library, drive.wiper_pairs(), &mut model, uploader);
    let gpu = GpuModel::new(uploader, &model, |name| {
        let map = windows.texture(name);
        map.or_else(|| texture_beside(uploader, path, name))
    });
    renderer.prepare(&gpu);
    Some((gpu, PickMesh::new(&model), windows))
}

impl Train {
    /// Reads the cab the player has gone to, if it is another one than was shown.
    pub(super) fn follow_cab(&mut self, library: &Library, renderer: &mut Renderer) {
        let Some(drive) = &mut self.drive else { return };
        if !drive.take_new_cab() {
            return;
        }
        let bytes = drive
            .seen_vehicle()
            .and_then(|path| assets::read_file(path).ok());
        self.cab = load_cab(library, self.drive.as_ref(), renderer);
        self.cab_pose = None;
        self.cab_parts = bytes
            .map(|bytes| load_cab_parts(library, &bytes, renderer))
            .unwrap_or_default();
    }
}

/// The vehicle's children that are only seen from inside.
pub(super) fn load_cab_parts(
    library: &Library,
    bytes: &[u8],
    renderer: &mut Renderer,
) -> Vec<CabPart> {
    crate::drive::cab_children(library, bytes)
        .into_iter()
        .filter_map(
            |CabChild {
                 child,
                 bytes,
                 part,
                 path: place,
             }| {
                let (path, _) = library.find_model(part.geometry.as_deref()?)?;
                let (model, source) = open_model(&path, &[], renderer)
                    .inspect_err(|error| eprintln!("{}: {error}", child.name))
                    .ok()?;
                let clock = matches!(part.clock, Some(world::Clock::Digital)).then(|| {
                    let textures = source.materials.iter().flat_map(|of| &of.textures);
                    let mut names = textures.map(|name| name.to_ascii_lowercase());
                    names.any(|name| name.contains("secondarynumber_"))
                });
                let mesh = (place.len() == 1).then(|| PickMesh::new(&source));
                let blank = Lettered::new(model, source);
                let set = |field| named_texture_set(library, &bytes, field).unwrap_or_default();
                let (primary, secondary) = (
                    set("PrimaryNamedTextureSet"),
                    set("SecondaryNamedTextureSet"),
                );
                crate::garage::learn(renderer.uploader(), &path, &blank, [&primary, &secondary]);
                Some(CabPart {
                    name: child.name,
                    child: place,
                    matrix: Mat4::from_cols_array(&child.matrix),
                    path,
                    primary,
                    secondary,
                    clock,
                    texts: [None, None],
                    pose: blank.model().nodes().rest_pose(),
                    mesh,
                    model: blank.model().clone(),
                    blank,
                })
            },
        )
        .collect()
}

/// Reads the digit-to-texture map from a blueprint's named texture set, and the vehicle's children
/// that have models; those only seen from inside too if `with_internal`.
pub(super) fn text_geometry(
    library: &Library,
    blueprint_bytes: &[u8],
    with_internal: bool,
) -> (HashMap<String, String>, Vec<TextModel>) {
    let object = world::ObjectBlueprint::read(blueprint_bytes).ok();
    let root_digits =
        named_texture_set(library, blueprint_bytes, "PrimaryNamedTextureSet").unwrap_or_default();
    let text_models = object
        .into_iter()
        .flat_map(|blueprint| {
            let animated = blueprint.animated_model;
            let children = blueprint.children.into_iter().enumerate();
            children.map(move |(index, child)| (index, child, animated))
        })
        .filter_map(|(index, child, on_animated)| {
            let child_bytes = library
                .read_blueprint(
                    &child.blueprint.provider,
                    &child.blueprint.product,
                    &child.blueprint.path,
                )?
                .ok()?;
            let child_blueprint = world::ObjectBlueprint::read(&child_bytes).ok()?;
            let geometry = child_blueprint.geometry.as_deref()?;
            let is_text = child.name.to_ascii_lowercase().contains("number")
                || geometry.to_ascii_lowercase().contains("number");
            // Any other child is drawn as it is, with nodes scripts move.
            let internal = !is_text && child_blueprint.internal_view;
            if !is_text && child_blueprint.is_editor_only() || internal && !with_internal {
                return None;
            }
            let digits = if is_text {
                named_texture_set(library, &child_bytes, "PrimaryNamedTextureSet")?
            } else {
                HashMap::new()
            };
            let (path, _) = library.find_model(geometry)?;
            Some(TextModel {
                name: child.name,
                index,
                matrix: Mat4::from_cols_array(&child.matrix),
                parent_node: child.parent_node,
                on_animated,
                path,
                digits,
                text: None,
                palettes: [child_blueprint.palettes[0], child_blueprint.palettes[1]],
                model: None,
                lettered: None,
                plain: !is_text,
                internal,
                all_views: child_blueprint.all_views,
                pose: None,
            })
        })
        .collect();
    (root_digits, text_models)
}

impl RouteView {
    /// Tells the player why the cab they asked for is not shown.
    pub(super) fn say_no_cab(&mut self) {
        /// Seconds it stays.
        const SHOWN: f64 = 6.0;
        if self.train.as_ref().is_none_or(|own| own.drive.is_none()) {
            return;
        }
        self.popups.push(Popup {
            title: "No cab".to_owned(),
            paragraphs: vec!["The vehicle you are driving has no cab to look from.".to_owned()],
            left: Some(SHOWN),
            alert: true,
            ..Popup::default()
        });
    }
}
