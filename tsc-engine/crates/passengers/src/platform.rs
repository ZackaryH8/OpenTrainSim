//! A platform: who comes onto it, and what they do when a train loads.

use glam::Vec2;
use world::{DensityBand, PointRow};

use crate::ground::Ground;
use crate::person::{Character, Person, State, Wish};
use crate::random::Random;
use crate::steering::{Walker, Way};

/// Seconds from one new person to the next.
const EVERY: f32 = 10.0;
/// Seconds from one look at how full the platform should be to the next.
const LOOK: f32 = 300.0;
/// Seconds loading takes where nothing says.
const LOADING: f32 = 30.0;

/// What a platform is made from.
#[derive(Debug, Clone, Default)]
pub struct Setup {
    pub ground: Ground,
    /// Metres across.
    pub width: f32,
    pub characters: Vec<Character>,
    pub density: Vec<DensityBand>,
    pub entrances: PointRow,
    pub waiting: PointRow,
    pub exits: PointRow,
    /// Where people come in and go out, in place of the rows.
    pub ways_in: Vec<Vec2>,
    pub ways_out: Vec<Vec2>,
    /// Where they like to go while they wait.
    pub interests: Vec<Vec2>,
    /// Seconds a train loads, 0 for as long as usual.
    pub loading_time: f32,
}

/// How things are while the platform runs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Conditions {
    /// New people may appear.
    pub appear: bool,
    /// How many there are of them: 0, 1 or 2.
    pub detail: u8,
    /// 0 for spring to 3 for winter.
    pub season: usize,
    pub raining: bool,
    /// Seconds since midnight.
    pub time: f32,
}

/// A door of a train that loads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Door {
    /// The doorway.
    pub at: Vec2,
    /// From the train to the platform, a unit vector.
    pub out: Vec2,
    /// Metres from the doorway where people wait to get in.
    pub wait: f32,
}

impl Door {
    /// Where people step in and out.
    pub(crate) fn step(&self) -> Vec2 {
        self.at + self.out
    }

    fn waiting(&self) -> Vec2 {
        self.at + self.out * self.wait
    }
}

/// A train that loads.
#[derive(Debug, Clone)]
struct Load {
    doors: Vec<Door>,
    /// How many still have to get off.
    inside: usize,
    /// Seconds since the last did.
    since: f32,
    /// Seconds until it is over, once everyone is off.
    left: f32,
}

#[derive(Debug, Clone)]
pub struct Platform {
    setup: Setup,
    people: Vec<Person>,
    /// The trains on the left and on the right of the platform's line.
    loads: [Option<Load>; 2],
    /// People for every 100 m.
    density: f32,
    /// The detail that is for.
    detail: u8,
    /// Seconds to the next look, and to the next new person.
    look: f32,
    next: f32,
    random: Random,
    /// For what people wear, apart so that it does not change what they do.
    colours: Random,
}

impl Platform {
    pub fn new(setup: Setup, seed: u32) -> Self {
        Self {
            setup,
            people: Vec::new(),
            loads: [None, None],
            density: 0.0,
            detail: 0,
            look: 0.0,
            next: 0.0,
            random: Random::new(seed),
            colours: Random::new(!seed),
        }
    }

    pub fn people(&self) -> &[Person] {
        &self.people
    }

    pub fn ground(&self) -> &Ground {
        &self.setup.ground
    }

    /// Metres across.
    pub fn width(&self) -> f32 {
        self.setup.width
    }

    /// Everyone is gone at once, as when the player is far away.
    pub fn empty(&mut self) {
        self.people.clear();
        self.next = 0.0;
    }

    /// Whether people still have to get off the train on this side: 0 for the left, 1 for the right.
    pub fn is_emptying(&self, side: usize) -> bool {
        self.load(side).is_some_and(|load| load.inside > 0)
    }

    /// Whether a train loads on this side.
    pub fn is_loading(&self, side: usize) -> bool {
        self.load(side).is_some()
    }

    fn load(&self, side: usize) -> Option<&Load> {
        self.loads.get(side)?.as_ref()
    }

    /// A train on this side begins to load with these doors, for this many seconds or, with 0,
    /// as long as the platform says. Nothing happens if one loads there already.
    pub fn begin_loading(&mut self, side: usize, doors: Vec<Door>, seconds: f32, now: &Conditions) {
        self.look_at_density(now);
        let inside = (doors.len() as f32 * self.density / 10.0) as usize;
        let left = if seconds > 0.0 {
            seconds
        } else {
            self.loading_time()
        };
        if let Some(place @ None) = self.loads.get_mut(side) {
            *place = Some(Load {
                doors,
                inside,
                since: 0.0,
                left,
            });
        }
    }

    /// Seconds loading takes here if the train does not say.
    pub fn loading_time(&self) -> f32 {
        let own = self.setup.loading_time;
        if own > 0.0 { own } else { LOADING }
    }

