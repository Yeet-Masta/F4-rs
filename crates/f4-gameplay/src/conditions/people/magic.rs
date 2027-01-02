//! Questions about spells and effects.

use f4_ai::conditions::{
    ParameterKind::{Form, Number},
    Question,
};
use f4_forms::{
    Any, Link,
    actor_value::ActorValue,
    keyword::Keyword,
    magic::{Casting, MagicEffect, SpellKind},
    perk::Perk,
};
use f4_world::{ActorKey, ReferenceKey};

use super::{Function, Player, form, number, one, subject, two};

/// What these questions have to know.
pub trait Magic: Player {
    /// The spell that somebody has chosen for a source.
    fn chosen_spell(&self, actor: ActorKey, source: Hand) -> Option<Link<Any>>;

    /// The spell that somebody casts from a source now.
    fn cast_spell(&self, actor: ActorKey, source: Hand) -> Option<Link<Any>>;

    /// The kind of a spell or something like it.
    fn kind_of_spell(&self, spell: Link<Any>) -> Option<SpellKind>;

    /// How a spell or something like it is cast.
    fn casting(&self, spell: Link<Any>) -> Option<Casting>;

    /// Whether a spell or something like it has a keyword.
    fn spell_has_keyword(&self, spell: Link<Any>, keyword: Link<Keyword>) -> bool;

    /// The skill of the costliest effect of a spell or something like it.
    fn skill_of_spell(&self, spell: Link<Any>) -> Option<Link<ActorValue>>;

    /// The perk with which a spell costs less.
    fn perk_of_spell(&self, spell: Link<Any>) -> Option<Link<Perk>>;

    /// What something in the world is one of, if that is magic. The game puts a spell into the world for the entries of
    /// perks that are about it.
    fn magic_in_world(&self, reference: ReferenceKey) -> Option<MagicInWorld>;

    /// Whether somebody knows a spell, or has it by their base or race.
    fn has_spell(&self, actor: ActorKey, spell: Link<Any>) -> bool;

    /// Whether an effect works on somebody.
    fn has_effect(&self, actor: ActorKey, effect: Link<MagicEffect>) -> bool;

    /// Whether an effect with a keyword works on somebody or something.
    fn has_effect_with(&self, whose: ReferenceKey, keyword: Link<Keyword>) -> bool;

    /// Whether any effect of a spell or something like it works on somebody.
    fn is_target_of(&self, actor: ActorKey, spell: Link<Any>) -> bool;

    /// Whether somebody or something has a disease.
    fn has_disease(&self, whose: ReferenceKey) -> bool;

    /// How often somebody used a spell, for effects that count that.
    fn uses_of_spell(&self, actor: ActorKey, spell: Link<Any>) -> f32;

    /// Whether somebody casts anything.
    fn is_casting(&self, actor: ActorKey) -> bool;

    /// Whether somebody casts with both hands.
    fn is_dual_casting(&self, actor: ActorKey) -> bool;

    /// Whether the effect that is asked about was cast on somebody with both hands.
    fn was_dual_cast(&self, actor: ActorKey) -> bool;

    /// Whether somebody is under the command of somebody else, such as after a spell.
    fn is_commanded(&self, actor: ActorKey) -> bool;
}

/// From where somebody casts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names say it")]
pub enum Hand {
    Left,
    Right,
    Voice,
    /// From an item, without holding a spell.
    Instant,
}

impl Hand {
    const ALL: [Self; 4] = [Self::Left, Self::Right, Self::Voice, Self::Instant];

    /// The one with the number that conditions have.
    fn from_number(number: u32) -> Option<Self> {
        Self::ALL.get(usize::try_from(number).ok()?).copied()
    }
}

