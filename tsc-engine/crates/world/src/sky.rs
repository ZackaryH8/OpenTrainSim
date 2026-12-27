//! The sky blueprint `cSkyInfoBP` (spec: `tsc-spec/specs/environment.md`).

use crate::Error;
use crate::view::{View, read};

/// When the sun or the moon is up.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SkyBody {
    /// Seconds since midnight.
    pub rise: f32,
    pub set: f32,
    /// Tilt of its path from the vertical, radians.
    pub azimuth: f32,
}

/// Stored colour values, red, green and blue.
pub type Rgb = [f32; 3];

/// The colours at one time of day.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SkyColours {
    /// Seconds since midnight.
    pub time: f32,
    pub upper_sky: Rgb,
    pub lower_sky: Rgb,
    pub sun_light: Rgb,
    pub moon_light: Rgb,
    pub back_fill: Rgb,
    pub up_light: Rgb,
    pub ambient: Rgb,
    /// What brightens the sky round the sun.
    pub sun_glare: Rgb,
    /// How tight the glare is: the power the angle's cosine is raised to.
    pub glare_amount: f32,
    /// How high up the dome, in the model's units, the upper colour is reached.
    pub gradient_height: f32,
    pub cloud: Rgb,
    pub fog: Rgb,
    /// Metres.
    pub fog_start: f32,
    pub fog_end: f32,
}

/// The picture of the sun or the moon.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SkySprite {
    /// A texture name from `Assets`, such as `Kuju\…\textures\[00]Object_Sun01`.
    pub texture: String,
    /// How far from the camera it is drawn.
    pub radius: f32,
    /// Half its width and height there.
    pub half_size: f32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SkyBlueprint {
    /// The dome and cloud layers' model, named from `Assets`.
    pub dome: String,
    pub sun_sprite: SkySprite,
    pub moon_sprite: SkySprite,
    pub sun: SkyBody,
    pub moon: SkyBody,
    /// In order of time.
    pub colours: Vec<SkyColours>,
}

const ENTRIES: [&str; 8] = [
    "BreakOfDawnTOD",
    "DawnTOD",
    "MorningTOD",
    "NoonTOD",
    "EarlyEveningTOD",
    "DuskTOD",
    "NightTOD",
    "MidnightTOD",
];

impl SkyBlueprint {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let sky = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            let bodies = sky.object("SkyTimeInfo")?;
            let mut colours = ENTRIES
                .iter()
                .filter_map(|&name| sky.find(name))
                .map(read_colours)
                .collect::<Result<Vec<_>, _>>()?;
            if colours.is_empty() {
                return Err(sky.missing("NoonTOD"));
            }
            // Stable, so that of two entries at one time the later listed one counts.
            colours.sort_by(|a, b| a.time.total_cmp(&b.time));
            let text = |field| sky.find_text(field).unwrap_or_default().to_owned();
            let sprite = |texture, radius, size| SkySprite {
                texture: text(texture),
                radius: sky.find_f32(radius).unwrap_or_default(),
                half_size: sky.find_f32(size).unwrap_or_default(),
            };
            Ok(Self {
                dome: text("skyDomeMesh"),
                sun_sprite: sprite("SunTexture", "SunRadius", "SunScaleVal"),
                moon_sprite: sprite("MoonTexture", "MoonRadius", "MoonScaleVal"),
                sun: read_body(bodies.object("InfoSun")?)?,
                moon: read_body(bodies.object("InfoMoon")?)?,
                colours,
            })
        })
    }
}

fn read_body(body: View) -> Result<SkyBody, Error> {
    Ok(SkyBody {
        rise: read_time(body.object("RiseTime")?)?,
        set: read_time(body.object("SetTime")?)?,
        azimuth: body.f32("AzimuthAngle")?,
    })
}

fn read_time(time: View) -> Result<f32, Error> {
    let seconds = time.i32("_iHour")? * 3600
        + time.i32("_iMinute")? * 60
        + time.find_i32("_iSeconds").unwrap_or_default();
    Ok(seconds as f32)
}

pub(crate) fn read_colour(object: View, field: &'static str) -> Result<Rgb, Error> {
    let colour = object.object(field)?;
    Ok([
        colour.f32("Red")?,
        colour.f32("Green")?,
        colour.f32("Blue")?,
    ])
}

