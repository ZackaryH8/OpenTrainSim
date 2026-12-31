//! The list of what the scenario has the player do, worded as the game words it (spec:
//! `route-map.md`, "Task list").

use std::collections::HashMap;
use std::path::Path;

use world::{Cargo, Instruction, InstructionKind, Target};

use super::chart::Place;

/// The game's words. Those its language file lacks are the English ones here.
#[derive(Debug, Clone, Default)]
pub struct Words(HashMap<String, String>);

/// Keys without their `rs_txt_`, and the words in English.
const ENGLISH: [(&str, &str); 41] = [
    ("back", "Back"),
    ("centre_player", "Centre Player"),
    ("show_task", "Show Task"),
    ("switch_jct", "Switch Junction"),
    ("task_list_", "Task List:"),
    ("windowsmanager_carriage", "Carriage"),
    (STOP_AT, "Stop at %s"),
    (GO_VIA, "Go via %s"),
    (PICK_UP, "Pick up %s from %s"),
    (DROP_OFF, "Drop off %s at %s"),
    (MARSHALL, "Marshall %s at %s"),
    (COUPLE_BACK, "Couple %s to the back of %s at %s"),
    (COUPLE_FRONT, "Couple %s to the front of %s at %s"),
    (PASSENGERS, "Passengers"),
    ("windowsmanager_freight_type_none", "General Freight"),
    (
        "windowsmanager_freight_type_container",
        "a Freight Container",
    ),
    ("windowsmanager_freight_type_bulk", "Freight Bulk"),
    ("windowsmanager_freight_type_coal", "Fuel (Coal)"),
    ("windowsmanager_freight_type_diesel", "Fuel (Diesel)"),
    ("windowsmanager_freight_type_water", "Fuel (Water)"),
    ("briefing", "Briefing"),
    ("task_list", "Task List"),
    (ARRIVES, "Arr %#02d:%#02d"),
    (DEPARTS, "Dep %#02d:%#02d"),
    ("ctxt_none", "None"),
    ("ctxt_load_passengers", "Load Passengers"),
    ("ctxt_load_freight", "Load Freight"),
    ("ctxt_unload_freight", "Unload Freight"),
    (
        "ctxt_request_spad_ahead",
        "Request Pass Signal At Danger Ahead",
    ),
    (
        "ctxt_request_spad_behind",
        "Request Pass Signal At Danger Behind",
    ),
    ("ctxt_couple_wagons", "Couple Wagons"),
    ("ctxt_uncouple_wagons", "Uncouple Wagons"),
    ("ctxt_switch_junction_ahead", "Switch Junction Ahead"),
    ("ctxt_switch_junction_behind", "Switch Junction Behind"),
    ("ctxt_cycle_cabs", "Cycle Cabs"),
    ("ctxt_stop_at_destination", "Wait"),
    ("ctxt_load_fuel", "Load Fuel"),
    ("corelibrary_units_metres", "m"),
    ("corelibrary_units_km", "km"),
    ("corelibrary_units_feet", "ft"),
    ("corelibrary_units_miles", "miles"),
];
const ARRIVES: &str = "windowsmanager_dialogassignmentdetails_arrivaltimes";
const DEPARTS: &str = "windowsmanager_dialogassignmentdetails_departuretimes";
const STOP_AT: &str = "windowsmanager_instruction_description_stop_at";
const GO_VIA: &str = "windowsmanager_instruction_description_go_via";
const PICK_UP: &str = "windowsmanager_instruction_description_pick_up";
const DROP_OFF: &str = "windowsmanager_instruction_description_drop_off";
const MARSHALL: &str = "windowsmanager_instruction_description_marshall";
const COUPLE_BACK: &str = "windowsmanager_instruction_description_couple_back";
const COUPLE_FRONT: &str = "windowsmanager_instruction_description_couple_front";
const PASSENGERS: &str = "windowsmanager_freight_type_passengers";