    /// The train on this side is there no more.
    pub fn end_loading(&mut self, side: usize) {
        if let Some(load) = self.loads.get_mut(side) {
            *load = None;
        }
    }

    /// Lets time pass. Says for each side whether loading has just ended there.
    pub fn update(&mut self, seconds: f32, now: &Conditions) -> [bool; 2] {
        /// People are moved for no longer than this at once.
        const STEP: f32 = 0.1;
        let mut ended = [false; 2];
        let mut left = seconds;
        while left > 0.0 {
            let step = left.min(STEP);
            left -= step;
            let done = self.step(step, now);
            ended = [0, 1].map(|side| ended[side] || done[side]);
        }
        ended
    }

    fn step(&mut self, seconds: f32, now: &Conditions) -> [bool; 2] {
        self.look -= seconds;
        if self.look <= 0.0 || self.detail != now.detail {
            self.look_at_density(now);
        }
        self.next -= seconds;
        if self.next <= 0.0 {
            self.next = EVERY;
            let wanted = self.density / 100.0 * self.setup.ground.length();
            if now.appear && wanted > self.people.len() as f32 {
                self.come_in(now);
            }
        }
        let ended = [0, 1].map(|side| self.go_on_loading(side, seconds, now));
        self.move_people(seconds);
        ended
    }

    fn look_at_density(&mut self, now: &Conditions) {
        let begun = |band: &&DensityBand| band.from <= now.time;
        let band = self.setup.density.iter().rfind(begun);
        let share = match now.detail {
            0 => 0.2,
            1 => 0.5,
            _ => 1.0,
        };
        self.density = band.map_or(0.0, |band| band.percent.clamp(0.0, 100.0)) * share;
        self.detail = now.detail;
        self.look = LOOK;
    }

    fn go_on_loading(&mut self, side: usize, seconds: f32, now: &Conditions) -> bool {
        let Some(load) = &mut self.loads[side] else {
            return false;
        };
        if load.inside == 0 {
            load.left -= seconds;
            let over = load.left <= 0.0;
            if over {
                self.loads[side] = None;
            }
            return over;
        }
        load.since += seconds;
        if load.since > 1.0 {
            load.since = 0.0;
            // One by each door, as far as they go.
            let out: Vec<Door> = load.doors.iter().take(load.inside).copied().collect();
            load.inside -= out.len();
            for door in out.into_iter().filter(|_| now.appear) {
                self.get_off(door, now);
            }
        }
        false
    }

    /// Which of the characters the next person is.
    fn choose(&mut self, now: &Conditions) -> Option<usize> {
        let fits = |one: &Character| {
            let weather = if now.raining { one.in_rain } else { one.in_dry };
            weather && one.seasons.get(now.season).copied().unwrap_or(true)
        };
        let all = &self.setup.characters;
        let total: f32 = all
            .iter()
            .filter(|one| fits(one))
            .map(|one| one.share)
            .sum();
        let mut left = self.random.part() * total;
        let mut fitting = all.iter().enumerate().filter(|(_, one)| fits(one));
        let chosen = fitting.find(|(_, one)| {
            left -= one.share;
            left < 0.0
        });
        chosen
            .map(|(index, _)| index)
            .or((!all.is_empty()).then_some(0))
    }

    fn add(&mut self, way: Way, state: State, now: &Conditions) {
        let Some(character) = self.choose(now) else {
            return;
        };
        let vary = 0.9 + 0.2 * self.random.part();
        let speed = self.setup.characters[character].walk_speed.max(0.2) * vary;
        // The game never takes 255.
        let palettes = [0; 2].map(|_: u8| self.colours.below(255) as u8);
        let person = Person::new(character, speed, way, state, &self.setup.ground, palettes);
        self.people.push(person);
    }

    fn come_in(&mut self, now: &Conditions) {
        let from = self.pick(&self.setup.ways_in.clone(), self.setup.entrances);
        let Some(mut way) = self.way_to_wait(from) else {
            return;
        };
        // The grid may begin a little way off.
        if way.corners.first() != Some(&from) {
            way.corners.insert(0, from);
        }
        self.add(way, State::Arriving, now);
    }

    fn get_off(&mut self, door: Door, now: &Conditions) {
        let aside = self.random.part() - 0.5;
        let from = door.step() + door.out.perp() * aside;
        let to = self.pick(&self.setup.ways_out.clone(), self.setup.exits);
        let ground = &self.setup.ground;
        let nodes = ground.free_near(from).zip(ground.free_near(to));
        let corners = nodes.and_then(|(from, to)| ground.way(from, to));
        let way = corners.map(on_grid).or_else(|| self.along_line(from, to));
        let Some(mut way) = way else { return };
        way.corners.insert(0, from);
        self.add(way, State::Leaving, now);
    }

