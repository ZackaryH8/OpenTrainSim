//! Trains that meet on the track: which touch, and what comes of it (spec: `consist.md`, "When
//! trains couple").

use physics::Meeting;
use world::Compatibility;

use super::stock::Rails;
use super::*;
use crate::drive::{Join, cutting_order};
use crate::marshalling::{Rake, Seat};

/// How far inside a train the way out of its end starts, metres: trains may overlap by that much.
const INSIDE: f32 = 5.0;
/// How far off another train is looked for, metres.
const NEAR: f32 = 1.0;
/// Trains whose middles are further apart than this do not touch, metres.
const FAR: f64 = 1500.0;
/// A click this near an open coupling is on it, metres.
const PICKED: f64 = std::f64::consts::SQRT_2;
/// How far the mouse reaches, metres.
const REACH: f32 = 50.0;

/// An end of a train that is by an end of another.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Touch {
    /// Whether it is this train's front.
    front: bool,
    other: usize,
    other_front: bool,
    /// Metres between their coupling pivots, below 0 when they overlap.
    gap: f32,
}

/// What the player has asked of the couplings, done at the next step as the game does.
#[derive(Debug, Default)]
pub(super) struct Shunting {
    couple: bool,
    /// Cuts in front of these vehicles.
    cuts: Vec<usize>,
    /// What can be coupled now, front before back.
    candidate: Option<Touch>,
    /// The player's `GameplayAutoCoupling` option: coupling types joined by hand join on contact.
    pub auto: bool,
}

impl Shunting {
    /// The trains are counted anew: what could be coupled is found again.
    pub fn forget_candidate(&mut self) {
        self.candidate = None;
    }
}

/// What a click on a coupling does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CouplingPick {
    Couple,
    /// In front of the vehicle at this place in the train.
    Uncouple(usize),
}

