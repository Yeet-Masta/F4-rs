//! Spells that the player has from the start, and all that one could have.

use f4_core::settings::settings;
use f4_forms::{
    Form, FormId, Forms, Link,
    magic::{Spell, SpellKind},
    person::Person,
};

settings! {
    /// Which spells the player has from the start.
    pub struct StartSpells {
        /// The least that they need of the skill of a spell.
        least_skill: i32 = Game("iPCStartSpellSkillLevel", 30),
    }
}

fn is_for_start(spell: &Spell) -> bool {
    /// The flag of a spell for the start.
    const FOR_START: u32 = 1 << 17;
    spell.flags & FOR_START != 0
}

impl StartSpells {
    /// Takes the spells for the start away from a person, and gives those that they have to learn instead.
    ///
    /// `skill` says how good they are at the skill that a spell needs, or nothing if it needs none.
    pub fn begin(
        &self,
        person: &mut Person,
        skill: impl Fn(&Form<Spell>) -> Option<f32>,
        forms: &Forms,
    ) -> Vec<Link<Spell>> {
        let of_start = |id: FormId| forms.spells.get(id).is_some_and(|spell| is_for_start(&spell.data));
        person.spells.retain(|spell| !spell.is_some_and(|spell| of_start(spell.id)));
        let can_learn = |spell: &&Form<Spell>| {
            is_for_start(&spell.data) && skill(spell).is_none_or(|skill| super::truncated(skill) >= self.least_skill)
        };
        forms.spells.iter().filter(can_learn).map(|spell| Link::new(spell.id)).collect()
    }
}

/// Every spell and power that somebody can use by themselves, for whoever wants to try them all.
pub fn all_usable(forms: &Forms) -> impl Iterator<Item = Link<Spell>> {
    let usable = |spell: &&Form<Spell>| {
        matches!(spell.data.kind, Some(SpellKind::Spell | SpellKind::Power | SpellKind::LesserPower))
    };
    forms.spells.iter().filter(usable).map(|spell| Link::new(spell.id))
}
