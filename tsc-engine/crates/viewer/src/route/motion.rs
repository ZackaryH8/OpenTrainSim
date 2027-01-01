//! A train moving along the track: signals, points, the front's walk, and what it reports.

use super::shunting::tell_places;
use super::stock::Rails;
use super::*;
use signalling::{Beyond, Permission};

impl Train {
    pub(super) fn start_signals(&mut self, (setups, motors): SignalSetups, library: &Arc<Library>) {
        if let Some(drive) = &mut self.drive {
            let sounds = setups.sounds.iter().map(|sound| (sound, None));
            drive.place_sounds(library, None, sounds);
        }
        self.guide.by_hand = motors.iter().map(|&(by_hand, _)| by_hand).collect();
        self.traffic.signals = traffic::stopping_signals(&setups.signals);
        self.traffic.speeds = traffic::signal_speeds(&setups.signals, |place| {
            unit_at(&self.properties, &self.rules, place)
        });
        let motors = motors.into_iter().map(|(_, seconds)| seconds).collect();
        let (length, speed) = self.size_and_speed();
        let stock = &self.stock;
        let own = signals::train_at(stock.follower, length, &stock.trail, speed, stock.class);
        let others = self.others.iter().map(|other| other.signalled(0.0));
        let trains: Vec<_> = std::iter::once(own).chain(others).collect();
        self.signals = Some(Signals::start(
            setups,
            self.graph.clone(),
            motors,
            library,
            self.drive.as_ref().map(|drive| drive.scenario() as _),
            &trains,
            self.is_metric(),
        ));
    }

    /// The unit of the track the front of the train is on: km/h rather than mph.
    pub(super) fn is_metric(&self) -> bool {
        metric_at(&self.properties, &self.rules, &self.stock.follower).unwrap_or(false)
    }

    /// Takes the unit for the HUD, which keeps it wherever the train goes. Without track rules
    /// here it stays as it was, miles to begin with.
    pub(super) fn read_unit(&mut self) {
        let here = metric_at(&self.properties, &self.rules, &self.stock.follower);
        self.metric = here.or(self.metric).or(Some(false));
    }

    pub(super) fn run_signals(&mut self, seconds: f64) {
        let (length, speed) = self.size_and_speed();
        let metric = self.is_metric();
        let stretch = self
            .line
            .as_ref()
            .map(|&(_, since)| (since - length, since));
        if let Some(signals) = &mut self.signals {
            let stock = &self.stock;
            let train = signals::train_at(stock.follower, length, &stock.trail, speed, stock.class);
            signals.set_metric(metric);
            signals.frame(seconds, &train, self.drive.as_mut(), stretch);
            if let Some(drive) = &mut self.drive {
                signals.crossing_looks(|object, look| drive.tell_object(object, look));
                drive.switch_objects(|object, part| signals.is_off(object, part));
            }
        }
    }

    /// The end of the train on the driver's `behind` or other side, going outwards, and whether it
    /// is the front.
    pub(super) fn end(&self, behind: bool) -> (TrackFollower, bool) {
        let turned = self.drive.as_ref().is_some_and(Drive::driver_turned);
        let front = behind == turned;
        let mut place = self.stock.follower;
        if !front {
            place = self.stock.back(self.rails(), self.stock.length());
            place.turn_round();
        }
        (place, front)
    }

    /// Asks to pass the signal ahead or behind at danger. `wanted` are the vehicles of the coupling
    /// job under way; `any` allows it with other trains in the way too. `None` if there is no
    /// signal.
    pub(super) fn request_pass(
        &mut self,
        behind: bool,
        wanted: &[&str],
        any: bool,
    ) -> Option<Permission> {
        let (lead, front) = self.end(behind);
        let numbers = |other| {
            let drive = self.drive.as_ref();
            drive.map_or_else(Vec::new, |drive| drive.numbers(Some(other)))
        };
        let others: Vec<_> = self.others.iter().enumerate().collect();
        let others: Vec<_> = others
            .into_iter()
            .map(|(at, stock)| {
                let mut numbers = numbers(at).into_iter();
                let is_wanted = numbers.any(|number| wanted.contains(&number.as_str()));
                (stock.spans(self.rails()), is_wanted)
            })
            .collect();
        let may = |beyond: &Beyond| may_pass(beyond, &others, any);
        self.signals.as_mut()?.request_pass((lead, !front), may)
    }

