//! What an entry of a perk says where the game asks.

use std::borrow::Cow;

use crate::{
    Any, Link,
    actor_value::ActorValue,
    condition::Conditions,
    magic::Spell,
    perk::{
        Operand, PerkChange, PerkOperation,
        place::{PerkPlace, Question},
    },
};

/// What an entry of a perk answers to something other than a number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PerkAnswer<'a> {
    /// Somebody gets what this leveled list gives for the owner of the perk, as far as these are objects.
    Items(Link<Any>),
    /// The player can do something more with an object.
    Choice(PerkChoice<'a>),
    /// This spell is cast, and not what an earlier entry said.
    Spell(Option<Link<Spell>>),
    /// This variable of the movements becomes true.
    GraphVariable(&'a str),
    /// The player sees this text, and not what an earlier entry said.
    Text(&'a str),
}

/// Something more that one can do with an object.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PerkChoice<'a> {
    /// What the player sees.
    pub title: Option<&'a str>,
    /// A spell that the player casts on the object.
    pub spell: Option<Link<Spell>>,
    /// The number by which scripts of the perk know it, if they are told.
    pub id: Option<u16>,
    /// Whether it happens as soon as the object is used, without a choice.
    pub is_automatic: bool,
    /// Whether what one usually does with the object does not happen.
    pub replaces_usual: bool,
}

/// The flag of choices that happen by themselves.
const IS_AUTOMATIC: u16 = 1 << 0;
/// The flag of choices that take the place of the usual one.
const REPLACES_USUAL: u16 = 1 << 1;

impl PerkChange {
    /// Whether it works for these, who and what the [place](PerkPlace::subjects) is about.
    ///
    /// `is_true` says whether the conditions in a list are met if they are asked about one of them. An entry with
    /// another number of lists never works.
    pub fn holds<S>(&self, subjects: &[S], mut is_true: impl FnMut(&Conditions, &S) -> bool) -> bool {
        self.conditions.len() == subjects.len()
            && self.conditions.iter().zip(subjects).all(|(conditions, subject)| is_true(conditions, subject))
    }

    /// What it answers, if the place asks for something other than a number and the entry has that.
    pub fn answer(&self) -> Option<PerkAnswer<'_>> {
        use PerkOperation as Do;

        let question = PerkPlace::new(self.place)?.question;
        Some(match (question, self.operation?, self.operand.as_ref()?) {
            (Question::Items, Do::AddItems, Operand::Items(list)) => PerkAnswer::Items((*list)?),
            (Question::Choices, Do::AddChoice, Operand::Choice { title, spell, flags }) => {
                PerkAnswer::Choice(PerkChoice {
                    title: title.as_deref(),
                    spell: *spell,
                    id: self.id_for_scripts(),
                    is_automatic: flags & IS_AUTOMATIC != 0,
                    replaces_usual: flags & REPLACES_USUAL != 0,
                })
            }
            (Question::Spell, Do::SelectSpell, Operand::Spell(spell)) => PerkAnswer::Spell(*spell),
            (Question::GraphVariable, Do::SetGraphVariable, Operand::GraphVariable(name)) if !name.is_empty() => {
                PerkAnswer::GraphVariable(name)
            }
            (Question::Text, Do::SetText, Operand::Text(text)) => PerkAnswer::Text(text.as_deref().unwrap_or_default()),
            _ => return None,
        })
    }

    /// The number by which scripts of the perk know this entry. They are told when it has changed a number or when its
    /// choice was made, but not for other answers.
    pub fn id_for_scripts(&self) -> Option<u16> {
        Some(self.id).filter(|id| *id != Self::NO_ID)
    }

    /// Whether the game asks at its place as soon as somebody gets the perk. This is so for variables of the movements,
    /// which nothing else would set.
    pub fn works_when_gained(&self) -> bool {
        matches!(self.operand, Some(Operand::GraphVariable(_)))
    }

    /// What it works with.
    ///
    /// Old records give the number of an actor value as the first end of a range. Here it is the value.
    pub fn works_with(&self) -> Option<Cow<'_, Operand>> {
        use PerkOperation::{
            AddActorValueTimes, MultiplyByActorValueTimes, MultiplyByOnePlusActorValueTimes, SetToActorValueTimes,
        };

        let operand = self.operand.as_ref()?;
        Some(match (self.operation, operand) {
            (
                Some(
                    AddActorValueTimes
                    | SetToActorValueTimes
                    | MultiplyByActorValueTimes
                    | MultiplyByOnePlusActorValueTimes,
                ),
                Operand::Range(number, factor),
            ) => {
                // Negative numbers are those of no value.
                let number = (!number.is_nan()).then(|| (*number as i32).cast_unsigned());
                Cow::Owned(Operand::ActorValue(number.and_then(ActorValue::from_old_number), *factor))
            }
            _ => Cow::Borrowed(operand),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use crate::{
        FormId, Link,
        condition::Conditions,
        perk::{Operand, PerkChange, PerkOperation},
    };

    use super::{PerkAnswer, PerkPlace};

    const ACTIVATE: u8 = 14;
    const SPELL_OF_HIT: u8 = 51;

    fn change(place: u8, operation: PerkOperation, operand: Operand) -> PerkChange {
        PerkChange { place, operation: Some(operation), conditions: Vec::new(), operand: Some(operand), id: 3 }
    }

    #[test]
    fn places_only_take_what_they_ask_for() {
        let spell = Some(Link::new(FormId(0x800)));
        let select = |place| change(place, PerkOperation::SelectSpell, Operand::Spell(spell));
        assert_eq!(select(SPELL_OF_HIT).answer(), Some(PerkAnswer::Spell(spell)));
        assert_eq!([select(ACTIVATE).answer(), select(200).answer()], [None; 2]);
        assert_eq!(change(SPELL_OF_HIT, PerkOperation::Set, Operand::Spell(spell)).answer(), None);
        let choice = Operand::Choice { title: Some("Hack".to_owned()), spell, flags: 2 };
        let choice = change(ACTIVATE, PerkOperation::AddChoice, choice);
        let Some(PerkAnswer::Choice(choice)) = choice.answer() else { panic!("no choice") };
        assert_eq!((choice.title, choice.is_automatic, choice.replaces_usual), (Some("Hack"), false, true));
        assert_eq!(choice.id, Some(3));
    }

    #[test]
    fn each_list_of_conditions_has_its_subject() {
        let mut entry = change(SPELL_OF_HIT, PerkOperation::SelectSpell, Operand::Spell(None));
        entry.conditions = vec![Conditions::default(); 3];
        assert!(entry.holds(&["owner", "gun", "target"], |_, _| true));
        assert!(!entry.holds(&["owner", "gun", "target"], |_, subject| *subject != "target"));
        assert!(!entry.holds(&["owner", "gun"], |_, _| true));
        let place = PerkPlace::new(SPELL_OF_HIT).unwrap();
        assert_eq!(place.things(&["owner", "gun", "target"]).collect::<Vec<_>>(), [&"gun"]);
    }

    #[test]
    fn old_records_name_values_by_number() {
        // Actor values that the game itself defines have the numbers from 700 on.
        let value = |number| {
            change(0, PerkOperation::AddActorValueTimes, Operand::Range(number, 0.5)).works_with().map(Cow::into_owned)
        };
        let health = Some(Link::new(FormId(700 + 24)));
        assert_eq!(value(24.9), Some(Operand::ActorValue(health, 0.5)));
        assert_eq!([value(-1.0), value(f32::NAN), value(1e9)], [(); 3].map(|()| Some(Operand::ActorValue(None, 0.5))));
        let range = Operand::Range(24.0, 30.0);
        assert_eq!(change(0, PerkOperation::AddRange, range.clone()).works_with().map(Cow::into_owned), Some(range));
    }
}