fn read_colours(entry: View) -> Result<SkyColours, Error> {
    let colour = |field| read_colour(entry, field);
    Ok(SkyColours {
        time: read_time(entry.object("Time")?)?,
        upper_sky: colour("UpperSkyColour")?,
        lower_sky: colour("LowerSkyColour")?,
        sun_light: colour("SunLightColour")?,
        moon_light: colour("MoonLightColour")?,
        back_fill: colour("BackFillColour")?,
        up_light: colour("UplightColour")?,
        ambient: colour("AmbientColour")?,
        sun_glare: colour("SunGlareColour")?,
        glare_amount: entry.f32("SunGlareAmount")?,
        gradient_height: entry.f32("SkyGradientHeight")?,
        cloud: colour("CloudColour")?,
        fog: colour("FogColour")?,
        fog_start: entry.f32("FogStart")?,
        fog_end: entry.f32("FogEnd")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn time(name: &str, hour: i32) -> String {
        format!(
            "<{name}><sTimeOfDay><_iHour d:type=\"sInt32\">{hour}</_iHour><_iMinute d:type=\"sInt32\">30</_iMinute>\
             <_iSeconds d:type=\"sInt32\">0</_iSeconds></sTimeOfDay></{name}>"
        )
    }

    fn entry(name: &str, hour: i32) -> String {
        let colours: String = [
            "UpperSkyColour",
            "LowerSkyColour",
            "SunLightColour",
            "MoonLightColour",
            "BackFillColour",
            "UplightColour",
            "AmbientColour",
            "SunGlareColour",
            "CloudColour",
            "FogColour",
        ]
        .iter()
        .map(|field| {
            format!("<{field}><cHcColour><Red d:type=\"sFloat32\">0.5</Red><Green d:type=\"sFloat32\">0.25</Green><Blue d:type=\"sFloat32\">1</Blue></cHcColour></{field}>")
        })
        .collect();
        format!(
            "<{name}><cTODColour>{}{colours}<SunGlareAmount d:type=\"sFloat32\">100</SunGlareAmount><SkyGradientHeight d:type=\"sFloat32\">35</SkyGradientHeight><FogStart d:type=\"sFloat32\">10</FogStart><FogEnd d:type=\"sFloat32\">20</FogEnd></cTODColour></{name}>",
            time("Time", hour)
        )
    }

    #[test]
    fn reads_bodies_and_colours_in_order_of_time() {
        let body = format!(
            "<sSkyBodyInfo>{}{}<AzimuthAngle d:type=\"sFloat32\">-1</AzimuthAngle></sSkyBodyInfo>",
            time("RiseTime", 5),
            time("SetTime", 21)
        );
        let text = format!(
            "<cBlueprintLoader xmlns:d=\"http://www.kuju.com/TnT/2003/Delta\"><Blueprint><cSkyInfoBP><SkyTimeInfo><cSkyTimeInfo>\
             <InfoSun>{body}</InfoSun><InfoMoon>{body}</InfoMoon></cSkyTimeInfo></SkyTimeInfo>\
             <skyDomeMesh>a\\[00]sky</skyDomeMesh><SunTexture>a\\sun</SunTexture>\
             <SunRadius d:type=\"sFloat32\">35</SunRadius><SunScaleVal d:type=\"sFloat32\">5</SunScaleVal>\
             {}{}</cSkyInfoBP></Blueprint></cBlueprintLoader>",
            entry("NoonTOD", 12),
            entry("MidnightTOD", 0)
        );
        let sky = SkyBlueprint::read(text.as_bytes()).unwrap();
        assert_eq!(sky.dome, "a\\[00]sky");
        let sun = &sky.sun_sprite;
        assert_eq!((sun.radius, sun.half_size), (35.0, 5.0));
        assert_eq!(sky.colours[0].gradient_height, 35.0);
        assert_eq!(sky.sun.rise, 5.5 * 3600.0);
        assert_eq!(sky.moon.azimuth, -1.0);
        assert_eq!(sky.colours[0].time, 1800.0);
        assert_eq!(sky.colours[1].ambient, [0.5, 0.25, 1.0]);
    }
}
