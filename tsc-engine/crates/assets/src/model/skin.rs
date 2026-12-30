//! Where skinned meshes stand in the rest pose.
//!
//! The vertices of a skinned mesh can be in other units than the model: centimetres in many of the
//! drivers. Its `cHcSGNodeBlendTransforms` node lists a transform for each bone, and each takes
//! the vertices to the model. At rest all bones of a mesh have the same matrix (all 613 skinned
//! models of a large install), so a mesh that nothing has posed can be taken whole with that one: for
//! its bounds, and for pointing at it.

use super::Transform;

type Matrix = [f32; 16];

const IDENTITY: Matrix = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// The rest matrices of the skinned meshes of one model.
pub(super) struct Skins {
    /// From each node of the file to the model.
    to_model: Vec<Matrix>,
    /// The ones that meshes need, which go after the nodes of the file.
    added: Vec<Matrix>,
}

impl Skins {
    /// The parents must not form a loop.
    pub fn new(transforms: &[Transform]) -> Self {
        let to_model = |transform: &Transform| {
            let mut matrix = transform.local;
            let mut parent = transform.parent;
            while let Some(index) = parent {
                matrix = product(&transforms[index].local, &matrix);
                parent = transforms[index].parent;
            }
            matrix
        };
        Self {
            to_model: transforms.iter().map(to_model).collect(),
            added: Vec::new(),
        }
    }

    /// The transform for a mesh that hangs on `bones`, or `None` if it needs none. It is a new one
    /// that no animation knows: a bone's own would carry the whole mesh along with the bone.
    pub fn at_rest(&mut self, bones: &[Option<usize>]) -> Option<usize> {
        let bone = bones.iter().find_map(|bone| self.to_model.get((*bone)?))?;
        if is_same(bone, &IDENTITY) {
            return None;
        }
        let known = self.added.iter().position(|added| is_same(added, bone));
        let at = known.unwrap_or_else(|| {
            self.added.push(*bone);
            self.added.len() - 1
        });
        Some(self.to_model.len() + at)
    }

    /// The transforms to put after those of the file.
    pub fn into_added(self) -> impl Iterator<Item = Transform> {
        self.added.into_iter().map(|local| Transform {
            name: "(skin at rest)".to_owned(),
            parent: None,
            local,
        })
    }
}

/// `inner` first, then `outer`; both stored as [`Transform::local`].
fn product(outer: &Matrix, inner: &Matrix) -> Matrix {
    std::array::from_fn(|i| {
        let (column, row) = (i / 4, i % 4);
        (0..4)
            .map(|k| outer[k * 4 + row] * inner[column * 4 + k])
            .sum()
    })
}

/// Whether two matrices are the same but for rounding.
fn is_same(a: &Matrix, b: &Matrix) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5)
}
