//! The bodies of things in the world, and the parts of their models that go with them.
//!
//! A mesh can have bodies, each tied to one of its objects. [`Blueprint`] says which, once for all things that look
//! alike. [`Bodies`] is one such thing: it knows where its objects are, and which bodies it has in the world of physics.
//!
//! Who leads depends on the body. What falls takes its object along. What only the game moves, such as a door, goes where
//! its object is, and pushes what is in its way. [`Bodies::update`] does both, for all objects from top to bottom.
//!
//! # A frame
//!
//! 1. Animations change [places](Bodies::set_place), and [`Bodies::lead`] gives the bodies that follow them the speed to
//!    arrive with the next step.
//! 2. The world of physics makes its steps.
//! 3. [`Bodies::update`] puts objects to where their bodies are, or will be when the frame is shown.
//!
//! # Order
//!
//! Objects are in the order of the mesh, each before its children. All functions here go through them in this order, and
//! physics gives another result in another one. The first body of a thing is special: it is what others are
//! [joined](Bodies::join) to, and what the whole thing can go [along](Leader::FirstBody) with.

mod change;
mod engine;
mod follow;
mod hold;
mod part;
mod saved;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use bitflags::bitflags;
use f4_core::{maths::Transform, name::Name};
use f4_physics::{BodyKey, Motion, Pose, System, SystemKey, engine::Start};
use glam::Quat;

pub use self::{
    change::Velocities,
    engine::BodyWorld,
    follow::{Moved, Times},
    hold::{JoinedMass, attach, connected},
    saved::{BodyState, OtherBodies, Owner, SavedBodies, SavedBody},
};

/// The objects of a mesh, and the bodies that some of them are tied to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Blueprint {
    /// The objects, each directly before all that is below it.
    pub nodes: Vec<Node>,
    /// The bodies.
    pub systems: Vec<Arc<System>>,
}

/// An object of a [`Blueprint`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    /// What it is called.
    pub name: Name,
    /// The number of its block in the file of the mesh.
    pub block: usize,
    /// What it hangs on, by its index, which is lower than its own.
    pub parent: Option<usize>,
    /// Where it is, relative to what it hangs on.
    pub place: Transform,
    /// Its body.
    pub tie: Option<Tie>,
}

/// Ties an object to a body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tie {
    /// The index of the [system](Blueprint::systems).
    pub system: usize,
    /// The index of the body there.
    pub body: usize,
    /// How they belong together.
    pub flags: TieFlags,
}

bitflags! {
    /// How an object and its body belong together. Meshes have other bits too, which are kept.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct TieFlags: u16 {
        /// Whoever asks is [told](Moved) when the body moves the object.
        const TELLS = 1 << 2;
        /// If the body moves the object, its [place](Node::place) changes too, and not only where it is in the world.
        const MOVES_PLACE = 1 << 3;
        /// The body goes to its object with the next update at once, and not the other way round.
        const JUMPS = 1 << 6;
        /// The object and the body follow each other. Without this, the object only follows what it hangs on.
        const FOLLOWS = 1 << 7;
        /// An animation moves the object of somebody whose body is a ragdoll.
        const ANIMATED = 1 << 10;
        /// What [`FOLLOWS`](Self::FOLLOWS) becomes after the body was [put](Bodies::put_apart) to its object once.
        const FOLLOWS_LATER = 1 << 11;

        const _ = !0;
    }
}

/// Who decides where a whole thing is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Leader {
    /// Whoever [puts](Bodies::set_place) it somewhere. Bodies that fall only take their own objects along, such as the
    /// bones of a ragdoll.
    #[default]
    Place,
    /// Its first body, if that can fall and no joint holds it. So something that was dropped gets another place in its
    /// cell, and the update [tells](Moved) of it. Bodies that are [held at first](f4_physics::Body::starts_held) are only
    /// moved by the game until something else is [said](Bodies::set_motion).
    FirstBody,
}

/// The objects of one thing in the world, and its bodies.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bodies {
    parts: Vec<Part>,
    systems: Vec<Added>,
    size: f32,
}

/// An object of a thing.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// What it is called.
    pub name: Name,
    /// The number of its block in the file of the mesh, by which animations name it.
    pub block: usize,
    /// What it hangs on, by its index.
    parent: Option<usize>,
    /// Where it is, relative to what it hangs on.
    place: Transform,
    /// Where it is in the world, since the last update.
    world: Transform,
    link: Link,
}

/// What moves an object, or is moved by it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Link {
    /// Only what it hangs on.
    #[default]
    None,
    /// Its own body.
    Body(Tie),
    /// It goes along with the body of another object, in a fixed place as seen from there.
    Along { part: usize, offset: Transform, flags: TieFlags },
}

