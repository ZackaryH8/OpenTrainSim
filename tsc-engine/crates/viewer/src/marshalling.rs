//! Whether a coupling job of a scenario is done: which vehicles are in which train, in what order,
//! and where they stand (spec: `task-list.md`, "Coupling jobs").

use world::Target;

/// A train as the jobs see it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rake {
    /// The running numbers of its vehicles, front to back.
    pub numbers: Vec<String>,
    /// Who drives it, for the player's.
    pub driver: Option<Seat>,
}

/// Where the driver sits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Seat {
    /// The vehicle, from the front of the train.
    pub vehicle: usize,
    /// It faces the back of the train.
    pub turned: bool,
    /// It has a cab at each end.
    pub two_cabs: bool,
}

/// How far a job has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    NotYet,
    /// The trains are as asked, but not at the place; or the vehicles to drop off are in the
    /// player's train.
    Reached,
    Done,
}

/// How far `target` has got. `marshalled` are the targets of the same job that are done, and
/// `standing` says how many vehicles of a train stand on the target's place.
pub fn progress(
    target: &Target,
    marshalled: &[&Target],
    trains: &[Rake],
    standing: impl Fn(usize) -> usize,
) -> Progress {
    let Some(first) = target.vehicles.first() else {
        return Progress::NotYet;
    };
    let holds = |train: &Rake, number: &String| train.numbers.contains(number);
    let Some(at) = trains.iter().position(|train| holds(train, first)) else {
        return Progress::NotYet;
    };
    let train = &trains[at];
    let made_up = match target.operation.as_str() {
        "Marshall" => {
            let numbers = train.numbers.iter().enumerate();
            train.numbers.len() == target.vehicles.len()
                && numbers.into_iter().all(|(at, own)| fits(target, own, at))
        }
        "AddToFront" => train.driver.is_some_and(|seat| {
            added(target, marshalled, train, seat, !seat.turned)
                || seat.two_cabs && added(target, marshalled, train, seat, seat.turned)
        }),
        "AddToBack" => train.driver.is_some_and(|seat| {
            added(target, marshalled, train, seat, seat.turned)
                || seat.two_cabs && added(target, marshalled, train, seat, !seat.turned)
        }),
        "DropOffRailVehicle" => {
            let mut wanted = target.vehicles.iter();
            if wanted.any(|number| {
                let own = trains.iter().filter(|train| train.driver.is_some());
                own.into_iter().any(|own| holds(own, number))
            }) {
                let mut wanted = target.vehicles.iter();
                let whole = train.driver.is_some() && wanted.all(|number| holds(train, number));
                return if whole {
                    Progress::Reached
                } else {
                    Progress::NotYet
                };
            }
            let mut wanted = target.vehicles.iter();
            wanted.all(|number| trains.iter().any(|train| holds(train, number)))
        }
        _ => false,
    };
    if !made_up {
        return Progress::NotYet;
    }
    // Half of the vehicles have to stand there, and one at least.
    if standing(at) >= (target.vehicles.len() / 2).max(1) {
        Progress::Done
    } else {
        Progress::Reached
    }
}

/// Whether a vehicle is one of those listed; where their order counts, the one at `at` from
/// either end of the list.
fn fits(target: &Target, number: &String, at: usize) -> bool {
    let list = &target.vehicles;
    if !target.train_order {
        return list.contains(number);
    }
    let mirrored = list.len().checked_sub(at + 1).and_then(|at| list.get(at));
    list.get(at) == Some(number) || mirrored == Some(number)
}

