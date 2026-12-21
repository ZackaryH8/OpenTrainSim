use std::path::PathBuf;

use glam::DVec3;
use render::Camera;

use crate::hud::Mode;

pub const USAGE: &str = "\
usage: viewer MODEL.GeoPcDx [options]
       viewer RailWorks/Content/Routes/ID [options]

  --camera X,Y,Z,YAW,PITCH   start here (metres, degrees) instead of beside the model or above
                             the track. On a route, Y counts from the ground
  --distance KILOMETRES      how far to see on a route (4)
  --hide NODE[,NODE...]      leave out these nodes of a model and everything attached to them
  --set CONTROL=VALUE        set a control of the driven vehicle at the start (e.g. DoorsOpenCloseLeft=1);
                             may be given more than once
  --anim FILE.ban[@SECONDS]  pose a model as this animation is SECONDS in (0); may be given more than once
  --train MODEL.GeoPcDx      on a route, run this model along the track from the start point
  --speed METRES_PER_SECOND  how fast the train runs; negative goes the other way (20)
  --loco VEHICLE.bin         drive the --train: its blueprint (mass, resistance, electric engine)
                             sets how it moves, and --speed is not used
  --consist TRAIN.bin        on a route, start this ready-made train (from a pack's PreLoad folder)
                             at a spawn point, and drive it. Without --consist (and --loco), a
                             menu in the window picks a scenario, a start and a train
  --scenario NAME            with --consist: the scenario, by the start of its folder name
                             (the first with a spawn point)
  --spawn N                  with --consist: which spawn point of the scenario, from 0 (0)
  --cab                      start in the driver's seat (V in the window)
  --throttle 0..1            the throttle to start with when driving (0)
  --time SECONDS             start animated textures this far in
  --panel PORT               serve the browser control panel on this port (8787), 0 for none
  --hud full|minimal|off     which HUD a driven train starts with (full)
  --screenshot FILE.png      save one picture instead of opening a window

In the window: hold a mouse button and move to look, W A S D to fly, E and Q for up and
down, Shift for faster, Escape to quit.
Following a train (C): hold a mouse button to turn round it, the wheel zooms the lens, Up and
Down move nearer and further, Left and Right turn, Shift for faster; with Control, Up and Down
tilt and Left and Right look at the next vehicle.
Menu: Up and Down choose, Enter goes on, Backspace goes back, Escape closes it. M opens it again.
Driving (--loco or a menu train): hold Up or Down to move the throttle lever (the train's combined throttle
and brake, or its throttle), let go to settle in a notch; ' and ; apply and release a separate
train brake; X returns the lever to 0, R changes the reverser (forwards, neutral, backwards),
F4 shows or hides the full HUD, F3 the minimal one, F5 (with the HUD off) engine information;
C follows the train with the camera, V looks from the driver's seat (hold the right mouse
button to look around). In the cab, point at a lever or switch to see its name, click a button
or switch, and drag a lever with the left button.";

#[derive(Debug, PartialEq)]
pub struct Args {
    /// A model, or the folder of a route.
    pub path: PathBuf,
    /// Metres.
    pub distance: f64,
    pub camera: Option<Camera>,
    pub hidden: Vec<String>,
    /// Animation files, each with the second to pose the model at.
    pub poses: Vec<(PathBuf, f32)>,
    /// Controls to set on the driven vehicle at the start.
    pub set: Vec<(String, f32)>,
    pub time: f64,
    pub train: Option<PathBuf>,
    /// Metres per second.
    pub speed: f64,
    /// A vehicle blueprint to drive `train` with.
    pub loco: Option<PathBuf>,
    /// 0 to 1.
    pub throttle: f32,
    /// A ready-made train to start at a spawn point.
    pub consist: Option<PathBuf>,
    /// The start of a scenario folder's name.
    pub scenario: Option<String>,
    /// Which spawn point of the scenario.
    pub spawn: usize,
    pub screenshot: Option<PathBuf>,
    /// Start in the driver's seat.
    pub cab: bool,
    /// The HUD to start with.
    pub hud: Mode,
    /// Where the control panel listens; 0 for nowhere.
    pub panel: u16,
}

/// Vertical field of view in radians.
pub const FOV: f32 = 0.8;

