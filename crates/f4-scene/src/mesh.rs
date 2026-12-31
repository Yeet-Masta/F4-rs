//! What a mesh file shows.

use f4_core::maths::Transform;
use f4_formats::nif::{Block, Link, Nif, shape::TriShape};

/// Triangles of a mesh with their place in it.
#[derive(Clone, Copy, Debug)]
pub struct Part<'a> {
    /// The triangles.
    pub shape: &'a TriShape,
    /// Their place.
    pub place: Transform,
}

/// All that one can see of a mesh, without what only editors show.
pub fn parts(mesh: &Nif) -> Vec<Part<'_>> {
    let mut parts = Vec::new();
    visit(mesh, &mut |block, place| parts.extend(block.shape().map(|shape| Part { shape, place })));
    parts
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
    use f4_core::name::Name;
    use f4_formats::nif::object::{IntegerData, Node, Object, Placed, SwitchNode};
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
    fn lamps_shine_from_their_node() {
        let mut mesh = mesh(0x20);
        assert_eq!(lamp_place(&mesh).translation.x, 201.0);
        mesh.blocks[6] = Block::NiNode(Box::new(node("AttachLightOverride", 0, 5.0, &[])));
        assert_eq!(lamp_place(&mesh).translation.x, 41.0);
        assert_eq!(lamp_place(&Nif { blocks: Vec::new(), roots: Vec::new() }), Transform::IDENTITY);
    }
}