impl Train {
    pub(super) fn rails(&self) -> Rails<'_> {
        Rails {
            graph: &self.graph,
            shapes: &self.shapes,
        }
    }

    fn stock_of(&self, train: Option<usize>) -> &Stock {
        train.map_or(&self.stock, |other| &self.others[other])
    }

    /// The nearest end of another train at one end of `train`.
    fn touch(&self, train: Option<usize>, front: bool) -> Option<Touch> {
        let stock = self.stock_of(train);
        let end = stock.end(self.rails(), front);
        let near: Vec<_> = self
            .others
            .iter()
            .enumerate()
            .filter(|&(index, _)| Some(index) != train)
            .flat_map(|(index, other)| {
                let ends = other.ends.iter().zip([true, false]);
                ends.map(move |(&place, front)| (index, front, place))
            })
            .collect();
        let found = touching(&self.graph, end, |id| stock.trail.contains(&id), &near);
        found.map(|((other, other_front), gap)| Touch {
            front,
            other,
            other_front,
            gap,
        })
    }

    /// Looks for trains that meet, and does what that and the player ask.
    pub(super) fn shunt(&mut self) {
        if self.others.is_empty() && self.stock.cars.len() < 2 {
            return;
        }
        if self.taken {
            // The train is not the player's to couple or part any more.
            self.shunting.couple = false;
            self.shunting.cuts.clear();
        }
        let couple = std::mem::take(&mut self.shunting.couple);
        if let Some(touch) = self.shunting.candidate.take().filter(|_| couple) {
            self.couple(touch);
        }
        let cuts = std::mem::take(&mut self.shunting.cuts);
        for at in cutting_order(cuts, self.driver) {
            self.uncouple(at);
        }
        for front in [true, false] {
            if !self.taken
                && let Some(touch) = self.touch(None, front)
            {
                self.meet(touch);
            }
        }
        let rolling: Vec<_> = (0..self.others.len())
            .filter(|&other| self.drive.as_ref().is_some_and(|d| d.is_rolling(other)))
            .collect();
        for other in rolling {
            for front in [true, false] {
                if let Some(touch) = self.touch(Some(other), front) {
                    self.bump(Some(other), touch);
                }
            }
        }
        if !self.taken {
            self.foul();
        }
    }

    /// The driven train is by another.
    fn meet(&mut self, touch: Touch) {
        let Some(drive) = self.drive.as_mut().filter(|drive| !drive.derailed) else {
            return;
        };
        let theirs = (touch.other, touch.other_front);
        let other = (Some(touch.other), touch.other_front);
        let Some(contact) = drive.contact((None, touch.front), other, touch.gap) else {
            return;
        };
        match contact.meeting() {
            Meeting::Collision => {
                println!("collision at {:.1} m/s", contact.closing());
                drive.derail("Your train ran into another train");
                return;
            }
            Meeting::Couple => {
                let fits = drive.compatibility(touch.front, theirs);
                let by_itself = fits == Compatibility::Automatic
                    || fits == Compatibility::Manual && self.shunting.auto;
                if by_itself && contact.closing() > 0.0 {
                    self.couple(touch);
                    return;
                }
                if fits != Compatibility::None && self.shunting.candidate.is_none() {
                    self.shunting.candidate = Some(touch);
                }
            }
            Meeting::Bump => {}
        }
        self.bump(None, touch);
    }

    /// Two ends that touch push each other, and are moved out of each other.
    fn bump(&mut self, train: Option<usize>, touch: Touch) {
        if touch.gap > 0.0 {
            return;
        }
        let Some(drive) = &mut self.drive else { return };
        let own = (train, touch.front);
        let other = (Some(touch.other), touch.other_front);
        let closing = drive
            .contact(own, other, touch.gap)
            .is_some_and(|contact| contact.closing() > 0.0);
        if closing {
            drive.push(own, (touch.other, touch.other_front));
        }
        let back = if touch.front { touch.gap } else { -touch.gap };
        let rails = Rails {
            graph: &self.graph,
            shapes: &self.shapes,
        };
        match train {
            None => {
                self.stock.roll(rails, back);
                if let Some((_, since)) = &mut self.line {
                    *since += back;
                }
            }
            Some(other) => {
                self.others[other].roll(rails, back);
                self.settle(other);
            }
        }
    }

    /// Vehicles that touch other than end to end, as where two tracks run together: a collision at
    /// any speed.
    fn foul(&mut self) {
        let Some(drive) = self.drive.as_ref().filter(|drive| !drive.derailed) else {
            return;
        };
        let moving = drive.speed_of(None).abs() > 0.01;
        let first = self.stock.cars.first().and_then(|car| car.place);
        let Some(here) = first else { return };
        let lines: Vec<_> = [true, false]
            .into_iter()
            .filter_map(|front| Some(self.touch(None, front)?.other))
            .collect();
        let hit = self.others.iter().enumerate().any(|(index, other)| {
            (moving || drive.is_rolling(index))
                && !lines.contains(&index)
                && other.is_near(here.position, FAR)
                && other.cars.iter().any(|theirs| {
                    let mut own = self.stock.cars.iter();
                    own.any(|own| boxes_meet(own, theirs))
                })
        });
        if hit && let Some(drive) = &mut self.drive {
            println!("collision with a train on another track");
            drive.derail("Your train hit another train where the tracks meet");
        }
    }

    fn couple(&mut self, touch: Touch) {
        if self.drive.is_none() || touch.other >= self.others.len() {
            return;
        }
        let join = Join::of(touch.front, touch.other_front);
        self.leave_signals(None);
        self.leave_signals(Some(touch.other));
        let other = self.others.remove(touch.other);
        // Its driver gets off.
        self.traffic.dispatcher.remove(other.number);
        println!("coupled to {} vehicles", other.cars.len());
        let rails = Rails {
            graph: &self.graph,
            shapes: &self.shapes,
        };
        self.stock.join(other, join, touch.gap, rails);
        if let Some(drive) = &mut self.drive {
            drive.couple(touch.front, (touch.other, touch.other_front), touch.gap);
        }
        self.regrouped();
        self.take_signals(None);
    }

    fn uncouple(&mut self, at: usize) {
        let count = self.stock.cars.len();
        let Some(drive) = self.drive.as_ref().filter(|_| (1..count).contains(&at)) else {
            return;
        };
        if drive.is_fixed(at) {
            println!("these vehicles cannot be uncoupled");
            return;
        }
        self.leave_signals(None);
        let Some(ahead) = self.drive.as_mut().and_then(|drive| drive.uncouple(at)) else {
            self.take_signals(None);
            return;
        };
        let rails = Rails {
            graph: &self.graph,
            shapes: &self.shapes,
        };
        self.last_number += 1;
        let other = self.stock.cut(at, !ahead, self.last_number, rails);
        println!("uncoupled {} vehicles", other.cars.len());
        self.others.push(other);
        self.man_if_powered(self.others.len() - 1);
        self.regrouped();
        self.settle(self.others.len() - 1);
        self.take_signals(None);
        self.take_signals(Some(self.others.len() - 1));
    }

    /// The driven train is made up of other vehicles now.
    fn regrouped(&mut self) {
        self.line = None;
        self.shunting.candidate = None;
        if let Some(drive) = &self.drive {
            self.driver = drive.driver();
            self.stock.open_gaps(drive.gaps());
        }
        self.place_cars();
    }

    /// Brings one of the other trains up to date after it moved.
    pub(super) fn settle(&mut self, other: usize) {
        let rails = Rails {
            graph: &self.graph,
            shapes: &self.shapes,
        };
        let stock = &mut self.others[other];
        if let Some(drive) = &self.drive {
            stock.open_gaps(drive.gaps_of(Some(other)));
        }
        let rough = stock::Unevenness {
            properties: &self.properties,
            rules: &self.rules,
            origin: self.origin.metres(),
        };
        stock.place_cars(rails, rough);
        stock.ends = [true, false].map(|front| stock.end(rails, front));
        if let Some(drive) = &mut self.drive {
            tell_places(drive, Some(other), stock);
        }
    }

    /// Moves the trains the computer drives, and those without a driver that are rolling.
    pub(super) fn roll_others(&mut self, seconds: f64) {
        self.direct(seconds);
        for other in 0..self.others.len() {
            let slope = self.others[other].slope(self.rails());
            let motion = self.computer_drives(other, seconds);
            let Some(drive) = &mut self.drive else { return };
            let carried = motion.is_some();
            let moved = match motion {
                Some(motion) if motion.metres != 0.0 || drive.is_rolling(other) => {
                    drive.carry(other, motion);
                    motion.metres
                }
                None if drive.is_rolling(other) => drive.roll(other, seconds, slope) as f32,
                _ => continue,
            };
            let rails = Rails {
                graph: &self.graph,
                shapes: &self.shapes,
            };
            let stock = &mut self.others[other];
            let left = if carried {
                stock.carry(&self.graph, moved)
            } else {
                stock.roll(rails, moved)
            };
            if left > 0.0 {
                drive.halt_other(other);
            }
            self.settle(other);
            let speed = self.drive.as_ref().map_or(0.0, |d| d.speed_of(Some(other)));
            let stock = &self.others[other];
            if let Some(signals) = &mut self.signals {
                let train = stock.signalled(speed as f32);
                signals.pass_other(stock.number, &train);
            }
        }
        for stock in &mut self.others {
            stock.ride(seconds, None);
        }
        self.do_jobs();
    }

    /// Every train as coupling jobs see it, the driven one first.
    pub(super) fn rakes(&self) -> Vec<Rake> {
        let Some(drive) = &self.drive else {
            return Vec::new();
        };
        let own = Rake {
            numbers: drive.numbers(None),
            driver: Some(Seat {
                vehicle: self.driver,
                turned: drive.driver_turned(),
                two_cabs: drive.has_two_cabs(),
            }),
        };
        let others = (0..self.others.len()).map(|other| Rake {
            numbers: drive.numbers(Some(other)),
            driver: None,
        });
        std::iter::once(own).chain(others).collect()
    }

    /// How many vehicles of a train, by its place in [`rakes`](Self::rakes), have every bogie on
    /// these stretches of track (`cConsist::vf107`).
    pub(super) fn vehicles_on(&self, rake: usize, marker: &[(Guid, f32, f32)]) -> usize {
        let on = self.which_are_on(rake, marker);
        on.into_iter().filter(|&on| on).count()
    }

    /// Of each vehicle, whether every bogie of it is on these stretches of track.
    pub(super) fn which_are_on(&self, rake: usize, marker: &[(Guid, f32, f32)]) -> Vec<bool> {
        let stock = self.stock_of(rake.checked_sub(1));
        let on = |behind: f32| {
            let place = stock.back(self.rails(), behind);
            let mut marker = marker.iter();
            marker.any(|&(ribbon, from, to)| {
                ribbon == place.ribbon && from <= place.at && place.at <= to
            })
        };
        let cars = stock.cars.iter().map(|car| {
            let ahead = if car.flipped { -1.0 } else { 1.0 };
            let mut bogies = car.gear.bogies.iter();
            if car.gear.bogies.is_empty() {
                on(car.origin)
            } else {
                bogies.all(|bogie| on(car.origin - ahead * bogie.pivot))
            }
        });
        cars.collect()
    }

    pub(super) fn leave_signals(&mut self, train: Option<usize>) {
        let speed = self.drive.as_ref().map_or(0.0, |d| d.speed_of(train));
        let stock = train.map_or(&self.stock, |other| &self.others[other]);
        if let Some(signals) = &mut self.signals {
            signals.vacate(stock.number, &stock.signalled(speed as f32));
        }
    }

    pub(super) fn take_signals(&mut self, train: Option<usize>) {
        let speed = self.drive.as_ref().map_or(0.0, |d| d.speed_of(train));
        let stock = train.map_or(&self.stock, |other| &self.others[other]);
        if let Some(signals) = &mut self.signals {
            signals.occupy(stock.number, &stock.signalled(speed as f32));
        }
    }

    /// Whether there is a train to couple to.
    pub(super) fn can_couple(&self) -> bool {
        self.shunting.candidate.is_some()
    }

    /// Couples to the train that is by an end, if one is.
    pub(super) fn request_coupling(&mut self) -> bool {
        self.shunting.couple = true;
        self.can_couple()
    }

    /// Cuts the train in front of the vehicle at `at`.
    pub(super) fn request_uncoupling(&mut self, at: usize) {
        self.shunting.cuts.push(at);
    }

    /// The coupling along a ray from `origin`: a joint of the driven train, or an open end of it
    /// or of another train by it.
    pub(super) fn pick_coupling(&self, origin: DVec3, direction: Vec3) -> Option<CouplingPick> {
        let direction = direction.normalize_or_zero().as_dvec3();
        // How far along the ray a place is, if the ray goes near it.
        let hit = |at: DVec3| {
            const RADIUS: f64 = 0.6;
            let along = (at - origin).dot(direction);
            let off = (origin + direction * along).distance(at);
            (along > 0.0 && along < f64::from(REACH) && off < RADIUS).then_some(along)
        };
        let cars = &self.stock.cars;
        let joints = (1..cars.len()).filter_map(|at| {
            let [ahead, behind] = [cars[at - 1].end(false)?, cars[at].end(true)?];
            Some((hit((ahead + behind) / 2.0)?, CouplingPick::Uncouple(at)))
        });
        let ends = [cars.first()?.end(true), cars.last()?.end(false)];
        let ends = ends.into_iter().flatten();
        let others = self.others.iter().flat_map(|other| {
            let first = other.cars.first().and_then(|car| car.end(true));
            let last = other.cars.last().and_then(|car| car.end(false));
            first.into_iter().chain(last)
        });
        let theirs = others.filter(|at| ends.clone().any(|end| end.distance(*at) < PICKED));
        let open = ends.clone().chain(theirs);
        let open = open.filter_map(|at| Some((hit(at)?, CouplingPick::Couple)));
        // The end of a train is where a joint would be, so the nearest wins.
        joints
            .chain(open)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, pick)| pick)
    }
}