impl Words {
    /// From the game's `Languages` folder.
    pub fn open(game: &Path) -> Self {
        let table = assets::find_file(&game.join("Languages"), "en.lan")
            .and_then(|file| assets::read_file(&file).ok())
            .map(|bytes| world::read_strings(&bytes))
            .unwrap_or_default();
        // Only what is used, out of thousands.
        Self(
            ENGLISH
                .iter()
                .filter_map(|&(key, _)| {
                    let text = table.get(&format!("rs_txt_{key}"))?;
                    Some((key.to_owned(), text.clone()))
                })
                .collect(),
        )
    }

    pub fn get(&self, key: &str) -> &str {
        let english = || ENGLISH.iter().find(|(name, _)| *name == key);
        self.0
            .get(key)
            .map(String::as_str)
            .or_else(|| english().map(|&(_, text)| text))
            .unwrap_or_default()
    }

    /// The words of `key` with its `%s` filled in order.
    fn filled(&self, key: &str, with: &[&str]) -> String {
        let mut parts = self.get(key).split("%s");
        let mut text = parts.next().unwrap_or_default().to_owned();
        for (index, part) in parts.enumerate() {
            text.push_str(with.get(index).copied().unwrap_or_default());
            text.push_str(part);
        }
        text
    }

    /// The words of `key` with the hour and minute of `seconds` after midnight for its two numbers.
    fn timed(&self, key: &str, seconds: f64) -> String {
        let minutes = (seconds.rem_euclid(86400.0) / 60.0) as u32;
        let mut numbers = [minutes / 60, minutes % 60].into_iter();
        let mut rest = self.get(key);
        let mut text = String::new();
        while let Some((before, after)) = rest.split_once('%') {
            text.push_str(before);
            // Such as `#02d`: always two digits.
            rest = after.split_once('d').map_or("", |(_, rest)| rest);
            if let Some(number) = numbers.next() {
                text.push_str(&format!("{number:02}"));
            }
        }
        text + rest
    }

    /// When to arrive and leave, as the task list says it. `start` is when the scenario starts,
    /// seconds after midnight.
    pub fn times(&self, start: f64, [arrive, depart]: [f64; 2]) -> String {
        let arrives = self.timed(ARRIVES, start + arrive);
        format!("{arrives} {}", self.timed(DEPARTS, start + depart))
    }

