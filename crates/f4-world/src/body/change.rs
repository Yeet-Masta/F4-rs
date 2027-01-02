//! What can be changed about all bodies of a thing, or of a part of it.

use f4_physics::{Change, Filter, Motion, Velocity};
use glam::Vec3;

use super::{Bodies, BodyWorld, Link, TieFlags, pose_of};

/// What a new velocity does to the one that a body has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Velocities {
    /// It is added.
    #[default]
    Add,
    /// It takes its place.
    Replace,
}

impl Bodies {
    /// What the body of an object collides with. Outside of the world of physics, that is what the mesh says.
    pub fn filter(&self, physics: &dyn BodyWorld, part: usize) -> Option<Filter> {
        let known = self.body(physics, part).and_then(|body| physics.body(body)).map(|state| state.filter);
        known.or_else(|| Some(self.described(part)?.filter))
    }

    /// Lets the bodies of an object and of all that is below it collide with other things.
    ///
    /// Each gets what `change` makes of what it has, such as another [layer](Filter::layer) or [group](Filter::group).
    pub fn change_filter(&self, physics: &mut dyn BodyWorld, part: usize, change: impl Fn(Filter) -> Filter) {
        for part in self.tied_below(part) {
            if let Some((body, filter)) = self.body(physics, part).zip(self.filter(physics, part)) {
                physics.change(body, Change::Filter(change(filter)));
            }
        }
    }

    /// Lets objects and bodies follow each other from an object down, or not any more.
    pub fn set_following(&mut self, part: usize, follows: bool) {
        for part in self.below(part) {
            if let Link::Body(tie) = &mut self.parts[part].link {
                tie.flags.set(TieFlags::FOLLOWS, follows);
            }
        }
    }

    /// Lets one object and its body follow each other, or not any more, whatever hangs on it.
    pub fn set_part_following(&mut self, part: usize, follows: bool) {
        if let Some(Link::Body(tie)) = self.parts.get_mut(part).map(|part| &mut part.link) {
            tie.flags.set(TieFlags::FOLLOWS, follows);
        }
    }

    /// Says whether an animation [moves](TieFlags::ANIMATED) the object of a body, as it does with the bones of somebody
    /// who has a ragdoll.
    pub fn set_animated(&mut self, part: usize, is_animated: bool) {
        if let Some(Link::Body(tie)) = self.parts.get_mut(part).map(|part| &mut part.link) {
            tie.flags.set(TieFlags::ANIMATED, is_animated);
        }
    }

    /// Changes how fast all bodies that can fall move, from an object down.
    pub fn set_velocity(&self, physics: &mut dyn BodyWorld, part: usize, linear: Vec3, how: Velocities) {
        self.change_speed(physics, part, |now| Velocity { linear: how.make(now.linear, linear), ..now });
    }

    /// Changes how fast all bodies that can fall turn, from an object down.
    pub fn set_spin(&self, physics: &mut dyn BodyWorld, part: usize, angular: Vec3, how: Velocities) {
        self.change_speed(physics, part, |now| Velocity { angular: how.make(now.angular, angular), ..now });
    }

    fn change_speed(&self, physics: &mut dyn BodyWorld, part: usize, change: impl Fn(Velocity) -> Velocity) {
        for part in self.tied_below(part) {
            let Some(body) = self.body(physics, part) else { continue };
            if let Some(state) = physics.body(body).filter(|state| state.motion == Motion::Dynamic) {
                physics.change(body, Change::Velocity(change(state.velocity)));
            }
        }
    }

    /// Lets the bodies of an object and of all that is below it go to their objects with the next
    /// [`update`](Self::update), wherever they are. Something that was put somewhere else needs this.
    pub fn jump(&mut self, physics: &dyn BodyWorld, part: usize) {
        for part in self.below(part) {
            if self.body(physics, part).is_some() {
                self.parts[part].flags_mut().into_iter().for_each(|flags| flags.insert(TieFlags::JUMPS));
            }
        }
    }

    /// Puts the bodies of an object and of all that is below it to where their objects are, at once.
    pub fn put(&self, physics: &mut dyn BodyWorld, part: usize) {
        for part in self.tied_below(part) {
            if let Some(body) = self.body(physics, part) {
                physics.change(body, Change::Pose(pose_of(&self.parts[part].world)));
            }
        }
    }

    /// Puts a body to where its object is by its own [place](Self::set_place), once, although they do not follow each
    /// other otherwise.
    pub fn put_apart(&mut self, physics: &mut dyn BodyWorld, part: usize) {
        let Some(flags) = self.parts.get_mut(part).and_then(|part| part.flags_mut()) else { return };
        flags.insert(TieFlags::JUMPS | TieFlags::FOLLOWS);
        self.update_part(physics, part, super::Times::default());
        if let Some(flags) = self.parts[part].flags_mut() {
            flags.remove(TieFlags::JUMPS);
            flags.set(TieFlags::FOLLOWS, flags.contains(TieFlags::FOLLOWS_LATER));
        }
    }

    /// Whether the front of an object, or of the first one, looks up. This is how one sees on which side somebody lies.
    pub fn looks_up(&self, part: usize) -> bool {
        self.parts.get(part).is_some_and(|part| part.world.rotation.y_axis.z > 0.0)
    }

    /// Whether the left side of an object looks up.
    pub fn left_is_up(&self, part: usize) -> bool {
        self.parts.get(part).is_some_and(|part| part.world.rotation.z_axis.z > 0.0)
    }

    /// Lets go of all bodies, so that nothing in the mesh collides any more.
    pub fn forget_bodies(&mut self, physics: &mut dyn BodyWorld) {
        self.leave(physics);
        self.systems.clear();
        for part in &mut self.parts {
            part.link = Link::None;
        }
    }
}

impl Velocities {
    fn make(self, now: Vec3, new: Vec3) -> Vec3 {
        match self {
            Self::Add => now + new,
            Self::Replace => new,
        }
    }
}
