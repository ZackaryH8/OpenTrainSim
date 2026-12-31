//! Older materials drawn as the game draws them: by the texture stages of its named
//! fixed-function shaders (spec: `formats/shaders.md`, "Named fixed-function shaders").
//!
//! The stages go to the GPU as a small table that `fragment_stages` in `model.wgsl` follows,
//! with the Direct3D 9 numbers unchanged.

use assets::{AlphaBlend, Coordinates, PassBlend, Technique};
use bytemuck::{Pod, Zeroable};

/// The most stages a material can have, over all its passes. The game's file has at most five.
pub(crate) const MAX_STAGES: usize = 8;
/// The most textures a material can show at once.
pub(crate) const MAX_TEXTURES: usize = 4;

/// `D3DTTFF_COUNT2`.
const COUNT2: u32 = 2;
/// Codes for where a stage's coordinates come from; sets are their own number.
const FROM_NORMAL: u32 = 8;
const FROM_REFLECTION: u32 = 9;
/// The texture slot for "no texture".
const NO_TEXTURE: u32 = 255;

/// The table, as part of the material's uniform.
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable, Default)]
#[repr(C)]
pub(crate) struct StageProgram {
    /// How far the textures of moving stages go each second, in texture widths and heights.
    pub scroll: [f32; 2],
    pub count: u32,
    /// 1 if `D3DTA_DIFFUSE` is the lit colour, 0 if it is the vertex colour.
    pub lit: u32,
    /// Each: colour op and arguments, the same for alpha (a byte each), then the coordinates,
    /// texture slot and whether it moves (a byte each), then the pass.
    pub stages: [[u32; 4]; MAX_STAGES],
}

impl StageProgram {
    /// `scroll` is the material's own. Stages past [`MAX_STAGES`] are left out.
    pub fn new(technique: &Technique, scroll: [f32; 2]) -> Self {
        let mut program = Self {
            scroll,
            lit: u32::from(technique.is_lit()),
            ..Self::default()
        };
        let stages = technique
            .passes
            .iter()
            .enumerate()
            .flat_map(|(pass, p)| p.stages.iter().map(move |stage| (pass, stage)));
        for (slot, (pass, stage)) in program.stages.iter_mut().zip(stages) {
            let operation =
                |o: assets::Operation| o.op & 0xff | (o.arg1 & 0xff) << 8 | (o.arg2 & 0xff) << 16;
            let (coordinates, moves) = match stage.coordinates {
                Coordinates::Set(set) => (set.min(3), stage.transform_flags == COUNT2),
                // The game sets these a texture matrix of its own (in the shader), over the
                // material's, so they do not scroll.
                Coordinates::Normal => (FROM_NORMAL, false),
                Coordinates::Reflection => (FROM_REFLECTION, false),
            };
            let texture = stage
                .texture
                .filter(|&t| t < MAX_TEXTURES)
                .map_or(NO_TEXTURE, |t| t as u32);
            *slot = [
                operation(stage.colour),
                operation(stage.alpha),
                coordinates | texture << 8 | u32::from(moves) << 16,
                pass as u32,
            ];
            program.count += 1;
        }
        program
    }
}

/// The blend that the first pass gives a material without an alpha mode, if any. The game's
/// file only has `BLEND` there, so the factors that are lacking here give `None`.
pub(crate) fn first_pass_blend(technique: &Technique) -> Option<AlphaBlend> {
    match technique.passes.first()?.blend {
        PassBlend::Blend => Some(AlphaBlend::Blend),
        PassBlend::Add => Some(AlphaBlend::Add),
        _ => None,
    }
}

/// How each pass after the first is blended over the first, by number. The first blends as the
/// material says, or else as [`first_pass_blend`].
pub(crate) fn later_passes(technique: &Technique) -> Vec<(u8, AlphaBlend)> {
    (1..)
        .zip(technique.passes.iter().skip(1))
        .map(|(pass, p)| {
            let blend = match p.blend {
                PassBlend::Add | PassBlend::AddDestination => AlphaBlend::Add,
                // ASSUMPTION(Q110): the rest are not used by later passes in the game's file.
                _ => AlphaBlend::Blend,
            };
            (pass, blend)
        })
        .collect()
}

