//! Questions about objects of a mesh, and changes of them, that nothing in the game needs, but plugins may.

use std::collections::{BTreeMap, HashSet};

use f4_core::{maths::Transform, name::Name};
use f4_formats::{
    body::SegmentBones,
    nif::{
        Block, Link, Nif,
        material::Shader,
        object::Placed,
        shape::{SegmentedTriShape, VertexLayout, VertexPart},
    },
};
use glam::Vec3;

/// Bits of [`Placed::flags`].
mod flag {
    pub const HIDDEN: u32 = 1;
    /// Its place, its looks and its bound are brought up to date. The next one is not there if it never moves.
    pub const UPDATES: u32 = 0b1110;
    pub const IS_RIGID: u32 = 1 << 4;
    pub const ALWAYS_DRAWN: u32 = 1 << 11 | 1 << 13;
    pub const NO_ANIMATION_SYNC_Y: u32 = 1 << 17;
}

/// An object and everything below it, from top to bottom.
pub fn below(mesh: &Nif, root: usize) -> Vec<usize> {
    let (mut all, mut seen, mut left) = (Vec::new(), HashSet::new(), vec![root]);
    while let Some(number) = left.pop() {
        let Some(block) = mesh.blocks.get(number).filter(|block| block.placed().is_some()) else { continue };
        // A file with a circle of nodes must not stop the program.
        if !seen.insert(number) {
            continue;
        }
        all.push(number);
        left.extend(block.node().iter().flat_map(|node| node.children.iter().rev()).filter_map(|child| child.0));
    }
    all
}

/// The first object with a name from a root down.
pub fn find(mesh: &Nif, root: usize, name: Name) -> Option<usize> {
    below(mesh, root).into_iter().find(|&number| has_name(mesh, number, name))
}

fn has_name(mesh: &Nif, number: usize, name: Name) -> bool {
    mesh.blocks[number].placed().is_some_and(|placed| placed.object.name == name)
}

fn change_all(mesh: &mut Nif, root: usize, change: impl Fn(&mut Placed)) {
    for number in below(mesh, root) {
        mesh.blocks[number].placed_mut().into_iter().for_each(&change);
    }
}

/// Whether the sideways movement of an animation leaves an object out.
pub fn has_no_animation_sync_y(object: &Placed) -> bool {
    object.flags & flag::NO_ANIMATION_SYNC_Y != 0
}

/// Lets an object and everything below it be drawn wherever the camera looks.
pub fn draw_always(mesh: &mut Nif, root: usize) {
    change_all(mesh, root, |object| object.flags |= flag::ALWAYS_DRAWN);
}

/// Lets an object and everything below it take part in all updates, as if it could move.
pub fn update_always(mesh: &mut Nif, root: usize) {
    change_all(mesh, root, |object| object.flags = object.flags & !flag::IS_RIGID | flag::UPDATES);
}

/// Whether two objects are of the same class and have the same below them, whatever that is called.
pub fn has_same_structure(one: (&Nif, Link), other: (&Nif, Link)) -> bool {
    let (mut seen, mut left) = (HashSet::new(), vec![(one.1, other.1)]);
    while let Some(pair) = left.pop() {
        // A file with a circle of nodes must not stop the program.
        if !seen.insert(pair) {
            continue;
        }
        let (a, b) = match (one.0.get(pair.0), other.0.get(pair.1)) {
            (None, None) => continue,
            (Some(a), Some(b)) if a.kind() == b.kind() => (a, b),
            _ => return false,
        };
        if let (Some(a), Some(b)) = (a.node(), b.node()) {
            if a.children.len() != b.children.len() {
                return false;
            }
            left.extend(a.children.iter().copied().zip(b.children.iter().copied()));
        }
    }
    true
}

/// Takes the shape out that the shapes below a node were joined into, and shows these again.
pub fn undo_combination(mesh: &mut Nif, node: usize) {
    let Some(name) = mesh.blocks.get(node).and_then(Block::node).map(|node| node.placed.object.name) else { return };
    let joined = find(mesh, node, Name::new(&format!("{name}Combined")));
    // It is always right below the node, and stays otherwise.
    if let Some(children) = mesh.blocks[node].node_mut().map(|node| &mut node.children)
        && let Some(place) = children.iter().position(|child| child.0.is_some() && child.0 == joined)
    {
        children[place] = Link(None);
        children.pop_if(|last| last.0.is_none());
    }
    for number in below(mesh, node) {
        if let Some(shape) = mesh.blocks[number].shape_mut() {
            shape.geometry.placed.flags &= !flag::HIDDEN;
        }
    }
}

/// From which alpha on editors show an object: that of the first shape that has one of its own for them.
pub fn editor_alpha_threshold(mesh: &Nif, root: usize) -> Option<u8> {
    const FOR_EDITORS: u16 = 1 << 15;
    below(mesh, root).into_iter().filter_map(|number| mesh.blocks[number].shape()).find_map(|shape| {
        match mesh.get(shape.geometry.alpha)? {
            Block::NiAlphaProperty(alpha) if alpha.flags & FOR_EDITORS != 0 => Some(alpha.threshold),
            _ => None,
        }
    })
}

/// The shapes that a [file with bones](SegmentBones::read) speaks of, each with the bones of its segments.
pub fn segment_bones<'a>(
    mesh: &'a Nif,
    root: usize,
    bones: &'a BTreeMap<Box<str>, SegmentBones>,
) -> Vec<(usize, &'a SegmentedTriShape, &'a SegmentBones)> {
    bones
        .iter()
        .filter_map(|(name, bones)| {
            let number = find(mesh, root, Name::new(name))?;
            match &mesh.blocks[number] {
                Block::BSSubIndexTriShape(shape) => Some((number, &**shape, bones)),
                _ => None,
            }
        })
        .collect()
}