    /// Whether the next signal on that side is at danger within `reach` metres.
    pub(super) fn is_at_danger(&mut self, behind: bool, reach: f32) -> bool {
        let (lead, _) = self.end(behind);
        let signals = self.signals.as_mut();
        signals.is_some_and(|signals| signals.is_at_danger(lead, reach))
    }

    /// Whether there are points on that side within `reach` metres.
    pub(super) fn has_points(&self, behind: bool, reach: f32) -> bool {
        self.graph.next_points(self.end(behind).0, reach).is_some()
    }

    /// The player's key for the points on that side. Outside free roam only those worked by
    /// hand are looked for, and another driver may have them (`cScenarioManager` slot 59).
    /// Points not worked by hand stay while a train is on them (`cTrackPattern::isLocked`).
    pub(super) fn throw_points(&mut self, behind: bool, roams: bool) -> Option<String> {
        let (place, towards_front) = self.end(behind);
        let take = |junction| roams || self.graph.is_manual(junction);
        let (junction, before) = self.graph.next_points_where(place, f32::MAX, take)?;
        if !roams && self.traffic.dispatcher.holds(junction) {
            return Some("points locked by another train".to_owned());
        }
        if !self.graph.is_manual(junction) {
            let stocks = std::iter::once(&self.stock).chain(&self.others);
            let mut under = stocks.flat_map(|stock| stock.spans(self.rails()));
            if under.any(|stretch| self.graph.is_on_points(junction, stretch)) {
                return None;
            }
        }
        let state = self.graph.throw(junction)?;
        if let Some(signals) = &mut self.signals {
            signals.set_points(junction, state);
        }
        // Behind the train, the way back is now the way the points are set.
        if !towards_front && let Some(index) = self.stock.trail.iter().position(|&id| id == before)
        {
            self.stock.trail.drain(..index);
        }
        self.line = None;
        let which = if behind { "behind" } else { "ahead" };
        Some(format!("points {which} switched"))
    }

    pub(super) fn advance(&mut self, seconds: f64) {
        let clock = self.clock;
        self.advance_front(seconds);
        self.roll_others(seconds);
        self.run_signals(seconds);
        self.move_nodes();
        self.leave_by_portals();
        if let Some(drive) = &self.drive {
            self.stock.open_gaps(drive.gaps());
        }
        self.shunt();
        self.place_cars();
        let physics = self.drive.as_ref().filter(|_| !self.taken);
        self.stock
            .ride(self.clock - clock, physics.map(Drive::share));
    }

    pub(super) fn advance_front(&mut self, seconds: f64) {
        let slope = self.stock.slope(self.rails());
        let bogie_slopes: Vec<Vec<f32>> = self
            .stock
            .cars
            .iter()
            .map(|car| {
                if car.slopes.is_empty() {
                    vec![slope]
                } else {
                    car.slopes.clone()
                }
            })
            .collect();
        self.feel_track();
        let line = self.scripts_line();
        let taken = self.taken_motion(seconds);
        if let Some(drive) = &mut self.drive {
            if let Some((profile, places, train)) = line {
                drive.set_line(profile, places, train);
            }
            tell_places(drive, None, &self.stock);
            drive.set_bogie_slopes(bogie_slopes);
            let ran = drive.ran();
            let mut moved = drive.advance(seconds, slope);
            // Its own levers move nothing once the computer has the train.
            if let Some(motion) = taken {
                drive.carry_driven(motion.speed);
                moved = f64::from(motion.metres);
                // The computer's train moves by the frame, not by the physics' steps.
                self.clock += seconds;
            } else {
                self.clock += drive.ran() - ran;
            }
            if let Some((_, since)) = &mut self.line {
                *since += moved as f32;
            }
            let rails = Rails {
                graph: &self.graph,
                shapes: &self.shapes,
            };
            let left = if taken.is_some() {
                self.stock.carry(&self.graph, moved as f32)
            } else {
                self.stock.roll(rails, moved as f32)
            };
            if left > 0.0 {
                // The buffers.
                drive.halt();
            }
            return;
        }
        self.clock += seconds;
        let rails = Rails {
            graph: &self.graph,
            shapes: &self.shapes,
        };
        let left = self.stock.roll(rails, (self.speed * seconds) as f32);
        if left > 0.0 {
            // The end of the track: go back the way it came.
            self.stock.follower.turn_round();
        }
    }

