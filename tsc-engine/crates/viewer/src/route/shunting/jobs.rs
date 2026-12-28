//! The coupling jobs of the computer's trains, done as they get there (spec: `consist.md`, "AI
//! coupling jobs").

use dispatcher::Job;

use super::*;

impl Train {
    /// Does the jobs of the trains that have just come to them.
    pub(super) fn do_jobs(&mut self) {
        let numbers: Vec<_> = self.others.iter().map(|stock| stock.number).collect();
        for number in numbers {
            let Some(job) = self.traffic.dispatcher.take_job(number) else {
                continue;
            };
            let found = self.others.iter().position(|stock| stock.number == number);
            let Some(train) = found else { continue };
            let done = if job.drop {
                self.drop_off(train, &job)
            } else {
                self.pick_up(train, &job)
            };
            if !done {
                eprintln!("an AI train cannot do its coupling job: {:?}", job.vehicles);
            }
        }
    }

    fn drop_off(&mut self, train: usize, job: &Job) -> bool {
        let Some(drive) = &self.drive else {
            return false;
        };
        let numbers = drive.numbers(Some(train));
        let Some(at) = job.cut(&numbers) else {
            return false;
        };
        // The part without the vehicles named goes on.
        let keep_ahead = !job.vehicles.contains(&numbers[0]);
        self.leave_signals(Some(train));
        let drive = self.drive.as_mut();
        if !drive.is_some_and(|drive| drive.uncouple_other(train, at, keep_ahead)) {
            self.take_signals(Some(train));
            return false;
        }
        let rails = Rails {
            graph: &self.graph,
            shapes: &self.shapes,
        };
        self.last_number += 1;
        let stock = &mut self.others[train];
        let mut left = stock.cut(at, keep_ahead, self.last_number, rails);
        left.awake = stock.awake;
        println!("an AI train dropped off {} vehicles", left.cars.len());
        self.others.push(left);
        let left = self.others.len() - 1;
        self.man_if_powered(left);
        for part in [train, left] {
            self.settle(part);
            self.take_signals(Some(part));
        }
        self.remade(train);
        true
    }

    fn pick_up(&mut self, train: usize, job: &Job) -> bool {
        let Some(drive) = &self.drive else {
            return false;
        };
        let wanted = job.vehicles.first();
        let theirs = (0..self.others.len()).find(|&other| {
            other != train
                && wanted.is_some_and(|wanted| drive.numbers(Some(other)).contains(wanted))
        });
        let Some(theirs) = theirs else {
            let players = wanted.is_some_and(|wanted| drive.numbers(None).contains(wanted));
            return players && !self.taken && self.take_the_players(train);
        };
        let ends = |stock: &Stock| {
            let first = stock.cars.first().and_then(|car| car.end(true))?;
            let last = stock.cars.last().and_then(|car| car.end(false))?;
            Some([first, last])
        };
        let both = ends(&self.others[train]).zip(ends(&self.others[theirs]));
        let Some((own, other)) = both else {
            return false;
        };
        let [own_front, their_front] = nearest(own, other);
        let ([ours, their], join) = (
            [own_front, their_front].map(|front| usize::from(!front)),
            Join::of(own_front, their_front),
        );
        let gap = own[ours].distance(other[their]) as f32;
        self.leave_signals(Some(train));
        self.leave_signals(Some(theirs));
        if let Some(drive) = &mut self.drive {
            drive.couple_others((train, own_front), (theirs, their_front));
        }
        let other = self.others.remove(theirs);
        let train = train - usize::from(theirs < train);
        self.traffic.dispatcher.remove(other.number);
        self.shunting.forget_candidate();
        println!("an AI train picked up {} vehicles", other.cars.len());
        let rails = Rails {
            graph: &self.graph,
            shapes: &self.shapes,
        };
        self.others[train].join(other, join, gap, rails);
        self.settle(train);
        self.take_signals(Some(train));
        self.remade(train);
        true
    }

    /// An AI train picks up the player's train with all of it (`consist.md` rule 23c): the
    /// player is left without one. Ours stays the train the camera is in, and the computer drives
    /// it on as the AI train.
    fn take_the_players(&mut self, train: usize) -> bool {
        let ends = |stock: &Stock| {
            let first = stock.cars.first().and_then(|car| car.end(true))?;
            let last = stock.cars.last().and_then(|car| car.end(false))?;
            Some([first, last])
        };
        let Some((theirs, own)) = ends(&self.others[train]).zip(ends(&self.stock)) else {
            return false;
        };
        let [their_front, own_front] = nearest(theirs, own);
        let [their_end, own_end] = [their_front, own_front].map(|front| usize::from(!front));
        let gap = theirs[their_end].distance(own[own_end]) as f32;
        self.leave_signals(Some(train));
        self.leave_signals(None);
        if let Some(drive) = &mut self.drive {
            drive.couple(own_front, (train, their_front), 0.0);
        }
        let other = self.others.remove(train);
        self.traffic
            .dispatcher
            .renumber(other.number, self.stock.number);
        let rails = Rails {
            graph: &self.graph,
            shapes: &self.shapes,
        };
        self.stock
            .join(other, Join::of(own_front, their_front), gap, rails);
        self.taken = true;
        println!("an AI train picked up the player's train");
        self.regrouped();
        self.take_signals(None);
        if let Some(drive) = &self.drive {
            let (performance, electric) = drive.own_abilities();
            self.traffic
                .dispatcher
                .remade(self.stock.number, performance, electric);
        }
        true
    }

    /// A part with an engine that was just cut off gets a driver (`consist.md` rule 18).
    pub(in crate::route) fn man_if_powered(&mut self, train: usize) {
        let stock = &self.others[train];
        if stock.cars.iter().any(|car| car.engine) {
            self.traffic.dispatcher.man(stock.number);
        }
    }

    /// Tells the dispatcher what a train can do with the vehicles it has now.
    fn remade(&mut self, train: usize) {
        let able = self.drive.as_ref().and_then(|drive| drive.abilities(train));
        if let Some((performance, electric)) = able {
            let number = self.others[train].number;
            self.traffic
                .dispatcher
                .remade(number, performance, electric);
        }
    }
}

/// Which ends of two trains are joined, true for the front, from where their fronts and backs
/// are: the pair `cConsistManager::CoupleAI` takes, which is the nearest, ties going to the later.
fn nearest(own: [DVec3; 2], other: [DVec3; 2]) -> [bool; 2] {
    let apart = |a: usize, b: usize| own[a].distance_squared(other[b]);
    let (front_front, front_rear) = (apart(0, 0), apart(0, 1));
    let (rear_front, rear_rear) = (apart(1, 0), apart(1, 1));
    if front_front < front_rear.min(rear_front).min(rear_rear) {
        [true, true]
    } else if front_rear < rear_front.min(rear_rear) {
        [true, false]
    } else if rear_rear <= rear_front {
        [false, false]
    } else {
        [false, true]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_ends_are_joined() {
        let train = |front: f64, back: f64| [front, back].map(|x| DVec3::new(x, 0.0, 0.0));
        assert_eq!(
            nearest(train(100.0, 0.0), train(150.0, 101.0)),
            [true, false]
        );
        assert_eq!(
            nearest(train(100.0, 0.0), train(101.0, 150.0)),
            [true, true]
        );
        assert_eq!(
            nearest(train(100.0, 0.0), train(-1.0, -50.0)),
            [false, true]
        );
        assert_eq!(
            nearest(train(100.0, 0.0), train(-50.0, -1.0)),
            [false, false]
        );
    }
}