/// Magic that is in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MagicInWorld {
    /// What it is.
    pub magic: Link<Any>,
    /// Whether it is a spell, and not a potion or an enchantment.
    pub is_spell: bool,
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Magic>(id: u16) -> Option<Function<W>> {
    Some(match id {
        39 => Function::<W>::whether_asked("GetDisease", |world, question| {
            question.subject.is_some_and(|whose| world.has_disease(whose))
        }),
        214 => Function::<W>::whether_asked("HasMagicEffect", |world, question| {
            subject(world, question)
                .zip(form(question, 0))
                .is_some_and(|(actor, effect)| world.has_effect(actor, effect))
        })
        .with(one(Form)),
        223 => Function::<W>::whether_asked("IsSpellTarget", |world, question| {
            subject(world, question)
                .zip(form(question, 0))
                .is_some_and(|(actor, spell)| world.is_target_of(actor, spell))
        })
        .with(one(Form)),
        264 => Function::<W>::whether_asked("HasSpell", |world, question| {
            subject(world, question).zip(form(question, 0)).is_some_and(|(actor, spell)| world.has_spell(actor, spell))
        })
        .with(one(Form)),
        552 => Function::<W>::asked("GetSpellUsageNum", |world, question| {
            subject(world, question)
                .zip(form(question, 0))
                .map_or(0.0, |(actor, spell)| world.uses_of_spell(actor, spell))
        })
        .with(one(Form)),
        570 => Function::<W>::whether_asked("HasEquippedSpell", has_spell_ready).with(one(Number)),
        571 => Function::<W>::special("GetCurrentCastingType", |world, question| casting(world, question))
            .with(one(Number)),
        595 => Function::<W>::whether_asked("IsCurrentSpell", is_chosen_spell).with(two(Form, Number)),
        596 => Function::<W>::whether_asked("SpellHasKeyword", |world, question| {
            chosen_spell(world, question)
                .zip(form(question, 1))
                .is_some_and(|(spell, keyword)| world.spell_has_keyword(spell, keyword))
        })
        .with(two(Number, Form)),
        627 => Function::<W>::whether("IsDualCasting", W::is_dual_casting),
        632 => Function::<W>::whether("IsCasting", W::is_casting),
        693 => Function::<W>::whether_asked("EPMagic_SpellHasKeyword", |world, question| {
            magic(world, question)
                .zip(form(question, 0))
                .is_some_and(|(spell, keyword)| world.spell_has_keyword(spell.magic, keyword))
        })
        .with(one(Form))
        .without_subject(),
        696 => Function::<W>::whether_asked("EPMagic_SpellHasSkill", has_skill).with(one(Form)).without_subject(),
        699 => Function::<W>::whether_asked("HasMagicEffectKeyword", |world, question| {
            question
                .subject
                .zip(form(question, 0))
                .is_some_and(|(whose, keyword)| world.has_effect_with(whose, keyword))
        })
        .with(one(Form)),
        700 => Function::<W>::whether("IsCommandedActor", W::is_commanded),
        713 => Function::<W>::whether_asked("SpellHasCastingPerk", needs_perk).with(one(Form)).without_subject(),
        724 => Function::<W>::whether("EffectWasDualCast", W::was_dual_cast),
        _ => return None,
    })
}

/// The source in the first parameter.
fn source(question: &Question<'_>) -> Option<Hand> {
    Hand::from_number(number(question, 0))
}

/// The spell that somebody has chosen for the source in the first parameter.
fn chosen_spell(world: &impl Magic, question: &Question<'_>) -> Option<Link<Any>> {
    world.chosen_spell(subject(world, question)?, source(question)?)
}

/// An enchantment does not count as a spell.
fn has_spell_ready(world: &impl Magic, question: &Question<'_>) -> bool {
    chosen_spell(world, question).is_some_and(|spell| world.kind_of_spell(spell) != Some(SpellKind::Enchantment))
}

/// Without a spell there is no answer.
fn casting(world: &impl Magic, question: &Question<'_>) -> Option<f32> {
    let (actor, source) = (subject(world, question)?, source(question)?);
    let spell = world.cast_spell(actor, source).or_else(|| world.chosen_spell(actor, source))?;
    Some(world.casting(spell).map_or(-1.0, |casting| f32::from(casting as u8)))
}

/// The original takes the spell for the source, and the source for the spell. So it is never true if the condition
/// names a spell. Without one it is true for the left hand, if that has no spell.
fn is_chosen_spell(world: &impl Magic, question: &Question<'_>) -> bool {
    let names_spell = form::<Any>(question, 0).is_some();
    !names_spell
        && number(question, 1) == 0
        && subject(world, question).is_some_and(|actor| world.chosen_spell(actor, Hand::Left).is_none())
}

/// The magic that an entry of a perk is about.
fn magic(world: &impl Magic, question: &Question<'_>) -> Option<MagicInWorld> {
    world.magic_in_world(question.subject?)
}

fn has_skill(world: &impl Magic, question: &Question<'_>) -> bool {
    magic(world, question)
        .and_then(|spell| world.skill_of_spell(spell.magic))
        .is_some_and(|skill| form(question, 0) == Some(skill))
}

fn needs_perk(world: &impl Magic, question: &Question<'_>) -> bool {
    magic(world, question)
        .filter(|spell| spell.is_spell)
        .and_then(|spell| world.perk_of_spell(spell.magic))
        .is_some_and(|perk| form(question, 0) == Some(perk))
}