/// The bodies of a thing that belong together.
#[derive(Clone, Debug, PartialEq)]
struct Added {
    system: Arc<System>,
    /// What they are in the world of physics, if they are there.
    key: Option<SystemKey>,
}

impl Bodies {
    /// A thing that looks like a mesh, in a size compared with it. Its bodies come into the world with
    /// [`enter`](Self::enter).
    pub fn new(blueprint: &Blueprint, size: f32) -> Self {
        let part = |node: &Node| Part {
            name: node.name,
            block: node.block,
            parent: node.parent,
            place: node.place,
            world: Transform::IDENTITY,
            link: node.tie.map_or(Link::None, Link::Body),
        };
        let added = |system: &Arc<System>| {
            let system = if size == 1.0 { Arc::clone(system) } else { Arc::new(system.for_size(size)) };
            Added { system, key: None }
        };
        let mut bodies = Self {
            parts: blueprint.nodes.iter().map(part).collect(),
            systems: blueprint.systems.iter().map(added).collect(),
            size,
        };
        bodies.place_all();
        bodies
    }

    /// The objects, each directly before all that is below it. Functions here name them by their index.
    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    /// The first object with a name.
    pub fn find(&self, name: Name) -> Option<usize> {
        self.parts.iter().position(|part| part.name == name)
    }

    /// Moves an object, as seen from what it hangs on. For the first one, that is its place in the world. Its body
    /// follows with the next [`update`](Self::update).
    pub fn set_place(&mut self, part: usize, place: Transform) {
        if let Some(part) = self.parts.get_mut(part) {
            part.place = place;
        }
    }

    /// Brings the bodies into the world of physics, to where their objects are. Those that are [hidden](BodyWorld::hide)
    /// do not come back.
    ///
    /// All bodies come into one [group](f4_physics::Filter::group), so that they do not collide with each other: that of
    /// the first one, or a `new` one if it has none.
    pub fn enter(&mut self, physics: &mut dyn BodyWorld, start: Start, leader: Leader, new: u16) {
        self.place_all();
        let first = self.first_tied(0).and_then(|first| self.filter(physics, first));
        let group = first.map(|filter| filter.group).filter(|&group| group != 0).unwrap_or(new);
        for index in 0..self.systems.len() {
            if self.systems[index].key.is_none_or(|key| physics.bodies(key).is_empty()) {
                let system = self.placed(index, leader, group);
                let size = Transform { scale: self.size, ..Transform::IDENTITY };
                self.systems[index].key = Some(physics.add_as(&system, &size, start));
            }
        }
        for flags in self.parts.iter_mut().filter_map(Part::flags_mut) {
            flags.remove(TieFlags::TELLS);
        }
        if leader == Leader::FirstBody {
            self.go_along(physics);
        }
    }

    /// Takes all bodies out of the world of physics for good. Objects stay where they are.
    pub fn leave(&mut self, physics: &mut dyn BodyWorld) {
        for system in &mut self.systems {
            if let Some(key) = system.key.take() {
                physics.remove(key);
            }
        }
    }

    /// The body of an object, if it is in the world of physics.
    pub fn body(&self, physics: &dyn BodyWorld, part: usize) -> Option<BodyKey> {
        let tie = self.tie(part)?;
        physics.bodies(self.systems[tie.system].key?).get(tie.body).copied()
    }

    /// The object of a body, if it belongs to this thing.
    pub fn part_of(&self, physics: &dyn BodyWorld, body: BodyKey) -> Option<usize> {
        (0..self.parts.len()).find(|&part| self.body(physics, part) == Some(body))
    }

    /// The tie of an object to its own body.
    pub fn tie(&self, part: usize) -> Option<Tie> {
        match self.parts.get(part)?.link {
            Link::Body(tie) => Some(tie),
            Link::None | Link::Along { .. } => None,
        }
    }

