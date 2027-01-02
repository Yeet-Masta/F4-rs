//! What a mesh file shows.

pub mod below;
pub mod extra;

use std::mem::take;

use f4_core::maths::Transform;
use f4_formats::nif::{
    Block, Link, Nif,
    shape::{Skin, SkinBones, TriShape},
};
use f4_render::View;

use crate::facing::Facing;

/// Triangles of a mesh with their place in it.
#[derive(Clone, Debug)]
pub struct Part<'a> {
    /// Which block of the mesh it is.
    pub block: usize,
    /// The triangles.
    pub shape: &'a TriShape,
    /// Their place.
    pub place: Place,
    /// The places that bones give to what they move, instead of the one above. Empty if there are no bones.
    pub bones: Vec<Transform>,
}

/// Where something is in a mesh, if parts of it turn to the camera.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    /// What turns to the camera above it, each with its place in what is above that, from the root on.
    turning: Vec<(Transform, Facing)>,
    /// Its place in the last one of these, or else in the mesh.
    rest: Transform,
}

impl Place {
    /// Where it is when the mesh is at a place in the world.
    pub fn in_world(&self, mesh: &Transform, camera: &View) -> Transform {
        let turned = self.turning.iter().fold(*mesh, |above, &(place, facing)| {
            let place = above * place;
            Transform { rotation: facing.turn(&place, camera), ..place }
        });
        turned * self.rest
    }

    /// Whether it turns to the camera.
    pub fn turns(&self) -> bool {
        !self.turning.is_empty()
    }

    /// Where it is if nothing turns to the camera.
    pub fn in_mesh(&self) -> Transform {
        self.turning.iter().fold(Transform::IDENTITY, |above, &(place, _)| above * place) * self.rest
    }

    /// The place of something in this.
    fn of(&self, inner: Transform) -> Self {
        Self { rest: self.rest * inner, ..self.clone() }
    }
}

/// All that one can see of a mesh, without what only editors show.
pub fn parts(mesh: &Nif) -> Vec<Part<'_>> {
    let mut parts = Vec::new();
    let nodes = places(mesh, &Transform::IDENTITY);
    visit(mesh, &mut |number, place| {
        parts.extend(mesh.blocks[number].shape().map(|shape| Part {
            block: number,
            shape,
            place: place.clone(),
            bones: bones(mesh, shape, &nodes),
        }));
    });
    parts
}

/// The places of all blocks that are placed, even of those that are hidden, if the mesh is at this one.
pub(crate) fn places(mesh: &Nif, place: &Transform) -> Vec<Option<Transform>> {
    let mut places = vec![None; mesh.blocks.len()];
    let mut left: Vec<_> = mesh.roots.iter().map(|&root| (root, *place)).collect();
    while let Some((link, parent)) = left.pop() {
        let (Some(number), Some(block)) = (link.0, mesh.get(link)) else { continue };
        let Some(placed) = block.placed() else { continue };
        let place = parent * placed.transform;
        if places[number].replace(place).is_none() {
            left.extend(block.node().iter().flat_map(|node| &node.children).map(|&child| (child, place)));
        }
    }
    places
}

/// Where the bones have what they move of a shape. Those that are not in the mesh do not move it.
///
/// The original also has factors for the size of each bone, which no file uses.
fn bones(mesh: &Nif, shape: &TriShape, places: &[Option<Transform>]) -> Vec<Transform> {
    let Some((skin, fitted)) = skin(mesh, shape) else { return Vec::new() };
    let place = |bone: &Link| bone.0.and_then(|number| *places.get(number)?).unwrap_or_default();
    skin.bones.iter().zip(&fitted.bones).map(|(bone, fitted)| place(bone) * fitted.transform).collect()
}

/// Which bones move a shape, and how it was fitted to each. Nothing if it has no skin.
pub(crate) fn skin<'a>(mesh: &'a Nif, shape: &TriShape) -> Option<(&'a Skin, &'a SkinBones)> {
    let Some(Block::BSSkinInstance(skin)) = mesh.get(shape.geometry.skin) else { return None };
    let Some(Block::BSSkinBoneData(fitted)) = mesh.get(skin.data) else { return None };
    Some((skin, fitted))
}

/// How a shape of a mesh was fitted to its bones, if it has a skin.
pub fn fitted_bones<'a>(mesh: &'a Nif, shape: &TriShape) -> Option<&'a SkinBones> {
    skin(mesh, shape).map(|(_, fitted)| fitted)
}

