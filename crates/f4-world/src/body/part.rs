//! Parts of a thing that come off, and bodies that get another object.

use std::sync::Arc;

use f4_core::maths::Transform;
use f4_physics::{System, body::Joint};

use super::{Added, Bodies, BodyWorld, Link, Part, Tie, TieFlags};

impl Bodies {
    /// Takes an object off with all that is below it, such as a limb. It stays where it is in the world, and hangs on
    /// nothing any more.
    ///
    /// Its bodies are taken out of the world of physics. What comes off has bodies of its own, just like them, which come
    /// into the world with [`enter`](Self::enter). Joints between them stay, and those to the rest of the thing are gone.
    #[must_use]
    pub fn split_off(&mut self, physics: &mut dyn BodyWorld, part: usize) -> Self {
        let below = self.below(part);
        let bodies: Vec<_> = below.clone().filter_map(|part| self.body(physics, part)).collect();
        for &body in &bodies {
            physics.sever(body);
        }
        physics.hide(&bodies);

        let mut systems = Vec::new();
        let mut parts: Vec<_> = self.parts[below.clone()].to_vec();
        for (index, old) in self.systems.iter().enumerate() {
            let ties = parts.iter().filter_map(|part| if let Link::Body(tie) = part.link { Some(tie) } else { None });
            let bodies: Vec<_> = ties.filter(|tie| tie.system == index).map(|tie| tie.body).collect();
            if bodies.is_empty() {
                continue;
            }
            let ties =
                parts.iter_mut().filter_map(|part| if let Link::Body(tie) = &mut part.link { Some(tie) } else { None });
            for (place, tie) in ties.filter(|tie| tie.system == index).enumerate() {
                // No new number is higher than an old one, so none is taken for that of a system that is still to come.
                *tie = Tie { system: systems.len(), body: place, ..*tie };
            }
            systems.push(Added { system: Arc::new(part_of(&old.system, &bodies)), key: None });
        }
        for (place, own) in parts.iter_mut().enumerate() {
            own.parent = if place == 0 { None } else { own.parent.map(|parent| parent - below.start) };
            if let Link::Along { part: leader, .. } = &mut own.link {
                match leader.checked_sub(below.start).filter(|leader| *leader < below.len()) {
                    Some(there) => *leader = there,
                    None => own.link = Link::None,
                }
            }
        }
        if let Some(first) = parts.first_mut() {
            first.place = first.world;
        }
        for own in &mut self.parts[below.clone()] {
            own.link = Link::None;
        }
        for own in &mut self.parts {
            if matches!(own.link, Link::Along { part, .. } if below.contains(&part)) {
                own.link = Link::None;
            }
        }
        Self { parts, systems, size: self.size }
    }

    /// Takes the bodies of an object and of all that is below it out of the world of physics, and lets go of them.
    pub fn drop_bodies(&mut self, physics: &mut dyn BodyWorld, part: usize) {
        drop(self.split_off(physics, part));
    }

    /// Ties the first body to the first object, such as that of an arrow, whose tip has the body in its mesh.
    ///
    /// The object that had the body goes to where the one is that it hangs on, and its size stays.
    pub fn tie_first_to_root(&mut self) {
        let Some(first) = self.first_tied(0).filter(|first| *first != 0) else { return };
        self.parts[0].link = std::mem::take(&mut self.parts[first].link);
        let place = &mut self.parts[first].place;
        *place = Transform { scale: place.scale, ..Transform::IDENTITY };
    }

    /// Gives all bodies to the objects of another thing with the same objects, such as the same limb in another state.
    /// What the other one had is gone.
    ///
    /// Two objects belong together if they are at the same place among the children of their parents. Bodies whose objects
    /// have other names there are gone too.
    pub fn hand_over(&mut self, physics: &mut dyn BodyWorld, to: &mut Self) {
        to.forget_bodies(physics);
        let (mut pairs, mut next) = (vec![(0, 0)], 0);
        while let Some(&(from, other)) = pairs.get(next) {
            let children = self.children(from).zip(to.children(other));
            pairs.extend(children);
            next += 1;
        }
        let links: Vec<_> = self.parts.iter_mut().map(|part| std::mem::take(&mut part.link)).collect();
        let is_known = |part: &(usize, usize)| part.0 < links.len() && part.1 < to.parts.len();
        let pairs: Vec<_> = pairs.into_iter().filter(is_known).collect();
        for &(from, other) in &pairs {
            if self.parts[from].name != to.parts[other].name {
                continue;
            }
            to.parts[other].link = match links[from] {
                Link::Along { part, offset, flags } => match pairs.iter().find(|(from, _)| *from == part) {
                    Some(&(_, part)) => Link::Along { part, offset, flags },
                    None => Link::None,
                },
                link @ (Link::None | Link::Body(_)) => link,
            };
        }
        to.systems = std::mem::take(&mut self.systems);
        to.size = self.size;
    }

    /// What hangs directly on an object.
    fn children(&self, part: usize) -> impl Iterator<Item = usize> + use<'_> {
        let below = self.parts.iter().enumerate();
        below.filter(move |(_, other)| other.parent == Some(part)).map(|(index, _)| index)
    }

    /// Ties an object to a body that no mesh says, such as the box around a trap. It comes into the world with
    /// [`enter`](Self::enter).
    pub fn tie_to(&mut self, part: usize, body: f4_physics::Body) {
        let Some(Part { link, .. }) = self.parts.get_mut(part) else { return };
        *link = Link::Body(Tie { system: self.systems.len(), body: 0, flags: TieFlags::FOLLOWS });
        self.systems.push(Added { system: Arc::new(System { bodies: vec![body], joints: Vec::new() }), key: None });
    }
}

/// Some bodies of a system by their indices, in this order, with the joints that hold two of them together.
fn part_of(system: &System, bodies: &[usize]) -> System {
    let place = |body: usize| bodies.iter().position(|&wanted| wanted == body);
    let joint = |joint: &Joint| {
        let (first, second) = joint.bodies;
        Some(Joint { bodies: (place(first)?, Some(place(second?)?)), ..*joint })
    };
    System {
        bodies: bodies.iter().filter_map(|&body| system.bodies.get(body)).cloned().collect(),
        joints: system.joints.iter().filter_map(joint).collect(),
    }
}
