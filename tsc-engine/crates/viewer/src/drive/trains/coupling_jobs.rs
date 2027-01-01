//! The trains the computer drives made up anew by their coupling jobs (spec: `consist.md`, "AI
//! coupling jobs").

use super::*;

impl Drive {
    /// Joins two trains the player does not drive, `own` keeping its place
    /// (`cConsistManager::CoupleAI`): no coupling types are compared. The number of `theirs` is
    /// free afterwards.
    pub fn couple_others(&mut self, own: (usize, bool), theirs: (usize, bool)) {
        let ((own, own_front), (theirs, their_front)) = (own, theirs);
        if own == theirs || own.max(theirs) >= self.others.len() {
            return;
        }
        let mut other = self.take_other(theirs);
        let own = own - usize::from(theirs < own);
        let train = &mut self.others[own];
        let join = Join::of(own_front, their_front);
        if join.turn_own {
            train.consist.reverse();
        }
        if join.turn_other {
            other.consist.reverse();
        }
        let joint = if join.ahead {
            other.fleet.len()
        } else {
            train.fleet.len()
        };
        join.apply(&mut train.fleet, other.fleet, |unit| {
            unit.flipped = !unit.flipped;
        });
        let coupler = coupler_between(
            train.fleet[joint - 1].coupling(false),
            train.fleet[joint].coupling(true),
        );
        if join.ahead {
            train.consist.join_ahead(other.consist, coupler, 0.0);
        } else {
            train.consist.join_behind(other.consist, coupler, 0.0);
        }
        train.awake &= other.awake;
        self.remake(own);
    }

    /// Cuts a train the player does not drive in front of the vehicle at `at`
    /// (`cConsistManager::UncoupleConsist`). The part ahead or behind, as `keep_ahead` says,
    /// stays the train it was; the other becomes the last of the trains, without a driver.
    pub fn uncouple_other(&mut self, other: usize, at: usize, keep_ahead: bool) -> bool {
        let Some(train) = self.others.get_mut(other) else {
            return false;
        };
        train.consist.driver = if keep_ahead { 0 } else { at };
        let Some(consist) = train.consist.split(at) else {
            return false;
        };
        let mut fleet = train.fleet.split_off(at);
        if !keep_ahead {
            std::mem::swap(&mut fleet, &mut train.fleet);
        }
        let awake = train.awake;
        self.others.push(Other {
            able: able(&consist, &fleet),
            lit: None,
            consist,
            fleet,
            awake,
            settling: 0,
            moved: 0.0,
            manned: false,
            last_speed: 0.0,
            sound: None,
            sound_asked: None,
        });
        self.remake(other);
        true
    }

    /// Brings one of the other trains up to date with the vehicles it has now.
    fn remake(&mut self, other: usize) {
        let train = &mut self.others[other];
        train.able = able(&train.consist, &train.fleet);
        // Lit and heard anew.
        train.lit = None;
        train.sound_asked = None;
        if let (Some(audio), Some(mut sound)) = (&mut self.audio, train.sound.take()) {
            audio.silence(&mut sound);
        }
        self.list_trains();
    }
}
