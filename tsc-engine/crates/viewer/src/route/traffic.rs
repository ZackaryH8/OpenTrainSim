//! The trains the computer drives: what the dispatcher is told of the route, and the trains moved
//! as it says (spec: `ai-traffic.md`).

use dispatcher::{
    Dispatcher, LinkSpeed, Motion, Place, Player, Seen, Service, SignalSpeed, State, Track,
};
use world::Leg;

use super::guide::line_uses;
use super::*;

mod portals;

pub(super) use portals::Waiting;

/// Seconds between looks at who may go on.
const EVERY: f64 = 1.0;

/// Slower than this, metres per second, the player's train stands.
const STANDING: f32 = 0.1;

type SignalPlaces = HashMap<Guid, Vec<(f32, bool)>>;
type SignalSpeeds = HashMap<Guid, Vec<SignalSpeed>>;

/// The computer's trains.
#[derive(Default)]
pub(super) struct Traffic {
    pub dispatcher: Dispatcher,
    /// Where trains are held: by ribbon, metres along it, and whether going towards its finish.
    pub signals: SignalPlaces,
    /// The speeds signals set for ways past them.
    pub speeds: SignalSpeeds,
    /// The trains still in their portals.
    pub waiting: Vec<Waiting>,
    /// Seconds since the scenario started.
    pub now: f64,
    /// Seconds to the next look at who may go on.
    pub(super) wait: f64,
}

/// Where the first link of each signal is that trains stop at.
pub(super) fn stopping_signals(setups: &[signalling::Setup]) -> SignalPlaces {
    let mut places = SignalPlaces::new();
    let stopping = setups.iter().filter(|setup| setup.stopping);
    for place in stopping.filter_map(|setup| setup.links.first()?.place) {
        let on = places.entry(place.ribbon).or_default();
        on.push((place.at, place.forward));
    }
    places
}

/// The speeds of the further links of signals trains stop at, `unit` making metres
/// per second of one at a place.
pub(super) fn signal_speeds(
    setups: &[signalling::Setup],
    unit: impl Fn(&TrackFollower) -> f32,
) -> SignalSpeeds {
    let mut speeds = SignalSpeeds::new();
    for setup in setups.iter().filter(|setup| setup.stopping) {
        let Some(head) = setup.links.first().and_then(|link| link.place) else {
            continue;
        };
        let links = setup.links.iter().skip(1).filter_map(|link| {
            let place = link.place?;
            let unit = unit(&place);
            Some(LinkSpeed {
                ribbon: place.ribbon,
                at: place.at,
                forward: place.forward,
                speed: link.record.speed_limit.max(0) as f32 * unit,
            })
        });
        let links: Vec<_> = links.collect();
        if links.iter().any(|link| link.speed > 0.0) {
            speeds.entry(head.ribbon).or_default().push(SignalSpeed {
                at: head.at,
                forward: head.forward,
                links,
            });
        }
    }
    speeds
}

impl RouteView {
    /// Gives the drivers of the scenario's other trains what they have to do.
    pub(super) fn start_traffic(&mut self) {
        let driven = |consist: &Consist| consist.driver.is_some();
        let others = self.scenario.as_ref().map(|scenario| &scenario.others);
        if !others.is_some_and(|others| others.iter().any(|(_, consist)| driven(consist))) {
            return;
        }
        let Some(places) = self.trackway() else {
            return;
        };
        let (Some(scenario), Some(train)) = (&self.scenario, &mut self.train) else {
            return;
        };
        train.guide.tasked = self.task.is_some() && !scenario.free_roam;
        train.guide.lines = line_uses(&train.graph, &train.properties, &train.rules);
        let mut dispatcher = Dispatcher::new(Track {
            lines: train.guide.lines.clone(),
            signals: train.traffic.signals.clone(),
            speeds: train.traffic.speeds.clone(),
        });
        let find = |name: &str| {
            let marker = places.waits.get(name).copied().unwrap_or_default();
            Some(Place {
                stretches: places.markers.get(name)?.clone(),
                wait: marker.wait,
                plain_length: marker.plain_length,
                portal: places.portals.contains(name),
            })
        };
        for (index, stock) in train.others.iter().enumerate() {
            let Some(order) = stock.order else { continue };
            let mut others = scenario.others.iter();
            let consist = others.find(|(which, _)| *which == Some(order));
            let driver = consist.and_then(|(_, consist)| consist.driver.as_ref());
            let drive = train.drive.as_ref();
            let abilities = drive.and_then(|drive| drive.abilities(index));
            let (Some(driver), Some((performance, electric))) = (driver, abilities) else {
                continue;
            };
            let calls = dispatcher::calls(driver, find);
            if calls.is_empty() {
                dispatcher.man(stock.number);
                continue;
            }
            let service = Service {
                calls,
                start: dispatcher::starts_in(driver.start_time, scenario.start as f32),
                start_speed: driver.start_speed,
                class: driver.service_class,
                electric,
                performance,
            };
            dispatcher.add(stock.number, service);
        }
        for waiting in &mut train.traffic.waiting {
            let mut others = scenario.others.iter();
            let consist = others.find(|(which, _)| *which == waiting.stock.order);
            let driver = consist.and_then(|(_, consist)| consist.driver.as_ref());
            let able = train
                .drive
                .as_mut()
                .map(|drive| drive.performance_of(&waiting.vehicles));
            let (Some(driver), Some(Ok((performance, electric)))) = (driver, able) else {
                continue;
            };
            let calls = dispatcher::calls(driver, find);
            let (Some(portal), false) = (places.markers.get(&waiting.portal), calls.is_empty())
            else {
                continue;
            };
            let mut service = Service {
                calls,
                start: dispatcher::starts_in(driver.start_time, scenario.start as f32),
                start_speed: driver.start_speed,
                class: driver.service_class,
                electric,
                performance,
            };
            let (seconds, speed) = dispatcher::out_after(&service, waiting.stock.length());
            service.start += seconds;
            service.start_speed = speed;
            waiting.due = Some((service, portal.clone()));
        }
        train.traffic.dispatcher = dispatcher;
        train.traffic.wait = 0.0;
    }
}