impl TrainCar {
    /// Its coupling pivot towards the front or the back of the train, in the world.
    fn end(&self, towards_front: bool) -> Option<DVec3> {
        let place = self.place?;
        let [along, up] = self.gear.ends[usize::from(towards_front == self.flipped)];
        Some(place.position + (place.axes * Vec3::new(0.0, up, along)).as_dvec3())
    }
}

impl Stock {
    /// As the signals are told of it.
    pub(super) fn signalled(&self, speed: f32) -> signalling::Train<'_> {
        signals::train_at(self.follower, self.length(), &self.trail, speed, self.class)
    }
}

/// Tells the scripts of a train where its vehicles are.
pub(super) fn tell_places(drive: &mut Drive, train: Option<usize>, stock: &Stock) {
    for (index, car) in stock.cars.iter().enumerate() {
        let Some(Placement { position, axes, .. }) = car.place else {
            continue;
        };
        drive.set_place(train, index, position, axes);
    }
    drive.set_class(train, stock.class);
}

/// The first of the ends `others` met going out from `end` of a train, and the gap to it. Each of
/// them has a name and faces out of its own train.
fn touching<T: Copy>(
    graph: &TrackGraph,
    end: TrackFollower,
    own: impl Fn(Guid) -> bool,
    others: &[(usize, T, TrackFollower)],
) -> Option<((usize, T), f32)> {
    let mut found: Option<((usize, T), f32)> = None;
    let mut look = |ribbon: Guid, a: f32, b: f32, covered: f32| {
        for &(index, name, place) in others {
            let within = place.at >= a.min(b) && place.at <= a.max(b);
            // Facing this one.
            if place.ribbon != ribbon || !within || a == b || place.forward == (b > a) {
                continue;
            }
            let gap = covered + (place.at - a).abs();
            if found.is_none_or(|(_, nearest)| gap < nearest) {
                found = Some(((index, name), gap));
            }
        }
    };
    let mut inside = end;
    let left = inside.advance_preferring(graph, -INSIDE, &own);
    // Out to the end over the train's own ribbons, then as the points lead.
    let covered = INSIDE - left;
    walk(graph, inside, covered, &own, |ribbon, a, b, gone| {
        look(ribbon, a, b, gone - covered);
    });
    walk(graph, end, NEAR, |_| false, &mut look);
    found
}

