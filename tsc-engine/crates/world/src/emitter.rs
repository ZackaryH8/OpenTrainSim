//! What a particle emitter's blueprint says of its smoke, steam or sparks (spec: `particles.md`).

use crate::view::View;

/// A `cEmitterComponentBlueprint`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EmitterSpec {
    /// The most particles there are at once, at the highest quality.
    pub most: i32,
    /// How many start at each release.
    pub release: i32,
    /// By how much that falls each frame; 0 for an emitter that goes on.
    pub roll_off: i32,
    /// Seconds until an emitter that falls off starts again, or stops for good.
    pub restart_after: f32,
    pub restarts: bool,
    /// Metres per second along the emitter's own axes.
    pub velocity: [f32; 3],
    /// The speed in the world that particles settle to in still air.
    pub gravity: [f32; 3],
    /// Metres across which particles start, along X and Z.
    pub spread: [f32; 2],
    /// Seconds between releases. Never exactly 0.
    pub rate: f32,
    /// Metres per second in any direction that are added to `velocity`.
    pub variance: f32,
    /// The share of the wind that particles take on.
    pub resistance: f32,
    /// Four times as bright without deferred mode.
    pub intense: bool,
    /// Particles go through all three `colours`; otherwise they keep the first.
    pub switches_colour: bool,
    /// At the start, at `middle` and at the end: red, green, blue and alpha.
    pub colours: [[f32; 4]; 3],
    /// Where in a particle's life it has the second colour, 0 to 1.
    pub middle: f32,
    /// The fastest a particle turns, radians a second either way.
    pub spin: f32,
    /// Half a particle's side at the start and at the end, metres.
    pub size: f32,
    pub final_size: f32,
    /// Seconds a particle lasts.
    pub life: f32,
    /// The next picture is any of them, not the one that follows.
    pub random_pictures: bool,
    /// Relative to `Assets`.
    pub texture: String,
    /// The texture holds this many pictures across, and as many down.
    pub grid: u16,
    /// Seconds that a picture shows; 0 to keep the first.
    pub picture_time: f32,
    pub light: ParticleLight,
    /// Scenery that is out of view by this many metres stands still; 0 for never.
    pub radius: f32,
}

/// How particles are lit and go over what is behind them: the emitter's `ShaderName`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParticleLight {
    /// `TrainParticleDefault`: all lit alike.
    #[default]
    Even,
    /// `TrainParticleEmissive`: they shine by themselves.
    Emissive,
    /// `TrainParticleLit`: as a ball is by the sun.
    Ball,
}

/// What `get` finds in an object, or in one right in it: some files hold the values one down.
fn within<'a, T>(holder: View<'a>, get: impl Fn(View<'a>) -> Option<T>) -> Option<T> {
    get(holder).or_else(|| holder.direct_objects().find_map(get))
}

fn number(holder: Option<View>, field: &str) -> f32 {
    let found = holder.and_then(|holder| within(holder, |view| view.find_f32(field)));
    found.unwrap_or(0.0)
}

fn flag(holder: Option<View>, field: &str) -> bool {
    let found = holder.and_then(|holder| within(holder, |view| view.find_text(field)));
    found == Some("eTrue")
}

fn numbers<const N: usize>(holder: Option<View>, field: &str, names: [&str; N]) -> [f32; N] {
    let held = holder.and_then(|holder| within(holder, |view| view.find(field)));
    names.map(|name| number(held, name))
}

