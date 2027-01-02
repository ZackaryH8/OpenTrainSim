//! The ground, scenery and track of a tile, read from the library on a worker thread.

use super::*;
use crate::points::Throw;

mod planting;

impl Source {
    /// The height of the ground.
    pub(super) fn height(&self, position: DVec3) -> Option<f64> {
        let terrain = self.terrain(tile_at(position))?;
        let sample = |metres: f64| {
            let inside = metres.rem_euclid(f64::from(TILE_SIZE)) as f32;
            ((inside / Terrain::SPACING) as usize).min(Terrain::SIZE - 1)
        };
        Some(
            terrain
                .height(sample(position.x), sample(position.z))
                .into(),
        )
    }

    pub(super) fn ground(&self, [x, z]: Tile) -> Option<GroundTileData> {
        let around: Vec<_> = (-1..=1)
            .flat_map(|north| (-1..=1).map(move |east| [x + east, z + north]))
            .map(|tile| self.terrain(tile))
            .collect();
        let heights =
            HeightGrid::new(|[east, north]| around[(4 + east + 3 * north) as usize].as_deref())?;
        let mixes = [[0, 0], [1, 0], [0, 1], [1, 1]].map(|[east, north]| {
            cached(&self.mixes, [x + east, z + north], |tile| {
                self.route.ground_mix(tile)
            })
        });
        let cells = GroundCells::new(&self.style, &heights, |[east, north]| {
            mixes[east + 2 * north].as_deref()
        });
        self.keep_flora([x, z], &cells);
        let size = Terrain::SIZE as i32;
        let points: Vec<_> = (0..=size)
            .flat_map(|north| (0..=size).map(move |east| (east, north)))
            .map(|(east, north)| GroundPoint {
                height: heights.height(east, north),
                slope: heights
                    .slope(east, north)
                    .map(|rise| rise / Terrain::SPACING),
            })
            .collect();
        let cut = GroundCut::new(&points, &self.holes([x, z]));
        let layers = cells.layers.iter().map(|layer| GroundTileLayer {
            texture: layer.texture.into(),
            strengths: layer.strengths,
        });
        Some(GroundTileData {
            points,
            layers: layers.collect(),
            cells: cells.cells,
            cut,
        })
    }