impl Train {
    /// Once a second: finds the computer's trains their ways, gives them track to go on to and
    /// sets the points there.
    pub(super) fn direct(&mut self, seconds: f64) {
        self.traffic.wait -= seconds;
        let idle = self.traffic.dispatcher.is_empty() && self.traffic.waiting.is_empty();
        if self.traffic.wait > 0.0 || idle {
            return;
        }
        self.traffic.wait = EVERY;
        self.come_out();
        let numbers = |index| {
            let drive = self.drive.as_ref();
            drive.map_or_else(Vec::new, |drive| drive.numbers(Some(index)))
        };
        let seen = self.others.iter().enumerate().map(|(index, stock)| Seen {
            vehicles: numbers(index),
            number: stock.number,
            ends: stock.ends,
            length: stock.length(),
            under: stock.spans(self.rails()),
        });
        let mut seen: Vec<_> = seen.collect();
        if self.taken {
            // The computer has the player's train.
            seen.push(Seen {
                number: self.stock.number,
                ends: [true, false].map(|front| self.stock.end(self.rails(), front)),
                length: self.stock.length(),
                under: self.stock.spans(self.rails()),
                vehicles: self
                    .drive
                    .as_ref()
                    .map_or_else(Vec::new, |d| d.numbers(None)),
            });
        }
        let player = if self.taken {
            Player::default()
        } else {
            self.player()
        };
        let now = self.traffic.now;
        let traffic = &mut self.traffic;
        let points = traffic.dispatcher.plan(now, &self.graph, &seen, &player);
        for index in 0..self.others.len() {
            let number = self.others[index].number;
            let state = self.traffic.dispatcher.state(number);
            let driven = matches!(state, Some(State::Running | State::Standing { .. }));
            let front = self.traffic.dispatcher.front_leads(number);
            if let Some(drive) = &mut self.drive {
                match state {
                    Some(State::Finished | State::Lost { .. }) => drive.leave_lights(index),
                    _ => drive.light_ends(index, driven.then_some(front)),
                }
                drive.set_manned(index, state.is_some());
            }
            if driven && !front {
                // Its front follows its rear, not the way it came.
                let mut under = self.others[index].ribbons(self.rails());
                under.reverse();
                self.others[index].trail = under;
            }
        }
        if self.taken && !self.traffic.dispatcher.front_leads(self.stock.number) {
            let mut under = self.stock.ribbons(self.rails());
            under.reverse();
            self.stock.trail = under;
        }
        self.set_points(&points);
    }

    /// How the player's train goes on, if the computer has taken it.
    pub(super) fn taken_motion(&mut self, seconds: f64) -> Option<Motion> {
        if !self.taken {
            return None;
        }
        let number = self.stock.number;
        let ends = [true, false].map(|front| self.stock.end(self.rails(), front));
        let now = self.traffic.now;
        Some(self.traffic.dispatcher.drive(number, now, seconds, ends))
    }

