//! A train moving along the track: signals, points, the front's walk, and what it reports.

use super::*;

impl Train {
    pub(super) fn start_signals(&mut self, (setups, motors): SignalSetups, library: &Arc<Library>) {
        let (length, speed) = self.size_and_speed();
        let train = signals::train_at(self.follower, length, &self.trail, speed);
        if let Some(drive) = &mut self.drive {
            let sounds = setups.sounds.iter().map(|sound| (sound, None));
            drive.place_sounds(library, None, sounds);
        }
        self.signals = Some(Signals::start(
            setups,
            self.graph.clone(),
            motors,
            library,
            self.drive.as_ref().map(|drive| drive.scenario() as _),
            &train,
        ));
    }

    pub(super) fn run_signals(&mut self, seconds: f64) {
        let (length, speed) = self.size_and_speed();
        let stretch = self
            .line
            .as_ref()
            .map(|&(_, since)| (since - length, since));
        if let Some(signals) = &mut self.signals {
            let train = signals::train_at(self.follower, length, &self.trail, speed);
            signals.frame(seconds, &train, self.drive.as_mut(), stretch);
            if let Some(drive) = &mut self.drive {
                signals.sound_parameters(|object, child, name, value| {
                    drive.set_parameter(object, child, name, value);
                });
            }
        }
    }

    /// Asks to pass the signal ahead at danger. Returns what to tell the player.
    pub(super) fn request_pass(&mut self) -> Option<String> {
        let mut lead = self.follower;
        if self.drive.as_ref().is_some_and(Drive::driver_turned) {
            let length = self.length();
            lead.advance_preferring(&self.graph, -length, |id| self.trail.contains(&id));
            lead.turn_round();
        }
        let answer = match self.signals.as_mut()?.request_pass(lead)? {
            true => "permission to pass the signal at danger asked for",
            false => "the signal ahead is not at danger",
        };
        Some(answer.to_owned())
    }

    pub(super) fn throw_points(&mut self, behind: bool) -> Option<String> {
        /// How far to look for points, metres.
        const REACH: f32 = 2000.0;
        let turned = self.drive.as_ref().is_some_and(Drive::driver_turned);
        let towards_front = behind == turned;
        let mut place = self.follower;
        if !towards_front {
            let length = self.length();
            place.advance_preferring(&self.graph, -length, |id| self.trail.contains(&id));
            place.turn_round();
        }
        let (junction, before) = self.graph.next_points(place, REACH)?;
        let state = self.graph.throw(junction)?;
        if let Some(signals) = &mut self.signals {
            signals.set_points(junction, state);
        }
        // Behind the train, the way back is now the way the points are set.
        if !towards_front && let Some(index) = self.trail.iter().position(|&id| id == before) {
            self.trail.drain(..index);
        }
        self.line = None;
        let which = if behind { "behind" } else { "ahead" };
        Some(format!("points {which} switched"))
    }

    pub(super) fn advance(&mut self, seconds: f64) {
        self.advance_front(seconds);
        if self.trail.last() != Some(&self.follower.ribbon) {
            self.trail.push(self.follower.ribbon);
            if self.trail.len() > 64 {
                self.trail.remove(0);
            }
        }
        self.run_signals(seconds);
        self.move_nodes();
        self.place_cars();
    }

    pub(super) fn advance_front(&mut self, seconds: f64) {
        let slope = self.slope();
        let bogie_slopes: Vec<Vec<f32>> = self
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
        let positions: Vec<_> = self
            .cars
            .iter()
            .enumerate()
            .filter_map(|(index, car)| {
                let Placement { position, axes } = car.place?;
                Some((
                    index,
                    [position.x as f32, position.y as f32, position.z as f32],
                    axes,
                ))
            })
            .collect();
        let under = self.under();
        let line = self.scripts_line();
        if let Some(drive) = &mut self.drive {
            drive.set_track(under);
            if let Some((profile, places, train)) = line {
                drive.set_line(profile, places, train);
            }
            for (index, position, axes) in positions {
                drive.set_place(index, position, axes);
            }
            drive.set_bogie_slopes(bogie_slopes);
            let moved = drive.advance(seconds, slope);
            if let Some((_, since)) = &mut self.line {
                *since += moved as f32;
            }
            if move_front(&mut self.follower, &self.graph, &self.trail, moved as f32) > 0.0 {
                // The buffers.
                drive.halt();
            }
            return;
        }
        let left = move_front(
            &mut self.follower,
            &self.graph,
            &self.trail,
            (self.speed * seconds) as f32,
        );
        if left > 0.0 {
            // The end of the track: go back the way it came.
            self.follower.turn_round();
        }
    }

