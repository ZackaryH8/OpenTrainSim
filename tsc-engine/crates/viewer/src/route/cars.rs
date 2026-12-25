//! Where each car, bogie, coupler and lamp of a train sits in the world.

use super::*;

impl Train {
    /// Where a car stands and how far each of its bogies is turned: on its axles, or for one
    /// without bogies, on the track under its middle.
    pub(super) fn stand(&self, car: &TrainCar) -> Option<Stood> {
        let ahead = if car.flipped { -1.0 } else { 1.0 };
        let bogies: Option<Vec<_>> = car
            .gear
            .bogies
            .iter()
            .enumerate()
            .map(|(index, bogie)| {
                let previous = car.frames.get(index).copied().flatten();
                let frame = place::bogie(bogie, previous, |offset| {
                    let behind = car.origin - ahead * (bogie.pivot + offset);
                    let (position, tangent) = self.on_track(behind, car.flipped)?;
                    // The route's cant is not read yet.
                    Some(place::Axle {
                        position,
                        tangent,
                        cant: 0.0,
                    })
                })?;
                Some((bogie, frame))
            })
            .collect();
        if let Some(bogies) = bogies.filter(|bogies| !bogies.is_empty()) {
            let body = place::body(&bogies)?;
            let yaws = bogies.iter().map(|(_, frame)| place::yaw(frame, &body));
            let slopes = bogies
                .iter()
                .map(|(bogie, frame)| self.bogie_slope(car, bogie, frame))
                .collect();
            return Some(Stood {
                place: body,
                yaws: yaws.collect(),
                frames: bogies.iter().map(|(_, frame)| Some(*frame)).collect(),
                slopes,
            });
        }
        let (position, forward) = self.on_track(car.origin, car.flipped)?;
        let axes = Mat3::from_cols(Vec3::new(forward.z, 0.0, -forward.x), Vec3::Y, forward);
        Some(Stood {
            place: Placement { position, axes },
            yaws: Vec::new(),
            frames: Vec::new(),
            slopes: Vec::new(),
        })
    }

    /// The rise per metre between a bogie's first two axles, in the direction the train runs:
    /// 0 for a bogie with fewer than two (spec: Gradient). The pose already runs along them.
    pub(super) fn bogie_slope(
        &self,
        car: &TrainCar,
        bogie: &place::Bogie,
        frame: &place::Frame,
    ) -> f32 {
        let _ = self;
        if bogie.axles.len() < 2 {
            return 0.0;
        }
        let rise = frame.axes.z_axis.y;
        if car.flipped { -rise } else { rise }
    }

    /// Works out where every car stands, and turns the bogies of their models. A car that
    /// cannot be placed stays where it was.
    pub(super) fn place_cars(&mut self) {
        let stands: Vec<_> = self.cars.iter().map(|car| self.stand(car)).collect();
        for (car, stand) in self.cars.iter_mut().zip(stands) {
            let Some(Stood {
                place,
                yaws,
                frames,
                slopes,
            }) = stand
            else {
                continue;
            };
            car.place = Some(place);
            car.frames = frames;
            car.slopes = slopes;
            let Some(model) = car.model.and_then(|index| self.models.get(index)) else {
                continue;
            };
            let mut turned = false;
            for (bogie, yaw) in car.gear.bogies.iter().zip(yaws) {
                if model.has_node(&bogie.geometry) {
                    let pose = car.pose.get_or_insert_with(|| model.rest_pose());
                    let turn = Some(Quat::from_rotation_y(yaw));
                    turned |= model.pose_node(pose, &bogie.geometry, None, turn, None);
                }
            }
            if let Some(pose) = car.pose.as_mut().filter(|_| turned) {
                model.solve(pose);
            }
        }
    }

    /// The vehicles as the cameras see them, front to back.
    pub(super) fn camera_vehicles(&self) -> Vec<camera::Vehicle> {
        let vehicle = |index: usize, car: &TrainCar| {
            let [centre, width, length] = car.gear.collision;
            let driven = self.drive.as_ref().filter(|_| index == self.driver);
            Some(camera::Vehicle {
                place: car.place?,
                centre,
                width,
                length,
                ends: car.gear.ends,
                cab: driven.and_then(Drive::cab).cloned(),
                passenger: car.views.passenger.clone(),
                head_out: car.views.head_out,
            })
        };
        let Some(driver) = self
            .cars
            .get(self.driver)
            .and_then(|car| vehicle(self.driver, car))
        else {
            return Vec::new();
        };
        // A car that cannot be placed stands in for itself with no box, so that the others
        // keep their numbers.
        self.cars
            .iter()
            .enumerate()
            .map(|(index, car)| {
                vehicle(index, car).unwrap_or(camera::Vehicle {
                    length: 0.0,
                    ends: [[0.0; 2]; 2],
                    cab: None,
                    passenger: None,
                    head_out: None,
                    ..driver.clone()
                })
            })
            .collect()
    }

