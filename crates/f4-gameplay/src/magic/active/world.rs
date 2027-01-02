//! What magic has to know about whom it works on, and what it does to them.

use f4_ai::{perks::Place, values::Layer};
use f4_forms::{
    Any, FormId, Link,
    actor_value::ActorValue,
    combat::DamageType,
    condition::Conditions,
    magic::{Archetype, Spell},
    perk::Perk,
};
use f4_world::{ActorKey, ReferenceKey, events::Event};

use super::{ActiveEffect, EffectKey, Hit};
use crate::magic::Caster;

/// Who counts as dead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Death {
    /// Those who are dead or dying.
    Real,
    /// Also those who lie on the ground and cannot die.
    OrDown,
}

/// Between whom conditions are asked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Between {
    /// Who is or would be under the effect.
    pub target: ReferenceKey,
    /// Who cast it.
    pub caster: Option<ActorKey>,
    /// Whether it is cast with both hands, which a condition can ask while an effect is about to hit.
    pub with_both_hands: bool,
}

/// What perks are asked about a number of magic.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PerkQuestion {
    /// Which entries are asked.
    pub place: Place,
    /// The magic.
    pub magic: Option<FormId>,
    /// The other one: the target, if the caster is asked, and the caster, if the target is. Not all places have one.
    pub other: Option<ReferenceKey>,
    /// The kind of damage that it does.
    pub damage: Option<Link<DamageType>>,
}

/// Something about an effect that others show, play or tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// It is in the list now.
    Added,
    /// It is about to leave the list.
    Removed,
    /// Conditions turned it on or off.
    Turned,
    /// Its sound begins.
    Sounds,
    /// One begins to see it.
    Shows,
    /// Nothing is seen of it from now on.
    Vanishes,
    /// Its sound ends.
    FallsSilent,
    /// It came to its end on the player, whose screen shows that for some magic.
    RanOut,
    /// It was the last one of a drug that can make the player addicted, which the screen shows.
    ComesDown,
}

/// Everything around the effects of somebody.
///
/// Both people and objects can be under effects. The methods with an [`ActorKey`] or about values are only called for
/// people.
pub trait World {
    /// Who it is, if it is a person. Objects are not.
    fn actor(&self, who: ReferenceKey) -> Option<ActorKey>;

    /// The player.
    fn player(&self) -> Option<ActorKey>;

    /// The number by which scripts know somebody or something.
    fn id(&self, who: ReferenceKey) -> FormId;

    /// The record of a person, which several can have.
    fn base(&self, who: ActorKey) -> Option<FormId>;

    /// Whether a menu stops the time.
    fn is_paused(&self) -> bool;

    /// Whether the model is there. Before that, nothing is seen or heard of effects.
    fn has_model(&self, who: ReferenceKey) -> bool;

    /// Whether new effects can begin. People who are far away get none.
    fn can_have_effects(&self, who: ReferenceKey) -> bool;

    /// Whether nothing harms them.
    fn is_invulnerable(&self, who: ReferenceKey) -> bool;

    /// Whether they are a ghost, which most magic passes.
    fn is_ghost(&self, who: ActorKey) -> bool;

    /// Whether they are dead.
    fn is_dead(&self, who: ActorKey, which: Death) -> bool;

    /// Their level.
    fn level(&self, who: ActorKey) -> u16;

    /// What makes magic cheaper for them, which decides how much stronger it is with both hands.
    fn skills(&self, _who: ActorKey) -> Option<&dyn Caster> {
        None
    }

    /// Whether they wear or hold this.
    fn wears(&self, who: ActorKey, object: FormId) -> bool;

    /// Whether they may be hostile to somebody.
    fn can_attack(&self, who: ActorKey, target: ReferenceKey) -> bool;

    /// Whether they cast this magic at the moment.
    fn is_casting(&self, who: ActorKey, magic: FormId) -> bool;

    /// Whether they cast with both hands at the moment.
    fn casts_with_both_hands(&self, who: ActorKey) -> bool;

