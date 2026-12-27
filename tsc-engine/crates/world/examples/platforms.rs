//! Which side of the track each platform marker of a route has its platform on:
//! `platforms GAME_FOLDER ROUTE_FOLDER`; with `ALL=1` also every marker.
use std::collections::HashMap;
use world::{BlueprintId, Layer, PropertyKind, SectionBlueprint};

fn main() {
    let mut args = std::env::args().skip(1);
    let game = args.next().expect("game folder");
    let route = world::Route::open(args.next().expect("route folder")).expect("route");
    let library = assets::Library::new(std::path::Path::new(&game).join("Assets"));
    let track = route.track().expect("track");
    let mut curves = HashMap::new();
    for tile in route.tiles(Layer::Track).unwrap_or_default() {
        curves.extend(route.track_curves(tile).unwrap_or_default());
    }
    let mut kinds: HashMap<BlueprintId, Option<bool>> = HashMap::new();
    let mut lofts = Vec::new();
    for tile in route.tiles(Layer::Lofts).unwrap_or_default() {
        lofts.extend(route.lofts(tile).unwrap_or_default().ribbons);
    }
    let all = std::env::var_os("ALL").is_some();
    let (mut right, mut left, mut none, mut unread) = (0, 0, 0, 0);
    for ribbon in &track.ribbons {
        for property in &ribbon.properties {
            let PropertyKind::Item { entity, label, .. } = &property.kind else {
                continue;
            };
            let path = entity.blueprint.as_ref().map(|id| id.path.to_lowercase());
            if !path.is_some_and(|path| path.ends_with("platform marker.xml")) {
                continue;
            }
            let Some(own) = curves.get(&ribbon.id) else {
                continue;
            };
            let middle = f32::midpoint(property.from, property.to);
            let Some(point) = world::point_at(own, &ribbon.heights, middle) else {
                continue;
            };
            let at = [point.position[0], point.position[2]];
            let across = |curves: &[world::Curve]| world::crossings(at, point.direction, curves);
            let tracks: Vec<f64> = curves
                .iter()
                .filter(|(id, _)| **id != ribbon.id)
                .flat_map(|(_, curves)| across(curves))
                .map(|(right, _)| right)
                .collect();
            let mut platforms = Vec::new();
            let mut missing = Vec::new();
            for loft in &lofts {
                for (right, along) in across(&loft.curves) {
                    for section in &loft.properties {
                        let PropertyKind::Section {
                            blueprint: Some(id),
                            ..
                        } = &section.kind
                        else {
                            continue;
                        };
                        if !(section.from..=section.to).contains(&along) {
                            continue;
                        }
                        let kind = *kinds.entry(id.clone()).or_insert_with(|| {
                            let bytes =
                                library.read_blueprint(&id.provider, &id.product, &id.path)?;
                            Some(SectionBlueprint::read(&bytes.ok()?).ok()?.platform)
                        });
                        match kind {
                            Some(true) => platforms.push(right),
                            Some(false) => {}
                            None => missing.push(id.path.clone()),
                        }
                    }
                }
            }
            let side = world::platform_beside(&platforms, &tracks);
            match side {
                Some(away) if away >= 0.0 => right += 1,
                Some(_) => left += 1,
                None if missing.is_empty() => none += 1,
                None => unread += 1,
            }
            if all || side.is_none() {
                println!(
                    "{label:?} {side:?} platforms {platforms:.1?} tracks {tracks:.1?} {missing:?}"
                );
            }
        }
    }
    println!("right {right}, left {left}, none {none}, sections not readable {unread}");
}
