//! Bodies that are held together for good, and what they weigh.

use f4_physics::{BodyKey, Change, Motion};
use glam::Vec3;

use super::{Bodies, BodyWorld, follow::is_first};

/// What bodies weigh that were joined.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum JoinedMass {
    /// As much as the first one did.
    First,
    /// As much as all of them by their meshes.
    Anew,
    /// As much as all of them did before, also if somebody had changed that.
    #[default]
    Sum,
}

impl Bodies {
    /// Joins the bodies of an object and of all that is below it, so that they move as one. The first one is what the
    /// others are joined to, and joints between them let go.
    ///
    /// This is how somebody who is paralyzed turns stiff.
    pub fn join(&self, physics: &mut dyn BodyWorld, part: usize, mass: JoinedMass) {
        let sum: f32 = self.tied_below(part).map(|part| self.mass(physics, part)).sum();
        let bodies = self.bodies_below(physics, part);
        let [first, others @ ..] = bodies.as_slice() else { return };
        if others.is_empty() {
            return;
        }
        physics.hold_joints(&bodies, false);
        physics.attach(*first, others);
        let mass = match mass {
            JoinedMass::First => return,
            JoinedMass::Anew => own_mass_of_all(physics, *first),
            JoinedMass::Sum => sum,
        };
        physics.weigh(*first);
        physics.change(*first, Change::Mass(mass));
    }

    /// Lets the bodies of an object and of all that is below it move by themselves again, after they were
    /// [joined](Self::join). Each weighs what its mesh says, if it `forgets` what was changed about that.
    pub fn take_apart(&self, physics: &mut dyn BodyWorld, part: usize, forgets: bool) {
        let bodies = self.bodies_below(physics, part);
        if bodies.len() < 2 {
            return;
        }
        physics.hold_joints(&bodies, true);
        for &body in &bodies {
            physics.detach(body);
        }
        if forgets {
            for body in bodies {
                let mass = physics.own_mass(body);
                if physics.body(body).is_some_and(|state| state.motion == Motion::Dynamic) {
                    physics.change(body, Change::Mass(mass));
                }
            }
        }
    }

    /// What can move the body of an object. Outside of the world of physics, that is what the mesh says.
    pub fn motion(&self, physics: &dyn BodyWorld, part: usize) -> Option<Motion> {
        let known = self.body(physics, part).and_then(|body| physics.body(body)).map(|state| state.motion);
        known.or_else(|| Some(self.described(part)?.motion))
    }

    /// Lets something else move the body of an object.
    ///
    /// Only what weighs something by its mesh can fall. Of bodies that are joined, the first one decides, and then all of
    /// them fall, with the mass of all.
    pub fn set_motion(&self, physics: &mut dyn BodyWorld, part: usize, motion: Motion) {
        let Some((body, now)) = self.body(physics, part).and_then(|body| Some((body, physics.body(body)?.motion)))
        else {
            return;
        };
        if now == motion {
            return;
        }
        if motion != Motion::Dynamic || now == Motion::Fixed {
            physics.change(body, Change::Motion(motion));
            return;
        }
        if physics.own_mass(body) <= 0.0 || !is_first(physics, body) {
            return;
        }
        let mass = Change::Mass(own_mass_of_all(physics, body));
        physics.change(body, mass);
        if physics.held_with(body).len() > 1 {
            physics.weigh(body);
            physics.change(body, mass);
        }
    }

    /// The same for the bodies of an object and of all that is below it.
    pub fn set_motion_below(&self, physics: &mut dyn BodyWorld, part: usize, motion: Motion) {
        for part in self.tied_below(part) {
            self.set_motion(physics, part, motion);
        }
    }

    /// What the body of an object weighs, in kilograms. Of bodies that are joined, the first one weighs as much as all,
    /// and the others nothing. What only the game can move weighs nothing either.
    pub fn mass(&self, physics: &dyn BodyWorld, part: usize) -> f32 {
        match self.body(physics, part) {
            Some(body) if is_first(physics, body) => mass(physics, body),
            Some(_) => 0.0,
            None => self.described(part).map_or(0.0, |body| body.mass.kilograms * self.size.powi(3)),
        }
    }

