//! How large a thing is that a menu shows.

use std::mem::replace;

use f4_core::maths::{Sphere, Transform};
use f4_formats::nif::{
    Block, Link, Nif,
    shape::{Skin, SkinBones, TriShape},
};

use crate::mesh::{places, skin};

/// What the names of glowing things contain. Their glow is much larger than they are.
const GLOWS: [&str; 2] = ["tritiumdot", "screengloweffect"];

/// The sphere around a mesh, seen from its root without the place of that. What only glows does not count: lights,
/// particles, and what turns to the camera.
pub fn extent(mesh: &Nif) -> Sphere {
    let sphere = mesh.roots.first().and_then(|&root| {
        let places = places(mesh, &Transform::IDENTITY);
        Measured { mesh, places, is_open: vec![false; mesh.blocks.len()] }.around(root, &Transform::IDENTITY)
    });
    sphere.unwrap_or_default()
}

/// The sheath of a weapon, which one does not see in menus: a block below the root, or below the one in which a model
/// was put to fade.
pub fn scabbard(mesh: &Nif) -> Option<usize> {
    const SHEATH: &str = "Scb";
    const FADING: &str = "FadeNode ";
    let mut node = mesh.get(*mesh.roots.first()?)?.node()?;
    // A broken file could have nodes in a circle.
    for _ in &mesh.blocks {
        let named = |link: &Link| Some((link.0?, &*mesh.get(*link)?.placed()?.object.name));
        let is_fading = |name: &str| name.get(..FADING.len()).is_some_and(|start| start.eq_ignore_ascii_case(FADING));
        let found = node.children.iter().filter_map(named);
        let (number, name) = { found }.find(|(_, name)| name.eq_ignore_ascii_case(SHEATH) || is_fading(name))?;
        if name.eq_ignore_ascii_case(SHEATH) {
            return Some(number);
        }
        node = mesh.blocks[number].node()?;
    }
    None
}

struct Measured<'a> {
    mesh: &'a Nif,
    /// Where each block is, for the bones.
    places: Vec<Option<Transform>>,
    /// Whether what is in a block is being measured. A broken file could have nodes in a circle.
    is_open: Vec<bool>,
}

impl Measured<'_> {
    /// The sphere around something that is at a place, if it has any size.
    fn around(&mut self, link: Link, place: &Transform) -> Option<Sphere> {
        let number = link.0?;
        if replace(self.is_open.get_mut(number)?, true) {
            return None;
        }
        let sphere = self.around_block(&self.mesh.blocks[number], place);
        self.is_open[number] = false;
        sphere.filter(|sphere| sphere.radius != 0.0)
    }

    fn around_block(&mut self, block: &Block, place: &Transform) -> Option<Sphere> {
        match block {
            Block::NiPointLight(_) | Block::NiParticleSystem(_) | Block::NiBillboardNode(_) => None,
            _ if glows(block) => None,
            // Only the child that one sees counts.
            Block::NiSwitchNode(switch) if switch.flags & 1 != 0 => {
                let child = usize::try_from(switch.index).ok().and_then(|index| switch.node.children.get(index))?;
                self.child(*child, place)
            }
            // Who made the mesh can say it for these.
            Block::BSOrderedNode(ordered) if ordered.fixed_bound => Some(ordered.bound.transformed(place)),
            _ => match block.shape() {
                Some(shape) => Some(self.around_shape(shape, place)),
                None => self.around_all(&block.node()?.children, place),
            },
        }
    }

    fn around_all(&mut self, children: &[Link], place: &Transform) -> Option<Sphere> {
        children.iter().filter_map(|&child| self.child(child, place)).reduce(Sphere::merge)
    }

    fn child(&mut self, child: Link, place: &Transform) -> Option<Sphere> {
        self.around(child, &(*place * self.mesh.get(child)?.placed()?.transform))
    }

    fn around_shape(&self, shape: &TriShape, place: &Transform) -> Sphere {
        let bones = skin(self.mesh, shape).and_then(|(skin, fitted)| self.around_bones(skin, fitted));
        bones.unwrap_or(shape.geometry.bound).transformed(place)
    }

    /// The sphere around what bones move, seen from the node that they hang on.
    fn around_bones(&self, skin: &Skin, fitted: &SkinBones) -> Option<Sphere> {
        let place = |link: Link| link.0.and_then(|number| *self.places.get(number)?);
        let back = place(skin.skeleton).unwrap_or_default().inverse();
        let spheres = skin.bones.iter().zip(&fitted.bones);
        let spheres = spheres.filter_map(|(&bone, fitted)| Some(fitted.bound.transformed(&place(bone)?)));
        Some(spheres.reduce(Sphere::merge)?.transformed(&back))
    }
}

