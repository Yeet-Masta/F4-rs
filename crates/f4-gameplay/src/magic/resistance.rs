//! What is left of magic for somebody who resists it.

use f4_core::formulas::damage::{Resistance, Resistances, part_let_through_percentage};
use f4_forms::{
    Form, FormId, Forms, Link,
    actor_value::{ActorValue, ActorValueKind},
};

use super::{Effect, MagicItem};

/// Resistances that the game itself defines.
mod value {
    use f4_forms::FormId;

    pub const DAMAGE: FormId = FormId(0x2e3);
    pub const POISON: FormId = FormId(0x2e4);
    pub const FIRE: FormId = FormId(0x2e5);
    pub const ELECTRICITY: FormId = FormId(0x2e6);
    pub const FROST: FormId = FormId(0x2e7);
    pub const MAGIC: FormId = FormId(0x2e8);
    pub const EATEN_RADIATION: FormId = FormId(0x2e9);
    pub const RADIATION: FormId = FormId(0x2ea);
    pub const ENERGY: FormId = FormId(0x2eb);
}

/// The settings for a resistance for which it matters how strong the attack is. Others are in percent.
fn by_strength(resistance: &Form<ActorValue>, settings: &Resistances) -> Option<Resistance> {
    /// The flag of an actor value that is in percent.
    const IN_PERCENT: u32 = 1 << 24;

    if resistance.data.flags & IN_PERCENT != 0 || resistance.data.kind != ActorValueKind::Resistance {
        return None;
    }
    match resistance.id {
        value::DAMAGE => Some(settings.physical),
        value::FIRE => Some(settings.fire),
        value::FROST => Some(settings.frost),
        value::ENERGY => Some(settings.energy),
        value::ELECTRICITY => Some(settings.electric),
        value::EATEN_RADIATION | value::RADIATION => Some(settings.radiation),
        value::POISON => Some(settings.poison),
        _ => None,
    }
}

impl MagicItem<'_> {
    /// The actor value that protects from all of it: one for poison, and one for everything else.
    pub fn resistance(&self) -> FormId {
        if self.is_poison() { value::POISON } else { value::MAGIC }
    }

    /// The part of an effect that gets through to somebody, from 0 to 1. `actor_value` gives their actor values.
    ///
    /// Two resistances count: that against the magic as a whole, and that against the effect. Ingredients that are food
    /// always work. So does, in the game, what somebody gets from what they wear; the caller knows that.
    pub fn part_let_through(
        &self,
        effect: &Effect<'_>,
        settings: &Resistances,
        forms: &Forms,
        actor_value: impl Fn(Link<ActorValue>) -> f32,
    ) -> f32 {
        if matches!(self.source, super::Source::Ingredient(_)) && self.is_food() {
            return 1.0;
        }
        let part = |resistance: Option<&Form<ActorValue>>| {
            let Some(resistance) = resistance else { return 1.0 };
            let points = actor_value(Link::new(resistance.id));
            match by_strength(resistance, settings) {
                Some(settings) => settings.part_let_through(effect.magnitude(), points),
                None => part_let_through_percentage(points),
            }
        };
        part(effect.resistance) * part(forms.get(Link::new(self.resistance())))
    }
}
