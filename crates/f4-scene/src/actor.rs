//! Somebody or something whose bones move, and where each bone is.
//!
//! [`Body`] finds the files for somebody in the records, and [`Project`] those that belong to a file with a behavior.
//! Then an [`Actor`] is made from the mesh of a skeleton. It can [wear](Actor::wear) more meshes, and each [`Pose`] moves
//! its bones and with them everything that hangs on these.
//!
//! Nothing here chooses an animation. That is the work of behavior graphs.

mod body;
mod project;

use std::slice;

use bitflags::bitflags;
use f4_animation::{Pose, Skeleton};
use f4_core::{maths::Transform, name::Name};
use f4_formats::nif::{Block, Link, Nif, object::Placed, shape::TriShape};

pub use self::{
    body::{Body, models_on},
    project::{Project, behavior_of},
};
use crate::mesh;

/// Somebody or something whose bones move.
#[derive(Clone, Debug)]
pub struct Actor {
    /// The nodes that other things hang on. Each comes after its parent.
    bones: Vec<Bone>,
    /// Which bone each block is of the mesh that the actor was made from.
    blocks: Vec<Option<BoneId>>,
    /// Which bone each one of the skeleton moves. The mesh can lack some.
    moved: Vec<Option<BoneId>>,
    /// Where things go that belong to no other bone.
    root: BoneId,
    place: Transform,
}

/// One of the bones of an [`Actor`]. It means nothing for another actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BoneId(usize);

#[derive(Clone, Copy, Debug)]
struct Bone {
    name: Name,
    parent: Option<BoneId>,
    /// Its place in that of its parent.
    local: Transform,
    /// Its place in the world.
    place: Transform,
    fixed: Fixed,
}

bitflags! {
    /// What animations do not change of a node. These are flags of the node in its mesh.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Fixed: u32 {
        const X = 1 << 16;
        const Y = 1 << 17;
        const Z = 1 << 18;
        const SIZE = 1 << 19;
    }
}

/// A part of a mesh that hangs on bones.
#[derive(Clone, Debug, PartialEq)]
pub struct Worn {
    /// Which block of the mesh it is.
    pub block: usize,
    /// How it hangs on them.
    pub hold: Hold,
}

/// How something hangs on bones.
#[derive(Clone, Debug, PartialEq)]
pub enum Hold {
    /// As a whole on a single bone.
    Fixed(Anchor),
    /// With a skin that many bones move. They are in the order of the skin, and each place is that of the whole skin.
    Skin(Vec<Anchor>),
}

/// A place that moves with a bone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    /// The bone.
    pub bone: BoneId,
    /// The place in that of the bone.
    pub place: Transform,
}

impl Actor {
    /// The name of a text in a mesh that says on which bone the mesh hangs.
    const PARENT: &str = "Prn";

    /// An actor of the nodes in the mesh of a skeleton, or nothing if it has none.
    ///
    /// Names say which bone is which. `root` is the bone for what belongs to no other. Without it, that is the first one.
    pub fn new(mesh: &Nif, skeleton: &Skeleton, root: Option<Name>) -> Option<Self> {
        let mut actor = Self {
            bones: Vec::new(),
            blocks: Vec::new(),
            moved: Vec::new(),
            root: BoneId(0),
            place: Transform::IDENTITY,
        };
        let mut blocks = vec![None; mesh.blocks.len()];
        for &link in &mesh.roots {
            actor.add_mesh(mesh, link, None, &mut blocks);
        }
        if actor.bones.is_empty() {
            return None;
        }
        actor.blocks = blocks;
        actor.root = root.and_then(|name| actor.find(name)).unwrap_or(actor.root);
        actor.moved = skeleton.bones().iter().map(|bone| actor.find(bone.name)).collect();
        actor.update();
        Some(actor)
    }

    /// The bone with this name.
    pub fn find(&self, name: Name) -> Option<BoneId> {
        self.bones.iter().position(|bone| bone.name == name).map(BoneId)
    }

    /// Where a bone is in the world.
    pub fn bone(&self, bone: BoneId) -> Transform {
        self.bones[bone.0].place
    }

    /// The names of all bones and where each is in the world.
    pub fn bones(&self) -> impl ExactSizeIterator<Item = (Name, Transform)> {
        self.bones.iter().map(|bone| (bone.name, bone.place))
    }

    /// Where the actor is.
    pub fn place(&self) -> Transform {
        self.place
    }

    /// Moves the actor to another place.
    pub fn move_to(&mut self, place: Transform) {
        self.place = place;
        self.update();
    }

    /// Moves the bones to where a pose of its skeleton has them. Those that the skeleton does not have stay as they are.
    pub fn take(&mut self, pose: &Pose) {
        for (bone, new) in self.moved.iter().zip(pose.transforms()) {
            let Some(bone) = bone else { continue };
            let Bone { local, fixed, .. } = &mut self.bones[bone.0];
            let old = *local;
            *local = new;
            if fixed.contains(Fixed::X) {
                local.translation.x = old.translation.x;
            }
            if fixed.contains(Fixed::Y) {
                local.translation.y = old.translation.y;
            }
            if fixed.contains(Fixed::Z) {
                local.translation.z = old.translation.z;
            }
            if fixed.contains(Fixed::SIZE) {
                local.scale = old.scale;
            }
        }
        self.update();
    }

