//! The parts of a train's sound that belong to the consist rather than to one vehicle: which
//! three vehicles and bogies are heard, the rail joints running along the train and the bogies'
//! curve squeal (spec: `sound-train.md`, "Audio consist").

/// How far along the train the camera is, for [`choose`]: the lengths of every vehicle that was
/// the nearest to it when walking from the front, added up. `vehicles` gives each one's squared
/// distance to the camera and its length, front to back.
pub fn along(vehicles: impl Iterator<Item = (f64, f32)>) -> f32 {
    let mut best = f64::INFINITY;
    let mut along = 0.0;
    for (distance_sq, length) in vehicles {
        if distance_sq < best {
            best = distance_sq;
            along += length;
        }
    }
    along
}

/// The up to three of the things at `positions` (metres from the front, in consist order) that
/// are switched on when the camera is `along` the train: the two that were last to be nearer
/// than all before them, and the first that was not.
pub fn choose(positions: impl Iterator<Item = f32>, along: f32) -> [Option<usize>; 3] {
    let [mut first, mut second, mut third] = [None; 3];
    let mut best = f32::INFINITY;
    for (index, position) in positions.enumerate() {
        let distance = (along - position).abs();
        if distance < best {
            second = first;
            first = Some(index);
            best = distance;
        } else if third.is_none() {
            third = Some(index);
        }
    }
    [first, second, third]
}

/// The track under one end of the train.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TrackEnd {
    /// Which track sound blueprint it has, so that a change is noticed. `None` for none.
    pub sound: Option<u32>,
    /// `DistancebetweenJoints`, metres. 0 for none.
    pub joint_distance: f32,
    /// `JunctionClatterDistance`, metres.
    pub clatter_distance: f32,
    /// Within that distance of a junction.
    pub clatter: bool,
}

/// What is kept for one end of the train.
#[derive(Debug, Default)]
struct End {
    sound: Option<u32>,
    /// Metres run since the last joint here.
    run: f32,
}

impl End {
    /// Runs `step` metres (negative backwards) on track with joints `spacing` apart. Whether a
    /// joint came up.
    fn run(&mut self, changed: bool, step: f32, spacing: f32) -> bool {
        if changed {
            self.run = 0.0;
            return true;
        }
        self.run += step;
        if self.run.abs() > spacing && self.run * step > 0.0 {
            self.run -= spacing.copysign(step);
            return true;
        }
        false
    }
}

/// The rail joints under a train, as points that run along it.
#[derive(Debug)]
pub struct Joints {
    /// Metres from the front of the train.
    joints: Vec<f32>,
    front: End,
    rear: End,
    /// Metres still to run before the next clatter of a junction.
    next_clatter: f32,
    /// The state of the game's random number generator.
    seed: u32,
}

impl Default for Joints {
    fn default() -> Self {
        Self {
            joints: Vec::new(),
            front: End::default(),
            rear: End::default(),
            next_clatter: 0.0,
            seed: 1,
        }
    }
}

impl Joints {
    /// Moves the joints on by `step` metres (positive when the train goes forwards) on a train
    /// `length` long, and calls `crossed` for every axle (metres from the front) a joint passes,
    /// with what came with the axle.
    pub fn advance<T: Copy>(
        &mut self,
        step: f32,
        length: f32,
        [front, rear]: [&TrackEnd; 2],
        axles: &[(T, f32)],
        mut crossed: impl FnMut(T),
    ) {
        let front_changed = front.sound != self.front.sound;
        let rear_changed = rear.sound != self.rear.sound;
        self.front.sound = front.sound;
        self.rear.sound = rear.sound;

        // The end that leads lays the joints.
        let forwards = step > 0.0;
        let (leading, start) = if forwards {
            (front, 0.0)
        } else {
            (rear, length)
        };
        if leading.clatter && step != 0.0 {
            if self.next_clatter >= 0.0 {
                self.next_clatter -= step.abs();
            } else {
                self.joints.push(start);
                let shortest = leading.clatter_distance / 4.0;
                self.next_clatter =
                    self.random() * (leading.clatter_distance - shortest) + shortest;
            }
        }
        let spacing = leading.joint_distance;
        if spacing > 0.0 {
            let at_front = self.front.run(front_changed, step, spacing);
            let at_rear = self.rear.run(rear_changed, step, spacing);
            if if forwards { at_front } else { at_rear } {
                self.joints.push(start);
            }
        }

        for joint in &mut self.joints {
            let before = *joint;
            *joint += step;
            let (low, high) = (before.min(*joint), before.max(*joint));
            for &(axle, at) in axles {
                if low < at && at < high {
                    crossed(axle);
                }
            }
        }
        self.joints.retain(|&joint| {
            if forwards {
                joint <= length
            } else {
                joint >= 0.0
            }
        });
    }

