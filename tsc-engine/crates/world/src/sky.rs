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
    pub fog: Rgb,
    /// Metres.
    pub fog_start: f32,
    pub fog_end: f32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SkyBlueprint {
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
            Ok(Self {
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
            "FogColour",
        ]
        .iter()
        .map(|field| {
            format!("<{field}><cHcColour><Red d:type=\"sFloat32\">0.5</Red><Green d:type=\"sFloat32\">0.25</Green><Blue d:type=\"sFloat32\">1</Blue></cHcColour></{field}>")
        })
        .collect();
        format!(
            "<{name}><cTODColour>{}{colours}<FogStart d:type=\"sFloat32\">10</FogStart><FogEnd d:type=\"sFloat32\">20</FogEnd></cTODColour></{name}>",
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
             {}{}</cSkyInfoBP></Blueprint></cBlueprintLoader>",
            entry("NoonTOD", 12),
            entry("MidnightTOD", 0)
        );
        let sky = SkyBlueprint::read(text.as_bytes()).unwrap();
        assert_eq!(sky.sun.rise, 5.5 * 3600.0);
        assert_eq!(sky.moon.azimuth, -1.0);
        assert_eq!(sky.colours[0].time, 1800.0);
        assert_eq!(sky.colours[1].ambient, [0.5, 0.25, 1.0]);
    }
}