    /// What one sees of the mesh that the actor was made from. This must be the same mesh.
    pub fn own(&self, mesh: &Nif) -> Vec<Worn> {
        let bone = |link: Link| self.blocks.get(link.0?).copied().flatten();
        let parents = parents(mesh);
        let worn = mesh::parts(mesh).into_iter().filter_map(|part| {
            let hold = if let Some(skin) = skin(mesh, part.shape) {
                let anchor = |(link, place)| Anchor { bone: bone(link).unwrap_or(self.root), place };
                Hold::Skin(skin.map(anchor).collect())
            } else {
                let bone = bone(Link(parents[part.block]))?;
                Hold::Fixed(Anchor { bone, place: part.shape.geometry.placed.transform })
            };
            Some(Worn { block: part.block, hold })
        });
        worn.collect()
    }

    /// Puts another mesh on, such as a body or clothes, and gives what one sees of it.
    ///
    /// The names of its nodes say which bones move it. Bones that the actor does not have yet come with the mesh. If a
    /// part of the mesh has a skin, one does not see those without, as in the original.
    pub fn wear(&mut self, mesh: &Nif) -> Vec<Worn> {
        let parts = mesh::parts(mesh);
        let mut added = vec![None; mesh.blocks.len()];
        let mut worn = Vec::new();
        for part in &parts {
            let Some(skin) = skin(mesh, part.shape) else { continue };
            let anchors = skin.map(|(link, place)| Anchor { bone: self.bone_of(mesh, link, &mut added), place });
            worn.push(Worn { block: part.block, hold: Hold::Skin(anchors.collect()) });
        }
        if worn.is_empty() {
            let parent = text(mesh, Self::PARENT).and_then(|name| self.find(name)).unwrap_or(self.root);
            for &link in &mesh.roots {
                self.add_mesh(mesh, link, Some(parent), &mut added);
            }
            let parents = parents(mesh);
            worn.extend(parts.iter().map(|part| {
                let bone = parents[part.block].and_then(|block| added[block]).unwrap_or(parent);
                let anchor = Anchor { bone, place: part.shape.geometry.placed.transform };
                Worn { block: part.block, hold: Hold::Fixed(anchor) }
            }));
        }
        self.update();
        worn
    }

    /// The places in the world that something on the bones has: one, or one for each bone of a skin.
    pub fn places<'a>(&'a self, hold: &'a Hold) -> impl ExactSizeIterator<Item = Transform> + 'a {
        let anchors = match hold {
            Hold::Fixed(anchor) => slice::from_ref(anchor),
            Hold::Skin(anchors) => anchors,
        };
        anchors.iter().map(|&Anchor { bone, place }| self.bone(bone) * place)
    }

    /// The bone that is called like a node in a mesh. If there is none, the node becomes one, with all that is below it.
    fn bone_of(&mut self, mesh: &Nif, link: Link, added: &mut [Option<BoneId>]) -> BoneId {
        let Some(node) = mesh.get(link).and_then(Block::placed) else { return self.root };
        self.find(node.object.name).unwrap_or_else(|| {
            self.add_nodes(mesh, link, Some(self.root), added);
            link.0.and_then(|block| added[block]).unwrap_or(self.root)
        })
    }

    /// Adds all nodes of a mesh. Its top is exactly where the parent is, or else where the actor is, and not where the
    /// mesh has it.
    fn add_mesh(&mut self, mesh: &Nif, top: Link, parent: Option<BoneId>, added: &mut [Option<BoneId>]) {
        self.add_nodes(mesh, top, parent, added);
        if let Some(BoneId(top)) = top.0.and_then(|block| added[block]) {
            self.bones[top].local = Transform::IDENTITY;
        }
    }

    /// Adds a node of a mesh and those below it that are not there yet. `added` says which block became which bone.
    fn add_nodes(&mut self, mesh: &Nif, top: Link, parent: Option<BoneId>, added: &mut [Option<BoneId>]) {
        let mut left = vec![(top, parent)];
        while let Some((link, parent)) = left.pop() {
            let (Some(block), Some(node)) = (link.0, mesh.get(link).and_then(Block::node)) else { continue };
            if added[block].is_some() {
                continue;
            }
            let id = BoneId(self.bones.len());
            added[block] = Some(id);
            let Placed { object, flags, transform, .. } = &node.placed;
            self.bones.push(Bone {
                name: object.name,
                parent,
                local: *transform,
                place: Transform::IDENTITY,
                fixed: Fixed::from_bits_truncate(*flags),
            });
            left.extend(node.children.iter().rev().map(|&child| (child, Some(id))));
        }
    }

    /// Computes where all bones are in the world.
    fn update(&mut self) {
        for index in 0..self.bones.len() {
            let Bone { parent, local, .. } = self.bones[index];
            let above = parent.map_or(self.place, |parent| self.bone(parent));
            self.bones[index].place = above * local;
        }
    }
}

/// Which bones move a shape, and where it is relative to each. Nothing if it has no skin.
fn skin<'a>(mesh: &'a Nif, shape: &TriShape) -> Option<impl Iterator<Item = (Link, Transform)> + 'a> {
    let (skin, fitted) = mesh::skin(mesh, shape)?;
    Some(skin.bones.iter().copied().zip(fitted.bones.iter().map(|bone| bone.transform)))
}

/// The node above each block.
fn parents(mesh: &Nif) -> Vec<Option<usize>> {
    let mut parents = vec![None; mesh.blocks.len()];
    for (number, block) in mesh.blocks.iter().enumerate() {
        for child in block.node().iter().flat_map(|node| &node.children) {
            if let Some(parent) = child.0.and_then(|child| parents.get_mut(child)) {
                parent.get_or_insert(number);
            }
        }
    }
    parents
}

/// A text in a mesh, by its name.
fn text(mesh: &Nif, name: &str) -> Option<Name> {
    mesh.blocks.iter().find_map(|block| match block {
        Block::NiStringExtraData(text) if text.name.eq_ignore_ascii_case(name) => Some(text.text),
        _ => None,
    })
}