    /// Makes all bodies that can fall so many times as heavy, from an object down.
    pub fn scale_mass(&self, physics: &mut dyn BodyWorld, part: usize, factor: f32) {
        if factor <= 0.0 {
            return;
        }
        for part in self.tied_below(part) {
            let mass = self.mass(physics, part) * factor;
            if let Some(body) = self.body(physics, part).filter(|_| mass > 0.0) {
                physics.change(body, Change::Mass(mass));
            }
        }
    }

    /// The center of mass of all bodies from an object down, and how much they weigh. What only notices others does not
    /// count.
    pub fn center_of_mass(&self, physics: &dyn BodyWorld, part: usize) -> (Vec3, f32) {
        let solid = self.tied_below(part).filter(|&part| self.described(part).is_some_and(|body| !body.is_trigger));
        let bodies = solid.filter_map(|part| self.body(physics, part)).filter(|&body| is_first(physics, body));
        bodies.fold((Vec3::ZERO, 0.0), |(center, sum), body| {
            let (own, sum) = (mass(physics, body), sum + mass(physics, body));
            let part = if sum > 0.0 { own / sum } else { 0.0 };
            let own_center = physics.body(body).map_or(center, |state| state.center);
            (center + (own_center - center) * part, sum)
        })
    }

    /// Whether any joint holds the body of an object.
    pub fn is_jointed(&self, part: usize) -> bool {
        self.joints_of(part).next().is_some()
    }

    /// Whether a joint holds the body of an object to the first body of its system.
    ///
    /// The original takes that one for what stands still, as the post of a sign.
    pub fn is_anchored(&self, part: usize) -> bool {
        let own = self.tie(part).map(|tie| tie.body);
        self.joints_of(part).any(|(first, second)| Some(first) == own && second == Some(0))
    }

    /// Whether the body of an object is the first one of a joint, and so hangs on the second one or on the world.
    pub fn hangs(&self, part: usize) -> bool {
        let own = self.tie(part).map(|tie| tie.body);
        self.joints_of(part).any(|(first, _)| Some(first) == own)
    }

    fn joints_of(&self, part: usize) -> impl Iterator<Item = (usize, Option<usize>)> + use<'_> {
        let tie = self.tie(part);
        let joints = tie.map(|tie| self.systems[tie.system].system.joints.as_slice()).unwrap_or_default();
        let own = tie.map(|tie| tie.body);
        joints.iter().map(|joint| joint.bodies).filter(move |&(first, second)| Some(first) == own || second == own)
    }
}

/// Joins bodies of any things to another one, such as a scope to a weapon. All together weigh what their meshes say.
pub fn attach(physics: &mut dyn BodyWorld, target: BodyKey, others: &[BodyKey]) {
    if others.is_empty() {
        return;
    }
    physics.attach(target, others);
    if physics.body(target).is_none_or(|state| state.motion != Motion::Dynamic) {
        return;
    }
    let mass = own_mass_of_all(physics, target);
    physics.weigh(target);
    physics.change(target, Change::Mass(mass));
}

/// All bodies that have to go along if one is put somewhere else: what it is joined with, what joints hold to it, and
/// what is connected to those.
pub fn connected(physics: &dyn BodyWorld, body: BodyKey) -> Vec<BodyKey> {
    let mut found = vec![body];
    let mut next = 0;
    while let Some(&body) = found.get(next) {
        for other in physics.held_with(body).into_iter().chain(physics.joined_with(body)) {
            if !found.contains(&other) {
                found.push(other);
            }
        }
        next += 1;
    }
    found.remove(0);
    found
}

/// What a body weighs with all that it is joined with, if anything but the game moves it.
fn mass(physics: &dyn BodyWorld, body: BodyKey) -> f32 {
    let state = physics.body(body).filter(|state| state.motion == Motion::Dynamic);
    state.map_or(0.0, |state| state.kilograms)
}

/// What a body and all that it is joined with weigh by their meshes.
fn own_mass_of_all(physics: &dyn BodyWorld, body: BodyKey) -> f32 {
    physics.held_with(body).into_iter().map(|body| physics.own_mass(body)).sum()
}