/// Takes the shapes right below a node off their bones, so that they are where the node is.
pub fn take_off_bones(mesh: &mut Nif, node: usize) {
    /// Bit of the flags of a shader.
    const HAS_BONES: u64 = 1 << 1;
    /// Bit of a layout of vertices.
    const BONES: u64 = 1 << (44 + VertexPart::Bones as u32);
    let children: Vec<_> = mesh.blocks.get(node).and_then(Block::node).map_or(Vec::new(), |node| node.children.clone());
    for child in children.into_iter().filter_map(|child| child.0) {
        let Some(shape) = mesh.blocks.get_mut(child).and_then(Block::shape_mut) else { continue };
        let geometry = &mut shape.geometry;
        geometry.placed.transform.translation = Vec3::ZERO;
        if geometry.skin.0.is_none() {
            continue;
        }
        geometry.skin = Link(None);
        geometry.layout = VertexLayout { bits: geometry.layout.bits & !BONES };
        let shader = geometry.shader.0;
        if let Some(shader) = shader.and_then(|shader| mesh.blocks.get_mut(shader)).and_then(shader_mut) {
            shader.flags &= !HAS_BONES;
        }
    }
}

fn shader_mut(block: &mut Block) -> Option<&mut Shader> {
    Some(match block {
        Block::BSLightingShaderProperty(shader) => &mut shader.surface.shader,
        Block::BSEffectShaderProperty(shader) => &mut shader.shader,
        Block::BSSkyShaderProperty(shader) => &mut shader.shader,
        Block::BSWaterShaderProperty(shader) => &mut shader.shader,
        _ => return None,
    })
}

/// Where points of something are when it is at a place.
pub fn points_at(place: &Transform, points: &[Vec3]) -> Vec<Vec3> {
    points.iter().map(|&point| place.point(point)).collect()
}

/// Where the surface faces in points of something when it is at a place. That does not depend on its size.
pub fn normals_at(place: &Transform, normals: &[Vec3]) -> Vec<Vec3> {
    normals.iter().map(|&normal| place.rotation * normal).collect()
}

/// Takes an object out of what a file begins with. The others keep their order.
pub fn remove_root(mesh: &mut Nif, block: usize) {
    if let Some(place) = mesh.roots.iter().position(|root| root.0 == Some(block)) {
        mesh.roots.remove(place);
    }
}

#[cfg(test)]
mod tests {
    use f4_core::maths::Sphere;
    use f4_formats::nif::{
        object::{Node, Object},
        shape::{Geometry, Segments, TriShape},
    };

    use super::*;

    const BONES: u64 = 1 << 50;

    fn placed(name: &str) -> Placed {
        let object = Object { name: Name::new(name), extra_data: Vec::new(), controller: Link(None) };
        let transform = Transform { translation: Vec3::X, ..Transform::IDENTITY };
        Placed { object, flags: 0, transform, collision: Link(None) }
    }

    /// A node with a shape that has segments and bones, and one that has neither.
    fn mesh() -> Nif {
        let shape = |name, skin| {
            let layout = VertexLayout { bits: BONES | 1 << 44 };
            let (none, bound) = (Link(None), Sphere::default());
            let geometry = Geometry { placed: placed(name), bound, skin, shader: none, alpha: none, layout };
            TriShape { geometry, vertex_count: 0, vertices: Vec::new(), triangles: Vec::new() }
        };
        let (segments, tops, uses) = (Vec::new(), Vec::new(), Vec::new());
        let segments = Segments { triangles: 0, segments, tops, uses, file: Box::default() };
        let segmented = SegmentedTriShape { shape: shape("Body:0", Link(Some(9))), segments };
        let blocks = vec![
            Block::NiNode(Box::new(Node { placed: placed("Root"), children: vec![Link(Some(1)), Link(Some(2))] })),
            Block::BSSubIndexTriShape(Box::new(segmented)),
            Block::BSTriShape(Box::new(shape("Hat:0", Link(None)))),
        ];
        Nif { blocks, roots: vec![Link(Some(0))] }
    }

    #[test]
    fn shapes_come_off_their_bones() {
        let mut mesh = mesh();
        take_off_bones(&mut mesh, 0);
        let geometry = |number: usize| &mesh.blocks[number].shape().unwrap().geometry;
        assert_eq!((geometry(1).skin, geometry(1).layout.bits), (Link(None), 1 << 44));
        // What has no bones only moves.
        assert_eq!(geometry(2).layout.bits, BONES | 1 << 44);
        assert!([1, 2].iter().all(|&number| geometry(number).placed.transform.translation == Vec3::ZERO));
        assert_eq!(mesh.blocks[0].placed().unwrap().transform.translation, Vec3::X);
    }

    #[test]
    fn bones_are_for_shapes_with_segments() {
        let bones = || SegmentBones { base: Name::new("Head"), others: BTreeMap::new() };
        let bones = ["body:0", "Hat:0", "Nobody"].map(|name| (name.into(), bones()));
        let (mesh, bones) = (mesh(), BTreeMap::from(bones));
        let found: Vec<_> = segment_bones(&mesh, 0, &bones).iter().map(|(number, ..)| *number).collect();
        assert_eq!(found, [1]);
    }

    #[test]
    fn nodes_in_circles_end() {
        let mut mesh = mesh();
        mesh.blocks[0].node_mut().unwrap().children.push(Link(Some(0)));
        assert_eq!(below(&mesh, 0), [0, 1, 2]);
        assert_eq!(find(&mesh, 0, Name::new("HAT:0")), Some(2));
        let root = (&mesh, Link(Some(0)));
        assert!(has_same_structure(root, root) && !has_same_structure(root, (&mesh, Link(Some(1)))));
    }
}