    /// 0 to 1, from the Microsoft C generator.
    fn random(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(214_013).wrapping_add(2_531_011);
        ((self.seed >> 16) & 0x7FFF) as f32 * 0.000_030_518_51
    }
}

/// A bogie's `Curvature` one frame on: towards that of the track under it, by at most 0.002 a
/// second. It is 0 on track that is all but straight, and while the train all but stands.
pub fn ease_curvature(kept: f32, track: f32, speed: f32, seconds: f32) -> f32 {
    let target = if track.abs() < 0.001 || speed.abs() < 0.2 {
        0.0
    } else {
        track.abs()
    };
    let most = 0.002 * seconds;
    kept + (target - kept).clamp(-most, most)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARS: [f32; 5] = [10.0, 30.0, 50.0, 70.0, 90.0];

    fn chosen(along: f32) -> Vec<usize> {
        let mut found: Vec<_> = choose(CARS.into_iter(), along)
            .into_iter()
            .flatten()
            .collect();
        found.sort_unstable();
        found
    }

    #[test]
    fn three_vehicles_near_the_camera_are_heard() {
        assert_eq!(chosen(52.0), [1, 2, 3]);
        assert_eq!(chosen(95.0), [3, 4]);
        // At the front nothing after the first is nearer: only it and the next.
        assert_eq!(chosen(0.0), [0, 1]);
    }

    #[test]
    fn the_camera_is_placed_by_the_vehicles_it_passed() {
        let vehicles = [(400.0, 20.0), (100.0, 20.0), (900.0, 20.0)];
        assert_eq!(along(vehicles.into_iter()), 40.0);
    }

    fn end(sound: u32) -> TrackEnd {
        TrackEnd {
            sound: Some(sound),
            joint_distance: 20.0,
            clatter_distance: 10.0,
            clatter: false,
        }
    }

    /// Runs `metres` in half-metre steps and counts the axle crossings.
    fn crossings(joints: &mut Joints, metres: f32, track: &TrackEnd, axle: f32) -> usize {
        let mut count = 0;
        for _ in 0..(metres.abs() * 2.0) as usize {
            let step = 0.5_f32.copysign(metres);
            joints.advance(step, 40.0, [track, track], &[((), axle)], |()| count += 1);
        }
        count
    }

    #[test]
    fn each_joint_crosses_an_axle_once() {
        // A joint as the track is first met, then one every 20 m.
        let track = end(1);
        let mut joints = Joints::default();
        assert_eq!(crossings(&mut joints, 100.0, &track, 4.75), 5);
        // Those past the back are dropped.
        assert!(joints.joints.len() <= 3);
    }

    #[test]
    fn joints_come_from_the_back_when_reversing() {
        let track = end(1);
        let mut joints = Joints::default();
        assert_eq!(crossings(&mut joints, -100.0, &track, 35.25), 5);
    }

    #[test]
    fn a_junction_clatters() {
        let track = TrackEnd {
            clatter: true,
            joint_distance: 0.0,
            ..end(1)
        };
        let mut joints = Joints::default();
        // Clatters are 2.5 to 10 m apart.
        let count = crossings(&mut joints, 100.0, &track, 1.25);
        assert!((9..=35).contains(&count), "{count}");
    }

    #[test]
    fn curvature_builds_slowly_and_only_on_the_move() {
        assert_eq!(ease_curvature(0.0, 0.004, 10.0, 1.0), 0.002);
        assert_eq!(ease_curvature(0.003, 0.004, 10.0, 1.0), 0.004);
        assert_eq!(ease_curvature(0.004, 0.004, 0.1, 1.0), 0.002);
        assert_eq!(ease_curvature(0.0, 0.0005, 10.0, 1.0), 0.0);
    }
}