/// Whether two vehicles overlap seen from above. A little is taken off, as boxes are longer and
/// wider than what they hold.
fn boxes_meet(one: &TrainCar, two: &TrainCar) -> bool {
    const SHARE: f32 = 0.45;
    let shape = |car: &TrainCar| {
        let place = car.place?;
        let [_, width, length] = car.gear.collision;
        let flat = |axis: Vec3| [axis.x, axis.z];
        let middle = place.position;
        Some((
            [middle.x, middle.z],
            [flat(place.axes.x_axis), flat(place.axes.z_axis)],
            [width * SHARE, length * SHARE],
        ))
    };
    let (Some(one), Some(two)) = (shape(one), shape(two)) else {
        return false;
    };
    let apart = [two.0[0] - one.0[0], two.0[1] - one.0[1]].map(|by| by as f32);
    let dot = |a: [f32; 2], b: [f32; 2]| a[0] * b[0] + a[1] * b[1];
    // They are apart if they are along any side of either.
    one.1.iter().chain(&two.1).all(|&axis| {
        let reach = |(_, axes, half): &([f64; 2], [[f32; 2]; 2], [f32; 2])| {
            (0..2)
                .map(|side| half[side] * dot(axes[side], axis).abs())
                .sum::<f32>()
        };
        dot(apart, axis).abs() < reach(&one) + reach(&two)
    })
}

mod jobs;
#[cfg(test)]
mod tests;