fn glows(block: &Block) -> bool {
    let name = block.placed().map(|placed| placed.object.name.to_ascii_lowercase()).unwrap_or_default();
    GLOWS.iter().any(|glow| name.contains(glow))
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;
    use f4_formats::nif::{
        object::{Node, Object, Placed},
        shape::{Geometry, SkinBone, VertexLayout},
    };
    use glam::Vec3;

    use super::*;

    fn placed(name: &str, x: f32) -> Placed {
        Placed {
            object: Object { name: Name::new(name), extra_data: Vec::new(), controller: Link(None) },
            flags: 0,
            transform: Transform { translation: Vec3::X * x, scale: 2.0, ..Transform::IDENTITY },
            collision: Link(None),
        }
    }

    fn node(name: &str, x: f32, children: &[usize]) -> Block {
        let children = children.iter().map(|&child| Link(Some(child))).collect();
        Block::NiNode(Box::new(Node { placed: placed(name, x), children }))
    }

    /// A shape with a sphere of this radius around it.
    fn shape(name: &str, x: f32, radius: f32) -> Block {
        let geometry = Geometry {
            placed: placed(name, x),
            bound: Sphere { center: Vec3::ZERO, radius },
            skin: Link(None),
            shader: Link(None),
            alpha: Link(None),
            layout: VertexLayout { bits: 0 },
        };
        Block::BSTriShape(Box::new(TriShape { geometry, vertex_count: 0, vertices: Vec::new(), triangles: Vec::new() }))
    }

    fn mesh(blocks: Vec<Block>) -> Nif {
        Nif { blocks, roots: vec![Link(Some(0))] }
    }

    #[test]
    fn what_glows_is_not_part_of_a_thing() {
        let thing = mesh(vec![
            node("Root", 1000.0, &[1, 2, 3, 4]),
            shape("Left", -10.0, 1.0),
            shape("Right", 10.0, 1.0),
            shape("TritiumDot01", 500.0, 50.0),
            shape("PipboyScreenGlowEffect", -500.0, 50.0),
        ]);
        // Each shape is twice as large as in its file. The place of the root does not count.
        let sphere = extent(&thing);
        assert!(sphere.center.abs_diff_eq(Vec3::ZERO, 1e-5), "{sphere:?}");
        assert!((sphere.radius - 12.0).abs() < 1e-5, "{sphere:?}");
    }

    #[test]
    fn nothing_has_no_size() {
        assert_eq!(extent(&mesh(vec![node("Root", 0.0, &[1]), shape("Point", 3.0, 0.0)])), Sphere::default());
        assert_eq!(extent(&Nif { blocks: Vec::new(), roots: Vec::new() }), Sphere::default());
    }

    #[test]
    fn bones_say_where_a_skin_is() {
        // The skin hangs on a node 100 to the right, and its bone is 10 to the right in that, twice as large each.
        let mut skinned = shape("Skin", 0.0, 1000.0);
        let Block::BSTriShape(shape) = &mut skinned else { unreachable!() };
        shape.geometry.skin = Link(Some(4));
        shape.geometry.placed.transform = Transform::IDENTITY;
        let link = |number| Link(Some(number));
        let skin = Skin { skeleton: link(1), data: link(5), bones: vec![link(3)], scales: Vec::new() };
        let bound = Sphere { center: Vec3::ZERO, radius: 1.0 };
        let bones = vec![SkinBone { bound, transform: Transform::IDENTITY }];
        let sphere = extent(&mesh(vec![
            node("Root", 0.0, &[1]),
            node("Skeleton", 100.0, &[2, 3]),
            skinned,
            node("Bone", 10.0, &[]),
            Block::BSSkinInstance(Box::new(skin)),
            Block::BSSkinBoneData(Box::new(SkinBones { bones })),
        ]));
        assert!(sphere.center.abs_diff_eq(Vec3::X * 120.0, 1e-4), "{sphere:?}");
        assert!((sphere.radius - 4.0).abs() < 1e-5, "{sphere:?}");
    }

    #[test]
    fn a_sheath_can_be_in_a_model_that_fades() {
        let direct = mesh(vec![node("Root", 0.0, &[1, 2]), shape("Blade", 0.0, 1.0), node("scb", 0.0, &[])]);
        assert_eq!(scabbard(&direct), Some(2));
        let fading = [node("Root", 0.0, &[1]), node("FadeNode Anim", 0.0, &[2]), node("Scb", 0.0, &[])];
        assert_eq!(scabbard(&mesh(fading.into())), Some(2));
        let deep = [node("Root", 0.0, &[1]), node("Other", 0.0, &[2]), node("Scb", 0.0, &[])];
        assert_eq!(scabbard(&mesh(deep.into())), None);
    }

    #[test]
    fn nodes_in_a_circle_end() {
        let circle =
            mesh(vec![node("Root", 0.0, &[1]), node("FadeNode", 0.0, &[2, 1]), shape("FadeNode Shape", 0.0, 3.0)]);
        assert!((extent(&circle).radius - 12.0).abs() < 1e-5, "{:?}", extent(&circle));
        let fading = mesh(vec![node("Root", 0.0, &[1]), node("FadeNode A", 0.0, &[2]), node("FadeNode B", 0.0, &[1])]);
        assert_eq!(scabbard(&fading), None);
    }
}