    /// Whether they are in a fight.
    fn is_fighting(&self, who: ActorKey) -> bool;

    /// Whether they are in water.
    fn is_in_water(&self, who: ActorKey) -> bool;

    /// The square of how far two are apart, in game units.
    fn distance_squared(&self, from: ReferenceKey, to: ReferenceKey) -> f32;

    /// A value as it is now.
    fn value(&mut self, who: ActorKey, value: Link<ActorValue>) -> f32;

    /// A value without what is only for a time.
    fn permanent_value(&mut self, who: ActorKey, value: Link<ActorValue>) -> f32;

    /// Adds to a value. `by` is who did it. See [`f4_ai::values::ActorValues::change`].
    fn change_value(&mut self, who: ActorKey, layer: Layer, value: Link<ActorValue>, amount: f32, by: Option<ActorKey>);

    /// Gives back what damage took from a value. See [`f4_ai::values::ActorValues::restore`].
    fn restore_value(&mut self, who: ActorKey, value: Link<ActorValue>, amount: f32);

    /// Brings a companion of the player who lies on the ground back to their feet, unless they still fight. Gives
    /// whether it did.
    fn help_up(&mut self, who: ActorKey) -> bool;

    /// Takes health as a hit does, with all that follows, such as anger and death.
    fn hurt(&mut self, who: ActorKey, damage: f32, by: Option<Hurt>);

    /// Whether the cheat is on with which nothing changes the values of the player for the worse.
    fn is_god(&self) -> bool;

    /// Whether conditions hold.
    fn holds(&mut self, conditions: &Conditions, between: Between) -> bool;

    /// What the perks of somebody make of a number.
    fn ask_perks(&mut self, who: ActorKey, question: PerkQuestion, number: f32) -> f32;

    /// Gives somebody a perk for as long as an effect works.
    fn lend_perk(&mut self, who: ActorKey, perk: Link<Perk>);

    /// Takes such a perk back.
    fn take_perk(&mut self, who: ActorKey, perk: Link<Perk>);

    /// A whole number from 0 to 99, each equally likely.
    fn percent(&mut self) -> u8;

    /// Somebody casts a spell at once, as hits with some kinds of damage do.
    fn cast(&mut self, caster: ActorKey, spell: Link<Any>, target: ReferenceKey);

    /// Somebody gets an addiction. This casts it on them.
    fn make_addicted(&mut self, who: ActorKey, addiction: Link<Spell>);

    /// Somebody learns from magic.
    fn learn(&mut self, who: ActorKey, skill: Link<ActorValue>, amount: f32, magic: FormId);

    /// Somebody was attacked with an effect, and may fight back.
    fn attacked(&mut self, who: ActorKey, by: ActorKey, hit: &Hit);

    /// Tells everybody who listens.
    fn tell(&mut self, event: Event);

    /// Something about an effect changed that one sees or hears.
    fn notice(&mut self, _whose: ReferenceKey, _effect: (EffectKey, &ActiveEffect), _notice: Notice) {}

    /// Whether an effect of this archetype can work on the target. Asked only for those that are not done here.
    fn accepts(&mut self, _archetype: Archetype, _target: ReferenceKey, _hit: &Hit) -> bool {
        true
    }

    /// An effect that is not done here starts. It can mark itself to end at once.
    fn start(&mut self, _effect: &mut ActiveEffect) {}

    /// Time goes by for an effect that is not done here.
    fn go_on(&mut self, _effect: &mut ActiveEffect, _seconds: f32) {}

    /// An effect that is not done here ends.
    fn finish(&mut self, _effect: &mut ActiveEffect) {}
}

/// Who takes health, and with what.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hurt {
    /// Who cast the effect.
    pub caster: ActorKey,
    /// The weapon whose enchantment it was. If it kills, that weapon may be charged again.
    pub weapon: Option<FormId>,
    /// The magic.
    pub magic: FormId,
}