    /// All objects with a body of their own, from an object down.
    fn tied_below(&self, part: usize) -> impl Iterator<Item = usize> + use<'_> {
        self.below(part).filter(|&part| self.tie(part).is_some())
    }

    /// An object and all that is below it.
    fn below(&self, part: usize) -> std::ops::Range<usize> {
        let rest = self.parts.iter().enumerate().skip(part.saturating_add(1));
        let end = rest.take_while(|(_, other)| other.parent.is_some_and(|parent| parent >= part)).last();
        part.min(self.parts.len())..end.map_or((part.saturating_add(1)).min(self.parts.len()), |(last, _)| last + 1)
    }

    /// The bodies of an object and of all that is below it, as far as they are in the world.
    pub fn bodies_below(&self, physics: &dyn BodyWorld, part: usize) -> Vec<BodyKey> {
        let bodies = self.tied_below(part).filter_map(|part| self.body(physics, part));
        bodies.filter(|&body| physics.is_there(body)).collect()
    }

    /// The first object with a body, from an object down.
    pub fn first_tied(&self, part: usize) -> Option<usize> {
        self.tied_below(part).next()
    }

    /// The highest object with a body on the way from one up to another, or that other one if there is none.
    pub fn highest_tied(&self, from: usize, to: usize) -> usize {
        let way =
            std::iter::successors(Some(from), |&part| (part != to).then(|| self.parts.get(part)?.parent).flatten());
        way.filter(|&part| self.parts.get(part).is_some_and(|part| part.link != Link::None)).last().unwrap_or(to)
    }

    /// What the mesh says of the body of an object, in the size of the mesh.
    pub fn described(&self, part: usize) -> Option<&f4_physics::Body> {
        let tie = self.tie(part)?;
        self.systems[tie.system].system.bodies.get(tie.body)
    }

    /// Works out where all objects are in the world, as if nothing had a body.
    fn place_all(&mut self) {
        for part in 0..self.parts.len() {
            self.place_by_parent(part);
        }
    }

    fn place_by_parent(&mut self, part: usize) {
        let Part { parent, place, .. } = self.parts[part];
        self.parts[part].world = parent.map_or(place, |parent| self.parts[parent].world * place);
    }

    /// The bodies of a system in a group and where their objects are, divided by the size that they will get. Those
    /// without an object are as far from the first one as in the mesh.
    fn placed(&self, index: usize, leader: Leader, group: u16) -> System {
        let mut system = System::clone(&self.systems[index].system);
        let ties = (0..self.parts.len()).filter_map(|part| Some((self.tie(part)?, pose_of(&self.parts[part].world))));
        let ties: Vec<_> = ties.filter(|(tie, _)| tie.system == index).collect();
        let base = ties.first().map(|(_, pose)| *pose).unwrap_or_default();
        for (body, described) in system.bodies.iter_mut().enumerate() {
            // If several objects have the same body, the last one counts.
            let tied = ties.iter().rfind(|(tie, _)| tie.body == body).map(|(_, pose)| *pose);
            let pose = tied.unwrap_or_else(|| Pose {
                position: base.position + base.rotation * described.pose.position * self.size,
                rotation: base.rotation * described.pose.rotation,
            });
            described.pose = Pose { position: pose.position / self.size, ..pose };
            if tied.is_some() {
                described.filter.group = group;
            }
            if described.starts_held && leader == Leader::FirstBody {
                described.motion = Motion::Keyframed;
            }
        }
        system
    }

    /// Lets the whole thing go along with its first body, if that can fall and nothing holds it.
    fn go_along(&mut self, physics: &dyn BodyWorld) {
        const LEADS: TieFlags = TieFlags::TELLS.union(TieFlags::MOVES_PLACE);
        let Some(first) = self.first_tied(0) else { return };
        if self.motion(physics, first) != Some(Motion::Dynamic) || self.is_anchored(first) {
            return;
        }
        if first == 0 {
            self.parts[0].link.flags_mut().into_iter().for_each(|flags| flags.insert(LEADS));
            return;
        }
        let offset = self.parts[first].world.inverse() * self.parts[0].world;
        self.parts[0].link = Link::Along { part: first, offset, flags: LEADS };
    }
}

impl Link {
    fn flags_mut(&mut self) -> Option<&mut TieFlags> {
        match self {
            Self::None => None,
            Self::Body(tie) => Some(&mut tie.flags),
            Self::Along { flags, .. } => Some(flags),
        }
    }
}

impl Part {
    /// Where it is, relative to what it hangs on.
    pub fn place(&self) -> &Transform {
        &self.place
    }

    /// Where it is in the world, since the last update.
    pub fn world(&self) -> &Transform {
        &self.world
    }

    /// What it hangs on, by its index.
    pub fn parent(&self) -> Option<usize> {
        self.parent
    }

    /// How it belongs together with the body that moves it or that it moves.
    pub fn flags(&self) -> TieFlags {
        match self.link {
            Link::None => TieFlags::empty(),
            Link::Body(tie) => tie.flags,
            Link::Along { flags, .. } => flags,
        }
    }

    fn flags_mut(&mut self) -> Option<&mut TieFlags> {
        self.link.flags_mut()
    }
}

/// Where the body of an object belongs. Bodies have no size of their own.
fn pose_of(world: &Transform) -> Pose {
    Pose { position: world.translation, rotation: Quat::from_mat3(&world.rotation).normalize() }
}
