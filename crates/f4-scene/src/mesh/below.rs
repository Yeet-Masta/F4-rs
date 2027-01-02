//! Questions about all that is below a part of a mesh, also what is hidden.

use f4_core::maths::Sphere;
use f4_formats::nif::{
    Block, Link, Nif,
    material::Shader,
    object::{AlignedBox, Node, OrientedBox},
    shape::TriShape,
};
use glam::{Mat3, Vec3, Vec3Swizzles as _};

/// Where to go on with looking at nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// With the children, and then with what is beside the node.
    Children,
    /// With what is beside the node.
    Beside,
    /// Nowhere.
    Nothing,
}

/// Shows all nodes from one on, each before its children. `see` gets the number of the block too.
pub fn visit_nodes<'a>(mesh: &'a Nif, root: Link, see: &mut impl FnMut(usize, &'a Node) -> Next) {
    let mut seen = vec![false; mesh.blocks.len()];
    let mut left = vec![root];
    while let Some(link) = left.pop() {
        let Some((number, node)) = link.0.and_then(|number| Some((number, mesh.get(link)?.node()?))) else { continue };
        // A broken file could have nodes in a circle.
        if std::mem::replace(&mut seen[number], true) {
            continue;
        }
        match see(number, node) {
            Next::Children => left.extend(node.children.iter().rev()),
            Next::Beside => {}
            Next::Nothing => return,
        }
    }
}

/// How a bone is turned that is stretched along its second and its third axis, as if it were not stretched before.
///
/// The original also takes a stretch along the first axis, but never uses it.
pub fn stretched(rotation: &Mat3, along: [f32; 2]) -> Mat3 {
    let Mat3 { x_axis, y_axis, z_axis } = *rotation;
    Mat3::from_cols(
        x_axis.normalize_or_zero(),
        y_axis.normalize_or_zero() * along[0],
        z_axis.normalize_or_zero() * along[1],
    )
}

/// The first node that collides with something, by the number of its block. Shapes do not count.
pub fn first_with_collision(mesh: &Nif, root: Link) -> Option<usize> {
    let mut found = None;
    visit_nodes(mesh, root, &mut |number, node| {
        if node.placed.collision.0.is_none() {
            return Next::Children;
        }
        found = Some(number);
        Next::Nothing
    });
    found
}

/// The shapes from a block on, in the order of the file.
fn shapes_below(mesh: &Nif, root: Link) -> Vec<&TriShape> {
    let mut seen = vec![false; mesh.blocks.len()];
    let mut left = vec![root];
    let mut shapes = Vec::new();
    while let Some(link) = left.pop() {
        let (Some(number), Some(block)) = (link.0, mesh.get(link)) else { continue };
        if std::mem::replace(&mut seen[number], true) {
            continue;
        }
        shapes.extend(block.shape());
        left.extend(block.node().iter().flat_map(|node| node.children.iter().rev()));
    }
    shapes
}

/// The alpha below which the editor leaves out pixels: that of the first shape that has one for it.
pub fn editor_threshold(mesh: &Nif, root: Link) -> Option<u8> {
    const FOR_EDITOR: u16 = 1 << 15;
    shapes_below(mesh, root).into_iter().find_map(|shape| match mesh.get(shape.geometry.alpha) {
        Some(Block::NiAlphaProperty(alpha)) => (alpha.flags & FOR_EDITOR != 0).then_some(alpha.threshold),
        _ => None,
    })
}

/// Whether the shader of a shape says that it throws a shadow. Decals do not count.
pub fn throws_shadow(mesh: &Nif, root: Link) -> bool {
    const THROWS_SHADOW: u64 = 1 << 9;
    const IS_DECAL: u64 = 1 << 26 | 1 << 27;
    shapes_below(mesh, root)
        .into_iter()
        .filter_map(|shape| shader(mesh, shape))
        .any(|shader| shader.flags & IS_DECAL == 0 && shader.flags & THROWS_SHADOW != 0)
}

fn shader<'a>(mesh: &'a Nif, shape: &TriShape) -> Option<&'a Shader> {
    match mesh.get(shape.geometry.shader)? {
        Block::BSLightingShaderProperty(lighting) => Some(&lighting.surface.shader),
        Block::BSEffectShaderProperty(effect) => Some(&effect.shader),
        _ => None,
    }
}

/// A box that says for what is in it whether one can see it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    /// Its middle.
    pub center: Vec3,
    /// Half its size.
    pub half_size: Vec3,
    /// How it is turned. Each column is one of its axes.
    pub rotation: Mat3,
}

impl From<&AlignedBox> for Room {
    fn from(&AlignedBox { center, half_size }: &AlignedBox) -> Self {
        Self { center, half_size, rotation: Mat3::IDENTITY }
    }
}

impl From<&OrientedBox> for Room {
    fn from(&OrientedBox { center, half_size, rotation }: &OrientedBox) -> Self {
        Self { center, half_size, rotation }
    }
}

impl Room {
    /// Whether a whole sphere is in it.
    fn contains(&self, sphere: Sphere) -> bool {
        let along = |axis: Vec3| (sphere.center.dot(axis) - self.center.dot(axis)).abs();
        let Mat3 { x_axis, y_axis, z_axis } = self.rotation;
        let distance = Vec3::new(along(x_axis), along(y_axis), along(z_axis));
        distance.cmple(self.half_size - sphere.radius).all()
    }

    /// How far its corners are from its middle.
    fn reach(&self) -> f32 {
        self.half_size.xzy().length()
    }

    /// Of some rooms that a whole sphere is in, the one whose corners are nearest to its middle, by its place. Of two
    /// that are alike, it is the first.
    pub fn smallest_around(rooms: impl IntoIterator<Item = Self>, sphere: Sphere) -> Option<usize> {
        let around = rooms.into_iter().enumerate().filter(|(_, room)| room.contains(sphere));
        around.min_by(|(_, one), (_, other)| one.reach().total_cmp(&other.reach())).map(|(place, _)| place)
    }
}