/// Where light comes from in the mesh of a lamp.
pub fn lamp_place(mesh: &Nif) -> Place {
    /// The first of these that there is.
    const NAMES: [&str; 2] = ["AttachLightOverride", "AttachLight"];
    let mut found = [None, None];
    visit(mesh, &mut |number, place| {
        let Some(node) = mesh.blocks[number].node() else { return };
        if let Some(number) = NAMES.iter().position(|name| node.placed.object.name.eq_ignore_ascii_case(name)) {
            found[number].get_or_insert(place.clone());
        }
    });
    found.into_iter().flatten().next().unwrap_or_default()
}

/// Goes through what is visible from the roots down, and gives the numbers of the blocks.
fn visit(mesh: &Nif, see: &mut impl FnMut(usize, &Place)) {
    /// Bit of `BSXFlags`.
    const HAS_MARKERS: u32 = 0x20;
    let has_markers = mesh.blocks.iter().any(|block| match block {
        Block::BSXFlags(flags) => flags.value & HAS_MARKERS != 0,
        _ => false,
    });
    for &root in &mesh.roots {
        visit_from(mesh, root, &Place::default(), has_markers, see);
    }
}

fn visit_from(mesh: &Nif, link: Link, parent: &Place, has_markers: bool, see: &mut impl FnMut(usize, &Place)) {
    const HIDDEN: u32 = 1;
    let (Some(number), Some(block)) = (link.0, mesh.get(link)) else { return };
    let placed = match (block.node(), block.shape()) {
        (Some(node), _) => &node.placed,
        (_, Some(shape)) => &shape.geometry.placed,
        _ => return,
    };
    let is_marker = has_markers && placed.object.name.to_ascii_lowercase().contains("editormarker");
    if is_marker || placed.flags & HIDDEN != 0 {
        return;
    }
    let mut place = parent.of(placed.transform);
    if let Block::NiBillboardNode(node) = block
        && let Some(facing) = Facing::new(node.mode)
    {
        place.turning.push((take(&mut place.rest), facing));
    }
    see(number, &place);
    let Some(node) = block.node() else { return };
    let shown = match block {
        Block::NiSwitchNode(switch) => {
            let index = usize::try_from(switch.index).unwrap_or(usize::MAX);
            node.children.get(index).map_or(&[][..], std::slice::from_ref)
        }
        _ => &node.children,
    };
    for &child in shown {
        visit_from(mesh, child, &place, has_markers, see);
    }
}

#[cfg(test)]
mod tests {
    use f4_core::maths::{Frustum, Sphere};
    use f4_core::name::Name;
    use f4_formats::nif::{
        object::{BillboardNode, IntegerData, Node, Object, Placed, SwitchNode},
        shape::{Geometry, Skin, SkinBone, SkinBones, VertexLayout},
    };
    use glam::{Mat3, Vec3};

    use super::*;

    /// A node that is this far to the right of its parent.
    fn node(name: &str, flags: u32, x: f32, children: &[usize]) -> Node {
        let object = Object { name: Name::new(name), extra_data: Vec::new(), controller: Link(None) };
        let transform = Transform { translation: Vec3::X * x, scale: 2.0, ..Transform::IDENTITY };
        let children = children.iter().map(|&child| Link(Some(child))).collect();
        Node { placed: Placed { object, flags, transform, collision: Link(None) }, children }
    }

    fn mesh(flags: u32) -> Nif {
        let blocks = vec![
            Block::NiNode(Box::new(node("Root", 0, 1.0, &[1, 2, 3, 4]))),
            Block::NiNode(Box::new(node("Hidden", 1, 1.0, &[5]))),
            Block::NiNode(Box::new(node("SomeEditorMarker01", 0, 1.0, &[5]))),
            Block::NiSwitchNode(Box::new(SwitchNode { node: node("Switch", 0, 10.0, &[5, 6]), flags: 0, index: 1 })),
            Block::NiNode(Box::new(node("attachlight", 0, 100.0, &[]))),
            Block::NiNode(Box::new(node("Never", 0, 0.0, &[]))),
            Block::NiNode(Box::new(node("Chosen", 0, 1000.0, &[]))),
            Block::BSXFlags(Box::new(IntegerData { name: Name::new("BSX"), value: flags })),
        ];
        Nif { blocks, roots: vec![Link(Some(0))] }
    }

    fn seen(mesh: &Nif) -> Vec<(Name, f32)> {
        let mut seen = Vec::new();
        visit(mesh, &mut |number, place| {
            seen.push((mesh.blocks[number].node().unwrap().placed.object.name, place.rest.translation.x));
        });
        seen
    }

    /// Names have no case, and are spelled as the first test does that has them.
    fn named((name, x): (&str, f32)) -> (Name, f32) {
        (Name::new(name), x)
    }

