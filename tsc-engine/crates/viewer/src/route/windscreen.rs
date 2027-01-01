//! Rain on the windows of the vehicle looked from, in its cab and its passenger view.
//!
//! Spec: `tsc-spec/specs/windscreen-rain.md`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use assets::Library;
use environment::windscreen::{Rain, Shower, Step, on_glass};
use glam::{DVec3, Mat3, Vec3};
use render::{GlassPane, GlassStep, GpuTexture, PANES, Uploader};
use script::VehicleObject;
use world::WiperPair;

use super::Train;
use crate::surroundings::Surroundings;

/// How much of the wind's speed pushes the water.
const WIND_SHARE: f32 = 0.1;

/// The pictures of a pane: when its blades pass where, and which way the glass faces.
#[derive(Default)]
struct Pane {
    mask: Option<GpuTexture>,
    normals: Option<GpuTexture>,
}

/// The windows that rain is on: those of the vehicle last looked from, also while the camera is
/// outside. Going to another one dries them.
pub(super) struct Windscreens {
    vehicle: Option<Rc<RefCell<VehicleObject>>>,
    rain: Rain,
    panes: Vec<Pane>,
    /// Brings the panes with their pictures, while those are read. Until then the panes stay dry.
    reading: Option<Receiver<Vec<Pane>>>,
    /// Where the blades were at the last step.
    blades: [[f32; 2]; PANES],
    /// Where the vehicle was, and its speed in the world's axes.
    before: Option<DVec3>,
    velocity: Vec3,
    /// A step that has not been drawn yet, and the one that is drawn in this frame.
    due: Option<Moved>,
    shown: Option<Moved>,
}

impl Default for Windscreens {
    fn default() -> Self {
        // Until the camera has been in a vehicle there are no panes.
        let mut due = Moved::default();
        due.step.anew = true;
        Self {
            vehicle: None,
            rain: Rain::default(),
            panes: Vec::new(),
            reading: None,
            blades: Default::default(),
            before: None,
            velocity: Vec3::ZERO,
            due: Some(due),
            shown: None,
        }
    }
}

/// A step, and what the windows did in it.
#[derive(Default)]
struct Moved {
    step: Step,
    blades: [[[f32; 2]; 2]; PANES],
    axes: Mat3,
    air: Vec3,
}

impl Windscreens {
    /// Goes to a vehicle with these wipers. Its panes get their pictures later:
    /// see [`take_pictures`](Self::take_pictures).
    fn enter(&mut self, library: &Arc<Library>, uploader: &Uploader, pairs: &[WiperPair]) {
        let pairs = &pairs[..pairs.len().min(PANES)];
        self.panes = pairs.iter().map(|_| Pane::default()).collect();
        self.rain.enter(self.panes.len());
        self.before = None;
        self.velocity = Vec3::ZERO;
        // What is still read for the vehicle before goes nowhere.
        self.reading = (!pairs.is_empty()).then(|| {
            let (send, reading) = channel();
            let (library, uploader, pairs) = (library.clone(), uploader.clone(), pairs.to_vec());
            std::thread::spawn(move || {
                let read = |name: &str| read(&library, &uploader, name);
                let panes = pairs.iter().map(|pair| Pane {
                    mask: read(&pair.mask),
                    normals: read(&pair.normals),
                });
                let _ = send.send(panes.collect());
            });
            reading
        });
    }

    /// Gives the panes their pictures if they have been read. With `wait`, they have them
    /// afterwards.
    fn take_pictures(&mut self, wait: bool) {
        let Some(reading) = &self.reading else { return };
        let read = if wait {
            reading.recv().map_err(|_| TryRecvError::Disconnected)
        } else {
            reading.try_recv()
        };
        match read {
            Ok(panes) => self.panes = panes,
            Err(TryRecvError::Empty) => return,
            // They go without.
            Err(TryRecvError::Disconnected) => {}
        }
        self.reading = None;
    }

    /// Notes that the vehicle got to `place` in `seconds`.
    fn run(&mut self, seconds: f64, place: DVec3) {
        /// No train is as fast, metres a second: it was put somewhere else.
        const FASTEST: f32 = 200.0;
        if seconds <= 0.0 {
            return;
        }
        let before = self.before.replace(place);
        let velocity = before.map(|before| ((place - before) / seconds).as_vec3());
        let velocity = velocity.filter(|velocity| velocity.length() < FASTEST);
        self.velocity = velocity.unwrap_or_default();
    }

    /// Lets it rain for `seconds` on glass in a model with these `axes`.
    fn advance(&mut self, seconds: f64, axes: Mat3, surroundings: &Surroundings) {
        let conditions = surroundings.conditions();
        let shower = Shower {
            density: on_glass(conditions),
            sheltered: surroundings.sheltered(),
            boost: conditions.glass_boost,
        };
        let Some(step) = self.rain.advance(seconds as f32, shower) else {
            return;
        };
        let mut blades = [[[0.0; 2]; 2]; PANES];
        let vehicle = self.vehicle.as_ref().map(|vehicle| vehicle.borrow());
        for (pair, pane) in self.panes.iter().enumerate() {
            // Only a pane with a mask looks at its blades.
            if pane.mask.is_none() {
                continue;
            }
            for blade in 0..2 {
                let place = vehicle.as_ref();
                let place = place.and_then(|own| own.wiper(pair as i32, blade as i32));
                let place = place.unwrap_or(0.0);
                let before = std::mem::replace(&mut self.blades[pair][blade], place);
                blades[pair][blade] = [before, place];
            }
        }
        drop(vehicle);
        let (sine, cosine) = conditions.wind_direction.sin_cos();
        let wind = Vec3::new(sine, 0.0, cosine) * conditions.wind_speed * WIND_SHARE;
        // What was not drawn has still happened.
        let mut moved = Moved {
            step,
            blades,
            axes,
            air: wind - self.velocity,
        };
        if let Some(missed) = self.due.take() {
            moved.step.anew |= missed.step.anew;
            let mut before = missed.step.before;
            before.extend(missed.step.landing.into_iter().flatten());
            before.append(&mut moved.step.before);
            moved.step.before = before;
            for (now, before) in moved.blades.iter_mut().zip(missed.blades) {
                now[0][0] = before[0][0];
                now[1][0] = before[1][0];
            }
        }
        self.due = Some(moved);
    }