    /// Puts what the animations and controls changed on the models of the cars and the cab.
    pub(super) fn move_nodes(&mut self) {
        let Some(drive) = &mut self.drive else { return };
        for (train, vehicle, update) in drive.take_updates() {
            let children = drive.children(train, vehicle);
            let key =
                |path: &[usize], name: &str| script::child_key(children.as_deref(), path, name);
            let stock = match train {
                None => Some(&mut self.stock),
                Some(other) => self.others.get_mut(other),
            };
            let Some(car) = stock.and_then(|stock| stock.cars.get_mut(vehicle)) else {
                continue;
            };
            if let Some(nodes) = car.model.as_ref().and_then(|model| model.nodes()) {
                let pose = car.pose.get_or_insert_with(|| nodes.rest_pose());
                animate::apply(nodes, pose, &update);
            }
            for child in &mut car.text_models {
                let Some(nodes) = child.model.as_ref().and_then(|model| model.nodes()) else {
                    continue;
                };
                let pose = child.pose.get_or_insert_with(|| nodes.rest_pose());
                let name = key(&[child.index], &child.name);
                animate::apply_child(nodes, pose, &name, &update);
            }
            if train.is_some() || vehicle != drive.seen_cab().vehicle {
                continue;
            }
            if let Some((cab, _)) = &self.cab {
                let pose = self.cab_pose.get_or_insert_with(|| cab.nodes().rest_pose());
                animate::apply_cab(cab.nodes(), pose, &update);
            }
            for part in &mut self.cab_parts {
                let name = key(&part.child, &part.name);
                animate::apply_part(part.model.nodes(), &mut part.pose, &name, &update);
            }
        }
        for part in &mut self.cab_parts {
            if let Some(place) = drive.child_place(drive.seen_cab().vehicle, &part.child) {
                part.matrix = place;
            }
        }
    }

    /// The line for the scripts, each vehicle's front and rear on it, and the train's.
    pub(super) fn scripts_line(&mut self) -> Option<(Rc<TrackProfile>, Places, (f32, f32))> {
        let length = self.drive.as_ref()?.length();
        let stale = |(_, since): &(Rc<TrackProfile>, f32)| since.abs() >= LINE_STALE;
        if self.line.as_ref().is_none_or(stale) {
            let line = Line {
                graph: &self.graph,
                properties: &self.properties,
                rules: &self.rules,
                secondary: self.secondary,
                signs: &self.signs,
            };
            let shapes = &self.shapes;
            let profile = line.profile(
                self.stock.follower,
                length,
                &self.stock.trail,
                |ribbon, at| {
                    shapes
                        .get(&ribbon)
                        .map_or(0.0, |(curves, _)| world::signed_curvature_at(curves, at))
                },
            );
            self.line = Some((Rc::new(profile), 0.0));
        }
        let (profile, since) = self.line.as_ref()?;
        let places = self
            .stock
            .cars
            .iter()
            .map(|car| {
                let front = since - (car.behind - car.length / 2.0);
                let rear = front - car.length;
                if car.flipped {
                    (rear, front)
                } else {
                    (front, rear)
                }
            })
            .collect();
        Some((profile.clone(), places, (since - length, *since)))
    }

    /// Tells the drive what the track is like under the trains that are heard.
    fn feel_track(&mut self) {
        let Some(drive) = &self.drive else { return };
        let heard = drive.heard();
        let own = (None, drive.bogie_places().to_vec());
        let others = heard.into_iter().map(|(at, bogies)| (Some(at), bogies));
        for (train, bogies) in std::iter::once(own).chain(others).collect::<Vec<_>>() {
            let under = self.under(train, &bogies);
            if let Some(drive) = &mut self.drive {
                drive.set_track(train, under);
            }
        }
        // The reverb is that of the track where the driven train is nearest to the camera.
        let behind = self.drive.as_ref().and_then(Drive::nearest_the_camera);
        let place = behind.map(|behind| self.stock.back(self.rails(), behind));
        let reverb = place.and_then(|place| self.track_sounds.reverb(&place));
        if let (Some(reverb), Some(drive)) = (reverb, &mut self.drive) {
            drive.set_reverb(reverb);
        }
    }

