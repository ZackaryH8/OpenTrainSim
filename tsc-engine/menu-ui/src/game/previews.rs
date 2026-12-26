//! The consist editor's pictures of vehicles. The game draws their models into named pictures of
//! the movie; here the viewer draws them, one after another in the background.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use assets::Library;
use image::{Rgba, RgbaImage, imageops};
use ruffle_core::external::Value;
use world::{BlueprintId, VehicleBlueprint};

use super::values::text;
use super::{Game, pictures};

/// Degrees round the vehicle that the pictures are taken from: 0 is ahead of it, and less than
/// that puts its front on the left, where a consist's front is.
const SIDE: i32 = -65;
const TURNED: i32 = SIDE + 180;
/// The large picture turns in steps of this many degrees.
const STEP: i32 = 6;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Shot {
    id: BlueprintId,
    angle: i32,
}

#[derive(Default)]
struct Work {
    /// What each picture of the movie is to show.
    wanted: HashMap<String, Shot>,
    /// The pictures still to be made, by their names in the movie.
    waiting: VecDeque<String>,
}

#[derive(Default)]
struct Shared {
    work: Mutex<Work>,
    more: Condvar,
    /// Whether a picture has changed since the menu was last drawn.
    changed: AtomicBool,
}

#[derive(Default)]
pub struct Previews {
    shared: Option<Arc<Shared>>,
    /// The vehicle of the large picture, the picture's name and how far it is turned.
    live: Option<BlueprintId>,
    live_picture: Option<String>,
    turn: i32,
}

impl Previews {
    pub fn changed(&self) -> bool {
        let shared = self.shared.as_ref();
        shared.is_some_and(|shared| shared.changed.swap(false, Ordering::Relaxed))
    }

    fn show(&mut self, assets: &Path, picture: &str, shot: Shot) {
        let shared = self.shared.get_or_insert_with(|| {
            let shared = Arc::new(Shared::default());
            let (own, library) = (shared.clone(), Library::new(assets));
            std::thread::spawn(move || run(&own, &library));
            shared
        });
        let mut work = shared.work.lock().unwrap();
        let before = work.wanted.insert(picture.to_owned(), shot.clone());
        if before.as_ref() == Some(&shot) {
            return;
        }
        // Not another vehicle's picture while this one's is being made.
        if before.is_none_or(|before| before.id != shot.id)
            && let Some((width, height)) = ruffle_core::picture_size(picture)
        {
            ruffle_core::set_picture(picture, vec![0; width as usize * height as usize * 4]);
        }
        if !work.waiting.iter().any(|name| name == picture) {
            work.waiting.push_back(picture.to_owned());
        }
        shared.more.notify_one();
    }
}

fn run(shared: &Shared, library: &Library) {
    let mut made: HashMap<Shot, Option<RgbaImage>> = HashMap::new();
    let mut models = HashMap::new();
    loop {
        let (picture, shot) = {
            let mut work = shared.work.lock().unwrap();
            loop {
                let next = work.waiting.pop_front();
                if let Some(name) = next
                    && let Some(shot) = work.wanted.get(&name)
                {
                    break (name.clone(), shot.clone());
                }
                work = shared.more.wait(work).unwrap();
            }
        };
        if made.len() > 200 {
            made.clear();
        }
        let image = made.entry(shot.clone()).or_insert_with(|| {
            let model = models
                .entry(shot.id.clone())
                .or_insert_with(|| model(library, &shot.id));
            let (model, length) = model.as_ref()?;
            draw(model, *length, shot.angle)
        });
        // The movie may want something else there by now.
        let work = shared.work.lock().unwrap();
        if work.wanted.get(&picture) == Some(&shot)
            && let Some(image) = image
            && let Some(size) = ruffle_core::picture_size(&picture)
        {
            ruffle_core::set_picture(&picture, fitted(image, size));
            shared.changed.store(true, Ordering::Relaxed);
        }
    }
}

/// The model of a vehicle and the vehicle's length.
fn model(library: &Library, id: &BlueprintId) -> Option<(PathBuf, f32)> {
    let bytes = library.read_blueprint(&id.provider, &id.product, &id.path)?;
    let vehicle = VehicleBlueprint::read(&bytes.ok()?).ok()?;
    let (model, _) = library.find_model(&vehicle.geometry)?;
    let length = (vehicle.front_pivot - vehicle.back_pivot).abs();
    Some((model, length.clamp(4.0, 60.0)))
}

/// Has the viewer draw a model, and cuts out what is not background.
fn draw(model: &Path, length: f32, angle: i32) -> Option<RgbaImage> {
    let file = pictures::cache_folder()?.join(format!("preview-{}.png", std::process::id()));
    std::fs::create_dir_all(file.parent()?).ok()?;
    let round = (angle as f32).to_radians();
    // Far off with a narrow view, so that the near end is not much larger.
    let (away, up) = (length * 2.0 + 6.0, 1.8);
    let (rise, middle) = (away * 0.13, up);
    let camera = format!(
        "{},{},{},{},{}",
        away * round.sin(),
        middle + rise,
        away * round.cos(),
        angle + 180,
        -(rise / away).atan().to_degrees(),
    );
    let drawn = Command::new(crate::viewer())
        .arg(model)
        .args(["-SetFOV=30", "--camera", &camera, "--screenshot"])
        .arg(&file)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let image = image::open(&file).ok().map(|image| image.into_rgba8());
    let _ = std::fs::remove_file(&file);
    if !drawn.ok()?.success() {
        return None;
    }
    cut_out(image?)
}