impl EmitterSpec {
    /// The emitter among an object's parts, if it has one.
    pub(crate) fn read(parts: &[View]) -> Option<Self> {
        let parts = parts.iter().copied();
        let emitter = { parts }.find(|part| part.class() == "cEmitterComponentBlueprint")?;
        let release = Some(emitter.find("_sEmitterProperties")?);
        let particle = emitter.find("_sParticleProperties");
        let whole = |field| {
            let found = release.and_then(|of| within(of, |view| view.find_i32(field)));
            found.unwrap_or(0)
        };
        let colour = |field| numbers(particle, field, ["Red", "Green", "Blue", "Alpha"]);
        let shader = emitter.find_text("ShaderName").unwrap_or_default();
        let size = number(particle, "_fSize");
        // The game's own constructor has -1.
        let final_size = particle.and_then(|of| within(of, |view| view.find_f32("_fFinalSize")));
        let rate = number(release, "_fEmissionRate");
        Some(Self {
            most: emitter.find_i32("_iMaxParticles").unwrap_or(0),
            release: whole("_iParticlesToRelease"),
            roll_off: whole("_iParticleEmissionRollOffRate"),
            restart_after: number(release, "_fTimeBeforeRestart"),
            restarts: flag(release, "_bRestartEmitting"),
            velocity: numbers(release, "_vInitVelocity", ["X", "Y", "Z"]),
            gravity: numbers(release, "_vGravity", ["X", "Y", "Z"]),
            spread: numbers(release, "_v2Spread", ["X", "Y"]),
            rate: if rate == 0.0 { 0.0001 } else { rate },
            variance: number(release, "_fVelocityVariance"),
            resistance: number(release, "_fResistanceFactor"),
            intense: flag(release, "_bIntense"),
            switches_colour: flag(particle, "_bSwitchColor"),
            colours: ["_HcInitialColor", "_HcMidColor", "_HcFinalColor"].map(colour),
            middle: number(particle, "_fPercSwitchToMidColor"),
            spin: number(particle, "_fSpin"),
            size,
            final_size: final_size.filter(|&size| size != -1.0).unwrap_or(size),
            life: number(particle, "_fLifeCycle"),
            random_pictures: flag(Some(emitter), "_bRandomizeTexture"),
            texture: emitter.find_text("_texID").unwrap_or_default().to_owned(),
            grid: emitter
                .find_i32("_iRowColumnSize")
                .map_or(0, |count| count.clamp(0, u16::MAX.into()) as u16),
            picture_time: emitter.find_f32("_fFrameSwitchTime").unwrap_or(0.0),
            light: match shader.to_ascii_lowercase().as_str() {
                "trainparticleemissive" => ParticleLight::Emissive,
                "trainparticlelit" => ParticleLight::Ball,
                _ => ParticleLight::Even,
            },
            // That of the game's own constructor: no installed file has the field.
            radius: emitter.find_f32("BoundingRadius").unwrap_or(100.0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ObjectBlueprint;

    fn read(release: &str, particle: &str, rest: &str) -> EmitterSpec {
        let xml = format!(
            r#"<cBlueprintLoader xmlns:d="http://www.kuju.com/TnT/2003/Delta"><Blueprint>
            <cEmitterBlueprint><EmitterComponentBP><cEmitterComponentBlueprint>
            <_iMaxParticles d:type="sInt32">300</_iMaxParticles>
            <_sEmitterProperties><sEmitterBPProp>{release}</sEmitterBPProp></_sEmitterProperties>
            <_sParticleProperties><sParticleBPProp>{particle}</sParticleBPProp></_sParticleProperties>
            {rest}</cEmitterComponentBlueprint></EmitterComponentBP></cEmitterBlueprint>
            </Blueprint></cBlueprintLoader>"#
        );
        let object = ObjectBlueprint::read(xml.as_bytes()).unwrap();
        object.emitter.unwrap()
    }

    #[test]
    fn fields_are_read_through_the_objects_that_hold_them() {
        let spec = read(
            r#"<_iParticlesToRelease d:type="sInt32">8</_iParticlesToRelease>
            <_bRestartEmitting d:type="cDeltaString">eTrue</_bRestartEmitting>
            <_vInitVelocity><sVector3><X d:type="sFloat32">-4</X><Y d:type="sFloat32">1</Y>
            <Z d:type="sFloat32">2</Z></sVector3></_vInitVelocity>
            <_v2Spread><sVector3><X d:type="sFloat32">1</X><Y d:type="sFloat32">3</Y></sVector3></_v2Spread>
            <_fEmissionRate d:type="sFloat32">12.5</_fEmissionRate>"#,
            r#"<_HcMidColor><cHcColour><Red d:type="sFloat32">0.5</Red>
            <Alpha d:type="sFloat32">0.25</Alpha></cHcColour></_HcMidColor>
            <_fSize d:type="sFloat32">0.5</_fSize><_fFinalSize d:type="sFloat32">2</_fFinalSize>"#,
            r#"<_texID d:type="cDeltaString">A\B\[00]smoke</_texID>
            <_iRowColumnSize d:type="sInt32">-1</_iRowColumnSize>
            <ShaderName d:type="cDeltaString">TrainParticleLit</ShaderName>
            <BoundingRadius d:type="sFloat32">7</BoundingRadius>"#,
        );
        assert_eq!((spec.most, spec.release, spec.grid), (300, 8, 0));
        assert!(spec.restarts && !spec.switches_colour);
        assert_eq!((spec.velocity, spec.spread), ([-4.0, 1.0, 2.0], [1.0, 3.0]));
        assert_eq!(spec.colours[1], [0.5, 0.0, 0.0, 0.25]);
        assert_eq!((spec.rate, spec.size, spec.final_size), (12.5, 0.5, 2.0));
        assert_eq!(spec.texture, r"A\B\[00]smoke");
        assert_eq!((spec.light, spec.radius), (ParticleLight::Ball, 7.0));
    }

    #[test]
    fn what_a_file_leaves_out_is_as_in_the_games_constructor() {
        let size = r#"<_fSize d:type="sFloat32">0.5</_fSize>"#;
        let spec = read("", size, "");
        assert_eq!((spec.rate, spec.final_size), (0.0001, 0.5));
        assert_eq!((spec.light, spec.radius), (ParticleLight::Even, 100.0));
        let same = format!(r#"{size}<_fFinalSize d:type="sFloat32">-1</_fFinalSize>"#);
        assert_eq!(read("", &same, "").final_size, 0.5);
    }
}
