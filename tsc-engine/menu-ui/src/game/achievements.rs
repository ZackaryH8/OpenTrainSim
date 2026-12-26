//! The calls of the Profile screen: the player's details, record and achievements.

use ruffle_core::external::Value;

use super::profile::{self, Achievement};
use super::values::{integer, list, number, object, text};
use super::{Game, pictures};

impl Game {
    /// Answers a call about the player; `None` for any other.
    pub(super) fn player(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        let steam = &self.profile.steam;
        let record = &self.profile.record;
        Some(match name {
            // Name, picture, one unused, experience, level, then the medals.
            "GetPlayerDetails" => {
                let picture = steam.avatar.as_ref().map(|path| path.display().to_string());
                let [bronze, silver, gold] = record.medals.map(|n| number(n as usize));
                list([
                    steam.name.clone().unwrap_or_else(|| "Driver".into()).into(),
                    picture.or_else(pictures::blank).unwrap_or_default().into(),
                    "".into(),
                    number(steam.xp as usize),
                    number(profile::level(steam.xp) as usize),
                    bronze,
                    silver,
                    gold,
                ])
            }
            "GetXPForLevel" => {
                let level = integer(args.first(), 0).clamp(0, 10_000) as u32;
                number(profile::xp_for_level(level) as usize)
            }
            "GetLevelForXP" => {
                let xp = integer(args.first(), 0).clamp(0, i64::from(u32::MAX)) as u32;
                number(profile::level(xp) as usize)
            }
            // Experience by day is not saved.
            "GetXPForLastNDays" => list([]),
            // Played, succeeded at, and made by the player.
            "GetScenariosPlayed" => {
                let (played, succeeded) = record.played();
                list([number(played), number(succeeded), number(0)])
            }
            "GetTotalDistanceTravelled" => Value::Number(f64::from(steam.miles())),
            "GetMostLoggedLoco" => steam
                .locos
                .first()
                .map(|l| l.0.clone())
                .unwrap_or_default()
                .into(),
            "GetMostLoggedLocoDetails" => {
                let Some((loco, _)) = steam.locos.first() else {
                    return Some(Value::Null);
                };
                let loco = loco.clone();
                let found = self
                    .trains
                    .iter()
                    .position(|t| t.name.eq_ignore_ascii_case(&loco));
                let picture = found.map(|index| self.train_image(index));
                object([
                    ("name", loco.into()),
                    (
                        "thumb",
                        picture.or_else(pictures::blank).unwrap_or_default().into(),
                    ),
                ])
            }
            "GetMostLoggedRoute" | "GetMostLoggedRouteGUID" => {
                let most = self
                    .routes
                    .iter()
                    .filter_map(|route| {
                        let miles = steam.routes.get(&route.id.to_ascii_lowercase())?;
                        Some((route, *miles))
                    })
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(route, _)| route);
                let guid = name.ends_with("GUID");
                most.map(|route| {
                    if guid {
                        route.id.clone()
                    } else {
                        route.name.clone()
                    }
                })
                .unwrap_or_default()
                .into()
            }
            // Which to give (all, unlocked or locked), and whether oldest comes first.
            "QueryAchievements" => {
                let which = integer(args.first(), 0);
                let oldest_first = !matches!(args.get(1), Some(Value::Bool(false)));
                let found = query(&steam.achievements, which, oldest_first, text(args.get(2)));
                list(found.into_iter().map(number))
            }
            "GetAchievementDetails" => {
                let index = usize::try_from(integer(args.first(), -1)).ok();
                let Some(achievement) = index.and_then(|i| steam.achievements.get(i)) else {
                    return Some(Value::Null);
                };
                let unlocked = achievement.unlocked;
                // Name, description, picture, share of players with it, hidden, unlocked, when.
                list([
                    achievement.name.clone().into(),
                    achievement.description.clone().into(),
                    pictures::badge(unlocked.is_some())
                        .unwrap_or_default()
                        .into(),
                    number(0),
                    achievement.hidden.into(),
                    unlocked.is_some().into(),
                    number(unlocked.unwrap_or(0) as usize),
                ])
            }
            _ => return None,
        })
    }
}

/// The numbers of the achievements wanted, in order of when they were unlocked. Hidden ones are
/// left out, as are those not starting with `prefix`.
fn query(all: &[Achievement], which: i64, oldest_first: bool, prefix: &str) -> Vec<usize> {
    let mut found: Vec<(usize, u32)> = all
        .iter()
        .enumerate()
        .filter(|(_, a)| !a.hidden && a.name.starts_with(prefix))
        .filter(|(_, a)| match which {
            1 => a.unlocked.is_some(),
            2 => a.unlocked.is_none(),
            _ => true,
        })
        .map(|(index, a)| (index, a.unlocked.unwrap_or(0)))
        .collect();
    found.sort_by_key(|&(_, when)| when);
    if !oldest_first {
        found.reverse();
    }
    found.into_iter().map(|(index, _)| index).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gives_the_latest_unlocked_first() {
        let made = |unlocked| Achievement {
            name: "a".into(),
            description: String::new(),
            hidden: false,
            unlocked,
        };
        let all = [made(Some(5)), made(None), made(Some(9))];
        assert_eq!(query(&all, 1, false, ""), [2, 0]);
        assert_eq!(query(&all, 2, true, ""), [1]);
        assert_eq!(query(&all, 0, true, "").len(), 3);
    }
}
