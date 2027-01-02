//! How large a thing is that a menu shows.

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
        Measured { mesh, places }.around(root, &Transform::IDENTITY)
    });
    sphere.unwrap_or_default()
}

/// The sheath of a weapon, which one does not see in menus: a block below the root, or below the one in which a model
/// was put to fade.
pub fn scabbard(mesh: &Nif) -> Option<usize> {
    const SHEATH: &str = "Scb";
    const FADING: &str = "FadeNode ";
    let mut node = mesh.get(*mesh.roots.first()?)?.node()?;
    loop {
        let named = |link: &Link| Some((link.0?, &*mesh.get(*link)?.placed()?.object.name));
        let is_fading = |name: &str| name.get(..FADING.len()).is_some_and(|start| start.eq_ignore_ascii_case(FADING));
        let found = node.children.iter().filter_map(named);
        let (number, name) = { found }.find(|(_, name)| name.eq_ignore_ascii_case(SHEATH) || is_fading(name))?;
        if name.eq_ignore_ascii_case(SHEATH) {
            return Some(number);
        }
        node = mesh.blocks[number].node()?;
    }
}

struct Measured<'a> {
    mesh: &'a Nif,
    /// Where each block is, for the bones.
    places: Vec<Option<Transform>>,
}

impl Measured<'_> {
    /// The sphere around something that is at a place, if it has any size.
    fn around(&self, link: Link, place: &Transform) -> Option<Sphere> {
        let block = self.mesh.get(link)?;
        let sphere = match block {
            Block::NiPointLight(_) | Block::NiParticleSystem(_) | Block::NiBillboardNode(_) => return None,
            _ if glows(block) => return None,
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
        };
        sphere.filter(|sphere| sphere.radius != 0.0)
    }

    fn around_all(&self, children: &[Link], place: &Transform) -> Option<Sphere> {
        children.iter().filter_map(|&child| self.child(child, place)).reduce(Sphere::merge)
    }

    fn child(&self, child: Link, place: &Transform) -> Option<Sphere> {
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
