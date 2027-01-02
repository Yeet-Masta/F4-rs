//! Parts of bodies by what they are, and the bodies of those whose race names none.

use crate::{
    Form, FormId, Forms, Link,
    actor_value::{ActorValue, ActorValueKind},
    body::{BodyPart, BodyParts},
    effect::ArtObject,
};

/// The body of races that name none, by its number in every game.
const USUAL: FormId = FormId(0x1d);
/// The body of the player.
const OF_PLAYER: FormId = FormId(0x1c);

impl BodyParts {
    /// The parts of races that name none. Without a record for them, they have no parts.
    pub fn usual(forms: &Forms) -> Option<&Form<Self>> {
        forms.body_parts.get(USUAL)
    }

    /// The parts of the player's body, if they are not those of the race.
    pub fn of_player(forms: &Forms) -> Option<&Form<Self>> {
        forms.body_parts.get(OF_PLAYER)
    }

    /// The part of this [kind](crate::body::BodyPartNumbers::kind), such as the head.
    pub fn part(&self, kind: u8) -> Option<&BodyPart> {
        self.parts.iter().find(|part| part.numbers.kind == kind)
    }

    /// The part with this condition. If several have it, the one with the lowest kind.
    pub fn part_with_condition(&self, condition: Link<ActorValue>) -> Option<&BodyPart> {
        let parts = self.parts.iter().filter(|part| part.numbers.actor_value == Some(condition));
        parts.min_by_key(|part| part.numbers.kind)
    }
}

impl BodyPart {
    /// Whether the part can be crippled: its value is a [condition](ActorValueKind::Condition), and not health or the
    /// like.
    pub fn can_be_crippled(&self, forms: &Forms) -> bool {
        let value = self.numbers.actor_value.and_then(|value| forms.get(value));
        value.is_some_and(|value| value.data.kind == ActorValueKind::Condition)
    }

    /// The effects that end when the part is healed: those that show what it has while it is
    /// [crippled](crate::body::BodyPartNumbers::crippled_art), the last one first.
    ///
    /// `shown` are the effects with a model on this actor, each with what it shows.
    pub fn effects_of_wound<K>(&self, shown: impl IntoIterator<Item = (K, Option<Link<ArtObject>>)>) -> Vec<K> {
        let Some(art) = self.numbers.crippled_art else { return Vec::new() };
        let mut effects: Vec<_> =
            shown.into_iter().filter(|(_, shown)| *shown == Some(art)).map(|(effect, _)| effect).collect();
        effects.reverse();
        effects
    }
}
