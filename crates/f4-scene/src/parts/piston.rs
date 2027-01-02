//! Shafts that go in and out between two parts, such as at the legs of power armor.

use f4_core::maths::Transform;
use f4_formats::nif::{Block, Link, Nif, object::ConnectPoint};
use glam::{Mat3, Vec3};

use super::{
    connect::{PlaceName, place_of},
    tree::Tree,
};

/// A shaft that always points at something, and is as long as the way there.
///
/// It consists of three nodes, each below the one before. The first turns, the second slides along it, and so does the
/// third on the second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piston {
    /// The blocks of the three nodes.
    pub nodes: [usize; 3],
    /// The block of the node that it points at.
    pub target: usize,
    /// The point in the space of that node.
    pub point: Transform,
    /// How long the two parts are that slide.
    pub lengths: [f32; 2],
}

/// Where the three nodes of a [`Piston`] are, each relative to what it hangs on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    /// How the first one is turned.
    pub rotation: Mat3,
    /// How far the second and the third one are along the first axis.
    pub slides: [f32; 2],
}

impl Piston {
    /// Where its nodes have to be, if the one that the first hangs on and the target are at these places in the world.
    pub fn stroke(&self, mount: &Transform, target: &Transform) -> Stroke {
        let [shaft, sleeve] = self.lengths;
        let end = (mount.inverse() * (*target * self.point)).translation;
        let distance = end.x.abs();
        // The sleeve neither comes off the shaft nor goes through its end. What is missing stays a gap.
        let slide = (distance - sleeve * 0.5).min(shaft + sleeve);
        let slide = if slide < shaft { shaft } else { slide };
        Stroke { rotation: Mat3::from_rotation_y(-end.z.atan2(end.x)), slides: [slide, distance - (slide + sleeve)] }
    }

    /// Moves the nodes in a mesh whose objects are at these places in the world.
    pub fn apply(&self, mesh: &mut Nif, places: &[Option<Transform>]) {
        let turning = Link(Some(self.nodes[0]));
        let mount =
            mesh.blocks.iter().position(|block| block.node().is_some_and(|node| node.children.contains(&turning)));
        let place = |block: usize| *places.get(block)?;
        let (Some(mount), Some(target)) = (mount.and_then(place), place(self.target)) else { return };
        let Stroke { rotation, slides } = self.stroke(&mount, &target);
        let placed =
            self.nodes.map(|node| mesh.blocks.get(node).and_then(Block::placed).map(|placed| placed.transform));
        let [Some(turned), Some(shaft), Some(sleeve)] = placed else { return };
        let slid = |place: Transform, slide| Transform { translation: Vec3 { x: slide, ..place.translation }, ..place };
        let places = [Transform { rotation, ..turned }, slid(shaft, slides[0]), slid(sleeve, slides[1])];
        for (node, place) in self.nodes.into_iter().zip(places) {
            if let Some(placed) = mesh.blocks[node].placed_mut() {
                placed.transform = place;
            }
        }
    }
}

impl Tree {
    /// The piston that a part becomes at a place, if it is one that has a place to point at.
    pub(super) fn piston(
        &mut self,
        point: &ConnectPoint,
        owner: usize,
        part: usize,
        number: Option<&str>,
    ) -> Option<Piston> {
        const PISTON: &str = "P-Piston";
        if !point.name.0.get(..PISTON.len())?.eq_ignore_ascii_case(PISTON) {
            return None;
        }
        let name = PlaceName::new(&point.name.0);
        let kind = format!("{}Target", name.kind);
        let end = self.point(owner, PlaceName { kind: &kind, number: number.unwrap_or(name.number) })?.clone();
        let target = self.node_of(&end.parent, owner, number, None);
        self.mesh.blocks[part].node_mut()?.children.retain(|child| child.0.is_some());
        let turning = *self.children(part).first()?;
        self.node(turning)?;
        // What the first node had as its place becomes that of the part.
        let place = std::mem::take(&mut self.placed_mut(turning)?.transform);
        self.placed_mut(part)?.transform = place;
        let first_child = |node: usize| self.node(node)?.children.first()?.0;
        let shaft = first_child(turning)?;
        let sleeve = first_child(shaft)?;
        let length = |node: usize| Some(self.placed(node)?.transform.translation.x.abs());
        let lengths = [length(shaft)?, length(sleeve)?];
        Some(Piston { nodes: [turning, shaft, sleeve], target, point: place_of(&end), lengths })
    }
}