    /// Puts what the animations and controls changed on the models of the cars and the cab.
    pub(super) fn move_nodes(&mut self) {
        let Some(drive) = &mut self.drive else { return };
        for (vehicle, update) in drive.take_updates() {
            let Some(car) = self.cars.get_mut(vehicle) else {
                continue;
            };
            if let Some(model) = car.model.and_then(|index| self.models.get(index)) {
                let pose = car.pose.get_or_insert_with(|| model.rest_pose());
                animate::apply(model, pose, &update);
            }
            for child in car.text_models.iter_mut().filter(|child| child.plain) {
                let Some(model) = child.model.and_then(|index| self.models.get(index)) else {
                    continue;
                };
                let pose = child.pose.get_or_insert_with(|| model.rest_pose());
                animate::apply_child(model, pose, &child.name, &update);
            }
            if vehicle != self.driver {
                continue;
            }
            if let Some((cab, _)) = &self.cab {
                let pose = self.cab_pose.get_or_insert_with(|| cab.rest_pose());
                animate::apply_cab(cab, pose, &update);
            }
            for part in &mut self.cab_parts {
                animate::apply_part(&part.model, &mut part.pose, &part.name, &update);
            }
        }
    }

    /// The rise per metre of track under the train in the direction it faces, from the height
    /// a bogie's axle spacing either side of the middle. 0 where the track is not known.
    pub(super) fn slope(&self) -> f32 {
        const HALF_SPACING: f32 = 1.3;
        let Some((curves, heights)) = self.shapes.get(&self.follower.ribbon) else {
            return 0.0;
        };
        let height = |at| world::point_at(curves, heights, at);
        let at = self.follower.at;
        let (Some(back), Some(front)) = (height(at - HALF_SPACING), height(at + HALF_SPACING))
        else {
            return 0.0;
        };
        let run = front.at - back.at;
        if run < 0.5 {
            return 0.0;
        }
        let rise = ((front.position[1] - back.position[1]) as f32) / run;
        if self.follower.forward { rise } else { -rise }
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
                metric: self.metric,
                secondary: self.secondary,
            };
            let shapes = &self.shapes;
            let profile = line.profile(self.follower, length, &self.trail, |ribbon, at| {
                shapes
                    .get(&ribbon)
                    .map_or(0.0, |(curves, _)| world::signed_curvature_at(curves, at))
            });
            self.line = Some((Rc::new(profile), 0.0));
        }
        let (profile, since) = self.line.as_ref()?;
        let places = self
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

    /// What the track under the driven train is like, for its sounds.
    pub(super) fn under(&mut self) -> Under {
        let Some(drive) = &self.drive else {
            return Under::default();
        };
        let back = |behind: f32| {
            let mut follower = self.follower;
            follower.advance_preferring(&self.graph, -behind, |id| self.trail.contains(&id));
            follower
        };
        let curvatures = drive
            .bogie_places()
            .iter()
            .map(|&behind| {
                let follower = back(behind);
                self.shapes
                    .get(&follower.ribbon)
                    .map_or(0.0, |(curves, _)| world::curvature_at(curves, follower.at))
            })
            .collect();
        let length = drive.length();
        let ends =
            [back(0.0), back(length)].map(|follower| self.track_sounds.at(&self.graph, &follower));
        Under { ends, curvatures }
    }

    /// The stretches of ribbon the train stands on.
    pub(super) fn spans(&self) -> Vec<(Guid, f32, f32)> {
        let mut rearwards = self.follower;
        rearwards.forward = !rearwards.forward;
        let mut spans = Vec::new();
        walk(
            &self.graph,
            rearwards,
            self.length().max(1.0),
            |id| self.trail.contains(&id),
            |ribbon, a, b, _| spans.push((ribbon, a.min(b), a.max(b))),
        );
        spans
    }

    /// Metres from the leading end to a marker, the way the driver faces; 0 once the train
    /// is on it and `None` if the points do not lead there.
    pub(super) fn distance_to(&self, marker: &[(Guid, f32, f32)]) -> Option<f32> {
        let on = self.spans().iter().any(|&(r, a, b)| {
            marker
                .iter()
                .any(|&(ribbon, from, to)| r == ribbon && a <= to && b >= from)
        });
        if on {
            return Some(0.0);
        }
        let mut lead = self.follower;
        if self.drive.as_ref().is_some_and(Drive::driver_turned) {
            lead.advance_preferring(&self.graph, -self.length(), |id| self.trail.contains(&id));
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
    pub(super) fn line(&self) -> hud::Track {
        let Some(drive) = &self.drive else {
            return hud::Track::default();
        };
        let reading_speed = drive.gauges().speed;
        // Standing still, the way the driver faces.
        let backwards = reading_speed < -0.1 || (reading_speed <= 0.1 && drive.driver_turned());
        let length = drive.length().max(1.0);
        // The end that leads, facing the way the train goes.
        let mut lead = self.follower;
        if backwards {
            lead.advance_preferring(&self.graph, -length, |id| self.trail.contains(&id));
            lead.forward = !lead.forward;
        }
        let cars = self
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
                }
            })
            .collect();
        let reach = profile_reach(reading_speed.abs() as f32, length);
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
            follower.advance_preferring(&self.graph, -behind, |id| self.trail.contains(&id));
            if let Some(here) = self.limit_at(&follower) {
                limit = Some(limit.map_or(here, |limit| limit.min(here)));
            }
            if let Some(h) = height(&follower) {
                profile.push((-behind, h));
            }
            behind += SAMPLE;
        }
        profile.reverse();
        let aspect = |object| self.signals.as_ref().and_then(|s| s.aspect(object));
        let ahead = marks_ahead(
            &self.graph,
            &self.properties,
            &self.rules,
            lead,
            self.limit_at(&lead),
            self.secondary,
            reach,
            aspect,
            height,
        );
        profile.extend(ahead.profile.into_iter().skip(1));
        let mut marks = ahead.marks;
        let mut names = Vec::new();
        for stretch in markers_along(&self.graph, &self.properties, lead, length, reach, |id| {
            self.trail.contains(&id)
        }) {
            let mark = hud::Mark::Marker {
                name: names.len(),
                kind: stretch.kind,
                length: stretch.end - stretch.start,
            };
            names.push(stretch.name);
            marks.push((stretch.start, mark));
        }
        marks.sort_by(|a, b| a.0.total_cmp(&b.0));
        let gradient = self.slope() * if backwards { -100.0 } else { 100.0 };
        let mut middle = self.follower;
        middle.advance_preferring(&self.graph, -length / 2.0, |id| self.trail.contains(&id));
        let curvature = self.shapes.get(&middle.ribbon).map_or(0.0, |(curves, _)| {
            let bend = world::curvature_at(curves, middle.at);
            if middle.forward { bend } else { -bend }
        });
        hud::Track {
            cars,
            length,
            reach,
            marks,
            names,
            profile,
            limit,
            gradient,
            curvature,
        }
    }

    pub(super) fn limit_at(&self, place: &TrackFollower) -> Option<i32> {
        limit_at(&self.properties, &self.rules, place, self.secondary)
    }

    /// The track `behind` metres behind the front of the train: the point, and the way a car
    /// there faces.
    pub(super) fn on_track(&self, behind: f32, flipped: bool) -> Option<(DVec3, Vec3)> {
        let mut follower = self.follower;
        if behind != 0.0 {
            follower.advance_preferring(&self.graph, -behind, |id| self.trail.contains(&id));
        }
        let (curves, heights) = self.shapes.get(&follower.ribbon)?;
        let point = world::point_at(curves, heights, follower.at)?;
        let [dx, dz] = point.direction;
        // Facing backwards along a ribbon is the other way round on the map. A flipped car
        // faces the other way again.
        let sign = if follower.forward != flipped {
            1.0
        } else {
            -1.0
        };
        let [x, y, z] = point.position;
        Some((DVec3::new(x, y, z), Vec3::new(dx * sign, 0.0, dz * sign)))
    }
}