    /// The holes that can reach onto a tile, in metres from its south-west corner.
    fn holes(&self, [x, z]: Tile) -> Vec<[[f32; 2]; 4]> {
        let around = (-1..=1).flat_map(|north| (-1..=1).map(move |east| [x + east, z + north]));
        let holes = around
            .filter_map(|tile| cached(&self.holes, tile, |tile| self.route.holes(tile).map(Some)));
        let origin = [x, z].map(|tile| f64::from(tile) * f64::from(TILE_SIZE));
        let local = |corner: [f64; 2]| [0, 1].map(|axis| (corner[axis] - origin[axis]) as f32);
        holes
            .flat_map(|holes| {
                holes
                    .iter()
                    .map(|hole| hole.corners.map(local))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    pub(super) fn scenery(&self, tile: Tile) -> SceneryTile {
        let placed = self.route.scenery(tile);
        let placed = placed
            .inspect_err(|error| eprintln!("{error}"))
            .unwrap_or_default();
        let global = self.global.get_or_init(|| {
            let global = self.route.global_scenery();
            by_tile(
                global
                    .inspect_err(|error| eprintln!("{error}"))
                    .unwrap_or_default(),
            )
        });
        let global = global.get(&tile).map(Vec::as_slice).unwrap_or_default();
        let global = not_among(&placed, global);
        let trackside = self.trackside.get_or_init(|| self.read_trackside());
        let texts = &trackside.texts;
        let trackside = trackside.tiles.get(&tile).into_iter().flatten();
        let (track, blades, road_junctions) = self.track(tile);
        let mut objects = Vec::new();
        let mut sounds = Vec::new();
        let (mut lights, mut chimneys) = (Vec::new(), Vec::new());
        let (mut shelters, mut shades) = (Vec::new(), Vec::new());
        let mut groves = Vec::new();
        let mut waters = Vec::new();
        // Not locked any longer than this, so that other threads can load their tiles.
        let added = lock(&self.added).get(&tile).cloned().unwrap_or_default();
        let own = placed.iter().chain(global).chain(&added);
        let own: Vec<_> = own.collect();
        self.keep_openings(tile, own.iter().copied());
        for entity in own.into_iter().chain(trackside).chain(&road_junctions) {
            let object = self.loader.object(entity);
            objects.extend(match (object, texts.get(&entity.id)) {
                (Some(object), Some((primary, secondary))) => {
                    Some(self.loader.written(object, primary, secondary))
                }
                (object, _) => object,
            });
            groves.extend(self.plant(entity));
            sounds.extend(self.loader.sounds(entity));
            let (lit, smoking) = self.fittings.placed(entity);
            lights.extend(lit);
            chimneys.extend(smoking);
            if let Some((shelter, shade)) = self.shelter(entity) {
                shelters.extend(shelter);
                shades.extend(shade);
            }
            waters.extend(self.water(entity));
        }
        let (graph, junctions) = self.junctions();
        let levers = objects
            .iter()
            .filter_map(|object| {
                let &(points, throw) = junctions.levers.get(&object.id)?;
                Some(Lever::new(object.id, points, throw, graph))
            })
            .collect();
        objects.extend(track);
        SceneryTile {
            objects,
            moved: (blades, levers),
            sounds,
            lamps: lights,
            chimneys,
            shelters,
            shades,
            groves,
            waters,
        }
    }

    /// What an object that is an occlusion volume keeps rain and snow out of, and daylight.
    fn shelter(&self, entity: &Entity) -> Option<(Option<Shelter>, Option<Shade>)> {
        // Every one that is placed has a size of its own, and hardly anything else has.
        let (id, size) = (entity.blueprint.as_ref()?, entity.volume?);
        let placement = entity.placement?;
        let volume = *lock(&self.shelters).entry(id.clone()).or_insert_with(|| {
            let library = self.loader.library();
            let bytes = library.read_blueprint(&id.provider, &id.product, &id.path);
            let read = bytes.and_then(|bytes| world::read_occlusion_volume(&bytes.ok()?).ok());
            read.flatten()
        });
        let volume = volume?;
        let [x, z] = placement.position.metres();
        let scale = Mat3::from_diagonal(placement.scale.into());
        let centre = DVec3::new(x, placement.height.into(), z);
        let axes = Mat3::from_cols_array_2d(&placement.axes) * scale;
        let shelter = volume.blocks_precipitation.then(|| Shelter {
            centre,
            axes,
            half: Vec3::from(size) / 2.0,
        });
        let shade = volume.darkness.map(|darkness| {
            let world::Darkness { fades, colour } = entity.darkness.unwrap_or(darkness);
            Shade {
                centre,
                sides: axes * Mat3::from_diagonal(size.into()),
                fades: fades.into(),
                colour,
                spares_glass: volume.spares_glass,
            }
        });
        Some((shelter, shade))
    }

    /// The stretch of water that an object is, if it is one.
    fn water(&self, entity: &Entity) -> Option<Water> {
        let saved = entity.water?;
        let (id, placement) = (entity.blueprint.as_ref()?, entity.placement?);
        let blueprint = *lock(&self.waters).entry(id.clone()).or_insert_with(|| {
            let library = self.loader.library();
            let bytes = library.read_blueprint(&id.provider, &id.product, &id.path);
            bytes.and_then(|bytes| WaterBlueprint::read(&bytes.ok()?).ok()?)
        });
        let world::Water { size, look } = blueprint?.placed(saved);
        let [x, z] = placement.position.metres();
        // Its scale does not count.
        let [side_x, _, side_z] = placement.axes.map(Vec3::from);
        Some(Water {
            centre: DVec3::new(x, placement.height.into(), z),
            sides: [side_x * size[0] / 2.0, side_z * size[1] / 2.0],
            colour: look.colour,
            murk_depth: look.murk_depth,
            reflects: blueprint?.reflects,
        })
    }

    /// Has the scenery of a scenario stand on the route, in place of the last one's. Returns the
    /// tiles that are different now.
    pub(super) fn add_scenery(&self, scenario: &world::Scenario) -> Vec<Tile> {
        let tiles = scenario.scenery_tiles().unwrap_or_default();
        let read = |tile: Tile| {
            let entities = scenario.scenery(tile);
            let entities = entities.inspect_err(|error| eprintln!("{error}")).ok()?;
            (!entities.is_empty()).then_some((tile, entities))
        };
        let new: HashMap<_, _> = tiles.into_iter().filter_map(read).collect();
        let mut added = self.added.lock().unwrap_or_else(PoisonError::into_inner);
        let old = std::mem::replace(&mut *added, new);
        old.into_keys().chain(added.keys().copied()).collect()
    }

    /// The track of the whole route, read once.
    fn ribbons(&self) -> &(HashMap<Guid, Ribbon>, TrackGraph, Vec<Motor>) {
        self.ribbons.get_or_init(|| {
            let network = self.route.track();
            let network = network
                .inspect_err(|error| eprintln!("{error}"))
                .unwrap_or_default();
            let mut graph = TrackGraph::new(&network);
            loading::bank(&mut graph, &network, self.loader.library());
            let motors = network
                .junctions
                .iter()
                .map(|j| (j.manual, j.transition_time))
                .collect();
            let ribbons = network.ribbons.into_iter().map(|r| (r.id, r)).collect();
            (ribbons, graph, motors)
        })
    }

    fn junctions(&self) -> (&TrackGraph, &Junctions) {
        let (ribbons, graph, motors) = self.ribbons();
        let found = self
            .junctions
            .get_or_init(|| self.find_junctions(ribbons, graph, motors));
        (graph, found)
    }

    /// The track, roads and lofts whose curves are in the tile, and the models of the road
    /// junctions in its file, also if a neighbour's file has the same one: the game draws both.
    pub(super) fn track(&self, tile: Tile) -> (Vec<Object>, Vec<Blade>, Vec<Entity>) {
        let (graph, junctions) = self.junctions();
        let (ribbons, ..) = self.ribbons();
        let curves = self.route.track_curves(tile);
        let curves = curves
            .inspect_err(|error| eprintln!("{error}"))
            .unwrap_or_default();
        let [roads, lofts] = [
            (Layer::Roads, self.route.roads(tile)),
            (Layer::Lofts, self.route.lofts(tile)),
        ]
        .map(|(layer, network)| {
            let network = network
                .inspect_err(|error| eprintln!("{error}"))
                .unwrap_or_default();
            let open = self.open_ends(layer, tile, &network);
            (network, open)
        });
        let track = curves.iter().filter_map(|(id, curves)| {
            let mut piece = Piece::new(ribbons.get(id)?, curves);
            piece.cant = graph.cant(*id);
            piece.overlap = junctions.overlaps.get(id);
            piece.half = junctions.halves.get(id).copied().unwrap_or_default();
            Some(piece)
        });
        let others = [&roads, &lofts].into_iter().flat_map(|(network, open)| {
            let ribbons = network.ribbons.iter().zip(open);
            ribbons.map(|(ribbon, &open)| Piece {
                open,
                ..Piece::new(ribbon, &ribbon.curves)
            })
        });
        let (objects, blades) =
            track::tile_objects(&self.loader, tile, junctions, graph, track.chain(others));
        let road_junctions = roads.0.junctions.into_iter().flat_map(|j| j.entities);
        let road_junctions = road_junctions.collect();
        (objects, blades, road_junctions)
    }

    /// Where the track of the whole route runs into itself. A junction can cross tiles.
    pub(super) fn find_junctions(
        &self,
        ribbons: &HashMap<Guid, Ribbon>,
        graph: &TrackGraph,
        motors: &[Motor],
    ) -> Junctions {
        let tiles = self.route.tiles(Layer::Track);
        let tiles = tiles
            .inspect_err(|error| eprintln!("{error}"))
            .unwrap_or_default();
        let mut curves = Vec::new();
        for tile in tiles {
            match self.route.track_curves(tile) {
                Ok(found) => curves.extend(found),
                Err(error) => eprintln!("{error}"),
            }
        }
        // Which line draws what depends on the order, so keep it the same every time.
        curves.sort_by_key(|&(id, _)| id);
        let mut read = HashMap::new();
        let (ids, lines): (Vec<_>, Vec<_>) = curves
            .iter()
            .filter_map(|(id, curves)| {
                let ribbon = ribbons.get(id)?;
                let kit = ribbon.properties.iter().find_map(|property| {
                    let PropertyKind::Section { blueprint, .. } = &property.kind else {
                        return None;
                    };
                    let section = self.loader.section(blueprint.as_ref()?)?;
                    section.junction.is_some().then_some(section)
                })?;
                let kit = kit.junction.as_ref()?;
                let gauge = self.rules_of(ribbon, &mut read).unwrap_or_default().gauge();
                let rules = &kit.properties;
                let line = TrackLine {
                    curves,
                    heights: &ribbon.heights,
                    half: (gauge + rules.rail_width) / 2.0,
                    rail_width: rules.rail_width,
                    timbers: TimberRules {
                        pitch: rules.sleeper_pitch,
                        max_length: rules.sleeper_max_length,
                        overhang: rules.sleeper_overhang,
                    },
                    guard: GuardRules {
                        indent: rules.check_rail_indent,
                        length: rules.guard_rail_length,
                        ext_length: rules.guard_rail_ext_length,
                        ext_offset: rules.guard_rail_ext_offset,
                    },
                };
                Some((*id, line))
            })
            .unzip();
        let numbers: HashMap<Guid, usize> = ids.iter().copied().zip(0..).collect();
        let network = self.route.track().ok();
        let mut points: Vec<_> = graph.points().collect();
        points.sort_by_key(|&(_, (ribbon, end), _)| (ribbon, end == End::Finish));
        let mut levers = HashMap::new();
        let (switches, found): (Vec<_>, Vec<_>) = points
            .into_iter()
            .filter_map(|(junction, toe, exits)| {
                // Slips name a way out once for each state that takes it.
                let mut ways: Vec<(Guid, End)> = Vec::new();
                for &exit in exits {
                    if numbers.contains_key(&exit.0) && !ways.contains(&exit) {
                        ways.push(exit);
                    }
                }
                let exits = ways
                    .iter()
                    .map(|&(ribbon, end)| (numbers[&ribbon], end == End::Start))
                    .collect();
                let (manual, own) = motors.get(junction).copied().unwrap_or_default();
                let seconds = if own > 0.0 {
                    own
                } else {
                    let ribbon = ribbons.get(&toe.0);
                    let rules = ribbon.and_then(|ribbon| self.rules_of(ribbon, &mut read));
                    rules.map_or(0.0, |rules| {
                        if manual {
                            rules.manual_seconds
                        } else {
                            rules.automatic_seconds
                        }
                    })
                };
                let turnout = ways.len() == 2
                    && network
                        .as_ref()
                        .and_then(|network| network.junctions.get(junction))
                        .is_some_and(|found| found.kind == "cTurnoutPattern");
                let thrown = network.as_ref().and_then(|network| {
                    let found = network.junctions.get(junction)?;
                    Some((Throw::of(&found.kind)?, &found.entities))
                });
                if let Some((throw, entities)) = thrown {
                    let points = Points { toe, seconds };
                    levers.extend(entities.iter().map(|e| (e.id, (points, throw))));
                }
                (ways.len() > 1)
                    .then_some((Switch { exits, turnout }, (Points { toe, seconds }, ways)))
            })
            .unzip();
        // The four arms of a diamond crossing all end at its middle.
        let crossings: Vec<world::Crossing> = network
            .as_ref()
            .map(|network| {
                network
                    .nodes
                    .iter()
                    .filter(|node| {
                        node.junction
                            .and_then(|(index, _)| network.junctions.get(index))
                            .is_some_and(|found| found.kind == "cCrossingPattern")
                    })
                    .filter_map(|node| {
                        let arms: Vec<_> = node
                            .connections
                            .iter()
                            .filter_map(|c| Some((*numbers.get(&c.ribbon)?, c.end == End::Start)))
                            .collect();
                        Some(world::Crossing {
                            arms: arms.try_into().ok()?,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        // Its exits are the connections after the one that comes in: straight on, left and right.
        let three_ways: Vec<world::ThreeWay> = network
            .as_ref()
            .map(|network| {
                network
                    .nodes
                    .iter()
                    .filter(|node| {
                        node.junction
                            .and_then(|(index, _)| network.junctions.get(index))
                            .is_some_and(|found| found.kind == "c3WayPattern")
                    })
                    .filter_map(|node| {
                        let arm = |at: usize| {
                            let c = node.connections.get(at)?;
                            Some((*numbers.get(&c.ribbon)?, c.end == End::Start))
                        };
                        Some(world::ThreeWay {
                            arms: [arm(2)?, arm(3)?, arm(1)?],
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        // Each of its four outer nodes has an outer ribbon, an inner one to the middle node and a
        // through one to a neighbour.
        let double_slips: Vec<world::DoubleSlip> = network
            .as_ref()
            .map(|network| {
                let mut found: HashMap<usize, [Option<&world::Node>; 5]> = HashMap::new();
                for node in &network.nodes {
                    let Some((index, at)) = node.junction else {
                        continue;
                    };
                    let is_slip = network
                        .junctions
                        .get(index)
                        .is_some_and(|found| found.kind == "cDoubleSlipPattern");
                    if let (true, Ok(at)) = (is_slip, usize::try_from(at))
                        && at < 5
                    {
                        found.entry(index).or_default()[at] = Some(node);
                    }
                }
                found
                    .into_values()
                    .filter_map(|nodes| {
                        let arm = |node: usize, at: usize| {
                            let c = nodes[node]?.connections.get(at)?;
                            Some((*numbers.get(&c.ribbon)?, c.end == End::Start))
                        };
                        Some(world::DoubleSlip {
                            ribbons: [
                                arm(0, 0)?,
                                arm(0, 1)?,
                                arm(1, 0)?,
                                arm(1, 1)?,
                                arm(2, 0)?,
                                arm(2, 1)?,
                                arm(3, 0)?,
                                arm(3, 1)?,
                                arm(0, 2)?,
                                arm(3, 2)?,
                            ],
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        // Node 0 and node 1 are the switches, node 2 the middle. Node 0 and node 1 each have an outer
        // ribbon, an inner one to the middle and (node 0 only here) a through one; the middle node's
        // other two connections leave without a switch.
        let single_slips: Vec<world::SingleSlip> = network
            .as_ref()
            .map(|network| {
                let mut found: HashMap<usize, [Option<&world::Node>; 3]> = HashMap::new();
                for node in &network.nodes {
                    let Some((index, at)) = node.junction else {
                        continue;
                    };
                    let is_slip = network
                        .junctions
                        .get(index)
                        .is_some_and(|found| found.kind == "cSingleSlipPattern");
                    if let (true, Ok(at)) = (is_slip, usize::try_from(at))
                        && at < 3
                    {
                        found.entry(index).or_default()[at] = Some(node);
                    }
                }
                found
                    .into_values()
                    .filter_map(|nodes| {
                        let arm = |node: usize, at: usize| {
                            let c = nodes[node]?.connections.get(at)?;
                            Some((*numbers.get(&c.ribbon)?, c.end == End::Start))
                        };
                        Some(world::SingleSlip {
                            ribbons: [
                                arm(0, 0)?,
                                arm(0, 1)?,
                                arm(2, 2)?,
                                arm(2, 3)?,
                                arm(1, 1)?,
                                arm(1, 0)?,
                                arm(0, 2)?,
                            ],
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let halves = ids.iter().copied().zip(lines.iter().map(|l| l.half));
        let halves = halves.collect();
        let overlaps = ids
            .into_iter()
            .zip(world::overlaps(
                &lines,
                &switches,
                &crossings,
                &three_ways,
                &double_slips,
                &single_slips,
            ))
            .filter(|(_, overlap)| !overlap.ranges.is_empty())
            .collect();
        Junctions {
            overlaps,
            halves,
            switches: found,
            levers,
        }
    }

    /// The first track rules a ribbon names. `read` has those already read.
    fn rules_of(
        &self,
        ribbon: &Ribbon,
        read: &mut HashMap<BlueprintId, Option<TrackRules>>,
    ) -> Option<TrackRules> {
        let id = ribbon.properties.iter().find_map(|p| match &p.kind {
            PropertyKind::TrackRule(id) => id.as_ref(),
            _ => None,
        })?;
        *read.entry(id.clone()).or_insert_with(|| {
            let library = self.loader.library();
            let bytes = library.read_blueprint(&id.provider, &id.product, &id.path)?;
            TrackRules::read(&bytes.ok()?).ok()
        })
    }

    /// Signals, signs, junction parts and so on are in the track network.
    pub(super) fn read_trackside(&self) -> Trackside {
        let network = self.route.track();
        let network = network
            .inspect_err(|error| eprintln!("{error}"))
            .unwrap_or_default();
        let properties: Properties = network
            .ribbons
            .into_iter()
            .map(|ribbon| (ribbon.id, ribbon.properties))
            .collect();
        let rules = read_rules(&properties, self.loader.library());
        let mut texts = sign_texts(&properties, &rules);
        texts.extend(milepost_texts(&properties));
        let items = properties
            .into_values()
            .flatten()
            .filter_map(|property| match property.kind {
                PropertyKind::Item { entity, .. } => Some(*entity),
                _ => None,
            });
        let junctions = network.junctions.into_iter().flat_map(|j| j.entities);
        let tiles = by_tile(without_copies(items.chain(junctions)));
        Trackside { tiles, texts }
    }

    pub(super) fn terrain(&self, tile: Tile) -> Option<Arc<Terrain>> {
        cached(&self.terrain, tile, |tile| self.route.terrain(tile))
    }

    pub(super) fn forget(&self, keep: impl Fn(Tile) -> bool) {
        lock(&self.terrain).retain(|&tile, _| keep(tile));
        lock(&self.mixes).retain(|&tile, _| keep(tile));
        self.forget_flora(&keep);
        lock(&self.holes).retain(|&tile, _| keep(tile));
        self.loader.forget_unused();
    }
}

/// Those of the route's `global` objects that are not in the file of their tile as well. An id
/// alone does not tell: routes have different buildings that share one, and the game makes both.
fn not_among<'a>(placed: &[Entity], global: &'a [Entity]) -> impl Iterator<Item = &'a Entity> {
    global.iter().filter(|one| {
        one.id.is_null()
            || placed
                .iter()
                .all(|other| other.id != one.id || other.placement != one.placement)
    })
}

/// The objects by the tile they stand on, without those that stand nowhere.
fn by_tile(entities: impl IntoIterator<Item = Entity>) -> HashMap<Tile, Vec<Entity>> {
    let mut tiles = HashMap::<_, Vec<_>>::new();
    for entity in entities {
        if let Some(placement) = entity.placement {
            let tile = placement.position.tile;
            tiles.entry(tile).or_default().push(entity);
        }
    }
    tiles
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    // Nothing is left half done in what these protect.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Two threads may load the same tile at once, which is wasteful but does no harm.
pub(super) fn cached<T>(
    cache: &Cache<T>,
    tile: Tile,
    load: impl FnOnce(Tile) -> std::result::Result<Option<T>, Error>,
) -> Option<Arc<T>> {
    if let Some(known) = lock(cache).get(&tile) {
        return known.clone();
    }
    let loaded = load(tile)
        .inspect_err(|error| eprintln!("{error}"))
        .ok()
        .flatten()
        .map(Arc::new);
    lock(cache).insert(tile, loaded.clone());
    loaded
}

/// The route's terrain blueprint, or the game's plain one if the route's is not installed.
pub(super) fn ground_style(library: &Library, id: Option<&BlueprintId>) -> Result<GroundStyle> {
    let own = id.and_then(|id| {
        let found = library.read_blueprint(&id.provider, &id.product, &id.path);
        if found.is_none() {
            eprintln!("not installed: {}/{}/{}", id.provider, id.product, id.path);
        }
        found
    });
    let default = || {
        library.read_blueprint(
            "Kuju",
            "RailSimulatorCore",
            r"Environment\Terrain\Default.xml",
        )
    };
    match own.or_else(default) {
        Some(bytes) => Ok(
            GroundStyle::read(&bytes?).map_err(|error| format!("terrain blueprint: {error}"))?
        ),
        None => Ok(GroundStyle::default()),
    }
}

/// The palette's pictures in `season`: 0 spring, 1 summer, 2 autumn, 3 winter.
pub(super) fn ground_pictures(
    library: &Library,
    style: &GroundStyle,
    season: i32,
) -> Vec<GroundPictures> {
    let load = |name: &str| {
        read_texture(library, name)
            .inspect_err(|error| eprintln!("texture {name}: {error}"))
            .ok()
    };
    style
        .textures
        .iter()
        .map(|texture| {
            let name = texture.name_in(season);
            if texture.wang {
                ('A'..='H')
                    .map(|letter| load(&format!("{name}_{letter}")))
                    .collect()
            } else {
                vec![load(name)]
            }
        })
        .collect()
}

pub(super) fn read_texture(library: &Library, name: &str) -> Result<Texture> {
    let path = library.find_texture("", name).ok_or("not found")?;
    Ok(assets::read_texture(&assets::read_file(path)?)?)
}

pub(super) fn tile_at(position: DVec3) -> Tile {
    [position.x, position.z].map(|metres| (metres / f64::from(TILE_SIZE)).floor() as i32)
}

pub(super) fn is_within(tile: Tile, here: Tile, tiles: f64) -> bool {
    distance_squared(tile, here) as f64 <= tiles * tiles
}

pub(super) fn distance_squared(a: Tile, b: Tile) -> i64 {
    let axis = |i: usize| i64::from(a[i] - b[i]).pow(2);
    axis(0) + axis(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use world::{Placement, Position};

    fn object(id: u64, tile: Option<Tile>) -> Entity {
        Entity {
            id: Guid([id, 0]),
            name: String::new(),
            blueprint: None,
            reskin: None,
            placement: tile.map(|tile| Placement {
                position: Position {
                    tile,
                    offset: [1.0, 2.0],
                },
                height: 0.0,
                axes: [[0.0; 3]; 3],
                scale: [1.0; 3],
            }),
            child_matrices: Vec::new(),
            saved_light: None,
            planting: None,
            volume: None,
            darkness: None,
            tunnel: None,
            palettes: None,
            water: None,
        }
    }

    #[test]
    fn global_objects_join_the_tile_they_stand_on_once() {
        let here = Some([-28, 75]);
        let global = by_tile([
            object(1, here),
            object(2, here),
            object(0, here),
            object(3, Some([9, 47])),
            object(4, None),
        ]);
        assert_eq!(global.len(), 2);
        let placed = [object(2, here), object(0, here)];
        let ids: Vec<_> = not_among(&placed, &global[&[-28, 75]])
            .map(|one| one.id.0[0])
            .collect();
        // Null ids are all different objects.
        assert_eq!(ids, [1, 0]);

        // The same id somewhere else on the tile is another object.
        let mut elsewhere = object(2, here);
        if let Some(placement) = &mut elsewhere.placement {
            placement.position.offset = [100.0, 2.0];
        }
        let ids: Vec<_> = not_among(&[elsewhere], &global[&[-28, 75]])
            .map(|one| one.id.0[0])
            .collect();
        assert_eq!(ids, [1, 2, 0]);
    }
}
