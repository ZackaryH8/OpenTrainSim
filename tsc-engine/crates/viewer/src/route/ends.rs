//! Which ends of roads and lofts are open: nothing else goes on from there.

use super::*;
use world::{Network, Ribbon, point_at};

impl Source {
    /// Whether the start and the finish of each ribbon of a tile are at a node of their own.
    pub(super) fn open_ends(&self, layer: Layer, tile: Tile, network: &Network) -> Vec<[bool; 2]> {
        let own = lone_ends(network);
        let mut others: HashMap<Tile, HashMap<(Guid, End), bool>> = HashMap::new();
        let mut is_open = |ribbon: &Ribbon, end: End| {
            let key = (ribbon.id, end);
            if let Some(&open) = own.get(&key) {
                return open;
            }
            // The node is in the tile it stands in. Older routes have ends without any, which the
            // original does not count as open.
            let at = match end {
                End::Start => 0.0,
                End::Finish => ribbon.length,
            };
            let Some(point) = point_at(&ribbon.curves, &ribbon.heights, at) else {
                return false;
            };
            let there = tile_at(DVec3::from(point.position));
            if there == tile {
                return false;
            }
            let nodes = others.entry(there).or_insert_with(|| {
                let network = match layer {
                    Layer::Roads => self.route.roads(there),
                    _ => self.route.lofts(there),
                };
                network
                    .map(|network| lone_ends(&network))
                    .unwrap_or_default()
            });
            nodes.get(&key).copied().unwrap_or(false)
        };
        let ribbons = network.ribbons.iter();
        ribbons
            .map(|ribbon| [End::Start, End::Finish].map(|end| is_open(ribbon, end)))
            .collect()
    }
}

/// The ends that have a node, and whether they are alone at it.
fn lone_ends(network: &Network) -> HashMap<(Guid, End), bool> {
    let nodes = network.nodes.iter();
    nodes
        .flat_map(|node| {
            let alone = node.connections.len() == 1;
            let ends = node.connections.iter();
            ends.map(move |end| ((end.ribbon, end.end), alone))
        })
        .collect()
}