    fn cargo(&self, cargo: Option<Cargo>) -> &str {
        self.get(match cargo {
            None => "windowsmanager_freight_type_none",
            Some(Cargo::Container) => "windowsmanager_freight_type_container",
            Some(Cargo::Bulk) => "windowsmanager_freight_type_bulk",
            Some(Cargo::Coal) => "windowsmanager_freight_type_coal",
            Some(Cargo::Diesel) => "windowsmanager_freight_type_diesel",
            Some(Cargo::Water) => "windowsmanager_freight_type_water",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Pending,
    Success,
    Failed,
}

/// One line of the list.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// Such as "1. Stop at ".
    pub text: String,
    /// The place's name.
    pub place: String,
    /// All of it, for the map.
    pub sentence: String,
    pub at: Option<[f64; 2]>,
    pub state: State,
    /// What the sentence has before and after the place.
    pub around: [String; 2],
    /// When to arrive and to leave, seconds after the scenario's start, if it is timed.
    pub times: Option<[f64; 2]>,
    /// Which instruction it is of, and which of its targets.
    pub instruction: usize,
    pub target: usize,
}

fn state(result: Option<bool>) -> State {
    match result {
        None => State::Pending,
        Some(true) => State::Success,
        Some(false) => State::Failed,
    }
}

/// How an instruction went once all of its targets are over.
fn overall(results: &[Option<bool>]) -> State {
    if results.contains(&None) {
        State::Pending
    } else if results.contains(&Some(false)) {
        State::Failed
    } else {
        State::Success
    }
}

/// The vehicles of a coupling job. Those with no number of their own have a random name in the
/// file, and are counted instead.
fn vehicles(target: &Target, words: &Words) -> String {
    let numbers = target.vehicles.iter().enumerate().map(|(index, number)| {
        let bytes = number.as_bytes();
        let random = bytes.len() >= 36 && [8, 13, 18, 23].iter().all(|&at| bytes[at] == b'-');
        if random {
            format!("{} {index}", words.get("windowsmanager_carriage"))
        } else {
            number.clone()
        }
    });
    let numbers = numbers.collect::<Vec<_>>().join(", ");
    match target.group.any() {
        "" => numbers,
        group if target.group_numbers && !numbers.is_empty() => format!("{group} - {numbers}"),
        group => group.to_owned(),
    }
}

/// What the task says, with `place` in it. `None` if the game has no words for it.
fn describe(
    instruction: &Instruction,
    target: &Target,
    place: &str,
    cargo: &str,
    service: &str,
    words: &Words,
) -> Option<String> {
    Some(match instruction.kind {
        InstructionKind::StopAt => {
            let key = if target.min_speed == 0 {
                STOP_AT
            } else {
                GO_VIA
            };
            words.filled(key, &[place])
        }
        InstructionKind::PickUpPassengers => words.filled(PICK_UP, &[words.get(PASSENGERS), place]),
        InstructionKind::PickUpFuelOrFreight => {
            let key = if target.picking_up { PICK_UP } else { DROP_OFF };
            words.filled(key, &[cargo, place])
        }
        InstructionKind::ConsistOperations => {
            let vehicles = vehicles(target, words);
            match target.operation.as_str() {
                "Marshall" => words.filled(MARSHALL, &[&vehicles, place]),
                "AddToFront" => words.filled(COUPLE_FRONT, &[&vehicles, service, place]),
                "AddToBack" => words.filled(COUPLE_BACK, &[&vehicles, service, place]),
                "DropOffRailVehicle" => words.filled(DROP_OFF, &[&vehicles, place]),
                _ => return None,
            }
        }
        InstructionKind::Trigger { .. } => return None,
    })
}

/// The rows for the instructions, each with how its targets went. `service` is what the train is
/// called.
/// `all_loads` makes one task of several loads at a place whatever is left, and counts them all, as the
/// task list does; the map counts what is left.
pub fn rows<'a>(
    progress: impl Iterator<Item = (&'a Instruction, &'a [Option<bool>])>,
    places: &HashMap<String, Place>,
    service: &str,
    words: &Words,
    all_loads: bool,
) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    for (number, (instruction, results)) in progress.enumerate() {
        let targets = &instruction.targets;
        // Several loads at one place are one task while more than one is still to do.
        let left = || {
            let rest = targets.iter().zip(results).skip(1);
            rest.filter(|(target, result)| result.is_none() && !target.hidden)
                .count()
        };
        let together = instruction.kind == InstructionKind::PickUpFuelOrFreight
            && targets.windows(2).all(|pair| {
                pair[0].entity == pair[1].entity && pair[0].picking_up == pair[1].picking_up
            })
            && (left() > 1 || all_loads && targets.len() > 1 && !targets[0].hidden);
        let shown: Vec<_> = if together {
            let loads = if all_loads { targets.len() } else { left() };
            // The task list ticks it off however its loads went.
            let state = match overall(results) {
                State::Failed if all_loads => State::Success,
                state => state,
            };
            vec![(0, &targets[0], state, loads)]
        } else {
            let each = targets.iter().zip(results).enumerate();
            each.filter(|(_, (target, _))| !target.waypoint && !target.hidden)
                .map(|(at, (target, &result))| (at, target, state(result), 1))
                .collect()
        };
        for (at, target, state, loads) in shown {
            let known = places.get(&target.entity);
            let mut cargo = words.cargo(known.and_then(|place| place.cargo)).to_owned();
            if loads > 1 {
                cargo = format!("{cargo} (x{loads}) ");
            }
            let mut place = target.name.clone();
            if let Some(beside) = known.and_then(|known| known.beside.as_deref()) {
                place = format!("{place} @ {beside}");
            }
            let say = |place: &str| describe(instruction, target, place, &cargo, service, words);
            let (Some(text), Some(sentence)) = (say(""), say(&target.name)) else {
                continue;
            };
            // Split where the place goes, wherever the language has it.
            let split = say("\u{1}").unwrap_or_default();
            let (before, after) = split.split_once('\u{1}').unwrap_or((&split, ""));
            let due = f64::from(target.due);
            rows.push(Row {
                around: [before.to_owned(), after.to_owned()],
                times: target
                    .timetabled
                    .then(|| [due - f64::from(target.duration), due]),
                target: at,
                text: format!("{}. {text}", rows.len() + 1),
                place,
                sentence,
                at: known.map(|known| known.at),
                state,
                instruction: number,
            });
        }
    }
    rows
}