/// `None` if the user asked for help.
pub fn parse(mut args: impl Iterator<Item = String>) -> Result<Option<Args>, String> {
    let (mut path, mut camera, mut hidden, mut screenshot) = (None, None, Vec::new(), None);
    let (mut poses, mut set) = (Vec::new(), Vec::new());
    let (mut panel, mut cab, mut hud) = (8787, false, Mode::Full);
    let (mut time, mut distance) = (0.0, 4000.0);
    let (mut train, mut speed, mut loco, mut throttle) = (None, 20.0, None, 0.0);
    let (mut consist, mut scenario, mut spawn) = (None, None, 0);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--camera" => camera = Some(parse_camera(&value()?)?),
            "--hide" => hidden.extend(value()?.split(',').map(str::to_owned)),
            "--set" => {
                let text = value()?;
                let (name, number) = text
                    .split_once('=')
                    .ok_or_else(|| format!("--set needs CONTROL=VALUE, not {text:?}"))?;
                set.push((name.to_owned(), parse_number("--set", number)? as f32));
            }
            "--anim" => {
                let text = value()?;
                let (file, seconds) = match text.rsplit_once('@') {
                    Some((file, seconds)) => {
                        (file, parse_number("--anim", seconds)?.max(0.0) as f32)
                    }
                    None => (text.as_str(), 0.0),
                };
                poses.push((file.into(), seconds));
            }
            "--time" => {
                time = parse_number("--time", &value()?)?;
            }
            "--distance" => {
                let kilometres = parse_number("--distance", &value()?)?;
                distance = kilometres.clamp(0.0, 30.0) * 1000.0;
            }
            "--train" => train = Some(value()?.into()),
            "--speed" => speed = parse_number("--speed", &value()?)?,
            "--throttle" => {
                throttle = parse_number("--throttle", &value()?)?.clamp(0.0, 1.0) as f32
            }
            "--cab" => cab = true,
            "--loco" => loco = Some(value()?.into()),
            "--consist" => consist = Some(value()?.into()),
            "--scenario" => scenario = Some(value()?),
            "--spawn" => spawn = parse_number("--spawn", &value()?)?.max(0.0) as usize,
            "--panel" => {
                let text = value()?;
                panel = text
                    .parse()
                    .map_err(|_| format!("--panel needs a port number, not {text:?}"))?;
            }
            "--hud" => {
                hud = match value()?.as_str() {
                    "full" => Mode::Full,
                    "minimal" => Mode::Minimal,
                    "off" => Mode::Off,
                    other => return Err(format!("--hud is full, minimal or off, not {other:?}")),
                };
            }
            "--screenshot" => screenshot = Some(value()?.into()),
            _ if arg.starts_with('-') => return Err(format!("unknown option {arg}")),
            _ if path.is_some() => return Err("only one thing can be shown".to_owned()),
            _ => path = Some(arg.into()),
        }
    }
    let path = path.ok_or("no model or route given")?;
    if loco.is_some() && train.is_none() {
        return Err("--loco needs --train, the model to drive".to_owned());
    }
    Ok(Some(Args {
        path,
        distance,
        camera,
        hidden,
        poses,
        set,
        time,
        train,
        speed,
        loco,
        throttle,
        consist,
        scenario,
        spawn,
        screenshot,
        cab,
        hud,
        panel,
    }))
}

fn parse_number(option: &str, text: &str) -> Result<f64, String> {
    text.parse()
        .map_err(|_| format!("{option} needs a number, not {text:?}"))
}

fn parse_camera(text: &str) -> Result<Camera, String> {
    let numbers: Result<Vec<f64>, _> = text.split(',').map(str::parse).collect();
    match numbers.as_deref() {
        Ok(&[x, y, z, yaw, pitch]) => Ok(Camera {
            position: DVec3::new(x, y, z),
            yaw: yaw.to_radians() as f32,
            pitch: pitch.to_radians() as f32,
            fov: FOV,
        }),
        _ => Err(format!("--camera needs five numbers, not {text:?}")),
    }
}

/// A view of the whole model from the front right, a little above.
pub fn default_camera(min: [f32; 3], max: [f32; 3]) -> Camera {
    let (min, max) = (
        DVec3::from(min.map(f64::from)),
        DVec3::from(max.map(f64::from)),
    );
    let radius = ((max - min).length() / 2.0).max(0.5);
    let (yaw, pitch) = (-2.2_f32, -0.2_f32);
    let mut camera = Camera {
        position: DVec3::ZERO,
        yaw,
        pitch,
        fov: FOV,
    };
    let distance = radius / f64::from(FOV / 2.0).sin() * 0.8;
    camera.position = (min + max) / 2.0 - camera.forward().as_dvec3() * distance;
    camera
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(line: &str) -> Result<Option<Args>, String> {
        parse(line.split(' ').map(str::to_owned))
    }

    #[test]
    fn reads_every_option() {
        let args = parsed(
            "a.GeoPcDx --hide b,c --screenshot d.png --time 2.5 --distance 1.5 --camera 1,2,3,90,0",
        )
        .unwrap()
        .unwrap();
        assert_eq!(args.path, PathBuf::from("a.GeoPcDx"));
        assert_eq!(args.hidden, ["b", "c"]);
        assert_eq!((args.time, args.distance), (2.5, 1500.0));
        assert_eq!(args.screenshot, Some("d.png".into()));
        let camera = args.camera.unwrap();
        assert_eq!(camera.position, DVec3::new(1.0, 2.0, 3.0));
        assert!((camera.yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
    }

    #[test]
    fn rejects_mistakes() {
        for line in [
            "--hide a",
            "a b",
            "a --what",
            "a --hide",
            "a --time x",
            "a --distance far",
            "a --speed fast",
            "a --loco b.bin",
            "a --camera 1,2",
        ] {
            assert!(parsed(line).is_err(), "{line}");
        }
    }

    #[test]
    fn default_camera_faces_the_model() {
        let camera = default_camera([-1.0, 0.0, -10.0], [1.0, 4.0, 10.0]);
        let to_centre = DVec3::new(0.0, 2.0, 0.0) - camera.position;
        assert!(to_centre.normalize().dot(camera.forward().as_dvec3()) > 0.999);
        assert!(camera.position.x > 0.0 && camera.position.z > 0.0);
    }
}