    /// What the water does in this frame: see [`Train::ready_windows`].
    pub fn step(&self) -> Option<GlassStep<'_>> {
        let moved = self.shown.as_ref()?;
        let landing = moved.step.landing.iter().zip(moved.blades);
        let panes = self.panes.iter().zip(landing);
        Some(GlassStep {
            anew: moved.step.anew,
            cells: self.rain.cells(),
            before: &moved.step.before,
            panes: panes
                .map(|(pane, (landing, blades))| GlassPane {
                    mask: pane.mask.as_ref(),
                    normals: pane.normals.as_ref(),
                    landing,
                    blades,
                })
                .collect(),
            axes: moved.axes,
            air: moved.air,
            density: moved.step.density,
            evaporation: moved.step.evaporation,
        })
    }
}

/// The texture with this name in full size, as its numbers are no colours.
fn read(library: &Library, uploader: &Uploader, name: &str) -> Option<GpuTexture> {
    if name.is_empty() {
        return None;
    }
    let read = || -> crate::loader::Result<_> {
        let path = library.find_texture("", name).ok_or("not found")?;
        let texture = assets::read_texture(&assets::read_file(&path)?)?;
        Ok(uploader
            .whole_texture(&texture)
            .ok_or("does not fit the GPU")?)
    };
    read()
        .inspect_err(|error| eprintln!("wiper texture {name}: {error}"))
        .ok()
}

impl Train {
    /// The axes of the model that the windows of a vehicle are seen in: its passenger view if the
    /// camera is `inside` that, else its cab.
    fn window_axes(&self, index: usize, inside: Option<(usize, bool)>) -> Option<Mat3> {
        let in_cab = inside != Some((index, false)) && self.seen_cab().vehicle == index;
        let place = if in_cab {
            self.cab_placement()
        } else {
            self.stock.cars.get(index)?.place
        };
        Some(place?.axes)
    }

    /// Lets it rain on the windows for `seconds`.
    pub(super) fn wet_windows(
        &mut self,
        seconds: f64,
        inside: Option<(usize, bool)>,
        surroundings: &Surroundings,
    ) {
        let Some(drive) = &self.drive else { return };
        // The step that dries the panes takes no time, and does not need the pictures.
        if seconds > 0.0 && self.windows.reading.is_some() {
            return;
        }
        let vehicle = self.windows.vehicle.as_ref();
        let Some(index) = vehicle.and_then(|own| drive.place_of(own)) else {
            return;
        };
        let place = self.stock.cars.get(index).and_then(|car| car.place);
        let (Some(place), Some(axes)) = (place, self.window_axes(index, inside)) else {
            return;
        };
        self.windows.run(seconds, place.position);
        self.windows.advance(seconds, axes, surroundings);
    }

    /// Makes ready what the water does in this frame, once. If the camera has got `inside`
    /// another vehicle, its windows are the ones that get wet from now on, or once their pictures
    /// are read if it does not `wait` for them.
    pub(super) fn ready_windows(
        &mut self,
        library: &Arc<Library>,
        uploader: &Uploader,
        inside: Option<(usize, bool)>,
        surroundings: &Surroundings,
        wait: bool,
    ) {
        self.windows.take_pictures(wait);
        if let (Some(drive), Some((index, _))) = (&self.drive, inside)
            && let Some(vehicle) = drive.vehicle(index)
            && !(self.windows.vehicle.as_ref()).is_some_and(|own| Rc::ptr_eq(own, vehicle))
        {
            self.windows.vehicle = Some(vehicle.clone());
            let pairs = drive.wiper_pairs(index);
            self.windows.enter(library, uploader, pairs);
            if wait {
                self.windows.take_pictures(true);
            }
            self.wet_windows(0.0, inside, surroundings);
        }
        self.windows.shown = self.windows.due.take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panes_wait_for_their_pictures_without_holding_anything_up() {
        let (send, reading) = channel();
        let mut windows = Windscreens {
            reading: Some(reading),
            ..Default::default()
        };
        windows.take_pictures(false);
        assert!(windows.reading.is_some() && windows.panes.is_empty());
        send.send(vec![Pane::default(), Pane::default()]).unwrap();
        windows.take_pictures(false);
        assert!(windows.reading.is_none());
        assert_eq!(windows.panes.len(), 2);
    }

    #[test]
    fn panes_whose_pictures_never_come_go_without() {
        let (_, reading) = channel();
        let mut windows = Windscreens {
            panes: vec![Pane::default()],
            reading: Some(reading),
            ..Default::default()
        };
        windows.take_pictures(true);
        assert!(windows.reading.is_none());
        assert_eq!(windows.panes.len(), 1);
    }
}
