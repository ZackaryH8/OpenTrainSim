//! Which textures the ground shows (spec: `tsc-spec/specs/terrain.md`).

use std::ops::Range;

use crate::view::{View, read};
use crate::{Error, Flora, GroundLayer, GroundMix, Terrain};

/// A terrain blueprint: the palette of ground textures, and the rules for ground that is not
/// painted.
#[derive(Debug, Clone, PartialEq)]
pub struct GroundStyle {
    /// The palette. The numbers in a [`GroundLayer`] count from 1.
    pub textures: Vec<GroundTexture>,
    /// Palette numbers for low, middle and high ground.
    by_height: [u16; 3],
    rock: u16,
    low_to_middle: Change,
    middle_to_high: Change,
    to_rock: Change,
    /// `DistantTerrainColour` and `WinterDistantTerrainColour`: what the ground fades to far
    /// away, red, green and blue.
    distant: [[f32; 3]; 2],
    /// `ProceduralFloraTextureID`: the pictures of what grows on the ground, relative to
    /// `Assets`.
    pub flora_texture: Option<String>,
}

/// The colours of the game's own default terrain blueprint.
const DEFAULT_DISTANT: [[f32; 3]; 2] = [
    [0.415_686, 0.364_706, 0.215_686],
    [0.701_961, 0.717_647, 0.705_882],
];

impl Default for GroundStyle {
    fn default() -> Self {
        Self {
            textures: Vec::new(),
            by_height: [0; 3],
            rock: 0,
            low_to_middle: Change::default(),
            middle_to_high: Change::default(),
            to_rock: Change::default(),
            distant: DEFAULT_DISTANT,
            flora_texture: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroundTexture {
    /// Relative to `Assets`, with `\` between folders and no ending.
    pub name: String,
    /// The names for spring, summer, autumn and winter. An empty one means `name`.
    pub seasons: [String; 4],
    /// The file name goes on with `_A` to `_H`: eight pictures that fit together at the edges.
    pub wang: bool,
    /// What grows on it, if anything does.
    pub flora: Option<Flora>,
}

impl GroundTexture {
    /// The name in `season`: 0 spring, 1 summer, 2 autumn, 3 winter.
    pub fn name_in(&self, season: i32) -> &str {
        usize::try_from(season)
            .ok()
            .and_then(|season| self.seasons.get(season))
            .filter(|name| !name.is_empty())
            .unwrap_or(&self.name)
    }
}

/// Where one texture takes over from another.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Change {
    at: f32,
    width: f32,
}

impl Change {
    /// 0 where both are equal, 64 where only the second is left.
    fn strength(self, value: f32) -> f32 {
        (value - self.at) * 64.0 / self.width.max(1e-4)
    }
}

impl GroundStyle {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let style = root
                .expect("cBlueprintLoader")?
                .object("Blueprint")?
                .expect("cTerrainTextureBluePrint")?;
            let number = |field| Ok::<_, Error>(style.i32(field)?.try_into().unwrap_or(0));
            let change = |at, width| {
                Ok::<_, Error>(Change {
                    at: style.f32(at)?,
                    width: style.f32(width)?,
                })
            };
            Ok(Self {
                textures: style
                    .objects("MixTex")
                    .map(read_texture)
                    .collect::<Result<_, _>>()?,
                by_height: [
                    number("LowGroundTextureIndex")?,
                    number("MidGroundTextureIndex")?,
                    number("HighGroundTextureIndex")?,
                ],
                rock: number("RockTextureIndex")?,
                low_to_middle: change("LowToMidHeightPoint", "LowToMidThreshold")?,
                middle_to_high: change("MidToHighHeightPoint", "MidToHighThreshold")?,
                to_rock: change("RockGradient", "RockThreshold")?,
                flora_texture: style
                    .find_text("ProceduralFloraTextureID")
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned),
                distant: [
                    colour(style, "DistantTerrainColour", DEFAULT_DISTANT[0]),
                    colour(style, "WinterDistantTerrainColour", DEFAULT_DISTANT[1]),
                ],
            })
        })
    }

    /// The colour the ground fades to far away: the winter one in winter (`season` 3).
    pub fn distant_colour(&self, season: i32) -> [f32; 3] {
        self.distant[usize::from(season == 3)]
    }

    /// The textures of ground that is not painted. `steepness` is the sum of the height
    /// differences to the four neighbours.
    fn automatic(&self, height: f32, steepness: f32) -> [GroundLayer; 4] {
        let [low, middle, high] = self.by_height;
        let above_high = height - self.middle_to_high.at;
        let above_middle = height - self.low_to_middle.at;
        let (pair, strength) = if above_high > 0.0 || above_middle > -above_high {
            ([middle, high], self.middle_to_high.strength(height))
        } else {
            ([low, middle], self.low_to_middle.strength(height))
        };
        let strength = strength.clamp(-63.0, 63.0);
        let [main, other] = if strength > 0.0 {
            [pair[1], pair[0]]
        } else {
            pair
        };
        let layer = |texture, strength: f32| GroundLayer {
            texture,
            strength: strength as i8,
        };
        let none = GroundLayer::default();
        let rock = self.to_rock.strength(steepness);
        let [second, third] = if rock >= 64.0 {
            return [layer(self.rock, 0.0), none, none, none];
        } else if rock > 0.0 {
            return [layer(self.rock, 0.0), layer(main, -rock), none, none];
        } else if rock > -64.0 {
            [layer(self.rock, rock), layer(other, -strength.abs())]
        } else if strength.abs() < 63.0 {
            [layer(other, -strength.abs()), none]
        } else {
            [none, none]
        };
        [layer(main, 0.0), second, third, none]
    }
}