    /// Metres per second, positive towards the front.
    pub(super) fn signed_speed(&mut self) -> f32 {
        match &mut self.drive {
            Some(drive) => drive.gauges().speed as f32,
            None => self.speed as f32,
        }
    }

    /// Metres from the front of the train to its rear.
    pub(super) fn length(&self) -> f32 {
        self.cars
            .last()
            .map_or(0.0, |car| car.behind + car.length / 2.0)
    }

    /// The model seen from inside in this view, if the camera is in one that has been loaded.
    pub(super) fn interior(&self, (car, cab): (usize, bool)) -> Option<&GpuModel> {
        if cab {
            return self.cab.as_ref().map(|(model, _)| model);
        }
        let path = self.cars.get(car)?.views.interior.as_ref()?;
        self.interiors.get(path)?.as_ref()
    }

    /// Reads the inside of a passenger vehicle the first time it is looked from.
    pub(super) fn load_interior(&mut self, car: usize, renderer: &mut Renderer) {
        let Some(path) = self.cars.get(car).and_then(|c| c.views.interior.clone()) else {
            return;
        };
        self.interiors.entry(path).or_insert_with_key(|path| {
            open_model(path, &[], renderer)
                .inspect_err(|error| eprintln!("{error}"))
                .ok()
                .map(|(model, _)| model)
        });
    }

    /// Where each coupler model stands, in the order of `couplers.models`.
    pub(super) fn coupler_places(&self) -> Vec<Vec<Placement>> {
        let cars: Vec<_> = self
            .cars
            .iter()
            .map(|car| {
                Some(coupler::Car {
                    place: car.place?,
                    flipped: car.flipped,
                    ends: &car.ends,
                })
            })
            .collect();
        coupler::places(self.couplers.models.len(), &cars)
    }

    /// Adds the lights of the cars that are on.
    pub(super) fn add_lamps<'a>(
        &'a self,
        eye: DVec3,
        darkness: f32,
        seconds: f64,
        lamp_list: &mut Vec<render::Lamp>,
        flares: &mut Vec<render::Flare<'a>>,
    ) {
        for (index, car) in self.cars.iter().enumerate() {
            let Some(place) = car.place else { continue };
            let scripted = self.drive.as_ref().and_then(|drive| drive.lights(index));
            for mount in &car.lamps {
                let mut lit = lamps::Lit {
                    seconds,
                    ..lamps::Lit::default()
                };
                // The light's own name first, then the children that hold it.
                let state = scripted.as_ref().and_then(|lights| {
                    mount.names.iter().rev().find_map(|name| {
                        lights
                            .iter()
                            .find(|(key, _)| key.eq_ignore_ascii_case(name))
                    })
                });
                if let Some((_, state)) = state {
                    lit = lamps::Lit {
                        strength: f32::from(u8::from(state.active)),
                        colour: state.colour,
                        range: state.range,
                        outer: state.umbra.filter(|angle| *angle > 0.0),
                        inner: state.penumbra.filter(|angle| *angle > 0.0),
                        seconds,
                    };
                }
                if mount.spec.day_night {
                    lit.strength = lit.strength.max(darkness);
                }
                lamps::add(
                    mount,
                    place.position,
                    place.axes,
                    eye,
                    lit,
                    lamp_list,
                    flares,
                );
            }
        }
    }

    /// Where the driven car stands.
    pub(super) fn driver_placement(&self) -> Option<Placement> {
        self.cars.get(self.driver)?.place
    }

    /// Where each model stands, in the order of `models`. The outside of the car the camera is
    /// inside is left out.
    pub(super) fn placements(
        &self,
        inside: Option<(usize, bool)>,
    ) -> (Vec<Vec<Placement>>, Vec<Vec<Option<&NodePose>>>) {
        let mut places = vec![Vec::new(); self.models.len()];
        let mut poses = vec![Vec::new(); self.models.len()];
        let hidden = inside
            .filter(|&inside| self.interior(inside).is_some())
            .map(|(car, _)| car);
        for (index, car) in self.cars.iter().enumerate() {
            if hidden == Some(index) {
                continue;
            }
            if let (Some(model), Some(place)) = (car.model, car.place) {
                places[model].push(place);
                poses[model].push(car.pose.as_ref());
            }
            let Some(parent) = car.place else { continue };
            for text in &car.text_models {
                let Some(model) = text.model else { continue };
                let matrix = text.matrix;
                let offset = parent.axes * matrix.w_axis.truncate();
                places[model].push(Placement {
                    position: parent.position + DVec3::from(offset),
                    axes: parent.axes * Mat3::from_mat4(matrix),
                });
                poses[model].push(text.pose.as_ref());
            }
        }
        (places, poses)
    }
}
