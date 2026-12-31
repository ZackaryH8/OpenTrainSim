//! Trains that load at platforms: which doors people use, and what happens when it is over.

use std::collections::BTreeMap;

use glam::Vec2;
use passengers::Door;
use world::InstructionKind;

use super::*;
use crate::timetable::Stage;

/// A train that loads at a platform.
pub(super) struct Loading {
    /// `Stock::number`.
    train: usize,
    platform: Guid,
    side: usize,
}

/// The number of the player's train.
const PLAYER: usize = 0;

impl RouteView {
    /// Starts loading where a train has come to a stand and opened its doors.
    pub(super) fn let_board(&mut self, now: &Conditions) {
        let Some(train) = &self.train else { return };
        let task = &self.task;
        let stage = task.as_ref().and_then(|task| {
            let (instruction, _, stage) = task.timetable.current()?;
            (instruction.kind == InstructionKind::PickUpPassengers).then_some(stage)
        });
        let doors = train.drive.as_ref().map(|drive| drive.doors_open());
        // Without door controls it loads as soon as it stops.
        let open = doors.is_some_and(|open| open.unwrap_or(stage == Some(Stage::Loading)));
        let mut begin = Vec::new();
        if open && !self.people.open {
            let since = self
                .scenario
                .as_ref()
                .map_or(0.0, |scenario| scenario.began);
            let time = task.as_ref().filter(|_| stage.is_some());
            let time = time.and_then(|task| task.timetable.boarding_time(self.clock - since));
            let time = time.unwrap_or_default();
            begin.push((None, time as f32));
        }
        self.people.open = open;

        /// Seconds before it leaves at which a train of the computer shuts its doors.
        const EARLY: f64 = 5.0;
        for (index, stock) in train.others.iter().enumerate() {
            let Some(call) = train.traffic.dispatcher.boarding(stock.number) else {
                continue;
            };
            if self
                .people
                .calling
                .insert(stock.number, call.unloads)
                .is_none()
            {
                let left = call.until - train.traffic.now - EARLY;
                begin.push((Some(index), left.max(EARLY) as f32));
            }
        }
        for (index, seconds) in begin {
            self.begin_boarding(index, seconds, now);
        }
        self.leave_platforms();
    }

    /// Tidies up after the computer's trains whose time at a platform is over.
    fn leave_platforms(&mut self) {
        let Some(train) = &mut self.train else { return };
        let dispatcher = &train.traffic.dispatcher;
        let calling = &mut self.people.calling;
        let gone = calling.extract_if(|number, _| dispatcher.boarding(*number).is_none());
        let gone: Vec<_> = gone.collect();
        for (number, unloads) in gone {
            let others = train.others.iter_mut().enumerate();
            let mut others = others.filter(|(_, stock)| stock.number == number);
            if let Some((index, stock)) = others.next() {
                stock.seat(!unloads, seated::AFTER_STOP);
                if let Some(drive) = &mut train.drive {
                    drive.shut_doors_of(Some(index));
                }
            }
            let loadings = &mut self.people.loadings;
            let left = loadings.extract_if(.., |loading| loading.train == number);
            let left: Vec<_> = left.collect();
            for loading in left {
                if let Some(station) = self.people.station(loading.platform) {
                    station.walked.end_loading(loading.side);
                }
            }
        }
    }

    fn begin_boarding(&mut self, index: Option<usize>, seconds: f32, now: &Conditions) {
        let Some(train) = &mut self.train else { return };
        let Some(stock) = index.map_or(Some(&train.stock), |index| train.others.get(index)) else {
            return;
        };
        let number = stock.number;
        let vehicles = train.vehicles_beside(stock, index, &self.people);
        let mut sides: BTreeMap<Guid, (usize, Vec<Door>)> = BTreeMap::new();
        for vehicle in vehicles {
            // The first vehicle says on which side of the platform the train is.
            let known = sides.entry(vehicle.platform);
            let (_, doors) = known.or_insert_with(|| (vehicle.side, Vec::new()));
            doors.extend(vehicle.doors);
            // The player's doors are open.
            if let (Some(_), Some(drive)) = (index, &mut train.drive) {
                drive.open_doors(index, vehicle.index, vehicle.right);
            }
        }
        for (platform, (side, doors)) in sides {
            let Some(station) = self.people.station(platform) else {
                continue;
            };
            if station.walked.is_loading(side) {
                continue;
            }
            station.walked.begin_loading(side, doors, seconds, now);
            self.people.loadings.push(Loading {
                train: number,
                platform,
                side,
            });
        }
    }