/// A `cHcColour` field of the blueprint, or `default` if it has none.
fn colour(style: View, field: &str, default: [f32; 3]) -> [f32; 3] {
    let Some(colour) = style
        .find(field)
        .filter(|colour| colour.class() == "cHcColour")
    else {
        return default;
    };
    ["Red", "Green", "Blue"]
        .map(|channel| colour.find_f32(channel))
        .into_iter()
        .zip(default)
        .map(|(value, default)| value.unwrap_or(default))
        .collect::<Vec<_>>()
        .try_into()
        .unwrap_or(default)
}

fn read_texture(texture: View) -> Result<GroundTexture, Error> {
    Ok(GroundTexture {
        name: texture.text("BaseTextureName")?.to_owned(),
        seasons: [
            "BaseSpringTextureName",
            "BaseSummerTextureName",
            "BaseAutumnTextureName",
            "BaseWinterTextureName",
        ]
        .map(|field| texture.find_text(field).unwrap_or_default().to_owned()),
        wang: texture.find_text("Wang") == Some("eTrue"),
        flora: texture
            .find_f32("FloraDensity")
            .filter(|&density| density > 0.0)
            .and_then(|density| {
                let picture = u8::try_from(texture.find_i32("FloraIndex")?).ok()?;
                (picture < 16).then_some(Flora { picture, density })
            }),
    })
}

/// Puts painted textures over the automatic ones. What is not painted over stays.
fn paint(layers: &mut [GroundLayer; 4], painted: [GroundLayer; 3]) {
    let [a, b, c] = painted;
    let used = |layer: GroundLayer| layer.texture != 0;
    if !used(a) {
        return;
    }
    if !used(b) && used(layers[2]) {
        layers[3] = a;
    } else if !used(c) && used(layers[1]) {
        [layers[2], layers[3]] = [a, b];
    } else {
        [layers[1], layers[2], layers[3]] = painted;
    }
}

/// The heights of a tile with enough of the tiles around it to know the slope at its edges.
pub struct HeightGrid {
    heights: Vec<f32>,
}

impl HeightGrid {
    const SIZE: usize = Terrain::SIZE + 3;