    /// The driven train as the dispatcher has to know it.
    // ASSUMPTION(Q119): a moving train keeps free what it needs to stop, and as much again.
    fn player(&self) -> Player {
        let rails = self.rails();
        let speed = self
            .drive
            .as_ref()
            .map_or(0.0, |drive| drive.speed_of(None)) as f32;
        let lead = self.stock.end(rails, speed >= 0.0);
        let reach = if speed.abs() < STANDING {
            0.0
        } else {
            200.0 + 1.5 * speed * speed
        };
        let way = self.guide.ahead();
        let mut ahead = Vec::new();
        if way.first() == Some(&Leg::from(lead)) {
            let mut left = reach;
            for (index, leg) in way.iter().enumerate() {
                if left <= 0.0 {
                    break;
                }
                let length = self.graph.length(leg.ribbon).unwrap_or(0.0);
                let from = match (index, leg.forward) {
                    (0, _) => lead.at,
                    (_, true) => 0.0,
                    (_, false) => length,
                };
                let to = if leg.forward {
                    (from + left).min(length)
                } else {
                    (from - left).max(0.0)
                };
                ahead.push((leg.ribbon, from.min(to), from.max(to)));
                left -= (to - from).abs().max(0.01);
            }
        } else if reach > 0.0 {
            walk(
                &self.graph,
                lead,
                reach,
                |_| false,
                |ribbon, a, b, _| ahead.push((ribbon, a.min(b), a.max(b))),
            );
        }
        Player {
            under: self.stock.spans(rails),
            ahead,
            way: way.to_vec(),
            journey: self.journey(),
            undecided: self.guide.is_undecided(),
            vehicles: self
                .drive
                .as_ref()
                .map_or_else(Vec::new, |drive| drive.numbers(None)),
        }
    }

    /// How another train goes on if the computer drives it now.
    pub(super) fn computer_drives(&mut self, other: usize, seconds: f64) -> Option<Motion> {
        let stock = &self.others[other];
        let dispatcher = &mut self.traffic.dispatcher;
        match dispatcher.state(stock.number)? {
            State::Running | State::Standing { .. } => {
                Some(dispatcher.drive(stock.number, self.traffic.now, seconds, stock.ends))
            }
            // Nobody holds it if something pushes it.
            _ => None,
        }
    }

    /// Takes the trains off the route that have gone into a portal.
    pub(super) fn leave_by_portals(&mut self) {
        for other in (0..self.others.len()).rev() {
            let number = self.others[other].number;
            if self.traffic.dispatcher.state(number) != Some(State::Gone) {
                continue;
            }
            self.leave_signals(Some(other));
            self.others.remove(other);
            self.traffic.dispatcher.remove(number);
            self.shunting.forget_candidate();
            if let Some(drive) = &mut self.drive {
                drive.remove_train(other);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signalling::{Link, Setup};

    #[test]
    fn trains_are_held_at_the_first_link_of_signals_they_stop_at() {
        let link = |at| Link {
            place: Some(signalling::Place {
                ribbon: Guid([7, 0]),
                at,
                forward: false,
            }),
            ..Link::default()
        };
        let signal = |stopping, at| Setup {
            stopping,
            links: vec![link(at), link(at + 50.0)],
            ..Setup::default()
        };
        // The second is a distant, the last is not on the track.
        let setups = [signal(true, 10.0), signal(false, 20.0), Setup::default()];
        let places = stopping_signals(&setups);
        assert_eq!(places[&Guid([7, 0])], [(10.0, false)]);
        assert_eq!(places.len(), 1);
    }

    #[test]
    fn links_give_their_speeds_in_the_routes_unit() {
        let link = |at, speed_limit| Link {
            place: Some(signalling::Place {
                ribbon: Guid([7, 0]),
                at,
                forward: true,
            }),
            record: world::LinkData {
                speed_limit,
                ..world::LinkData::default()
            },
            ..Link::default()
        };
        let setup = Setup {
            stopping: true,
            links: vec![link(10.0, 0), link(20.0, -9), link(30.0, 36)],
            ..Setup::default()
        };
        let speeds = signal_speeds(&[setup], |_| 1.0 / 3.6);
        let [signal] = &speeds[&Guid([7, 0])][..] else {
            panic!("{speeds:?}");
        };
        let [none, set] = &signal.links[..] else {
            panic!("{signal:?}");
        };
        assert_eq!((signal.at, none.at, set.at), (10.0, 20.0, 30.0));
        assert_eq!(none.speed, 0.0);
        assert!((set.speed - 10.0).abs() < 1e-4);
    }
}
