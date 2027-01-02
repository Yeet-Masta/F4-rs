//! Questions about actor values, levels and perks.

use f4_ai::conditions::{ParameterKind::Form, Question};
use f4_forms::{Link, actor_value::ActorValue, perk::Perk};
use f4_world::{ActorKey, ReferenceKey};

use super::{Function, Player, form, one, subject};

/// What these questions have to know.
pub trait Values: Player {
    /// An actor value of somebody or something, with all that changes it now.
    fn value(&self, whose: ReferenceKey, value: Link<ActorValue>) -> f32;

    /// An actor value as the record says it, or the last script.
    fn base_value(&self, whose: ReferenceKey, value: Link<ActorValue>) -> f32;

    /// An actor value without what changes it only for a while.
    fn permanent_value(&self, whose: ReferenceKey, value: Link<ActorValue>) -> f32;

    /// The same for the base of somebody.
    fn permanent_value_of_base(&self, actor: ActorKey, value: Link<ActorValue>) -> f32;

    /// Whether something is not there for now, as [`Reference::is_disabled`](f4_world::Reference::is_disabled) says.
    fn is_disabled(&self, reference: ReferenceKey) -> bool;

    /// How much of a value somebody has left, from 0 to 1.
    fn part_left(&self, actor: ActorKey, value: Link<ActorValue>) -> f32;

    /// How much of their health somebody has left, from 0 to 1.
    fn health_left(&self, actor: ActorKey) -> f32;

    /// The actor value of the limb of somebody that was crippled last.
    fn last_crippled(&self, actor: ActorKey) -> Option<Link<ActorValue>>;

    /// The level of somebody.
    fn level(&self, actor: ActorKey) -> u16;

    /// The level of something that is no actor, which its encounter zone decides.
    fn level_of_object(&self, reference: ReferenceKey) -> u16;

    /// The level of the encounter zone that something is in, if it is in one.
    fn level_of_zone(&self, reference: ReferenceKey) -> Option<u16>;

    /// The rank of somebody in a perk. Without the perk it is 0.
    fn perk_rank(&self, actor: ActorKey, perk: Link<Perk>) -> u8;
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Values>(id: u16) -> Option<Function<W>> {
    Some(match id {
        14 => Function::<W>::asked("GetValue", value).with(one(Form)),
        80 => Function::<W>::asked("GetLevel", level),
        277 => Function::<W>::asked("GetBaseValue", base_value).with(one(Form)),
        430 => Function::<W>::how_much("GetHealthPercentage", W::health_left),
        448 => Function::<W>::whether_asked("HasPerk", has_perk).with(one(Form)),
        494 => Function::<W>::asked("GetPermanentValue", permanent_value).with(one(Form)),
        506 => Function::<W>::asked("DialogueGetAv", value).with(one(Form)).without_subject(),
        507 => Function::<W>::whether_asked("DialogueHasPerk", has_perk).with(one(Form)).without_subject(),
        511 => Function::<W>::whether_asked("LastCrippledCondition", is_last_crippled).with(one(Form)),
        578 => Function::<W>::asked("LevelMinusPCLevel", levels_above_player),
        640 => Function::<W>::asked("GetValuePercent", part_left).with(one(Form)),
        794 => Function::<W>::whether_asked("IsEncounterAbovePlayerLevel", is_zone_above_player),
        _ => return None,
    })
}

fn value(world: &impl Values, question: &Question<'_>) -> f32 {
    question.subject.zip(form(question, 0)).map_or(0.0, |(whose, value)| world.value(whose, value))
}

fn base_value(world: &impl Values, question: &Question<'_>) -> f32 {
    question.subject.zip(form(question, 0)).map_or(0.0, |(whose, value)| world.base_value(whose, value))
}

/// The value of whoever is disabled is that of their base. What else is disabled has none.
fn permanent_value(world: &impl Values, question: &Question<'_>) -> f32 {
    let Some((whose, value)) = question.subject.zip(form(question, 0)) else { return 0.0 };
    if world.is_disabled(whose) {
        world.actor(whose).map_or(0.0, |actor| world.permanent_value_of_base(actor, value))
    } else {
        world.permanent_value(whose, value)
    }
}

fn part_left(world: &impl Values, question: &Question<'_>) -> f32 {
    subject(world, question).zip(form(question, 0)).map_or(0.0, |(actor, value)| world.part_left(actor, value))
}

fn is_last_crippled(world: &impl Values, question: &Question<'_>) -> bool {
    subject(world, question)
        .and_then(|actor| world.last_crippled(actor))
        .is_some_and(|crippled| form(question, 0) == Some(crippled))
}

fn level(world: &impl Values, question: &Question<'_>) -> f32 {
    let Some(whose) = question.subject else { return 0.0 };
    world.actor(whose).map_or_else(|| world.level_of_object(whose), |actor| world.level(actor)).into()
}

/// For what is no actor, the level counts as 0.
fn levels_above_player(world: &impl Values, question: &Question<'_>) -> f32 {
    let level = subject(world, question).map_or(0, |actor| world.level(actor));
    f32::from(level) - f32::from(world.level(world.player()))
}

fn is_zone_above_player(world: &impl Values, question: &Question<'_>) -> bool {
    question
        .subject
        .and_then(|reference| world.level_of_zone(reference))
        .is_some_and(|level| level > world.level(world.player()))
}

fn has_perk(world: &impl Values, question: &Question<'_>) -> bool {
    subject(world, question).zip(form(question, 0)).is_some_and(|(actor, perk)| world.perk_rank(actor, perk) > 0)
}