    /// `terrain` gives the tile that many tiles to the east and north. Where there is none,
    /// the ground goes on level. `None` if the tile itself is missing.
    pub fn new<'a>(terrain: impl Fn([i32; 2]) -> Option<&'a Terrain>) -> Option<Self> {
        let around: Vec<_> = (-1..=1)
            .flat_map(|north| (-1..=1).map(move |east| [east, north]))
            .map(terrain)
            .collect();
        let own = around[4]?;
        let last = Terrain::SIZE as i32 - 1;
        let mut heights = Vec::with_capacity(Self::SIZE * Self::SIZE);
        for north in -1..=last + 2 {
            for east in -1..=last + 2 {
                let (tile_east, tile_north) =
                    (east.div_euclid(last + 1), north.div_euclid(last + 1));
                let height = |tile: &Terrain, east: i32, north: i32| {
                    tile.height(east as usize, north as usize)
                };
                heights.push(match around[(4 + tile_east + 3 * tile_north) as usize] {
                    Some(tile) => {
                        height(tile, east.rem_euclid(last + 1), north.rem_euclid(last + 1))
                    }
                    None => height(own, east.clamp(0, last), north.clamp(0, last)),
                });
            }
        }
        Some(Self { heights })
    }

    /// From -1 to [`Terrain::SIZE`] + 1, counted from the tile's south-west corner.
    pub fn height(&self, east: i32, north: i32) -> f32 {
        let index = |v: i32| usize::try_from(v + 1).expect("at least -1");
        self.heights[index(north) * Self::SIZE + index(east)]
    }

    /// How much higher it is one sample further east and north, from both sides.
    pub fn slope(&self, east: i32, north: i32) -> [f32; 2] {
        [
            (self.height(east + 1, north) - self.height(east - 1, north)) / 2.0,
            (self.height(east, north + 1) - self.height(east, north - 1)) / 2.0,
        ]
    }

    fn steepness(&self, east: i32, north: i32) -> f32 {
        let own = self.height(east, north);
        [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .map(|(x, y)| (self.height(east + x, north + y) - own).abs())
            .iter()
            .sum()
    }
}

/// A texture that shows in a cell, the square between four samples.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellLayer {
    /// Its number in the palette, counted from 1.
    pub texture: u16,
    /// At the corners: south-west, south-east, north-west, north-east.
    pub strengths: [i8; 4],
}

/// The textures of every cell of a tile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroundCells {
    pub layers: Vec<CellLayer>,
    /// Where each cell's layers are, row by row from the south-west.
    pub cells: Vec<Range<u32>>,
}

impl GroundCells {
    /// How little a texture shows at a corner that does not have it.
    const ABSENT: i8 = -64;

