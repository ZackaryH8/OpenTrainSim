//! The installed routes and their scenarios, read once at the start.

use std::path::{Path, PathBuf};

use world::{BlueprintId, Route, Scenario};

/// A place in a scenario to start a train of the player's choice.
pub struct Start {
    pub label: String,
    pub scenario: String,
    pub spawn: usize,
}

/// The train a scenario has placed for the player.
pub struct Placed {
    pub name: String,
    pub engine: Option<BlueprintId>,
}

/// A scenario to drive as it is.
pub struct Listed {
    /// What the movies pass back to name it: the route's folder and the scenario's.
    pub id: String,
    /// The game's class number: 0 free roam, 1 standard, 2 timetable, 3 career, 4 tutorial.
    pub class: u8,
    pub folder: String,
    pub name: String,
    pub description: String,
    pub minutes: i32,
    pub rating: i32,
    /// 1 electric, 2 diesel, 3 steam.
    pub engine_class: u8,
    /// The part of the Academy it is in, such as `tsa_controls`; empty if in none.
    pub lesson: String,
    /// Seconds since midnight.
    pub start_time: u32,
    /// 1 spring to 4 winter.
    pub season: u8,
    /// The game's weather number: 0 clear, 1 overcast, 2 rain, 3 storm, 4 cloudy, 5 foggy,
    /// 6 snow.
    pub weather: u8,
    pub train: Option<Placed>,
}

pub struct RouteEntry {
    pub id: String,
    pub name: String,
    pub folder: PathBuf,
    /// Places Quick Drive can start from.
    pub starts: Vec<Start>,
    pub scenarios: Vec<Listed>,
}

/// The routes with something to drive, by name.
pub fn routes(folder: &Path) -> Vec<RouteEntry> {
    let mut found: Vec<_> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| read(entry.path()))
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

fn read(folder: PathBuf) -> Option<RouteEntry> {
    let route = Route::open(&folder).ok()?;
    let id = folder.file_name()?.to_string_lossy().into_owned();
    let mut starts = Vec::new();
    let mut scenarios = Vec::new();
    for path in route.scenarios().unwrap_or_default() {
        let Some(file_name) = path.file_name() else {
            continue;
        };
        let file_name = file_name.to_string_lossy().into_owned();
        let Ok(scenario) = Scenario::open(&path) else {
            continue;
        };
        let properties = &scenario.properties;
        let name = properties.name.any().to_owned();
        for (spawn, point) in scenario.network.spawn_points.iter().enumerate() {
            starts.push(Start {
                label: format!("{} ({name})", point.name),
                scenario: file_name.clone(),
                spawn,
            });
        }
        let Some(class) = class(&properties.class) else {
            continue;
        };
        let listed = properties.trains.iter().find(|train| train.player);
        // Without a train of its own, only free roam can start from a spawn point.
        if scenario.player().is_none() {
            continue;
        }
        scenarios.push(Listed {
            id: format!("{id}/{file_name}"),
            class,
            folder: file_name,
            name,
            description: properties.description.any().trim().to_owned(),
            minutes: properties.duration_minutes,
            rating: properties.rating,
            engine_class: match properties.engine_class.as_str() {
                "LOCO_CLASS_ELECTRIC" => 1,
                "LOCO_CLASS_DIESEL" => 2,
                "LOCO_CLASS_STEAM" => 3,
                _ => 0,
            },
            lesson: lesson(class, &properties.tags),
            start_time: properties.start_time as u32,
            season: season(&properties.season),
            weather: weather(properties.weather.as_ref().map_or("", |id| &id.path)),
            train: listed.map(|train| Placed {
                name: train.engine_name.any().trim().to_owned(),
                engine: train.engine.clone(),
            }),
        });
    }
    if starts.is_empty() && scenarios.is_empty() {
        return None;
    }
    starts.sort_by(|a, b| a.label.cmp(&b.label));
    scenarios.sort_by_key(|scenario| scenario.name.to_lowercase());
    Some(RouteEntry {
        name: route.properties.name.any().to_owned(),
        id,
        folder,
        starts,
        scenarios,
    })
}

/// Templates, relays and unknown classes are on no list.
fn class(name: &str) -> Option<u8> {
    match name {
        "eFreeRoamScenarioClass" => Some(0),
        "eStandardScenarioClass" => Some(1),
        "eTimetableScenarioClass" => Some(2),
        "eCareerScenarioClass" => Some(3),
        "eTutorialScenarioClass" => Some(4),
        _ => None,
    }
}

/// A tutorial from outside the Academy says no part, and the movie leaves out what has none.
fn lesson(class: u8, tags: &str) -> String {
    let tags = tags.split(',').map(|tag| tag.trim().to_ascii_lowercase());
    let mut lessons = tags.filter(|tag| tag.starts_with("tsa_"));
    let other = if class == 4 { "tsa_driving" } else { "" };
    lessons.next().unwrap_or_else(|| other.to_owned())
}

fn season(name: &str) -> u8 {
    match name {
        "SEASON_SPRING" => 1,
        "SEASON_AUTUMN" => 3,
        "SEASON_WINTER" => 4,
        _ => 2,
    }
}

/// Judged by the name of the weather's blueprint, which add-ons too name for what it looks like.
fn weather(path: &str) -> u8 {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let name = name.to_ascii_lowercase();
    // The first that is in the name counts, so the worst weather comes first.
    const WORDS: [(&str, u8); 10] = [
        ("storm", 3),
        ("thunder", 3),
        ("snow", 6),
        ("rain", 2),
        ("shower", 2),
        ("drizzle", 2),
        ("fog", 5),
        ("mist", 5),
        ("overcast", 1),
        ("cloud", 4),
    ];
    let found = WORDS.iter().find(|(word, _)| name.contains(word));
    found.map_or(0, |(_, number)| *number)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tutorial_is_in_a_part_of_the_academy() {
        assert_eq!(lesson(3, "electric, TSA_Safety"), "tsa_safety");
        assert_eq!(lesson(4, ""), "tsa_driving");
        assert_eq!(lesson(3, "electric"), "");
    }

    #[test]
    fn weather_goes_by_the_name() {
        let names = [
            (r"Weather\RW_Clear.xml", 0),
            (r"Weather\SL_Stormy.xml", 3),
            (r"Weather\RW_Overcast_HeavyRain.xml", 2),
            (r"Weather\RW_Overcast.xml", 1),
            (r"Weather\RW_Cloudy_Snow.xml", 6),
            ("", 0),
        ];
        for (name, number) in names {
            assert_eq!(weather(name), number, "{name}");
        }
    }
}