    #[test]
    fn only_what_is_visible_is_there() {
        let [root, switch, chosen, light] =
            [("Root", 1.0), ("Switch", 21.0), ("Chosen", 4021.0), ("attachlight", 201.0)].map(named);
        assert_eq!(seen(&mesh(0x20)), [root, switch, chosen, light]);
        // Without the bit, names do not matter.
        let [marker, never] = [("SomeEditorMarker01", 3.0), ("Never", 3.0)].map(named);
        assert_eq!(seen(&mesh(0)), [root, marker, never, switch, chosen, light]);
    }

    #[test]
    fn hidden_bones_move_shapes() {
        let mut mesh = mesh(0x20);
        let number = mesh.blocks.len();
        let place = |x: f32| Transform { translation: Vec3::X * x, ..Transform::IDENTITY };
        let geometry = Geometry {
            placed: node("Shape", 0, 7.0, &[]).placed,
            bound: Sphere::default(),
            skin: Link(Some(number + 1)),
            shader: Link(None),
            alpha: Link(None),
            layout: VertexLayout { bits: 0 },
        };
        let shape = TriShape { geometry, vertex_count: 0, vertices: Vec::new(), triangles: Vec::new() };
        let bones = [Some(1), Some(5), None].map(Link).to_vec();
        let skin = Skin { skeleton: Link(None), data: Link(Some(number + 2)), bones, scales: Vec::new() };
        let bones = [1.0, 2.0, 3.0].map(|x| SkinBone { bound: Sphere::default(), transform: place(x) }).to_vec();
        mesh.blocks.push(Block::BSTriShape(Box::new(shape)));
        mesh.blocks.push(Block::BSSkinInstance(Box::new(skin)));
        mesh.blocks.push(Block::BSSkinBoneData(Box::new(SkinBones { bones })));
        mesh.roots.push(Link(Some(number)));

        let parts = parts(&mesh);
        let [Part { place, bones, .. }] = &parts[..] else { panic!("{} parts", parts.len()) };
        assert_eq!(place.rest.translation.x, 7.0);
        // The first two are in nodes that are not shown. Each node makes twice as large what is in it.
        let xs: Vec<_> = bones.iter().map(|bone| bone.translation.x).collect();
        assert_eq!(xs, [3.0 + 4.0, 3.0 + 8.0 * 2.0, 3.0]);
    }

    #[test]
    fn lamps_shine_from_their_node() {
        let mut mesh = mesh(0x20);
        assert_eq!(lamp_place(&mesh).rest.translation.x, 201.0);
        mesh.blocks[6] = Block::NiNode(Box::new(node("AttachLightOverride", 0, 5.0, &[])));
        assert_eq!(lamp_place(&mesh).rest.translation.x, 41.0);
        assert_eq!(lamp_place(&Nif { blocks: Vec::new(), roots: Vec::new() }), Place::default());
    }

    #[test]
    fn some_parts_turn_to_the_camera() {
        // A node, one that turns around its own y axis, one that turns against where the camera looks, and another node.
        let turning =
            |mode, x, child| Block::NiBillboardNode(Box::new(BillboardNode { node: node("", 0, x, &[child]), mode }));
        let plain = |x, children: &[usize]| Block::NiNode(Box::new(node("", 0, x, children)));
        let blocks = vec![plain(1.0, &[1]), turning(1, 2.0, 2), turning(2, 3.0, 3), plain(4.0, &[])];
        let mesh = Nif { blocks, roots: vec![Link(Some(0))] };
        // Up is z in the world, so the camera looks along y from the first one's side.
        let camera = Transform {
            rotation: Mat3::from_cols(Vec3::Y, Vec3::Z, Vec3::X),
            translation: Vec3::new(105.0, -50.0, 0.0),
            scale: 1.0,
        };
        let frustum =
            Frustum { left: -1.0, right: 1.0, top: 1.0, bottom: -1.0, near: 1.0, far: 9.0, orthographic: false };
        let camera = View::new(&camera, &frustum);
        let mut seen = Vec::new();
        let start = Transform { translation: Vec3::X * 100.0, ..Transform::IDENTITY };
        visit(&mesh, &mut |_, place| seen.push(place.in_world(&start, &camera)));
        // Each has twice the size of the one above.
        assert_eq!(seen[0].translation, Vec3::X * 101.0);
        assert_eq!(seen[1].translation, Vec3::X * 105.0);
        // The camera is above the second one's own y axis, so that one does not turn.
        assert_eq!(seen[1].rotation, Mat3::IDENTITY);
        assert_eq!(seen[2].translation, Vec3::X * 117.0);
        assert_eq!(seen[2].rotation, Mat3::from_cols(Vec3::X, Vec3::Z, -Vec3::Y));
        assert_eq!(seen[3].translation, Vec3::X * 149.0);
        assert_eq!(seen[3].scale, 16.0);
    }
}