    /// One of the `gates` if there are any, or else of the points in the row.
    fn pick(&mut self, gates: &[Vec2], row: PointRow) -> Vec2 {
        if !gates.is_empty() {
            return gates[self.random.below(gates.len())];
        }
        let ground = &self.setup.ground;
        let count = if row.spacing > 0.0 {
            (ground.length() / row.spacing) as usize
        } else {
            1
        };
        let point = ground.at((self.random.below(count) + 1) as f32 * row.spacing);
        point.place + point.right() * row.offset
    }

    /// A way to somewhere to wait: over the grid or, if there is none, along the platform.
    fn way_to_wait(&mut self, from: Vec2) -> Option<Way> {
        let ground = &self.setup.ground;
        let row = self.random.middling(ground.rows(), 2);
        let column = 5 + self.random.middling(9, 3);
        let start = ground.free_near(from);
        if let Some(corners) = start.and_then(|start| ground.way(start, (row, column))) {
            return Some(on_grid(corners));
        }
        let to = self.pick(&[], self.setup.waiting);
        self.along_line(from, to)
    }

    /// Follows the platform's line from one place beside it to another. `None` if something
    /// stands at either.
    fn along_line(&self, from: Vec2, to: Vec2) -> Option<Way> {
        /// Metres between corners.
        const CORNERS: f32 = 10.0;
        let ground = &self.setup.ground;
        if ground.is_blocked(from) || ground.is_blocked(to) {
            return None;
        }
        let [start, end] = [from, to].map(|place| ground.nearest(place));
        let offset = (to - end.place).dot(end.right());
        let long = end.at - start.at;
        let steps = (long.abs() / CORNERS) as usize;
        let between = (1..=steps).map(|step| {
            let point = ground.at(start.at + step as f32 * CORNERS * long.signum());
            point.place + point.right() * offset
        });
        let corners = [from].into_iter().chain(between).chain([to]);
        Some(Way {
            corners: corners.collect(),
            radius: 1.0,
            checked: false,
        })
    }

    fn move_people(&mut self, seconds: f32) {
        let walkers: Vec<Walker> = self.people.iter().map(|person| person.walker).collect();
        let loading = self.loads.iter().any(Option::is_some);
        let mut loads = self.loads.iter().flatten();
        let clear = loading && loads.all(|load| load.inside == 0);
        let mut wishes = Vec::new();
        for (index, person) in self.people.iter_mut().enumerate() {
            let others = walkers.iter().enumerate();
            let others = others.filter(|(other, _)| *other != index);
            let others = others.map(|(_, walker)| *walker);
            let character = self.setup.characters.get(person.character);
            person.walk(seconds, &self.setup.ground, others, character);
            let wish = person.decide([loading, clear], character, &mut self.random);
            wishes.extend(wish.map(|wish| (index, wish)));
        }
        for (index, wish) in wishes {
            self.grant(index, wish);
        }
        self.people.retain(|person| person.state != State::Gone);
    }

    fn grant(&mut self, index: usize, wish: Wish) {
        let place = self.people[index].place();
        match wish {
            Wish::Door => {
                let door = self.nearest_door(place);
                let person = &mut self.people[index];
                person.state = door.map_or(State::Waiting, State::ToDoor);
                if let Some(door) = door {
                    person.way = Way {
                        corners: vec![place, door.waiting()],
                        radius: 1.0,
                        checked: false,
                    };
                }
            }
            Wish::Board => {
                if let Some(door) = self.nearest_door(place) {
                    self.people[index].state = State::Boarding(door);
                }
            }
            Wish::Stroll => {
                /// Metres to the furthest point of interest someone goes to.
                const NEAR: f32 = 25.0;
                let near = |to: &&Vec2| to.distance(place) < NEAR;
                let interests = self.setup.interests.iter().filter(near);
                let interests: Vec<Vec2> = interests.copied().collect();
                let amused = !self.people[index].amused && !interests.is_empty();
                let way = if amused {
                    let to = interests[self.random.below(interests.len())];
                    let ground = &self.setup.ground;
                    let nodes = ground.free_near(place).zip(ground.free_near(to));
                    let corners = nodes.and_then(|(from, to)| ground.way(from, to));
                    corners.map(on_grid).or_else(|| self.along_line(place, to))
                } else {
                    self.way_to_wait(place)
                };
                if let Some(way) = way {
                    self.people[index].amused = amused;
                    self.people[index].send(way);
                }
            }
        }
    }

    /// The nearest door of a train that loads, on either side by chance if both do.
    fn nearest_door(&mut self, place: Vec2) -> Option<Door> {
        let has_doors = |load: &&Load| !load.doors.is_empty();
        let loads: Vec<&Load> = self.loads.iter().flatten().filter(has_doors).collect();
        let load = loads.get(self.random.below(loads.len()))?;
        let away = |door: &&Door| door.waiting().distance_squared(place);
        let doors = load.doors.iter();
        doors.min_by(|a, b| away(a).total_cmp(&away(b))).copied()
    }
}

fn on_grid(corners: Vec<Vec2>) -> Way {
    Way {
        corners,
        radius: 0.4,
        checked: true,
    }
}

#[cfg(test)]
mod tests;