    /// Shuts the doors of the trains whose loading is over at these sides of platforms.
    pub(super) fn end_boarding(&mut self, ended: &[(Guid, usize)]) {
        let loadings = &mut self.people.loadings;
        let over = |loading: &mut Loading| ended.contains(&(loading.platform, loading.side));
        let over: Vec<_> = loadings.extract_if(.., over).collect();
        let others = self.train.iter().flat_map(|train| train.others.iter());
        let numbers: Vec<_> = others.map(|stock| stock.number).collect();
        let Some(drive) = self.train.as_mut().and_then(|train| train.drive.as_mut()) else {
            return;
        };
        for loading in over {
            if loading.train == PLAYER {
                drive.shut_doors();
            } else if let Some(index) = numbers.iter().position(|of| *of == loading.train) {
                drive.shut_doors_of(Some(index));
            }
        }
    }

    /// Seconds loading takes at the platform the player's train loads at.
    pub(in crate::route) fn platform_time(&self) -> Option<f64> {
        let mut loadings = self.people.loadings.iter();
        let own = loadings.find(|loading| loading.train == PLAYER)?;
        let mut stations = self.people.stations();
        let station = stations.find(|station| station.found.ribbon.id == own.platform)?;
        Some(f64::from(station.walked.loading_time()))
    }

    /// Whether people still have to get off the player's train.
    pub(in crate::route) fn is_emptying(&self) -> bool {
        let mut own = self.people.loadings.iter();
        own.any(|loading| {
            let mut stations = self.people.stations();
            loading.train == PLAYER
                && stations.any(|station| {
                    station.found.ribbon.id == loading.platform
                        && station.walked.is_emptying(loading.side)
                })
        })
    }
}

/// A vehicle that stands at a platform.
struct Beside {
    index: usize,
    platform: Guid,
    /// The side of the platform's line the vehicle is on: 1 for its right.
    side: usize,
    /// The platform is on the right of the vehicle.
    right: bool,
    doors: Vec<Door>,
}

impl Train {
    /// The vehicles of a train that stand at platforms with people.
    fn vehicles_beside(&self, stock: &Stock, train: Option<usize>, people: &People) -> Vec<Beside> {
        let lofts: Vec<_> = people.stations().collect();
        let cars = stock.cars.iter().enumerate();
        let beside = cars.filter_map(|(index, car)| {
            let car_place = car.place?;
            let under = stock.back(self.rails(), car.behind);
            let (curves, heights) = self.shapes.get(&under.ribbon)?;
            let point = world::point_at(curves, heights, under.at)?;
            let curves = lofts.iter().map(|station| &station.found.ribbon.curves[..]);
            let (which, place) = self.platform_beside(under.ribbon, &point, curves, |_, _| true)?;
            let station = lofts.get(which)?;
            let origin = station.found.origin;
            let local = |x: f64, z: f64| Vec2::new((x - origin.x) as f32, (z - origin.z) as f32);
            let hand = car_place.axes.x_axis;
            let across = Vec2::new(hand.x, hand.z).normalize_or_zero();
            let to_platform =
                local(place[0], place[1]) - local(car_place.position.x, car_place.position.z);
            let right = to_platform.dot(across) >= 0.0;
            let out = if right { across } else { -across };
            let ground = station.walked.ground();
            let here = local(car_place.position.x, car_place.position.z);
            let line = ground.nearest(here);
            let doors = self.drive.as_ref();
            let doors = doors.map_or(&[][..], |drive| drive.doorways(train, index));
            let doors = doors.iter().filter(|door| door.right == right);
            let doors = doors.map(|door| {
                let [x, z] = door.at;
                let at = car_place.position + DVec3::from(car_place.axes * Vec3::new(x, 0.0, z));
                Door {
                    at: local(at.x, at.z),
                    out,
                    wait: station.walked.width() / 2.0,
                }
            });
            Some(Beside {
                index,
                platform: station.found.ribbon.id,
                side: usize::from((here - line.place).dot(line.right()) >= 0.0),
                right,
                doors: doors.collect(),
            })
        });
        beside.collect()
    }
}
