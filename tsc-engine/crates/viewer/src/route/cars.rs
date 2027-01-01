//! Where the cars, couplers and lamps of all the trains are, for drawing and for the cameras.

use super::stock::{Rails, Unevenness};
use super::*;
use crate::camera::half_turn;
use crate::drive::CabSeat;

impl Train {
    /// The vehicles as the cameras see them, front to back.
    pub(super) fn camera_vehicles(&self) -> Vec<camera::Vehicle> {
        let seen = self.seen_cab();
        let vehicle = |index: usize, car: &TrainCar| {
            let [centre, width, length] = car.gear.collision;
            let seated = self.drive.as_ref().filter(|_| index == seen.vehicle);
            Some(camera::Vehicle {
                place: car.place?,
                step: car.between,
                centre,
                width,
                length,
                ends: car.gear.ends,
                body_moved: body_moved(car),
                cab: seated.and_then(Drive::cab).cloned(),
                cab_turned: seated.is_some() && seen.rear,
                passenger: car.views.passenger.clone(),
                head_out: car.views.head_out,
            })
        };
        let Some(driver) = self
            .stock
            .cars
            .get(self.driver)
            .and_then(|car| vehicle(self.driver, car))
        else {
            return Vec::new();
        };
        // A car that cannot be placed stands in for itself with no box, so that the others
        // keep their numbers.
        self.stock
            .cars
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

    /// Lets it rain on the cab's windows for `seconds`.
    pub(super) fn wet_windows(&mut self, seconds: f64, surroundings: &Surroundings) {
        let place = self.driver_placement();
        if let (Some((.., windows)), Some(drive)) = (&mut self.cab, &self.drive) {
            windows.advance(seconds, drive, place, surroundings);
        }
    }

    /// The model seen from inside in this view, if the camera is in one that has been loaded.
    pub(super) fn interior(&self, (car, cab): (usize, bool)) -> Option<&GpuModel> {
        if cab {
            return self.cab.as_ref().map(|(model, ..)| model);
        }
        let path = self.stock.cars.get(car)?.views.interior.as_ref()?;
        self.interiors.get(path)?.as_ref()
    }

    /// Reads the inside of a passenger vehicle the first time it is looked from.
    pub(super) fn load_interior(&mut self, car: usize, renderer: &mut Renderer) {
        let Some(path) = self
            .stock
            .cars
            .get(car)
            .and_then(|c| c.views.interior.clone())
        else {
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
    pub(super) fn coupler_places(&self, eye: DVec3, distance: f64) -> Vec<Vec<Placement>> {
        let mut places = vec![Vec::new(); self.couplers.models.len()];
        for (_, stock) in self.seen(eye, distance) {
            coupler::places(&mut places, &stock.coupler_cars());
        }
        places
    }

    /// The driven train, and the others within `distance` metres of `eye`, with which each is of
    /// the drive's.
    pub(super) fn seen(
        &self,
        eye: DVec3,
        distance: f64,
    ) -> impl Iterator<Item = (Option<usize>, &Stock)> {
        let others = self.others.iter().enumerate();
        let near = others.filter(move |(_, other)| other.is_near(eye, distance));
        let near = near.map(|(index, other)| (Some(index), other));
        std::iter::once((None, &self.stock)).chain(near)
    }

    /// Works out where every car of the driven train stands.
    pub(super) fn place_cars(&mut self) {
        let rails = Rails {
            graph: &self.graph,
            shapes: &self.shapes,
        };
        let rough = Unevenness {
            properties: &self.properties,
            rules: &self.rules,
            origin: self.origin.metres(),
        };
        self.stock.place_cars(rails, rough);
    }

    /// Adds the lights of the cars that are on.
    pub(super) fn add_lamps<'a>(
        &'a self,
        eye: DVec3,
        distance: f64,
        darkness: f32,
        seconds: f64,
        lamp_list: &mut Vec<render::Lamp>,
        flares: &mut Vec<render::Flare<'a>>,
    ) {
        let drive = self.drive.as_ref();
        for (train, stock) in self.seen(eye, distance) {
            stock.add_lamps(drive, train, eye, darkness, seconds, lamp_list, flares);
        }
    }

    /// Where the driven car stands.
    pub(super) fn driver_placement(&self) -> Option<Placement> {
        self.stock.cars.get(self.driver)?.place
    }

    /// The cab looked from.
    pub(super) fn seen_cab(&self) -> CabSeat {
        let driven = CabSeat {
            vehicle: self.driver,
            rear: false,
        };
        self.drive.as_ref().map_or(driven, Drive::seen_cab)
    }

    /// Where the inside of the cab looked from stands. There is one model for both cabs of a
    /// vehicle.
    // ASSUMPTION(Q154): for the one at the back it is turned round with the camera.
    pub(super) fn cab_placement(&self) -> Option<Placement> {
        let seat = self.seen_cab();
        let place = self.stock.cars.get(seat.vehicle)?.place?;
        Some(if seat.rear { half_turn(place) } else { place })
    }

    /// The vehicles within `distance` metres of `eye`, without the outside of the one the camera is
    /// `inside`, if there is something to see there.
    pub(super) fn placements(
        &self,
        inside: Option<(usize, bool)>,
        eye: DVec3,
        distance: f64,
    ) -> stock::Drawn<'_> {
        let mut drawn = stock::Drawn::default();
        let hidden = inside.filter(|&inside| self.interior(inside).is_some());
        for (train, stock) in self.seen(eye, distance) {
            stock.add_places(hidden.filter(|_| train.is_none()), &mut drawn);
        }
        drawn
    }
}

/// What the animations did to the node that the head hangs on, in the vehicle's axes (spec:
/// camera-input, head sway).
fn body_moved(car: &TrainCar) -> Mat4 {
    let nodes = car.model.as_ref().and_then(|model| model.nodes());
    let (Some(nodes), Some(pose)) = (nodes, &car.pose) else {
        return Mat4::IDENTITY;
    };
    let name = &car.gear.body_node;
    let node = nodes.find_parent(name, true).filter(|_| !name.is_empty());
    let rest = nodes.node_matrix(node, None);
    nodes.node_matrix(node, Some(pose)) * rest.inverse()
}
