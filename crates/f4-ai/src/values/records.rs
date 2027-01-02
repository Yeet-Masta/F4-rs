//! What the records say about somebody's values.

use f4_forms::{
    Link,
    actor_value::ActorValue,
    class::{Class, Properties},
    person::{Person, PersonStats},
    race::Race,
};

use super::{Known, Traits};

/// The records that somebody's values come from.
#[derive(Clone, Copy, Debug)]
pub struct Records<'a> {
    /// The person, with what comes from templates.
    pub person: &'a Person,
    /// The race that is in the record of the person.
    pub race: Option<&'a Race>,
    /// The class.
    pub class: Option<&'a Class>,
}

impl Records<'_> {
    /// What they say about a value, where `traits` are those of the value.
    ///
    /// People whose health and action points follow from class and level have them ready in their record. All else
    /// is the sum of what person, race and class say.
    pub fn value(&self, value: Link<ActorValue>, traits: Traits) -> f32 {
        let stats = &self.person.stats;
        if stats.flags & PersonStats::HAS_AUTOMATIC_STATS != 0 && traits.contains(Traits::AUTOMATIC) {
            return match Known::of(value) {
                Some(Known::Health) => f32::from(stats.health),
                Some(Known::ActionPoints) => f32::from(stats.action_points),
                _ => 0.0,
            };
        }
        let behavior = &self.person.behavior;
        let own = match Known::of(value) {
            Some(Known::Aggression) => f32::from(behavior.aggression),
            Some(Known::Assistance) => f32::from(behavior.assistance),
            Some(Known::Confidence) => f32::from(behavior.confidence),
            Some(Known::Energy) => f32::from(behavior.energy),
            Some(Known::Morality) => f32::from(behavior.morality),
            _ => property(&self.person.properties, value),
        };
        let race = self.race.map_or(0.0, |race| property(&race.properties, value));
        let class = self.class.map_or(0.0, |class| property(&class.properties, value));
        own + race + class
    }
}

/// What a list of properties says about a value, or 0.
fn property(properties: &Properties, value: Link<ActorValue>) -> f32 {
    properties.0.iter().find(|(link, _)| *link == value).map_or(0.0, |&(_, number)| number)
}
