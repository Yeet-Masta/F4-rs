//! How a deadly blow pushes a body.

use f4_core::{formulas::hits::DeathForce, maths, settings::settings};
use glam::Vec3;

/// The push that waits for somebody's death.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeathPush {
    /// How strong it is. [`PushRules::no_force`] stands for none.
    pub force: f32,
    /// Where it goes, as a unit vector, or zero if nobody has said so.
    pub direction: Vec3,
    /// Whether blows push the body at all.
    pub is_allowed: bool,
}

impl Default for DeathPush {
    /// That of somebody at whom nobody looks closely.
    fn default() -> Self {
        Self { force: 1.0, direction: Vec3::ZERO, is_allowed: true }
    }
}

impl DeathPush {
    /// Lets the push go this way, whatever the length of `direction`.
    pub fn aim(&mut self, direction: Vec3) {
        self.direction = maths::direction(direction);
    }

    /// Forgets the force, but not the direction.
    pub fn clear(&mut self, rules: &PushRules) {
        self.force = rules.no_force;
    }
}

settings! {
    /// How blows push bodies.
    pub struct PushRules {
        /// The force that stands for none.
        no_force: f32 = Ini("fDeathForceCleared:Combat", 1.0),
        /// What each point of mass counts for.
        mass_factor: f32 = Game("fDeathForceMassMult", 0.15),
        /// What a body without mass counts for.
        mass_base: f32 = Game("fDeathForceMassBase", 3.0),
    }
}

/// A deadly blow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blow {
    /// Its damage.
    pub damage: f32,
    /// What its force is multiplied with.
    pub factor: f32,
    /// Where it was going.
    pub direction: Vec3,
    /// Where it hit.
    pub place: Vec3,
    /// Whether it was a shot, and not a strike.
    pub is_ranged: bool,
    /// Whether somebody is known to have dealt it.
    pub has_attacker: bool,
}

impl Blow {
    /// From where the blow pushes the whole body, and how strongly. It works like a blast at a place far behind the
    /// one that was hit, so that all limbs fly about the same way.
    pub fn push(&self, mass: f32, forces: &DeathForce, rules: &PushRules) -> (Vec3, f32) {
        /// How far away the blast is for strikes, in game units.
        const BEHIND_STRIKE: f32 = 1024.0;
        /// The same for shots, and for what nobody did.
        const BEHIND_SHOT: f32 = 2048.0;

        let distance = if !self.is_ranged && self.has_attacker { BEHIND_STRIKE } else { BEHIND_SHOT };
        let source = self.place + maths::direction(-self.direction) * distance;
        let lightness = 1.0 / (mass * rules.mass_factor + rules.mass_base);
        (source, forces.of(self.damage, self.is_ranged) * self.factor * lightness)
    }
}