/// Which of the material's textures the stages show, by slot.
pub(crate) fn textures_used(technique: &Technique) -> [bool; MAX_TEXTURES] {
    let mut used = [false; MAX_TEXTURES];
    for stage in technique.passes.iter().flat_map(|p| &p.stages) {
        if let Some(slot) = stage.texture.and_then(|t| used.get_mut(t)) {
            *slot = true;
        }
    }
    used
}

#[cfg(test)]
mod tests {
    use super::*;
    use assets::{Operation, RenderPass, RenderStage};

    fn stage(texture: Option<usize>, coordinates: Coordinates, flags: u32) -> RenderStage {
        RenderStage {
            texture,
            coordinates,
            colour: Operation {
                op: 5,
                arg1: 1,
                arg2: 0x22,
            },
            alpha: Operation {
                op: 2,
                arg1: 1,
                arg2: 2,
            },
            transform_flags: flags,
        }
    }

    fn technique(passes: Vec<(PassBlend, Vec<RenderStage>)>, lit: bool) -> Technique {
        Technique {
            vertex_shader: None,
            software_transform: false,
            requirements: vec![],
            passes: passes
                .into_iter()
                .map(|(blend, stages)| RenderPass { blend, stages })
                .collect(),
            lights: if lit {
                vec![assets::LightKind::Directional]
            } else {
                vec![]
            },
        }
    }

    #[test]
    fn stages_are_packed_in_order() {
        let technique = technique(
            vec![
                (
                    PassBlend::None,
                    vec![
                        stage(Some(0), Coordinates::Set(0), 2),
                        stage(Some(1), Coordinates::Set(1), 0),
                    ],
                ),
                (
                    PassBlend::Add,
                    vec![stage(None, Coordinates::Reflection, 2)],
                ),
            ],
            true,
        );
        let program = StageProgram::new(&technique, [0.5, 0.0]);
        assert_eq!((program.count, program.lit), (3, 1));
        assert_eq!(program.stages[0], [0x22_01_05, 0x02_01_02, 0x1_00_00, 0]);
        assert_eq!(program.stages[1][2], 0x0_01_01);
        assert_eq!(program.stages[2][2], 0x0_ff_09);
        assert_eq!(program.stages[2][3], 1);
        assert_eq!(later_passes(&technique), [(1, AlphaBlend::Add)]);
        assert_eq!(textures_used(&technique), [true, true, false, false]);
    }

    /// Also checks that `Material` in the shader is laid out as `MaterialUniform`.
    #[test]
    fn the_model_shader_is_valid() {
        let source = concat!(include_str!("frame.wgsl"), include_str!("model.wgsl"));
        let module = wgpu::naga::front::wgsl::parse_str(source).unwrap_or_else(|e| {
            panic!("{}", e.emit_to_string(source));
        });
        let mut validator = wgpu::naga::valid::Validator::new(
            wgpu::naga::valid::ValidationFlags::all(),
            wgpu::naga::valid::Capabilities::all(),
        );
        validator.validate(&module).unwrap();
        let material = module
            .types
            .iter()
            .find(|(_, ty)| ty.name.as_deref() == Some("Material"))
            .unwrap()
            .1;
        let size = material.inner.size(module.to_ctx());
        assert_eq!(size as usize, size_of::<crate::model::MaterialUniform>());
    }

    #[test]
    fn too_many_stages_are_left_out() {
        let many = vec![stage(Some(7), Coordinates::Set(5), 0); 10];
        let program = StageProgram::new(&technique(vec![(PassBlend::None, many)], false), [0.0; 2]);
        assert_eq!((program.count, program.lit), (8, 0));
        // Sets past the vertex's last and textures past the last slot.
        assert_eq!(program.stages[7][2], 0x0_ff_03);
    }
}
