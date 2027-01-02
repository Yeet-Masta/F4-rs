//! Magic, as far as fights look at it.

use f4_forms::{
    Any, Link,
    actor_value::ActorValue,
    magic::{Casting, Delivery, MagicEffect},
    projectile::Projectile,
};

/// Some magic: a spell, what a staff casts, or a potion.
///
/// Whoever knows the rules of magic fills it in. In this program that is `f4_gameplay::magic::MagicItem`.
#[derive(Clone, Debug)]
pub struct KnownMagic<'a> {
    /// The spell, the enchantment of the staff, or the potion.
    pub form: Link<Any>,
    /// How long it works.
    pub casting: Option<Casting>,
    /// Whom it reaches.
    pub delivery: Option<Delivery>,
    /// How long it takes to cast it, in seconds.
    pub charge_seconds: f32,
    /// Whether it is cast at once, without a hand.
    pub is_instant: bool,
    /// Whether it reaches people through walls.
    pub ignores_walls: bool,
    /// What flies with its main effect.
    pub projectile: Option<Link<Projectile>>,
    /// What it does. Fights know effects by their place here.
    pub effects: Vec<KnownEffect<'a>>,
}

/// One effect of some magic.
#[derive(Clone, Copy, Debug)]
pub struct KnownEffect<'a> {
    /// Its record.
    pub base: &'a MagicEffect,
    /// Whether it belongs to those that change an actor value.
    pub changes_value: bool,
    /// The actor value that it changes, also if only its archetype says which one.
    pub value: Option<Link<ActorValue>>,
    /// The other actor value that it changes.
    pub second_value: Option<Link<ActorValue>>,
    /// What protects from it.
    pub resistance: Option<Link<ActorValue>>,
    /// How strong it is. 0 if that does not count.
    pub magnitude: f32,
    /// The size of its area in feet. 0 if that does not count.
    pub area: i32,
    /// How long it works, in seconds. 0 if that does not count.
    pub duration: i32,
    /// What it adds to the cost of the magic.
    pub cost: f32,
}

impl KnownMagic<'_> {
    /// Whether it works for as long as somebody casts it.
    pub fn is_held(&self) -> bool {
        self.casting == Some(Casting::WhileHeld)
    }

    /// Whether whoever casts it has it work on themselves.
    pub fn is_for_oneself(&self) -> bool {
        self.delivery == Some(Delivery::Caster)
    }

    /// Whether any of its effects is hostile.
    pub fn is_hostile(&self) -> bool {
        self.effects.iter().any(KnownEffect::is_hostile)
    }
}

impl KnownEffect<'_> {
    /// Whether whom it hits takes it as an attack.
    pub fn is_hostile(&self) -> bool {
        self.base.flags & MagicEffect::IS_HOSTILE != 0
    }
}
