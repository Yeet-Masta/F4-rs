//! What a mesh file shows.

use f4_core::maths::Transform;
use f4_formats::nif::{Block, Link, Nif, shape::TriShape};

/// Triangles of a mesh with their place in it.
#[derive(Clone, Debug)]
pub struct Part<'a> {
    /// The triangles.
    pub shape: &'a TriShape,
    /// Their place.
    pub place: Transform,
    /// The places that bones give to what they move, instead of the one above. Empty if there are no bones.
    pub bones: Vec<Transform>,
}

/// All that one can see of a mesh, without what only editors show.
pub fn parts(mesh: &Nif) -> Vec<Part<'_>> {
    let mut parts = Vec::new();
    let nodes = places(mesh);
    visit(mesh, &mut |block, place| {
        parts.extend(block.shape().map(|shape| Part { shape, place, bones: bones(mesh, shape, &nodes) }));
    });
    parts
}

/// The places of all blocks that are placed, even of those that are hidden.
fn places(mesh: &Nif) -> Vec<Option<Transform>> {
    let mut places = vec![None; mesh.blocks.len()];
    let mut left: Vec<_> = mesh.roots.iter().map(|&root| (root, Transform::IDENTITY)).collect();
    while let Some((link, parent)) = left.pop() {
        let (Some(number), Some(node)) = (link.0, mesh.get(link).and_then(Block::node)) else { continue };
        let place = parent * node.placed.transform;
        if places[number].replace(place).is_none() {
            left.extend(node.children.iter().map(|&child| (child, place)));
        }
    }
    places
}

/// Where the bones have what they move of a shape. Those that are not in the mesh do not move it.
///
/// The original also has factors for the size of each bone, which no file uses.
fn bones(mesh: &Nif, shape: &TriShape, places: &[Option<Transform>]) -> Vec<Transform> {
    let Some(Block::BSSkinInstance(skin)) = mesh.get(shape.geometry.skin) else { return Vec::new() };
    let Some(Block::BSSkinBoneData(fitted)) = mesh.get(skin.data) else { return Vec::new() };
    let place = |bone: &Link| bone.0.and_then(|number| *places.get(number)?).unwrap_or_default();
    skin.bones.iter().zip(&fitted.bones).map(|(bone, fitted)| place(bone) * fitted.transform).collect()
}

/// Where light comes from in the mesh of a lamp.
pub fn lamp_place(mesh: &Nif) -> Transform {
    /// The first of these that there is.
    const NAMES: [&str; 2] = ["AttachLightOverride", "AttachLight"];
    let mut found = [None; 2];
    visit(mesh, &mut |block, place| {
        let Some(node) = block.node() else { return };
        if let Some(number) = NAMES.iter().position(|name| node.placed.object.name.eq_ignore_ascii_case(name)) {
            found[number].get_or_insert(place);
        }
    });
    found.into_iter().flatten().next().unwrap_or_default()
}

/// Goes through what is visible from the roots down.
fn visit<'a>(mesh: &'a Nif, see: &mut impl FnMut(&'a Block, Transform)) {
    /// Bit of `BSXFlags`.
    const HAS_MARKERS: u32 = 0x20;
    let has_markers = mesh.blocks.iter().any(|block| match block {
        Block::BSXFlags(flags) => flags.value & HAS_MARKERS != 0,
        _ => false,
    });
    for &root in &mesh.roots {
        visit_from(mesh, root, Transform::default(), has_markers, see);
    }
}

fn visit_from<'a>(
    mesh: &'a Nif,
    link: Link,
    parent: Transform,
    has_markers: bool,
    see: &mut impl FnMut(&'a Block, Transform),
) {
    const HIDDEN: u32 = 1;
    let Some(block) = mesh.get(link) else { return };
    let placed = match (block.node(), block.shape()) {
        (Some(node), _) => &node.placed,
        (_, Some(shape)) => &shape.geometry.placed,
        _ => return,
    };
    let is_marker = has_markers && placed.object.name.to_ascii_lowercase().contains("editormarker");
    if is_marker || placed.flags & HIDDEN != 0 {
        return;
    }
    let place = parent * placed.transform;
    see(block, place);
    let Some(node) = block.node() else { return };
    let shown = match block {
        Block::NiSwitchNode(switch) => {
            let index = usize::try_from(switch.index).unwrap_or(usize::MAX);
            node.children.get(index).map_or(&[][..], std::slice::from_ref)
        }
        _ => &node.children,
    };
    for &child in shown {
        visit_from(mesh, child, place, has_markers, see);
    }
}

#[cfg(test)]
mod tests {
    use f4_core::maths::Sphere;
    use f4_core::name::Name;
    use f4_formats::nif::{
        object::{IntegerData, Node, Object, Placed, SwitchNode},
        shape::{Geometry, Skin, SkinBone, SkinBones, VertexLayout},
    };
    use glam::Vec3;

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

    fn seen(mesh: &Nif) -> Vec<(&str, f32)> {
        let mut seen = Vec::new();
        visit(mesh, &mut |block, place| {
            seen.push((&*block.node().unwrap().placed.object.name, place.translation.x));
        });
        seen
    }

    #[test]
    fn only_what_is_visible_is_there() {
        let [root, switch, chosen, light] =
            [("Root", 1.0), ("Switch", 21.0), ("Chosen", 4021.0), ("attachlight", 201.0)];
        assert_eq!(seen(&mesh(0x20)), [root, switch, chosen, light]);
        // Without the bit, names do not matter.
        let marker = ("SomeEditorMarker01", 3.0);
        assert_eq!(seen(&mesh(0)), [root, marker, ("Never", 3.0), switch, chosen, light]);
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
        assert_eq!(place.translation.x, 7.0);
        // The first two are in nodes that are not shown. Each node makes twice as large what is in it.
        let xs: Vec<_> = bones.iter().map(|bone| bone.translation.x).collect();
        assert_eq!(xs, [3.0 + 4.0, 3.0 + 8.0 * 2.0, 3.0]);
    }

    #[test]
    fn lamps_shine_from_their_node() {
        let mut mesh = mesh(0x20);
        assert_eq!(lamp_place(&mesh).translation.x, 201.0);
        mesh.blocks[6] = Block::NiNode(Box::new(node("AttachLightOverride", 0, 5.0, &[])));
        assert_eq!(lamp_place(&mesh).translation.x, 41.0);
        assert_eq!(lamp_place(&Nif { blocks: Vec::new(), roots: Vec::new() }), Transform::IDENTITY);
    }
}
