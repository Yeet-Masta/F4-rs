//! How explosions push what can move.

use f4_core::{
    random::Random,
    settings::{Settings, Source, Value, settings},
};
use f4_forms::explosion::Explosion as Record;
use f4_physics::BodyKey;
use glam::Vec3;

use super::{Event, Explosion, Moment, Rules, State, Thing, Touched, layer};
use crate::projectile::any_spin;

settings! {
    /// How hard the game pushes things, by what they are.
    pub struct Impulses {
        /// The factor for all.
        scale: f32 = Game("fGameplayImpulseScale", 150.0),
        /// For traps.
        trap: f32 = Game("fGameplayImpulseMultTrap", 0.15),
        /// For bodies.
        body: f32 = Game("fGameplayImpulseMultBiped", 0.2),
        /// For props.
        prop: f32 = Game("fGameplayImpulseMultProp", 0.1),
        /// For large debris.
        large_debris: f32 = Game("fGameplayImpulseMultDebrisLarge", 1.0),
        /// For everything else.
        clutter: f32 = Game("fGameplayImpulseMultClutter", 1.0),
        /// What is lighter than this is pushed less.
        least_mass: f32 = Game("fGameplayImpulseMinMass", 5.0),
    }

    /// How hard explosions push.
    pub struct PushSettings {
        /// The factor for what exploded itself.
        source_factor: f32 = Game("fExplosionSourceRefMult", 1.0),
        /// The hardest push for everything else.
        most: f32 = Game("fExplosionMaxImpulse", 8000.0),
        /// The factor for how fast things fly.
        linear: f32 = Game("fExplosionForceMultLinear", 1.0),
        /// The factor for how fast they spin.
        angular: f32 = Game("fExplosionForceMultAngular", 1.0),
        /// The highest speed that something gets, in game units in a second.
        top_speed: f32 = Ini("fMaxLinearSpeedAfterExplosion:Explosion", 2000.0),
    }
}

impl Impulses {
    /// How hard a push with this force is for something on a [layer] and with this mass.
    pub fn of(&self, force: f32, on_layer: u32, mass: f32) -> f32 {
        let mut factor = match on_layer {
            layer::TRAP => self.trap,
            layer::LIMBS | layer::DEAD_LIMBS | layer::LOOSE_LIMBS => self.body,
            layer::PROP => self.prop,
            layer::LARGE_DEBRIS => self.large_debris,
            _ => self.clutter,
        };
        if mass < self.least_mass {
            factor *= mass / self.least_mass;
        }
        self.scale * factor * force
    }
}

/// The settings for pushes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pushing {
    /// By what things are.
    pub impulses: Impulses,
    /// By explosions.
    pub explosions: PushSettings,
}

impl Settings for Pushing {
    fn visit(&mut self, visit: &mut dyn FnMut(Source, &'static str, Value<'_>)) {
        self.impulses.visit(visit);
        self.explosions.visit(visit);
    }
}

/// A body that can be pushed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Movable {
    /// The middle of its mass.
    pub middle: Vec3,
    /// Its mass.
    pub mass: f32,
}

/// A push at a body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Push {
    /// Which body.
    pub body: BodyKey,
    /// How hard and where to, in the units of mass and speed of the game.
    pub impulse: Vec3,
    /// How it makes it spin, in the same units. Physics does not let it be larger than [`MOST_SPIN`](Self::MOST_SPIN).
    pub spin: Vec3,
    /// The body is not faster than this afterwards, in game units in a second.
    pub top_speed: f32,
}

impl Push {
    /// The largest spin, in the units of physics.
    pub const MOST_SPIN: f32 = 5.0;
}

impl Explosion {
    /// Pushes everything that it touches and that can move.
    pub(super) fn push(&mut self, moment: &mut Moment<'_>) {
        for touched in &self.touched {
            if self.can_push(touched, moment)
                && let Some(movable) = moment.surroundings.movable(touched.body)
                && let Some(push) = self.push_at(touched, movable, moment.rules, moment.random)
            {
                moment.events.push(Event::Pushed(push));
            }
        }
        self.state |= State::PUSHED;
    }

    fn can_push(&self, touched: &Touched, moment: &Moment<'_>) -> bool {
        let key = touched.thing.key();
        if self.design.is(Record::PUSHES_ONLY_SOURCE) && (key.is_none() || key != self.exploded) {
            return false;
        }
        let asks = self.design.is(Record::PUSHES_ONLY_SOURCE) || touched.layer == layer::DEAD_LIMBS;
        if asks
            && let Thing::Person(who) = touched.thing
            && moment.surroundings.person(who).is_melting
        {
            return false;
        }
        (touched.is_movable || touched.layer == layer::LARGE_DEBRIS) && touched.layer != layer::WALKER
    }

    /// The push at one body: away from the explosion, and a spin in any direction. The distance does not matter.
    fn push_at(&self, touched: &Touched, movable: Movable, rules: &Rules, random: &mut Random) -> Option<Push> {
        let mut force = self.design.force;
        if force <= 0.0 {
            return None;
        }
        let Pushing { impulses, explosions } = &rules.pushing;
        let mut direction = f4_core::maths::direction(movable.middle - self.place);
        if matches!(touched.layer, layer::LIMBS | layer::DEAD_LIMBS | layer::LOOSE_LIMBS) {
            direction.z += rules.explosions.lift;
        }
        let is_source = self.exploded.is_some() && touched.thing.key() == self.exploded;
        if is_source {
            force *= explosions.source_factor;
        }
        let mut force = impulses.of(force, touched.layer, movable.mass);
        if !is_source && force >= explosions.most {
            force = explosions.most;
        }
        Some(Push {
            body: touched.body,
            impulse: direction * force * explosions.linear,
            spin: any_spin(random) * force * explosions.angular,
            top_speed: explosions.top_speed,
        })
    }
}
