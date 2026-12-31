//! The rain and snow round the camera (specs: `environment.md` "Rain and snow", `silverlining.md`
//! "Rain, sleet and snow").

use assets::Library;
use environment::Conditions;
use glam::{DVec3, Mat3, Vec3};
use render::{Camera, Precipitation, Renderer};

mod game;
mod library;
mod pictures;

/// A box that no rain or snow gets into, such as a tunnel's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shelter {
    pub centre: DVec3,
    /// The directions of its sides, as long as the object is scaled.
    pub axes: Mat3,
    /// Half its size along each of them, metres.
    pub half: Vec3,
}

impl Shelter {
    pub fn contains(&self, place: DVec3) -> bool {
        let off = (place - self.centre).as_vec3();
        let along = |axis: Vec3| off.dot(axis) / axis.length_squared().max(1e-6);
        let axes = [self.axes.x_axis, self.axes.y_axis, self.axes.z_axis];
        let places = Vec3::from(axes.map(along)).abs();
        places.cmple(self.half).all()
    }

    /// Whether some of it may be within `reach` metres of `place`.
    pub fn is_near(&self, place: DVec3, reach: f32) -> bool {
        let far = (self.axes * self.half).length().max(self.half.length()) + reach;
        (place - self.centre).length_squared() <= f64::from(far).powi(2)
    }
}

/// How the camera got here since the last frame.
struct Step {
    /// Seconds.
    seconds: f32,
    eye: DVec3,
    /// Metres the camera moved.
    moved: Vec3,
    forward: Vec3,
}

/// Numbers that look random, the same on every run.
#[derive(Debug)]
struct Dice(u32);

impl Dice {
    /// From 0 up to 1.
    fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / 16_777_216.0
    }

    fn place(&mut self) -> Vec3 {
        Vec3::new(self.roll(), self.roll(), self.roll())
    }
}

/// Which picture the renderer was last given.
#[derive(Debug, PartialEq, Eq)]
enum Picture {
    /// A legacy weather's `TextureID`.
    Game(String),
    Library,
}

/// All that falls, and where it has got to.
#[derive(Debug, Default)]
pub(super) struct Falling {
    game: game::Drops,
    library: library::Drops,
    /// Seconds that have passed since the last frame.
    pending: f32,
    /// Where the camera was then.
    eye: Option<DVec3>,
    given: Option<Picture>,
    /// Whether that picture could be had.
    loaded: bool,
}

impl Falling {
    /// Lets `seconds` pass before the next frame.
    pub fn advance(&mut self, seconds: f32) {
        self.pending += seconds;
    }

    /// What falls round the camera now. Call it once a frame.
    pub fn frame(
        &mut self,
        conditions: &Conditions,
        camera: &Camera,
        shelters: &[Shelter],
        sheltered: bool,
    ) -> Option<Precipitation> {
        /// Metres in a frame beyond which the camera has jumped and not moved.
        const JUMP: f32 = 20.0;
        let eye = camera.position;
        let moved = self
            .eye
            .map_or(Vec3::ZERO, |before| (eye - before).as_vec3());
        self.eye = Some(eye);
        let step = Step {
            seconds: std::mem::take(&mut self.pending),
            eye,
            moved: if moved.length() < JUMP {
                moved
            } else {
                Vec3::ZERO
            },
            forward: camera.forward(),
        };
        let found = match &conditions.look {
            Some(look) => self.game.frame(conditions, look, &step, shelters),
            // The library draws nothing at all while the camera is in a shelter.
            None if sheltered => return None,
            None => self.library.frame(conditions, &step),
        };
        (self.loaded && !found.drops.is_empty()).then_some(found)
    }

    /// Gives the renderer the picture of what falls in `conditions`, if it has not got it.
    /// `texture` is a legacy weather's `TextureID`, empty for none.
    pub fn prepare(
        &mut self,
        library: &Library,
        renderer: &mut Renderer,
        conditions: &Conditions,
        texture: &str,
    ) {
        let falls = conditions.falls;
        let wanted = if conditions.look.is_some() {
            Picture::Game(texture.to_owned())
        } else if falls.rain + falls.sleet + falls.snow > 0.0 {
            Picture::Library
        } else {
            return;
        };
        if self.given.as_ref() == Some(&wanted) {
            return;
        }
        let picture = match &wanted {
            Picture::Game(name) if name.is_empty() => None,
            Picture::Game(name) => {
                let read = library
                    .find_texture("", name)
                    .and_then(|path| assets::read_file(path).ok())
                    .and_then(|bytes| assets::read_texture(&bytes).ok());
                if read.is_none() {
                    eprintln!("precipitation picture not read: {name}");
                }
                read
            }
            Picture::Library => {
                // Beside `Assets`.
                let game = library.root().parent().unwrap_or(library.root());
                let pictures = pictures::Pictures::read(game);
                self.library.brightness = pictures.brightness;
                Some(pictures.sheet)
            }
        };
        self.loaded = picture.is_some();
        renderer.set_precipitation_picture(picture.as_ref());
        self.given = Some(wanted);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shelter_is_a_turned_box() {
        let shelter = Shelter {
            centre: DVec3::new(100.0, 5.0, 0.0),
            axes: Mat3::from_rotation_y(std::f32::consts::FRAC_PI_2),
            half: Vec3::new(2.0, 5.0, 40.0),
        };
        assert!(shelter.contains(DVec3::new(139.0, 9.0, 1.0)));
        assert!(!shelter.contains(DVec3::new(100.0, 9.0, 39.0)));
        assert!(!shelter.contains(DVec3::new(100.0, 11.0, 0.0)));
        assert!(shelter.is_near(DVec3::new(170.0, 5.0, 0.0), 40.0));
        assert!(!shelter.is_near(DVec3::new(200.0, 5.0, 0.0), 40.0));
    }
}
