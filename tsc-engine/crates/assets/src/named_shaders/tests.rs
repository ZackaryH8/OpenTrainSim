//! Tests for reading `.shaders` files, with hand-made files shaped like the game's.

use super::*;

/// The schema part that matters, with the undeclared `ext:` prefix as in the game's file.
const HEAD: &str = r#"<?xml version="1.0" encoding="utf-8" ?>
<!DOCTYPE ShaderFile [
	<!ENTITY comma "&#63488;">
]>
<ShaderFile>
	<schema>
		<defElement name="D3DTextureStageVars">
			<attribute name="ColorOp" type="sUInt32" default="4" ext:textureStageStatePC="1" ext:textureStageStateXBox="12" />
			<attribute name="ColorArg1" type="sUInt32" default="0" ext:textureStageStatePC="2" />
			<attribute name="ColorArg2" type="sUInt32" default="2" ext:textureStageStatePC="3" />
			<attribute name="AlphaOp" type="sUInt32" default="4" ext:textureStageStatePC="4" />
			<attribute name="AlphaArg1" type="sUInt32" default="0" ext:textureStageStatePC="5" />
			<attribute name="AlphaArg2" type="sUInt32" default="2" ext:textureStageStatePC="6" />
			<attribute name="TextureTransformFlags" type="sUInt32" default="0" ext:textureStageStatePC="24" />
		</defElement>
	</schema>
"#;

fn parse(body: &str) -> NamedShaders {
    NamedShaders::parse(&format!("{HEAD}{body}</ShaderFile>")).unwrap()
}

fn op(op: u32, arg1: u32, arg2: u32) -> Operation {
    Operation { op, arg1, arg2 }
}

#[test]
fn reads_stages_with_schema_defaults() {
    let shaders = parse(
        r#"<Shader Name="PrelitDualLightmap">
		<PlatformShader Platform="PC" VertexFormat="VertexPrelitDualUV">
			<Technique >
				<Requirements>
					TextureStages,2;
				</Requirements>
				<RenderPass>
					<RenderStage UVChannel = "0" TextureIndex="0" >
						<D3DTextureStageVars ColorOp="2" ColorArg1="2"/>
					</RenderStage>
					<RenderStage UVChannel = "1" TextureIndex="1" >
						<D3DTextureStageVars ColorOp="5" ColorArg1="1" ColorArg2="2" AlphaOp="2" AlphaArg1="1" TextureTransformFlags="2"/>
					</RenderStage>
				</RenderPass>
			</Technique>
		</PlatformShader>
	</Shader>"#,
    );
    let shader = shaders.get("prelitduallightmap").unwrap();
    assert_eq!(shader.vertex_format, "VertexPrelitDualUV");
    let technique = shader.technique().unwrap();
    assert!(!technique.is_lit());
    assert_eq!(
        technique.requirements,
        [Requirement {
            feature: "TextureStages".into(),
            minimum: "2".into()
        }]
    );
    let stages = &technique.passes[0].stages;
    assert_eq!(stages[0].texture, Some(0));
    assert_eq!(stages[0].coordinates, Coordinates::Set(0));
    // Not given: the schema's defaults.
    assert_eq!(stages[0].colour, op(2, 2, 2));
    assert_eq!(stages[0].alpha, op(4, 0, 2));
    assert_eq!(stages[0].transform_flags, 0);
    assert_eq!(stages[1].coordinates, Coordinates::Set(1));
    assert_eq!(stages[1].colour, op(5, 1, 2));
    assert_eq!(stages[1].alpha, op(2, 1, 2));
    assert_eq!(stages[1].transform_flags, 2);
}

#[test]
fn a_stage_without_states_multiplies_texture_and_current() {
    let shaders = parse(
        r#"<Shader Name="Lit3DirSingleVSkinned">
		<PlatformShader Platform="PC" VertexFormat="VertexSingleUV">
			<Technique>
				<RenderPass><RenderStage></RenderStage></RenderPass>
				<Lights>
					DIRECTIONAL;DIRECTIONAL;POINT;
				</Lights>
			</Technique>
			<Technique><RenderPass><RenderStage/></RenderPass></Technique>
		</PlatformShader>
	</Shader>"#,
    );
    let shader = shaders.get("LIT3DIRSINGLEVSKINNED").unwrap();
    assert_eq!(shader.techniques.len(), 2);
    let technique = shader.technique().unwrap();
    assert!(technique.is_lit());
    assert_eq!(
        technique.lights,
        [
            LightKind::Directional,
            LightKind::Directional,
            LightKind::Point
        ]
    );
    let stage = technique.passes[0].stages[0];
    assert_eq!(stage.colour, op(4, 2, 1));
    assert_eq!(stage.alpha, op(4, 2, 1));
}

