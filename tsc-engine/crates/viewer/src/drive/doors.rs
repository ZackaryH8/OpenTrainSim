//! The passenger doors: whether they are open, and which side may open.

use super::*;

/// Whether the nearest of `platforms` (X and Z) is on the right of something at `at` whose
/// right hand points along `hand`; `None` with no platform.
pub(super) fn platform_side(at: [f64; 2], hand: Vec3, platforms: &[[f64; 2]]) -> Option<bool> {
    let away = |p: &[f64; 2]| (p[0] - at[0]).powi(2) + (p[1] - at[1]).powi(2);
    let [px, pz] = platforms
        .iter()
        .copied()
        .min_by(|a, b| away(a).total_cmp(&away(b)))?;
    Some(f64::from(hand.x) * (px - at[0]) + f64::from(hand.z) * (pz - at[1]) >= 0.0)
}

impl Drive {
    /// Whether a door is open; `None` if the driver has no door control.
    pub fn doors_open(&self) -> Option<bool> {
        let controls = self.controls();
        DOORS
            .into_iter()
            .filter_map(|name| controls.value(name))
            .map(|value| value > 0.5)
            .reduce(|a, b| a || b)
    }

    /// The game's own door key (T). A vehicle standing still (under 0.1 m/s) beside a platform
    /// opens the doors on the platform's side, found from which way the vehicle's right hand
    /// points; if its doors are open, or there is no platform, whatever is open shuts. The
    /// vehicle's script and mapper keys (the 365's release keys, say) are separate and only move
    /// the door leaves. `platforms` has X and Z of the platform markers each vehicle stands at
    /// (IDA: `cRailVehicle::OpenCloseDoors` 0x180C08790).
    pub fn toggle_doors(&mut self, platforms: &[Vec<[f64; 2]>]) {
        let standing = self.gauges().speed.abs() < 0.1;
        for (index, unit) in self.fleet.iter().enumerate() {
            let platforms = platforms.get(index).map_or(&[][..], Vec::as_slice);
            let mut object = unit.object.borrow_mut();
            let [x, _, z] = object.position;
            let (right, left) = (DOORS[0], DOORS[1]);
            let hand = unit.axes.x_axis;
            let side = platform_side([x, z].map(f64::from), hand, platforms)
                .filter(|_| standing)
                .map(|on_right| if on_right { right } else { left });
            let controls = &mut object.controls;
            let toggled = |controls: &ControlSet, name: &str| {
                controls
                    .value(name)
                    .map(|value| if value > 0.0 { 0.0 } else { 1.0 })
            };
            match side {
                Some(name) => {
                    if let Some(value) = toggled(controls, name) {
                        controls.set_value(name, value);
                    }
                }
                None => {
                    for name in DOORS {
                        if controls.value(name).is_some_and(|value| value > 0.0) {
                            controls.set_value(name, 0.0);
                        }
                    }
                }
            }
        }
    }

    /// Shuts every door of the train, as when the passengers are in.
    pub fn shut_doors(&mut self) {
        for unit in &self.fleet {
            let mut object = unit.object.borrow_mut();
            for name in DOORS {
                if object.controls.exists(name) {
                    object.controls.set_value(name, 0.0);
                }
            }
        }
    }

    /// Whether a vehicle has doors for passengers.
    pub fn has_doors(&self, vehicle: usize) -> bool {
        self.fleet.get(vehicle).is_some_and(|unit| {
            let object = unit.object.borrow();
            DOORS.into_iter().any(|name| object.controls.exists(name))
        })
    }

    /// The key that works the doors: the vehicle's own for them, else the game's door key (T) if
    /// it has door controls.
    pub fn door_key(&self) -> Option<&str> {
        let mapped = self.mapper.as_ref().and_then(|mapper| {
            DOORS.into_iter().find_map(|door| {
                let entry = mapper.entries.iter().find(|entry| entry.control == door)?;
                Some(entry.button.trim_start_matches("Button_"))
            })
        });
        mapped.or_else(|| {
            let controls = self.controls();
            DOORS
                .into_iter()
                .any(|name| controls.value(name).is_some())
                .then_some("T")
        })
    }
}
