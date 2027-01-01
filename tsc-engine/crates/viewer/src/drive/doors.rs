//! The passenger doors: whether they are open, and which side may open.

use super::*;

/// Whether a platform at `platform` (X and Z) is on the right of something at `at` whose right
/// hand points along `hand`.
pub(super) fn on_right(at: [f64; 2], hand: Vec3, platform: [f64; 2]) -> bool {
    let [x, z] = [platform[0] - at[0], platform[1] - at[1]];
    f64::from(hand.x) * x + f64::from(hand.z) * z >= 0.0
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
    /// the door leaves. `platforms` has X and Z of a point on the platform each vehicle stands at
    /// (IDA: `cRailVehicle::OpenCloseDoors` 0x180C08790).
    pub fn toggle_doors(&mut self, platforms: &[Option<[f64; 2]>]) {
        let standing = self.gauges().speed.abs() < 0.1;
        for (index, unit) in self.fleet.iter().enumerate() {
            let platform = platforms.get(index).copied().flatten();
            let mut object = unit.object.borrow_mut();
            let [x, _, z] = object.position;
            let (right, left) = (DOORS[0], DOORS[1]);
            let hand = unit.axes.x_axis;
            let side = platform.filter(|_| standing).map(|platform| {
                if on_right([x, z], hand, platform) {
                    right
                } else {
                    left
                }
            });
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

    /// The doors passengers use on a vehicle.
    pub fn doorways(&self, train: Option<usize>, vehicle: usize) -> &[world::Doorway] {
        let unit = self.units(train).get(vehicle);
        unit.map_or(&[], |unit| &unit.opened.doorways)
    }

    /// Opens the doors of a vehicle on its right or its left.
    pub fn open_doors(&mut self, train: Option<usize>, vehicle: usize, right: bool) {
        let Some(unit) = self.units(train).get(vehicle) else {
            return;
        };
        let name = DOORS[usize::from(!right)];
        let controls = &mut unit.object.borrow_mut().controls;
        if controls.exists(name) {
            controls.set_value(name, 1.0);
        }
    }

    /// Shuts every door of the player's train, as when the passengers are in.
    pub fn shut_doors(&mut self) {
        self.shut_doors_of(None);
    }

    /// Shuts every door of a train.
    pub fn shut_doors_of(&mut self, train: Option<usize>) {
        for unit in self.units(train) {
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
        let mapped = self.desk.mapper.as_ref().and_then(|mapper| {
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
