//! Where the platforms beside the train are, for its doors (spec: `bin-scenario.md`, "The door
//! key").

use super::*;
use world::{PathPoint, TILE_SIZE, crossings, platform_beside};

impl Source {
    /// The lofts of the tiles round these places (X and Z, metres). A loft can run on past the
    /// tile it is kept in.
    fn lofts_round(&self, places: &[PathPoint]) -> Vec<Ribbon> {
        let size = f64::from(TILE_SIZE);
        let mut tiles: Vec<Tile> = places
            .iter()
            .map(|place| [0, 2].map(|axis| (place.position[axis] / size).floor() as i32))
            .flat_map(|[x, z]| (-1..=1).flat_map(move |a| (-1..=1).map(move |b| [x + a, z + b])))
            .collect();
        tiles.sort_unstable();
        tiles.dedup();
        let lofts = tiles.into_iter().filter_map(|tile| {
            let lofts = self.route.lofts(tile);
            lofts.inspect_err(|error| eprintln!("{error}")).ok()
        });
        lofts.flat_map(|network| network.ribbons).collect()
    }
}

/// Whether the section of a loft `along` metres from its start is a platform.
fn is_platform(
    loft: &Ribbon,
    along: f32,
    library: &Library,
    kinds: &mut HashMap<BlueprintId, bool>,
) -> bool {
    let mut sections = loft.properties.iter().filter_map(|one| match &one.kind {
        PropertyKind::Section { blueprint, .. } if (one.from..=one.to).contains(&along) => {
            blueprint.as_ref()
        }
        _ => None,
    });
    sections.any(|id| {
        *kinds.entry(id.clone()).or_insert_with(|| {
            let bytes = library.read_blueprint(&id.provider, &id.product, &id.path);
            let section = bytes.and_then(|bytes| world::SectionBlueprint::read(&bytes.ok()?).ok());
            section.is_some_and(|section| section.platform)
        })
    })
}

impl Train {
    /// For each vehicle that stands at one of the `platforms`, a point on the platform, X and Z.
    /// `None` where there is only a model of one, as in the game.
    pub(super) fn platforms_beside(
        &self,
        platforms: &[Platform],
        source: &Source,
        library: &Library,
    ) -> Vec<Option<[f64; 2]>> {
        let places: Vec<Option<(Guid, PathPoint)>> = self
            .middles()
            .map(|place| {
                let mut platforms = platforms.iter();
                platforms.find(|platform| {
                    platform.ribbon == place.ribbon
                        && (platform.from..=platform.to).contains(&place.at)
                })?;
                let (curves, heights) = self.shapes.get(&place.ribbon)?;
                let point = world::point_at(curves, heights, place.at)?;
                Some((place.ribbon, point))
            })
            .collect();
        let points: Vec<PathPoint> = places.iter().flatten().map(|&(_, point)| point).collect();
        let lofts = source.lofts_round(&points);
        let mut kinds = HashMap::new();
        let mut side = |(own, point): (Guid, PathPoint)| {
            let curves = lofts.iter().map(|loft| &loft.curves[..]);
            let is_one =
                |which: usize, along| is_platform(&lofts[which], along, library, &mut kinds);
            Some(self.platform_beside(own, &point, curves, is_one)?.1)
        };
        places
            .into_iter()
            .map(|place| place.and_then(&mut side))
            .collect()
    }

    /// Which of the `lofts` is the platform beside a `point` of the track `own`, and a point on it, X
    /// and Z. `is_one` tells whether a loft is a platform so many metres from its start.
    pub(super) fn platform_beside<'a>(
        &self,
        own: Guid,
        point: &PathPoint,
        lofts: impl Iterator<Item = &'a [Curve]>,
        mut is_one: impl FnMut(usize, f32) -> bool,
    ) -> Option<(usize, [f64; 2])> {
        let at = [point.position[0], point.position[2]];
        let ahead = point.direction;
        let mut found = Vec::new();
        for (which, curves) in lofts.enumerate() {
            let crossed = crossings(at, ahead, curves).into_iter();
            let crossed = crossed.filter(|(_, along)| is_one(which, *along));
            found.extend(crossed.map(|(right, _)| (right, which)));
        }
        if found.is_empty() {
            return None;
        }
        let tracks = self.shapes.iter().filter(|(id, _)| **id != own);
        let tracks: Vec<f64> = tracks
            .flat_map(|(_, (curves, _))| crossings(at, ahead, curves))
            .map(|(right, _)| right)
            .collect();
        let sides: Vec<f64> = found.iter().map(|(right, _)| *right).collect();
        let right = platform_beside(&sides, &tracks)?;
        let (_, which) = found.into_iter().find(|(side, _)| *side == right)?;
        let [east, north] = ahead.map(f64::from);
        Some((which, [at[0] + north * right, at[1] - east * right]))
    }
}