/// Whether the vehicles listed are in the driver's train before (`ahead`) or behind the one
/// driven, counting from that end of the train.
fn added(target: &Target, marshalled: &[&Target], train: &Rake, seat: Seat, ahead: bool) -> bool {
    let count = |found: usize, number: &String| {
        // Only in front does the game let vehicles marshalled before stand in.
        let stands_in = ahead
            && marshalled
                .iter()
                .any(|done| done.operation == "Marshall" && done.vehicles.contains(number));
        found + usize::from(fits(target, number, found) || stands_in)
    };
    let found = if ahead {
        train.numbers.iter().take(seat.vehicle).fold(0, count)
    } else {
        let behind = train.numbers.iter().skip(seat.vehicle + 1);
        behind.rev().fold(0, count)
    };
    found >= target.vehicles.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(operation: &str, vehicles: &str, train_order: bool) -> Target {
        Target {
            operation: operation.into(),
            vehicles: list(vehicles),
            train_order,
            ..Target::default()
        }
    }

    fn list(numbers: &str) -> Vec<String> {
        numbers.split_whitespace().map(str::to_owned).collect()
    }

    fn rake(numbers: &str) -> Rake {
        Rake {
            numbers: list(numbers),
            driver: None,
        }
    }

    /// The player's train, driven from `vehicle`.
    fn driven(numbers: &str, vehicle: usize, turned: bool) -> Rake {
        Rake {
            numbers: list(numbers),
            driver: Some(Seat {
                vehicle,
                turned,
                two_cabs: false,
            }),
        }
    }

    fn check(job: &Target, trains: &[Rake]) -> Progress {
        progress(job, &[], trains, |train| trains[train].numbers.len())
    }

    use Progress::*;

    #[test]
    fn vehicles_are_added_on_the_side_asked_for() {
        let back = job("AddToBack", "a b", false);
        assert_eq!(check(&back, &[driven("L", 0, false), rake("a b")]), NotYet);
        assert_eq!(check(&back, &[driven("L a b", 0, false)]), Done);
        assert_eq!(check(&back, &[driven("L x b a", 0, false)]), Done);
        assert_eq!(check(&back, &[driven("a b L", 2, false)]), NotYet);
        assert_eq!(check(&back, &[driven("a b L", 2, true)]), Done);
        let front = job("AddToFront", "a b", false);
        assert_eq!(check(&front, &[driven("a b L", 2, false)]), Done);
        assert_eq!(check(&front, &[driven("L a b", 0, false)]), NotYet);
        // From an engine with a cab at each end either side will do.
        let mut two = driven("L a b", 0, false);
        two.driver.as_mut().unwrap().two_cabs = true;
        assert_eq!(check(&front, &[two]), Done);
    }

    #[test]
    fn the_order_counts_when_asked_for() {
        let back = job("AddToBack", "a b c", true);
        assert_eq!(check(&back, &[driven("L a b c", 0, false)]), Done);
        assert_eq!(check(&back, &[driven("L c b a", 0, false)]), Done);
        assert_eq!(check(&back, &[driven("L b a c", 0, false)]), NotYet);
        let marshall = job("Marshall", "a b c", true);
        assert_eq!(check(&marshall, &[rake("c b a")]), Done);
        assert_eq!(check(&marshall, &[rake("b a c")]), NotYet);
    }

    #[test]
    fn a_marshalled_train_holds_nothing_else() {
        let marshall = job("Marshall", "a b", false);
        assert_eq!(check(&marshall, &[rake("b a")]), Done);
        assert_eq!(check(&marshall, &[rake("a b c")]), NotYet);
        assert_eq!(check(&marshall, &[rake("a"), rake("b")]), NotYet);
    }

    #[test]
    fn vehicles_are_dropped_off_once_none_is_in_the_players_train() {
        let drop = job("DropOffRailVehicle", "a b", false);
        assert_eq!(check(&drop, &[driven("L a b", 0, false)]), Reached);
        assert_eq!(check(&drop, &[driven("L a", 0, false), rake("b")]), NotYet);
        assert_eq!(check(&drop, &[driven("L", 0, false), rake("a b")]), Done);
        assert_eq!(check(&drop, &[driven("L", 0, false), rake("a")]), NotYet);
        assert_eq!(check(&drop, &[driven("L", 0, false)]), NotYet);
    }

    #[test]
    fn half_of_the_vehicles_stand_at_the_place() {
        let drop = job("DropOffRailVehicle", "a b c d e", false);
        let trains = [driven("L", 0, false), rake("a b c d e")];
        let with = |standing| progress(&drop, &[], &trains, |_| standing);
        assert_eq!(with(1), Reached);
        assert_eq!(with(2), Done);
        let one = job("DropOffRailVehicle", "a", false);
        let trains = [driven("L", 0, false), rake("a")];
        assert_eq!(progress(&one, &[], &trains, |_| 0), Reached);
        assert_eq!(progress(&one, &[], &trains, |_| 1), Done);
    }

    #[test]
    fn marshalled_vehicles_stand_in_ahead_only() {
        let done = job("Marshall", "x y", false);
        let front = job("AddToFront", "a b", false);
        let trains = [driven("a y L", 2, false)];
        assert_eq!(progress(&front, &[&done], &trains, |_| 3), Done);
        assert_eq!(progress(&front, &[], &trains, |_| 3), NotYet);
        let back = job("AddToBack", "a b", false);
        let trains = [driven("L y a", 0, false)];
        assert_eq!(progress(&back, &[&done], &trains, |_| 3), NotYet);
    }
}
