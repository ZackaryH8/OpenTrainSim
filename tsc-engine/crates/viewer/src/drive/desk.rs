//! The cabs of the driven train: which there are, whose levers the driver has in hand, and which one
//! is looked from (spec: `consist.md`, "Changing cab").

use super::*;

/// Metres per second below which the driver can walk to another cab
/// (`cConsist::MovedToCab` 0x180C27310).
const STANDING: f64 = 0.1;

/// A cab of a train.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CabSeat {
    /// The vehicle, from the front of the train.
    pub vehicle: usize,
    /// The one at the back of that vehicle.
    pub rear: bool,
}

/// What the driver works the train with in the driven vehicle.
pub(super) struct Desk {
    /// The lever the throttle keys move: the combined throttle and brake if the vehicle has
    /// one, else the throttle. `None` if it has neither.
    pub power: Option<&'static str>,
    /// The separate train brake lever, when there is no combined one.
    pub brake: Option<&'static str>,
    /// What the keys do, from the vehicle's input mapper for the difficulty level.
    pub mapper: Option<InputMapper>,
    /// What the HUD shows of it.
    pub board: Board,
    /// The mouse's hold on the cab.
    pub input: CabInput,
}

impl Desk {
    /// The desk of a vehicle, whose levers are made to work at the player's level.
    pub fn of(
        opener: &mut Opener,
        opened: &Opened,
        path: &Path,
        controls: &mut ControlSet,
    ) -> Self {
        let blueprint = &opened.blueprint;
        controls.set_level(LEVEL);
        let named =
            |names: &[&'static str]| names.iter().copied().find(|name| controls.exists(name));
        let combined = named(&["ThrottleAndBrake"]);
        Self {
            power: combined.or_else(|| named(&["Regulator", "CombinedThrottleBrake"])),
            brake: match combined {
                Some(_) => None,
                None => named(&["TrainBrakeControl"]),
            },
            board: Board::of(&opener.library, opened, path, controls),
            mapper: find_mapper(&opener.library, &blueprint.mappers, &mut opener.mappers),
            input: CabInput::new(blueprint.cab_elements.clone()),
        }
    }
}

/// The cab looked from.
#[derive(Default)]
pub(super) struct Inside {
    pub seat: CabSeat,
    /// Counts the cabs gone to, so that what is loaded for one is not taken for another's.
    number: u64,
    /// Where the driver sits, when the vehicle has a cab.
    pub camera: Option<CabCamera>,
    /// The file of the cab's inside, which is drawn instead of the outside when looking from
    /// the driver's seat.
    pub model: Option<PathBuf>,
}

impl Inside {
    pub fn of(library: &Library, blueprint: &VehicleBlueprint, seat: CabSeat) -> Self {
        let camera = blueprint.cab_camera.as_ref().and_then(|id| {
            let bytes = library.read_blueprint(&id.provider, &id.product, &id.path)?;
            bytes
                .map_err(|e| e.to_string())
                .and_then(|bytes| CabCamera::read(&bytes).map_err(|e| e.to_string()))
                .map(|camera| camera.shifted(blueprint.collision_centre_x))
                .map_err(|error| eprintln!("{}: {error}", id.path))
                .ok()
        });
        let model = library.find_model(&blueprint.cab_interior);
        Self {
            seat,
            number: 0,
            camera,
            model: model.map(|(path, _)| path),
        }
    }
}

/// The cabs of a train in the order the player goes through them, front to back. `vehicles` has
/// for each how many cabs it has and whether it faces the back.
fn cabs_of(vehicles: impl Iterator<Item = (usize, bool)>) -> Vec<CabSeat> {
    let mut cabs = Vec::new();
    for (vehicle, (count, flipped)) in vehicles.enumerate() {
        let seat = |rear| CabSeat { vehicle, rear };
        match count {
            0 => {}
            1 => cabs.push(seat(false)),
            _ => cabs.extend([seat(flipped), seat(!flipped)]),
        }
    }
    cabs
}

impl Drive {
    /// The cab the driver works the train from.
    pub fn seat(&self) -> CabSeat {
        CabSeat {
            vehicle: self.driver,
            rear: self.consist.rear_cab,
        }
    }

    /// The cab looked from, which is another one only if the player went there on the move.
    pub fn seen_cab(&self) -> CabSeat {
        self.inside.seat
    }

    /// The cab gone to last. It is the one looked from once it is loaded.
    fn wanted_cab(&self) -> &Inside {
        self.going.as_ref().unwrap_or(&self.inside)
    }

    /// The number of the cab gone to last: another one for each that has to be loaded.
    pub fn wanted_number(&self) -> u64 {
        self.wanted_cab().number
    }

    /// The blueprint file of the vehicle whose cab was gone to last.
    pub fn wanted_vehicle(&self) -> Option<&Path> {
        let unit = self.fleet.get(self.wanted_cab().seat.vehicle)?;
        Some(&unit.path)
    }

    /// The model of the inside of the cab gone to last, if it has one that is installed.
    pub fn cab_model(&self) -> Option<&Path> {
        self.wanted_cab().model.as_deref()
    }

    /// Where the driver sits in the cab looked from.
    pub fn cab(&self) -> Option<&CabCamera> {
        self.inside.camera.as_ref()
    }

    /// Whether the driven vehicle has a cab at each end.
    pub fn has_two_cabs(&self) -> bool {
        let unit = self.fleet.get(self.driver);
        unit.is_some_and(|unit| unit.opened.blueprint.cabs > 1)
    }