    /// What the track under a train is like, for its sounds: `None` is the driven one, and
    /// `bogies` are how far behind its front they are.
    fn under(&mut self, train: Option<usize>, bogies: &[f32]) -> Under {
        let stock = match train {
            None => &self.stock,
            Some(other) => &self.others[other],
        };
        let back = |behind: f32| stock.back(self.rails(), behind);
        let curvatures = bogies.iter().map(|&behind| {
            let follower = back(behind);
            let shape = self.shapes.get(&follower.ribbon);
            shape.map_or(0.0, |(curves, _)| world::curvature_at(curves, follower.at))
        });
        let curvatures = curvatures.collect();
        let drive = self.drive.as_ref();
        let length = match train {
            None => drive.map_or(0.0, Drive::length),
            Some(_) => stock.length(),
        };
        let ends =
            [back(0.0), back(length)].map(|follower| self.track_sounds.at(&self.graph, &follower));
        Under { ends, curvatures }
    }

    /// Whether any part of the train is on a marker.
    pub(super) fn is_on(&self, marker: &[(Guid, f32, f32)]) -> bool {
        self.stock.spans(self.rails()).iter().any(|&(r, a, b)| {
            marker
                .iter()
                .any(|&(ribbon, from, to)| r == ribbon && a <= to && b >= from)
        })
    }

    /// Metres from the leading end to a marker, the way the driver faces. `None` if the points
    /// do not lead there within [`STOP_REACH`].
    pub(super) fn distance_to(&self, marker: &[(Guid, f32, f32)]) -> Option<f32> {
        let mut lead = self.stock.follower;
        if self.drive.as_ref().is_some_and(Drive::driver_turned) {
            lead = self.stock.back(self.rails(), self.stock.length());
            lead.forward = !lead.forward;
        }
        let mut found = None;
        walk(
            &self.graph,
            lead,
            STOP_REACH,
            |_| false,
            |ribbon, a, b, covered| {
                if found.is_some() {
                    return;
                }
                found = marker
                    .iter()
                    .filter(|&&(r, from, to)| r == ribbon && a.min(b) <= to && a.max(b) >= from)
                    .map(|&(_, from, to)| covered + (a.clamp(from, to) - a).abs())
                    .reduce(f32::min);
            },
        );
        found
    }

    /// What the HUD shows of the line: the train, and what is ahead the way it goes.
    pub(super) fn line(&self, speed_signs: bool) -> hud::Track {
        let Some(drive) = &self.drive else {
            return hud::Track::default();
        };
        let reading_speed = drive.gauges().speed;
        // Standing still, the way the driver faces.
        let backwards = reading_speed < -0.1 || (reading_speed <= 0.1 && drive.driver_turned());
        let length = drive.length().max(1.0);
        // The end that leads, facing the way the train goes.
        let mut lead = self.stock.follower;
        if backwards {
            lead = self.stock.back(self.rails(), length);
            lead.forward = !lead.forward;
        }
        let cars = self
            .stock
            .cars
            .iter()
            .enumerate()
            .map(|(index, car)| {
                let start = car.behind - car.length / 2.0;
                let behind = if backwards {
                    length - start - car.length
                } else {
                    start
                };
                hud::Blob {
                    behind,
                    length: car.length,
                    driven: index == self.driver,
                    engine: car.engine,
                }
            })
            .collect();
        let reach = profile_reach(&self.zoom, reading_speed.abs() as f32, length);
        // The lowest limit anywhere under the train, so that a higher one counts once the rear
        // is past it (spec: track, rule 2a).
        let mut limit: Option<i32> = None;
        let height = |follower: &TrackFollower| {
            let (curves, heights) = self.shapes.get(&follower.ribbon)?;
            Some(world::point_at(curves, heights, follower.at)?.position[1] as f32)
        };
        let mut profile = Vec::new();
        let mut behind = 0.0;
        while behind <= length {
            let mut follower = lead;
            follower.advance_preferring(&self.graph, -behind, |id| self.stock.trail.contains(&id));
            if let Some(here) = self.limit_at(&follower) {
                limit = Some(limit.map_or(here, |limit| limit.min(here)));
            }
            if let Some(h) = height(&follower) {
                profile.push((-behind, h));
            }
            behind += SAMPLE;
        }
        profile.reverse();
        // Only signals trains stop at, as in the game (spec: hud, rule 27).
        let signal = |object| match &self.signals {
            Some(signals) => signals.is_stopping(object).then_some(hud::Mark::Signal),
            None => Some(hud::Mark::Signal),
        };
        let ahead = marks_ahead(
            &self.graph,
            &self.properties,
            &self.rules,
            lead,
            self.limit_at(&lead),
            self.secondary,
            reach,
            signal,
            height,
        );
        profile.extend(ahead.profile.into_iter().skip(1));
        let mut posts = posts::Lineside {
            graph: &self.graph,
            properties: &self.properties,
            signs: &self.signs,
            secondary: self.secondary,
        }
        .posts(
            lead,
            [length, reach],
            |id| self.stock.trail.contains(&id),
            self.metric.unwrap_or_default(),
            signal,
        );
        // Without signs, it is where the limit of the track changes.
        if !speed_signs {
            posts.retain(|(_, mark)| !matches!(mark, hud::Mark::Limit(_)));
            posts.extend(limits_beside(
                &self.graph,
                &self.properties,
                &self.rules,
                lead,
                length,
                self.secondary,
                |id| self.stock.trail.contains(&id),
            ));
            let limits = ahead.marks.iter();
            posts.extend(limits.filter(|(_, mark)| matches!(mark, hud::Mark::Limit(_))));
        }
        let mut marks = ahead.marks;
        let mut names = Vec::new();
        for stretch in markers_along(&self.graph, &self.properties, lead, length, reach, |id| {
            self.stock.trail.contains(&id)
        }) {
            let mark = hud::Mark::Marker {
                name: names.len(),
                kind: stretch.kind,
                length: stretch.end - stretch.start,
                middle: stretch.middle,
            };
            names.push(stretch.name);
            marks.push((stretch.start, mark));
        }
        marks.sort_by(|a, b| a.0.total_cmp(&b.0));
        let gradient = self.stock.slope(self.rails()) * if backwards { -100.0 } else { 100.0 };
        let middle = self.stock.back(self.rails(), length / 2.0);
        let curvature = self.shapes.get(&middle.ribbon).map_or(0.0, |(curves, _)| {
            let bend = world::curvature_at(curves, middle.at);
            if middle.forward { bend } else { -bend }
        });
        hud::Track {
            cars,
            length,
            reach,
            marks,
            posts,
            names,
            profile,
            limit,
            gradient,
            gradient_unit: gradient_unit_at(&self.properties, &self.rules, &lead),
            curvature,
        }
    }