/// Ticks off the rows whose instruction is over. True if any changed.
pub fn refresh<'a>(
    rows: &mut [Row],
    progress: impl Iterator<Item = (&'a Instruction, &'a [Option<bool>])>,
) -> bool {
    let states: Vec<_> = progress.map(|(_, results)| overall(results)).collect();
    let mut changed = false;
    for row in rows {
        let now = states.get(row.instruction).copied();
        if let Some(now) = now.filter(|&now| now != State::Pending && now != row.state) {
            row.state = now;
            changed = true;
        }
    }
    changed
}

#[cfg(test)]
impl Row {
    pub fn example(state: State) -> Self {
        Self {
            text: "1. Stop at ".into(),
            place: "Derby".into(),
            sentence: "Stop at Derby".into(),
            at: None,
            state,
            around: ["Stop at ".into(), String::new()],
            times: None,
            instruction: 0,
            target: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use world::LocalisedText;

    use super::*;

    fn target(entity: &str) -> Target {
        Target {
            name: entity.into(),
            entity: entity.into(),
            picking_up: true,
            reversing: false,
            keep_to_way: false,
            ..Target::default()
        }
    }

    fn instruction(kind: InstructionKind, targets: Vec<Target>) -> Instruction {
        Instruction {
            kind,
            targets,
            text: LocalisedText::default(),
            success_text: LocalisedText::default(),
            failure_text: LocalisedText::default(),
            kept: [false; 3],
            success_event: String::new(),
            failure_event: String::new(),
            delay_seconds: 0,
            in_order: true,
            active: true,
            activation_level: 0,
            condition: String::new(),
            stops_train: false,
            arrive: 0,
            depart: 0,
            unloads: false,
        }
    }

    fn list(items: &[(Instruction, Vec<Option<bool>>)]) -> Vec<Row> {
        list_with(items, false)
    }

    fn list_with(items: &[(Instruction, Vec<Option<bool>>)], all_loads: bool) -> Vec<Row> {
        let places = HashMap::from([(
            "Tower".to_owned(),
            Place {
                at: [1.0, 2.0],
                cargo: Some(Cargo::Coal),
                beside: Some("Yard 2".into()),
            },
        )]);
        let progress = items.iter().map(|(i, results)| (i, results.as_slice()));
        rows(progress, &places, "The Goods", &Words::default(), all_loads)
    }

    #[test]
    fn stops_and_passing_places() {
        let mut fast = target("Junction");
        fast.min_speed = 20;
        let mut waypoint = target("Nowhere");
        waypoint.waypoint = true;
        let mut hidden = target("Secret");
        hidden.hidden = true;
        let targets = vec![target("Didcot"), waypoint, hidden, fast];
        let results = vec![Some(true), None, None, None];
        let rows = list(&[
            (
                instruction(InstructionKind::Trigger { start_time: 0.0 }, Vec::new()),
                Vec::new(),
            ),
            (instruction(InstructionKind::StopAt, targets), results),
        ]);
        let said: Vec<_> = rows
            .iter()
            .map(|r| (r.text.as_str(), r.sentence.as_str(), r.state))
            .collect();
        assert_eq!(
            said,
            [
                ("1. Stop at ", "Stop at Didcot", State::Success),
                ("2. Go via ", "Go via Junction", State::Pending)
            ]
        );
    }

    #[test]
    fn loads_at_one_place_are_one_task() {
        let kind = InstructionKind::PickUpFuelOrFreight;
        let several = || instruction(kind, vec![target("Tower"); 4]);
        let rows = list(&[(several(), vec![None; 4])]);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].text, "1. Pick up Fuel (Coal) (x3)  from ");
        assert_eq!(rows[0].place, "Tower @ Yard 2");
        assert_eq!(rows[0].at, Some([1.0, 2.0]));
        let mut last = several();
        last.targets.truncate(2);
        assert_eq!(list(&[(last, vec![None; 2])]).len(), 2);
    }

