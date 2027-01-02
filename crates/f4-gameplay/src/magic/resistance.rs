//! What is left of magic for somebody who resists it.

use f4_core::formulas::damage::{Resistance, Resistances, part_let_through_percentage};
use f4_forms::{
    Form, Link,
    actor_value::{ActorValue, ActorValueKind},
};

use super::{Effect, MagicItem, Source};

/// Resistances that the game itself defines.
pub(super) mod value {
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
pub(crate) fn by_strength(resistance: &Form<ActorValue>, settings: &Resistances) -> Option<Resistance> {
    if resistance.data.kind != ActorValueKind::Resistance {
        return None;
    }
    // None of these has the flag for a resistance in percent, and plugins cannot give it to them.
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
    /// The part of an effect that gets through to somebody, from 0 to 1. `actor_value` gives their actor values.
    ///
    /// Two resistances count: that against the magic as a whole, and that against the effect. Ingredients that are food
    /// always work. In the game, so does what somebody gets from what they wear; the caller has to know that.
    pub fn part_let_through(
        &self,
        effect: &Effect<'_>,
        settings: &Resistances,
        actor_value: impl Fn(Link<ActorValue>) -> f32,
    ) -> f32 {
        if matches!(self.source, Source::Ingredient(_)) && self.is_food() {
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
        part(effect.resistance) * part(self.resistance)
    }
}

#[cfg(test)]
mod tests {
    use f4_core::formulas::damage::Resistances;
    use f4_forms::{
        Form,
        actor_value::{ActorValue, ActorValueKind},
    };

    use super::{by_strength, value};

    #[test]
    fn resistances_that_a_plugin_made_something_else_are_in_percent() {
        let fire =
            |kind| Form { id: value::FIRE, data: ActorValue { kind, ..ActorValue::default() }, ..Form::default() };
        let settings = Resistances::default();
        assert!(by_strength(&fire(ActorValueKind::Resistance), &settings).is_some());
        assert!(by_strength(&fire(ActorValueKind::Variable), &settings).is_none());
    }
}