#[test]
fn generated_coordinates_and_passes() {
    let shaders = parse(
        r#"<Shader Name="PrelitDualAddReflectmap">
		<PlatformShader Platform="PC" VertexFormat="VertexColouredSingleUV">
			<Technique VertexShader="PerpAxisViewSpaceOffset" Flags="USE_SOFTWARE_TRANSFORM">
				<RenderPass>
					<RenderStage UVChannel = "0" TextureIndex="0"><D3DTextureStageVars ColorOp="2" ColorArg1="2" AlphaOp="2" AlphaArg1="2" /></RenderStage>
				</RenderPass>
				<RenderPass AlphaOp="ADD" >
					<RenderStage UVChannel = "REFLECTION" TextureIndex="1"><D3DTextureStageVars ColorOp="2" ColorArg1="2" /></RenderStage>
					<RenderStage UVChannel = "normal" TextureIndex="-1"></RenderStage>
				</RenderPass>
				<RenderPass AlphaOp="MODULATE2X"><RenderStage/></RenderPass>
			</Technique>
		</PlatformShader>
		<PlatformShader Platform="PS2" VertexFormat="Other" />
	</Shader>
	<Shader Name="OnlyPs2"><PlatformShader Platform="PS2" /></Shader>"#,
    );
    assert_eq!(shaders.len(), 1);
    assert!(shaders.get("OnlyPs2").is_none());
    let technique = shaders
        .get("PrelitDualAddReflectmap")
        .unwrap()
        .technique()
        .unwrap();
    assert_eq!(
        technique.vertex_shader.as_deref(),
        Some("PerpAxisViewSpaceOffset")
    );
    assert!(technique.software_transform);
    let blends: Vec<_> = technique.passes.iter().map(|p| p.blend).collect();
    // An unknown name blends as none.
    assert_eq!(blends, [PassBlend::None, PassBlend::Add, PassBlend::None]);
    let reflection = technique.passes[1].stages[0];
    assert_eq!(reflection.coordinates, Coordinates::Reflection);
    assert_eq!(reflection.texture, Some(1));
    // Generated coordinates always go through the texture matrix.
    assert_eq!(reflection.transform_flags, 2);
    let normal = technique.passes[1].stages[1];
    assert_eq!(normal.coordinates, Coordinates::Normal);
    assert_eq!(normal.texture, None);
}

#[test]
fn bad_input_is_an_error() {
    let bad_number = format!(
        r#"{HEAD}<Shader Name="A"><PlatformShader Platform="PC"><Technique><RenderPass>
        <RenderStage UVChannel="x"/></RenderPass></Technique></PlatformShader></Shader></ShaderFile>"#
    );
    assert!(matches!(
        NamedShaders::parse(&bad_number),
        Err(Error::Unknown { .. })
    ));
    assert!(matches!(
        NamedShaders::parse("<ShaderFile><Shader>"),
        Err(Error::Xml(_))
    ));
    assert!(matches!(NamedShaders::parse(""), Err(Error::Xml(_))));
}

#[test]
fn declared_prefixes_are_left_alone() {
    let text = r#"<a xmlns:ext="x"><b ext:c="1"/></a>"#;
    assert_eq!(declare_prefixes(text), text);
    assert_eq!(
        declare_prefixes(r#"<a><b ext:c = "1" d="e:f"/></a>"#),
        r#"<a xmlns:ext="urn:undeclared:ext"><b ext:c = "1" d="e:f"/></a>"#
    );
}

/// The file of the installed game, if there is one.
#[test]
fn reads_the_installed_file() {
    let game = crate::testing::game_dir();
    let Ok(shaders) = NamedShaders::of_game(&game) else {
        return;
    };
    assert_eq!(shaders.len(), 61);
    let lightmap = shaders.get("PrelitDualLightmap").unwrap();
    let stages = &lightmap.technique().unwrap().passes[0].stages;
    assert_eq!(stages[1].colour, op(5, 1, 2));
    assert_eq!(stages[1].alpha, op(2, 1, 2));
    let glow = shaders.get("PrelitPerpAxisViewSpaceOffset").unwrap();
    assert_eq!(glow.techniques.len(), 2);
}
