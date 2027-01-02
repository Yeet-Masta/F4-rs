//! Questions about life and death, and about falling and staggering.

use f4_ai::conditions::{
    ParameterKind::{Form, Number},
    Question,
};
use f4_forms::{Any, Link, keyword::LocationRefType, location::Location};
use f4_world::ActorKey;

use super::{Function, Player, form, number, one, subject, two};

/// What these questions have to know.
pub trait Life: Player {
    /// How alive somebody is.
    fn life(&self, actor: ActorKey) -> LifeState;

    /// Whether somebody is dead. Who is down for now only counts as the game decides for them.
    fn is_dead(&self, actor: ActorKey) -> bool;

    /// Whether somebody is down and will die if nobody helps.
    fn is_bleeding_to_death(&self, actor: ActorKey) -> bool;

    /// Whether somebody does not get up by themselves when they are down.
    fn stays_down(&self, actor: ActorKey) -> bool;

    /// How many hours of the game had passed when somebody died, if that is known.
    fn died_at(&self, actor: ActorKey) -> Option<f32>;

    /// How many hours of the game have passed.
    fn hours_passed(&self) -> f32;

    /// The number of the limb that the last hit on somebody hit, or -1.
    fn last_hit_limb(&self, actor: ActorKey) -> i32;

    /// Whether somebody lost the limb with this number.
    fn has_lost_limb(&self, actor: ActorKey, limb: u32) -> bool;

    /// Whether somebody cannot die.
    fn is_essential(&self, actor: ActorKey) -> bool;

    /// Whether only the player can kill somebody.
    fn is_protected(&self, actor: ActorKey) -> bool;

    /// Whether nothing can hurt somebody.
    fn is_ghost(&self, actor: ActorKey) -> bool;

    /// Whether somebody is undead.
    fn is_undead(&self, actor: ActorKey) -> bool;

    /// What knocks somebody over now.
    fn fall(&self, actor: ActorKey) -> FallState;

    /// Whether somebody staggers.
    fn is_staggered(&self, actor: ActorKey) -> bool;

    /// Whether somebody recoils from a blow.
    fn is_recoiling(&self, actor: ActorKey) -> bool;

    /// How somebody staggered last.
    fn stagger(&self, actor: ActorKey) -> Stagger;

    /// How many with this base have died.
    fn deaths(&self, base: Link<Any>) -> u32;

    /// How many of those that a location has for something are dead.
    fn deaths_at(&self, location: Link<Location>, role: Link<LocationRefType>) -> u32;

    /// The location in an alias of a quest.
    fn location_in_alias(&self, question: &Question<'_>, alias: u32) -> Option<Link<Location>>;
}

/// How alive somebody is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LifeState {
    /// Well.
    #[default]
    Alive,
    /// The animation of their death plays.
    Dying,
    /// Dead.
    Dead,
    /// Unconscious.
    Unconscious,
    /// Comes back to life.
    Reanimating,
    /// Is made anew.
    Recycling,
    /// Cannot move.
    Restrained,
    /// Down, but cannot die.
    EssentialDown,
    /// Down, and can die.
    BleedingOut,
}

/// What knocks somebody over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FallState {
    /// Nothing.
    #[default]
    Standing,
    /// An explosion.
    Blasted,
    /// It is about to be an explosion.
    AboutToBeBlasted,
    /// They are unconscious.
    Out,
    /// They are about to be unconscious.
    AboutToBeOut,
    /// It will happen soon.
    Queued,
    /// They get up again.
    GettingUp,
    /// They lie.
    Down,
    /// The rest waits for other work of the game.
    Waiting,
}

/// How somebody staggers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stagger {
    /// From where the blow came.
    pub direction: f32,
    /// How strong it was.
    pub strength: f32,
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Life>(id: u16) -> Option<Function<W>> {
    Some(match id {
        46 => Function::<W>::whether("GetDead", W::is_dead),
        84 => Function::<W>::asked("GetDeadCount", deaths).with(one(Form)).without_subject(),
        107 => Function::<W>::whether("GetKnockedState", |world, actor| {
            matches!(world.fall(actor), FallState::Out | FallState::AboutToBeOut)
        }),
        130 => Function::<W>::whether("GetDying", |world, actor| world.life(actor) == LifeState::Dying),
        237 => Function::<W>::whether("GetIsGhost", W::is_ghost),
        242 => Function::<W>::whether("GetUnconscious", |world, actor| world.life(actor) == LifeState::Unconscious),
        354 => Function::<W>::whether("IsEssential", W::is_essential),
        361 => Function::<W>::how_much("GetTimeDead", hours_dead),
        397 => Function::<W>::whether_asked("IsLimbGone", is_limb_gone).with(one(Number)),
        476 => Function::<W>::whether("IsProtected", W::is_protected),
        495 => Function::<W>::asked("GetKillingBlowLimb", |world, question| {
            subject(world, question).map_or(-1.0, |actor| world.last_hit_limb(actor) as f32)
        }),
        580 => Function::<W>::whether("IsBleedingOut", is_bleeding_out),
        591 => Function::<W>::asked("GetRefTypeDeadCount", deaths_at).with(two(Form, Form)).without_subject(),
        600 => Function::<W>::asked("GetLocationAliasRefTypeDeadCount", deaths_at_alias)
            .with(two(Number, Form))
            .without_subject(),
        694 => Function::<W>::whether("GetNoBleedoutRecovery", W::stays_down),
        701 => Function::<W>::whether("IsStaggered", W::is_staggered),
        702 => Function::<W>::whether("IsRecoiling", W::is_recoiling),
        715 => Function::<W>::whether("IsUndead", W::is_undead),
        725 => Function::<W>::asked("GetKnockStateEnum", |world, question| {
            subject(world, question).map_or(-1.0, |actor| f32::from(world.fall(actor) as u8))
        }),
        774 => Function::<W>::how_much("GetActorStaggerDirection", |world, actor| world.stagger(actor).direction),
        775 => Function::<W>::how_much("GetActorStaggerMagnitude", |world, actor| world.stagger(actor).strength),
        _ => return None,
    })
}

fn is_bleeding_out(world: &impl Life, actor: ActorKey) -> bool {
    matches!(world.life(actor), LifeState::EssentialDown | LifeState::BleedingOut) || world.is_bleeding_to_death(actor)
}

fn hours_dead(world: &impl Life, actor: ActorKey) -> f32 {
    world.died_at(actor).map_or(0.0, |then| world.hours_passed() - then)
}

fn is_limb_gone(world: &impl Life, question: &Question<'_>) -> bool {
    subject(world, question).is_some_and(|actor| world.has_lost_limb(actor, number(question, 0)))
}

fn deaths(world: &impl Life, question: &Question<'_>) -> f32 {
    form(question, 0).map_or(0.0, |base| world.deaths(base) as f32)
}

fn deaths_at(world: &impl Life, question: &Question<'_>) -> f32 {
    form(question, 0).zip(form(question, 1)).map_or(0.0, |(location, role)| world.deaths_at(location, role) as f32)
}

fn deaths_at_alias(world: &impl Life, question: &Question<'_>) -> f32 {
    world
        .location_in_alias(question, number(question, 0))
        .zip(form(question, 1))
        .map_or(0.0, |(location, role)| world.deaths_at(location, role) as f32)
}