    pub(super) fn limit_at(&self, place: &TrackFollower) -> Option<i32> {
        limit_at(&self.properties, &self.rules, place, self.secondary)
    }
}

/// Stretches of ribbon: from and to, the lower first.
type Spans = Vec<(Guid, f32, f32)>;

/// Whether a signal may be passed at danger, with these `others` on the route: where each stands,
/// and whether the coupling job under way is about its vehicles. Those are what the driver has to
/// get to, so with them there it always may; any other train in the way forbids it, unless `any`.
fn may_pass(beyond: &Beyond, others: &[(Spans, bool)], any: bool) -> bool {
    let mut clear = !beyond.points_against;
    for &(ribbon, from, to) in &beyond.spans {
        let here = |spans: &[(Guid, f32, f32)]| {
            let mut spans = spans.iter();
            spans.any(|&(id, start, end)| id == ribbon && start <= to && end >= from)
        };
        let mut there = others.iter().filter(|(spans, _)| here(spans)).peekable();
        clear &= any || there.peek().is_none();
        if there.any(|&(_, is_wanted)| is_wanted) {
            return true;
        }
    }
    clear
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_red_signal_may_be_passed_if_the_track_is_clear_or_holds_what_to_couple_to() {
        let ribbon = |id| Guid([id, 0]);
        let beyond = Beyond {
            spans: vec![(ribbon(1), 100.0, 200.0), (ribbon(2), 0.0, 50.0)],
            points_against: false,
        };
        let train = |id, from, to, is_wanted| (vec![(ribbon(id), from, to)], is_wanted);
        assert!(may_pass(&beyond, &[], false));
        // Before the signal and past the next one.
        let elsewhere = [train(1, 0.0, 90.0, false), train(2, 60.0, 90.0, false)];
        assert!(may_pass(&beyond, &elsewhere, false));
        let other = train(1, 190.0, 210.0, false);
        assert!(!may_pass(&beyond, std::slice::from_ref(&other), false));
        assert!(may_pass(&beyond, std::slice::from_ref(&other), true));
        // The vehicles to couple to count wherever they are among the others.
        let wanted = train(2, 40.0, 60.0, true);
        assert!(may_pass(&beyond, &[other, wanted.clone()], false));

        let against = Beyond {
            points_against: true,
            ..beyond
        };
        assert!(!may_pass(&against, &[], true));
        assert!(may_pass(&against, &[wanted], false));
    }
}
