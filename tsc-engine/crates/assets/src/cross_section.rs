use serz::Element;

use crate::Error;
use crate::tree::{Ids, count, field, float, floats, list, string, text, value, values};

/// The part of a cross-section that has one texture, at one level of detail.
///
/// Swept along a line, with X to the right of the direction of travel and Y up, in metres.
#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    /// Outlines with the same name are levels of detail of each other.
    pub name: String,
    /// As written in the file, such as `LoftTexDiff.fx`.
    pub shader: String,
    /// Names for [`Library::find_texture`](crate::Library::find_texture).
    pub textures: Vec<String>,
    /// Metres along the line in which the texture repeats. 0 if it does not.
    pub stride: f32,
    /// Distances from the camera between which the outline shows, in metres.
    pub visible: [f32; 2],
    pub segments: Vec<Segment>,
}

/// A strip between two points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub points: [[f32; 2]; 2],
    /// The front is on this side.
    pub normals: [[f32; 2]; 2],
    /// The texture coordinate across the line.
    pub u: [f32; 2],
}

/// Reads an `.XSec` file.
pub fn read_cross_sections(bytes: &[u8]) -> Result<Vec<Outline>, Error> {
    let document = serz::read(bytes)?.ok_or(Error::Empty)?;
    from_root(&document.root)
}

fn from_root(root: &Element) -> Result<Vec<Outline>, Error> {
    if &*root.name != "cHcCrossSections" {
        return Err(Error::WrongRoot(root.name.to_string()));
    }
    let ids = Ids::new(root);
    let sections = list(root, "CrossSection").ok_or(Error::Missing("CrossSection"))?;
    // One shipped file has no detail levels.
    let detail = |section| count(section, "LOD").unwrap_or(0);
    let name = |section| text(section, "Name").unwrap_or_default();
    let distance = |section| number(section, "VisibleDistance").unwrap_or(f32::INFINITY);
    ids.objects(sections)
        .map(|section| {
            // Each level starts where the one with more detail stops.
            let from = ids
                .objects(sections)
                .filter(|other| name(other) == name(section) && detail(other) < detail(section))
                .map(distance)
                .fold(0.0, f32::max);
            let textures = list(section, "Texture").into_iter().flat_map(values);
            let segments = list(section, "Segment").into_iter();
            Ok(Outline {
                name: name(section).to_owned(),
                shader: text(section, "Shader")
                    .ok_or(Error::Missing("Shader"))?
                    .to_owned(),
                textures: textures
                    .filter_map(string)
                    .map(str::to_owned)
                    // Only the number in brackets, so no name.
                    .take_while(|name| !name.ends_with(']'))
                    .collect(),
                stride: number(section, "VStride").unwrap_or(0.0),
                visible: [from, distance(section)],
                segments: segments
                    .flat_map(|list| ids.objects(list))
                    .map(read_segment)
                    .collect::<Result<_, _>>()?,
            })
        })
        .collect()
}

fn read_segment(segment: &Element) -> Result<Segment, Error> {
    let vector = |name: &'static str| {
        let [x, y, _, _] = field(segment, name)
            .and_then(floats::<4>)
            .ok_or(Error::Missing(name))?;
        Ok::<_, Error>([x, y])
    };
    let u = |name: &'static str| number(segment, name).ok_or(Error::Missing(name));
    Ok(Segment {
        points: [vector("Point0")?, vector("Point1")?],
        normals: [vector("Normal0")?, vector("Normal1")?],
        u: [u("U0")?, u("U1")?],
    })
}

fn number(element: &Element, name: &str) -> Option<f32> {
    value(element, name).and_then(float)
}

#[cfg(test)]
mod tests {
    use serz::Node;

    use super::*;
    use crate::testing::{element, float, number, text};

    fn section(name: &str, detail: i32, distance: f32) -> Node {
        let vector = |name, x, y| {
            let numbers = [x, y, 0.0, 0.0].map(|v| float("e", v)).to_vec();
            let inner = element("cHcRVector4", vec![element("Element", numbers)]);
            element(name, vec![inner])
        };
        let segment = element(
            "cHcCrossSectionSegment",
            vec![
                vector("Point0", 1.0, 0.5),
                vector("Point1", -1.0, 0.5),
                vector("Normal0", 0.0, 1.0),
                vector("Normal1", 0.0, 1.0),
                float("U0", 0.25),
                float("U1", 0.75),
            ],
        );
        element(
            "cHcCrossSection",
            vec![
                text("Name", name),
                text("Shader", "LoftTexDiff.fx"),
                float("VStride", 2.0),
                number("LOD", detail),
                float("VisibleDistance", distance),
                element(
                    "Texture",
                    vec![text("e", r"textures\[08]rail"), text("e", "[00]")],
                ),
                element("Segment", vec![segment]),
            ],
        )
    }

    #[test]
    fn details_follow_each_other() {
        let sections = vec![
            section("Rails", 0, 200.0),
            section("Ballast", 1, 300.0),
            section("Ballast", 0, 100.0),
        ];
        let root = element("cHcCrossSections", vec![element("CrossSection", sections)]);
        let Node::Element(root) = root else { panic!() };
        let outlines = from_root(&root).unwrap();
        let visible: Vec<_> = outlines.iter().map(|outline| outline.visible).collect();
        assert_eq!(visible, [[0.0, 200.0], [100.0, 300.0], [0.0, 100.0]]);
        assert_eq!(outlines[0].textures, [r"textures\[08]rail"]);
        assert_eq!(outlines[0].stride, 2.0);
        assert_eq!(
            outlines[0].segments,
            [Segment {
                points: [[1.0, 0.5], [-1.0, 0.5]],
                normals: [[0.0, 1.0]; 2],
                u: [0.25, 0.75],
            }]
        );
    }
}