/// How dark a pixel's shadow on the background is; `None` for a pixel of the vehicle.
fn shade(pixel: &Rgba<u8>, background: &Rgba<u8>) -> Option<u8> {
    let share = |i: usize| f32::from(pixel[i]) / f32::from(background[i]).max(1.0);
    let shares = [share(0), share(1), share(2)];
    let most = shares.iter().copied().fold(0.0, f32::max);
    let least = shares.iter().copied().fold(f32::MAX, f32::min);
    // The background is blue, which hardly anything of a vehicle is in just that way.
    (most <= 1.0 && most > 0.25 && most - least < 0.04).then_some(((1.0 - most) * 255.0) as u8)
}

/// Takes the plain background away and what is empty around the rest.
fn cut_out(mut image: RgbaImage) -> Option<RgbaImage> {
    let background = *image.get_pixel(0, 0);
    let (mut left, mut top, mut right, mut bottom) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        if let Some(shade) = shade(pixel, &background) {
            *pixel = Rgba([0, 0, 0, shade]);
        }
        if pixel[3] > 0 {
            (left, right) = (left.min(x), right.max(x));
            (top, bottom) = (top.min(y), bottom.max(y));
        }
    }
    if right < left {
        return None;
    }
    let size = (right - left + 1, bottom - top + 1);
    Some(imageops::crop_imm(&image, left, top, size.0, size.1).to_image())
}

/// The picture as large as it goes in the middle of `size`, a little off the edges.
fn fitted(image: &RgbaImage, (width, height): (u32, u32)) -> Vec<u8> {
    let share = |of: u32, by: u32| of as f32 * 0.94 / by as f32;
    let scale = share(width, image.width()).min(share(height, image.height()));
    let side = |of: u32| ((of as f32 * scale) as u32).max(1);
    let (wide, tall) = (side(image.width()), side(image.height()));
    let small = imageops::resize(image, wide, tall, imageops::FilterType::Triangle);
    let mut whole = RgbaImage::new(width, height);
    let (x, y) = ((width - wide) / 2, (height - tall) / 2);
    imageops::replace(&mut whole, &small, x.into(), y.into());
    for Rgba([r, g, b, a]) in whole.pixels_mut() {
        for part in [r, g, b] {
            *part = (u16::from(*part) * u16::from(*a) / 255) as u8;
        }
    }
    whole.into_raw()
}

impl Game {
    /// Answers a call about the pictures of vehicles; `None` for any other.
    pub(super) fn previews(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        let id = || BlueprintId {
            provider: text(args.first()).to_owned(),
            product: text(args.get(1)).to_owned(),
            path: text(args.get(2)).to_owned(),
        };
        let assets = self.library.root();
        Some(match name {
            // The picture can be put in place at once; it fills in when it is ready.
            "RequestPreviewImage" => true.into(),
            // The vehicle, a size, whether it is turned round, and the movie's picture.
            "ReplacePreviewImage" => {
                let turned = matches!(args.get(5), Some(Value::Bool(true)));
                let angle = if turned { TURNED } else { SIDE };
                let shot = Shot { id: id(), angle };
                self.previews.show(assets, text(args.get(6)), shot);
                Value::Undefined
            }
            "RequestLivePreviewImage" => {
                self.previews.live = Some(id());
                self.replies.push("replaceLiveImage".to_owned());
                Value::Undefined
            }
            "ReplaceLivePreviewImage" => {
                self.previews.live_picture = Some(text(args.first()).to_owned());
                self.show_live();
                Value::Undefined
            }
            // Degrees up, 0, radians round, and the angle of the view.
            "RotateLivePreview" => {
                if let Some(Value::Number(round)) = args.get(2) {
                    self.previews.turn = (round.to_degrees() as i32 / STEP * STEP).rem_euclid(360);
                    self.show_live();
                }
                Value::Undefined
            }
            "FreeLivePreviewImage" => Value::Undefined,
            _ => return None,
        })
    }

    fn show_live(&mut self) {
        let previews = &mut self.previews;
        if let (Some(id), Some(picture)) = (previews.live.clone(), previews.live_picture.clone()) {
            let angle = SIDE + previews.turn;
            previews.show(self.library.root(), &picture, Shot { id, angle });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_background_goes_and_the_rest_fits() {
        let mut image = RgbaImage::from_pixel(40, 30, Rgba([158, 183, 209, 255]));
        for (x, y) in [(10, 5), (19, 9)] {
            image.put_pixel(x, y, Rgba([200, 0, 0, 255]));
        }
        let cut = cut_out(image).unwrap();
        assert_eq!(cut.dimensions(), (10, 5));
        assert_eq!(cut.get_pixel(1, 0)[3], 0);
        let shown = fitted(&cut, (100, 100));
        assert_eq!(shown.len(), 100 * 100 * 4);
        // Nothing is stretched, so there is room above.
        assert!(shown[..100 * 20 * 4].iter().all(|&part| part == 0));
    }

    #[test]
    fn an_empty_picture_is_none() {
        assert!(cut_out(RgbaImage::new(4, 4)).is_none());
    }
}