    /// Whether the driver faces the rear of the train.
    pub fn driver_turned(&self) -> bool {
        self.consist.driver_turned()
    }

    /// The train's cabs, front to back: those of its engines in use.
    // The game also counts an engine without a cab camera, which shows nothing when it is chosen.
    fn cabs(&self) -> Vec<CabSeat> {
        cabs_of(self.fleet.iter().map(|unit| {
            let blueprint = &unit.opened.blueprint;
            let state = &unit.object.borrow().state;
            let has = state.is_engine && !state.is_dead && blueprint.cab_camera.is_some();
            (if has { blueprint.cabs } else { 0 }, unit.flipped)
        }))
    }

    /// Whether the train stands, with a cab to walk to.
    pub fn can_change_cab(&self) -> bool {
        self.consist.speed().abs() < STANDING && self.cabs().len() > 1
    }

    /// Goes to the next cab towards the rear (1) or the front (-1) of the train, and from the last
    /// one round to the first. On the move only the camera goes. False if there is no other cab.
    pub fn change_cab(&mut self, by: isize) -> bool {
        let cabs = self.cabs();
        let Some(at) = cabs.iter().position(|&cab| cab == self.wanted_cab().seat) else {
            return false;
        };
        let next = (at as isize + by).rem_euclid(cabs.len() as isize) as usize;
        if next == at {
            return false;
        }
        self.look_from(cabs[next]);
        if self.consist.speed().abs() < STANDING {
            self.take_over(cabs[next]);
        }
        true
    }

    /// As [`change_cab`](Self::change_cab), the way the button of the task list goes: first to the
    /// back of the driver's own vehicle (`cCabCameraUpdate::vf37` 0x1809840C0).
    pub fn cycle_cabs(&mut self) -> bool {
        let unit = self.fleet.get(self.wanted_cab().seat.vehicle);
        let flipped = unit.is_some_and(|unit| unit.flipped);
        self.change_cab(if flipped { -1 } else { 1 })
    }

    /// Goes to look from this cab. One in another vehicle is only looked from once it is loaded
    /// ([`enter_cab`](Self::enter_cab)).
    pub(super) fn look_from(&mut self, seat: CabSeat) {
        let Some(unit) = self.fleet.get(seat.vehicle) else {
            return;
        };
        self.desk.input.release(&mut self.vehicle.borrow_mut());
        if seat.vehicle == self.inside.seat.vehicle {
            self.going = None;
            self.inside.seat = seat;
            return;
        }
        if let Some(going) = &mut self.going
            && going.seat.vehicle == seat.vehicle
        {
            going.seat = seat;
            return;
        }
        self.cabs_entered += 1;
        self.going = Some(Inside {
            number: self.cabs_entered,
            ..Inside::of(&self.opener.library, &unit.opened.blueprint, seat)
        });
    }

    /// Looks from the cab gone to last from now on, loaded or not.
    pub fn enter_cab(&mut self) {
        let Some(going) = self.going.take() else {
            return;
        };
        self.inside = going;
        let unit = self.fleet.get(self.inside.seat.vehicle);
        if let (Some(unit), Some(audio)) = (unit, &mut self.audio) {
            let occlusion = unit.opened.blueprint.cab_occlusion.as_ref();
            audio.set_cab(&self.opener.library, occlusion);
        }
    }

    /// The cab gone to last is loaded: it is looked from now, and told of its levers and lamps
    /// from the start.
    pub fn cab_loaded(&mut self) {
        self.enter_cab();
        if let Some(unit) = self.fleet.get_mut(self.inside.seat.vehicle) {
            unit.animator.tell_again(&mut unit.object.borrow_mut());
        }
    }

    /// The driver takes the key to this cab. The levers of the one left stay as they are.
    fn take_over(&mut self, seat: CabSeat) {
        let Some(unit) = self.fleet.get(seat.vehicle) else {
            return;
        };
        self.consist.rear_cab = seat.rear;
        // The lamps go by the way the driver faces.
        self.headlights = None;
        if seat.vehicle == self.driver {
            return;
        }
        self.vehicle.borrow_mut().state.has_key = false;
        self.vehicle = unit.object.clone();
        {
            let mut taken = self.vehicle.borrow_mut();
            taken.state.has_key = true;
            self.desk = Desk::of(
                &mut self.opener,
                &unit.opened,
                &unit.path,
                &mut taken.controls,
            );
        }
        self.scripted = unit.opened.blueprint.script.is_some();
        self.aws = Aws::Idle;
        self.driver = seat.vehicle;
        self.consist.driver = seat.vehicle;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cabs_are_counted_from_the_front_of_the_train() {
        let order = |vehicles: &[(usize, bool)]| -> Vec<(usize, bool)> {
            let cabs = cabs_of(vehicles.iter().copied());
            cabs.iter().map(|cab| (cab.vehicle, cab.rear)).collect()
        };
        // A multiple unit: a cab at each end, none between.
        assert_eq!(
            order(&[(1, false), (0, false), (1, true)]),
            [(0, false), (2, false)]
        );
        // In a turned engine the one at its own back comes first.
        assert_eq!(
            order(&[(2, true), (2, false)]),
            [(0, true), (0, false), (1, false), (1, true)]
        );
        assert!(order(&[(0, false)]).is_empty());
    }
}
