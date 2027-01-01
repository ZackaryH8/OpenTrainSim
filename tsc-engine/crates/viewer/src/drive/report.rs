//! What the driver and the debug views read from the train: status, readings and the log.

use super::*;
use crate::hud_mouse::HudLever;

impl Drive {
    /// What the instruments show.
    pub fn gauges(&self) -> Gauges {
        let levers = Controls::read(&self.controls());
        Gauges {
            speed: self.consist.speed(),
            throttle: levers.throttle,
            reverser: levers.reverser,
            effort: self.consist.effort(),
            acceleration: self.consist.acceleration(),
        }
    }

    pub(super) fn show_log(&mut self) {
        for line in self.host.take_log() {
            if self.logged < LOG_LIMIT {
                eprintln!("{line}");
                self.logged += 1;
                if self.logged == LOG_LIMIT {
                    eprintln!("script: more messages left out");
                }
            }
        }
    }

    pub fn status(&self) -> String {
        let levers = Controls::read(&self.controls());
        let reverser = match levers.reverser {
            r if r > 0.0 => "forwards",
            r if r < 0.0 => "backwards",
            _ => "neutral",
        };
        let lever = |name: Option<&str>| {
            name.and_then(|name| Some(format!("{name} {:+.2}", self.controls().value(name)?)))
                .unwrap_or_default()
        };
        // Forwards is the way the driver faces.
        let facing = if self.driver_turned() { -1.0 } else { 1.0 };
        format!(
            "{:.1} mph   {}   {}   reverser {reverser}   effort {:.2}   accel {:+.2} m/s²",
            self.consist.speed() * facing * 2.236_94,
            lever(self.desk.power),
            lever(self.desk.brake),
            self.consist.effort() * facing as f32,
            self.consist.acceleration() * facing,
        )
    }

    /// What the HUD shows of the train.
    pub fn reading(&self) -> Reading {
        let levers = Controls::read(&self.controls());
        let controls = self.controls();
        let lever = |name: Option<&str>| {
            let name = name?;
            Some(Lever {
                value: controls.value(name)?,
                min: controls.minimum(name)?,
                max: controls.maximum(name)?,
            })
        };
        let [power, reverser, brake] =
            [HudLever::Power, HudLever::Reverser, HudLever::Brake].map(|of| self.hud_control(of));
        let scenario = self.scenario.borrow();
        let [power, reverser, brake] = [&power, &reverser, &brake].map(Option::as_deref);
        let pointed_out = |name: Option<&str>| {
            let mut names = scenario.highlighted.keys();
            name.is_some_and(|name| names.any(|own| own.eq_ignore_ascii_case(name)))
        };
        let notches = [power, reverser, brake].map(|name| controls.shown_notch(name?).cloned());
        // The brake lever stands at its end while the emergency brake is on (0x180f015d9); its
        // notch stays that of the real value.
        let emergency = controls.value("EmergencyBrake").is_some_and(|v| v != 0.0);
        let brake_lever = lever(brake).map(|lever| Lever {
            value: if emergency { lever.max } else { lever.value },
            ..lever
        });
        Reading {
            notches,
            speed: self.consist.speed(),
            acceleration: self.consist.acceleration(),
            power: lever(power),
            brake: brake_lever,
            combined: self.desk.power == Some("ThrottleAndBrake"),
            reverser: levers.reverser,
            direction: lever(reverser),
            pointed_out: [
                [self.desk.power, power],
                [Some("Reverser"), reverser],
                [self.desk.brake, brake],
            ]
            .map(|names| names.into_iter().any(pointed_out)),
            pipe_bar: self.consist.pipe_bar(self.driver),
            cylinder_bar: self.consist.cylinder_bar(self.driver),
            dials: self.dials(),
            hand: self.brake_in_hand(),
            brakes: self.brakes_there(),
            brake_state: self.brake_state(),
            fuel: self.tank(world::Cargo::Diesel),
            engine: self.engine_kind(),
            layouts: self.desk.board.layouts.clone(),
        }
    }

    /// Live values behind the driver's instruments, for the F5 debug panel.
    pub fn debug_lines(&self) -> Vec<String> {
        let controls = self.controls();
        let mut lines = vec![format!(
            "speed {:+.2} m/s  accel {:+.3} m/s2  effort {:+.3}  mass {:.1} t",
            self.consist.speed(),
            self.consist.acceleration(),
            self.consist.effort(),
            self.consist.mass()
        )];
        lines.push(format!(
            "scripted {}  Regulator driven by script {}",
            self.scripted,
            self.vehicle.borrow().driven_by_script.contains("Regulator")
        ));
        lines.push("controls (value -> target):".to_string());
        lines.extend(controls.names().take(18).map(|name| {
            format!(
                "{name}: {:+.3} -> {:+.3}",
                controls.value(name).unwrap_or_default(),
                controls.target(name).unwrap_or_default()
            )
        }));
        lines
    }
}