    #[test]
    fn the_task_list_counts_all_loads() {
        let several = instruction(
            InstructionKind::PickUpFuelOrFreight,
            vec![target("Tower"); 4],
        );
        let results = vec![Some(true), Some(true), Some(true), None];
        let rows = list_with(&[(several.clone(), results)], true);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].around[0], "Pick up Fuel (Coal) (x4)  from ");
        assert_eq!(rows[0].state, State::Pending);
        let results = vec![Some(true), Some(false), Some(true), Some(true)];
        assert_eq!(
            list_with(&[(several, results)], true)[0].state,
            State::Success
        );
    }

    #[test]
    fn a_timed_stop_says_when_to_arrive_and_leave() {
        let mut stop = target("Radley");
        stop.timetabled = true;
        stop.duration = 60;
        stop.due = 840.0;
        let mut plain = target("Oxford");
        plain.due = 900.0;
        let kind = InstructionKind::PickUpPassengers;
        let rows = list(&[(instruction(kind, vec![stop, plain]), vec![None; 2])]);
        assert_eq!(rows[0].around, ["Pick up Passengers from ", ""]);
        assert_eq!((rows[0].instruction, rows[0].target), (0, 0));
        assert_eq!((rows[1].target, rows[1].times), (1, None));
        let times = rows[0].times.unwrap();
        assert_eq!(times, [780.0, 840.0]);
        let words = Words::default();
        assert_eq!(words.times(14.0 * 3600.0, times), "Arr 14:13 Dep 14:14");
        // Past midnight it starts again.
        assert_eq!(words.times(86_100.0, times), "Arr 00:08 Dep 00:09");
    }

    #[test]
    fn coupling_names_the_vehicles() {
        let mut job = target("Siding");
        job.operation = "AddToBack".into();
        job.vehicles = vec![
            "82680".into(),
            "00000000-0000-0000-0000-000000000000".into(),
        ];
        let kind = InstructionKind::ConsistOperations;
        let say = |job: &Target| {
            let rows = list(&[(instruction(kind, vec![job.clone()]), vec![None])]);
            rows.first().map(|row| row.sentence.clone())
        };
        assert_eq!(
            say(&job).unwrap(),
            "Couple 82680, Carriage 1 to the back of The Goods at Siding"
        );
        job.group.texts = vec![("English".into(), "Wagons".into())];
        assert!(say(&job).unwrap().starts_with("Couple Wagons to"));
        job.group_numbers = true;
        assert!(say(&job).unwrap().starts_with("Couple Wagons - 82680, "));
        job.operation = "Default".into();
        assert_eq!(say(&job), None);
    }

    #[test]
    fn rows_are_ticked_when_the_whole_instruction_is_over() {
        let two = instruction(InstructionKind::StopAt, vec![target("A"), target("B")]);
        let mut rows = list(&[(two.clone(), vec![None, None])]);
        let mut now = |results: &[Option<bool>]| {
            refresh(&mut rows, [(&two, results)].into_iter());
            rows.iter().map(|row| row.state).collect::<Vec<_>>()
        };
        assert_eq!(now(&[Some(true), None]), [State::Pending; 2]);
        assert_eq!(now(&[Some(true), Some(true)]), [State::Success; 2]);
        assert_eq!(now(&[Some(true), Some(false)]), [State::Failed; 2]);
    }
}