    /// `mix` gives what is painted on the tile that many tiles to the east and north, 0 or 1.
    pub fn new<'a>(
        style: &GroundStyle,
        heights: &HeightGrid,
        mix: impl Fn([usize; 2]) -> Option<&'a GroundMix>,
    ) -> Self {
        let size = Terrain::SIZE;
        let mixes = [[0, 0], [1, 0], [0, 1], [1, 1]].map(mix);
        let points: Vec<_> = (0..=size)
            .flat_map(|north| (0..=size).map(move |east| (east, north)))
            .map(|(east, north)| {
                let (x, y) = (east as i32, north as i32);
                let mut layers = style.automatic(heights.height(x, y), heights.steepness(x, y));
                if let Some(mix) = mixes[east / size + 2 * (north / size)] {
                    paint(&mut layers, mix.at(east % size, north % size));
                }
                layers
            })
            .collect();

        let mut all = Self {
            layers: Vec::new(),
            cells: Vec::with_capacity(size * size),
        };
        for south_west in
            (0..size).flat_map(|north| (0..size).map(move |east| north * (size + 1) + east))
        {
            let corners = [0, 1, size + 1, size + 2].map(|offset| points[south_west + offset]);
            let first = all.layers.len();
            for (corner, layers) in corners.iter().enumerate() {
                for layer in layers.iter().take_while(|layer| layer.texture != 0) {
                    let index = all.layers[first..]
                        .iter()
                        .position(|known| known.texture == layer.texture)
                        .map_or(all.layers.len(), |index| first + index);
                    if index == all.layers.len() {
                        all.layers.push(CellLayer {
                            texture: layer.texture,
                            strengths: [Self::ABSENT; 4],
                        });
                    }
                    all.layers[index].strengths[corner] = layer.strength;
                }
            }
            all.layers[first..].sort_unstable_by_key(|layer| layer.texture);
            all.cells.push(first as u32..all.layers.len() as u32);
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(texture: u16, strength: i8) -> GroundLayer {
        GroundLayer { texture, strength }
    }

    const NONE: GroundLayer = GroundLayer {
        texture: 0,
        strength: 0,
    };

    /// Low 1, middle 2, high 3, rock 4. Changes at 100 m, 200 m and a steepness of 10.
    fn style() -> GroundStyle {
        let change = |at, width| Change { at, width };
        GroundStyle {
            textures: vec![],
            by_height: [1, 2, 3],
            rock: 4,
            low_to_middle: change(100.0, 64.0),
            middle_to_high: change(200.0, 64.0),
            to_rock: change(10.0, 6.4),
            distant: [[0.1, 0.2, 0.3], [0.7, 0.8, 0.9]],
            flora_texture: None,
        }
    }

    #[test]
    fn the_distant_colour_follows_the_season() {
        let style = style();
        for season in [0, 1, 2] {
            assert_eq!(style.distant_colour(season), [0.1, 0.2, 0.3]);
        }
        assert_eq!(style.distant_colour(3), [0.7, 0.8, 0.9]);
        assert_eq!(GroundStyle::default().distant_colour(1), DEFAULT_DISTANT[0]);
    }

    #[test]
    fn textures_follow_the_season() {
        let xml = r#"<cBlueprintLoader xmlns:d="http://www.kuju.com/TnT/2003/Delta"><Blueprint>
            <cTerrainTextureBluePrint><MixTex><cMixTexDescriptor>
            <BaseTextureName>a\Grass</BaseTextureName>
            <BaseSpringTextureName></BaseSpringTextureName>
            <BaseAutumnTextureName>a\Grass_Au</BaseAutumnTextureName>
            <BaseWinterTextureName>a\Grass_Wi</BaseWinterTextureName>
            <Wang>eTrue</Wang>
            </cMixTexDescriptor></MixTex>
            <LowGroundTextureIndex d:type="sInt32">1</LowGroundTextureIndex>
            <MidGroundTextureIndex d:type="sInt32">1</MidGroundTextureIndex>
            <HighGroundTextureIndex d:type="sInt32">1</HighGroundTextureIndex>
            <RockTextureIndex d:type="sInt32">1</RockTextureIndex>
            <LowToMidHeightPoint d:type="sFloat32">0</LowToMidHeightPoint><LowToMidThreshold d:type="sFloat32">1</LowToMidThreshold>
            <MidToHighHeightPoint d:type="sFloat32">0</MidToHighHeightPoint><MidToHighThreshold d:type="sFloat32">1</MidToHighThreshold>
            <RockGradient d:type="sFloat32">0</RockGradient><RockThreshold d:type="sFloat32">1</RockThreshold>
            </cTerrainTextureBluePrint></Blueprint></cBlueprintLoader>"#;
        let style = GroundStyle::read(xml.as_bytes()).unwrap();
        let texture = &style.textures[0];
        assert!(texture.wang);
        assert_eq!(
            [0, 1, 2, 3].map(|season| texture.name_in(season)),
            [r"a\Grass", r"a\Grass", r"a\Grass_Au", r"a\Grass_Wi"]
        );
    }

    #[test]
    fn unpainted_ground_depends_on_height_and_slope() {
        let style = style();
        assert_eq!(style.automatic(0.0, 0.0), [layer(1, 0), NONE, NONE, NONE]);
        assert_eq!(
            style.automatic(90.0, 0.0)[..2],
            [layer(1, 0), layer(2, -10)]
        );
        assert_eq!(
            style.automatic(110.0, 0.0)[..2],
            [layer(2, 0), layer(1, -10)]
        );
        assert_eq!(
            style.automatic(190.0, 0.0)[..2],
            [layer(2, 0), layer(3, -10)]
        );
        assert_eq!(style.automatic(900.0, 0.0), [layer(3, 0), NONE, NONE, NONE]);
        assert_eq!(
            style.automatic(110.0, 9.0),
            [layer(2, 0), layer(4, -10), layer(1, -10), NONE]
        );
        assert_eq!(
            style.automatic(110.0, 11.0),
            [layer(4, 0), layer(2, -10), NONE, NONE]
        );
        assert_eq!(
            style.automatic(110.0, 90.0),
            [layer(4, 0), NONE, NONE, NONE]
        );
    }

    #[test]
    fn paint_replaces_what_it_must() {
        let painted = |before: [GroundLayer; 4], paint_with| {
            let mut layers = before;
            paint(&mut layers, paint_with);
            layers
        };
        let (base, rock, other) = (layer(1, 0), layer(4, -9), layer(2, -8));
        let [a, b, c] = [layer(7, 62), layer(8, 60), layer(9, 58)];
        let full = [base, rock, other, NONE];
        assert_eq!(painted(full, [NONE, b, c]), full);
        assert_eq!(painted(full, [a, NONE, NONE]), [base, rock, other, a]);
        assert_eq!(painted(full, [a, b, NONE]), [base, rock, a, b]);
        assert_eq!(painted(full, [a, b, c]), [base, a, b, c]);
        let two = [base, rock, NONE, NONE];
        assert_eq!(painted(two, [a, NONE, NONE]), [base, rock, a, NONE]);
        let one = [base, NONE, NONE, NONE];
        assert_eq!(painted(one, [a, NONE, NONE]), [base, a, NONE, NONE]);
    }

    fn terrain(height: impl Fn(usize, usize) -> f32) -> Terrain {
        Terrain::from_heights(height)
    }

    #[test]
    fn heights_continue_on_the_next_tile() {
        let own = terrain(|east, _| east as f32);
        let east = terrain(|_, north| 200.0 + north as f32);
        let grid = HeightGrid::new(|tile| match tile {
            [0, 0] => Some(&own),
            [1, 0] => Some(&east),
            _ => None,
        })
        .unwrap();
        assert_eq!(grid.height(127, 5), 127.0);
        assert_eq!(grid.height(128, 5), 205.0);
        assert_eq!(grid.height(129, 5), 205.0);
        assert_eq!(grid.height(-1, 5), 0.0);
        assert_eq!(grid.height(3, 128), 3.0);
        assert_eq!(grid.slope(5, 5), [1.0, 0.0]);
        assert!(HeightGrid::new(|_| None).is_none());
    }

    #[test]
    fn cells_collect_the_textures_of_their_corners() {
        // A step from texture 1 to texture 2 between the samples 0 and 1.
        let ground = terrain(|east, _| if east == 0 { 0.0 } else { 150.0 });
        let grid = HeightGrid::new(|tile| (tile == [0, 0]).then_some(&ground)).unwrap();
        let style = GroundStyle {
            to_rock: Change {
                at: 1e6,
                width: 1.0,
            },
            ..style()
        };
        let cells = GroundCells::new(&style, &grid, |_| None);
        assert_eq!(cells.cells.len(), 128 * 128);
        let first = cells.cells[0].clone();
        let layers = &cells.layers[first.start as usize..first.end as usize];
        assert_eq!(
            layers[..2],
            [
                CellLayer {
                    texture: 1,
                    strengths: [0, -50, 0, -50]
                },
                CellLayer {
                    texture: 2,
                    strengths: [-64, 0, -64, 0]
                },
            ]
        );
    }
}
