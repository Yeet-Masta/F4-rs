//! Eating.

use f4_forms::{
    Any, FormId, FormType, Forms, Link,
    list::FormList,
    magic::{Ingestible, Ingredient},
    package::TargetChoice,
};

use super::{Deed, Posture, Resident};
use crate::packages::{choose::Closeness, rules::objects::ObjectKind, tree::Outcome};

/// Somebody who eats.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meal {
    /// What they eat. Nothing if it is anything of a kind, or not chosen yet.
    pub food: Option<Link<Any>>,
    /// Which kind of food they eat, by its number.
    pub kind: u32,
    /// Whether they have eaten something of their own. After that, they only pretend.
    pub has_eaten: bool,
    /// Whether they only pretend from the start.
    pub pretends: bool,
}

/// What people can eat.
#[derive(Clone, Copy, Debug)]
pub struct Food<'a> {
    /// All forms.
    pub forms: &'a Forms,
    /// What people eat who have nothing particular in mind: a food or a list. It is a default object of the game,
    /// `EatPackageDefaultFood`.
    pub usual: Option<Link<Any>>,
}

/// What the first input of the procedure says about food.
#[derive(Clone, Copy, Debug)]
pub struct Wanted {
    /// The target that it is. Nothing if the package does not say.
    pub target: Option<TargetChoice>,
    /// What the reference is one of for which it stands now.
    pub base: Option<Link<Any>>,
    /// The best food that the person has.
    pub best: Option<Link<Any>>,
}

impl Meal {
    /// Somebody who only pretends to eat, as in a sandbox.
    pub fn pretended() -> Self {
        /// The number of [`ObjectKind::Food`]. Nobody asks for it, but saves have it.
        const FOOD: u32 = 15;
        Self { kind: FOOD, pretends: true, ..Self::default() }
    }

    /// Goes on for a frame with the inputs of the procedure. Without the second one, people `pretend`.
    ///
    /// `carried` is all that the person has, in its order. It is only asked for if they want to eat of it.
    pub fn go_on(
        &mut self,
        wanted: impl FnOnce() -> Wanted,
        pretend: Option<bool>,
        food: Food<'_>,
        person: &mut impl Resident,
        carried: impl FnOnce() -> Vec<FormId>,
    ) -> Outcome {
        if self.food.is_none() && self.kind == 0 {
            self.choose(&wanted(), food.forms);
            if self.food.is_none() && self.kind == 0 {
                return Outcome::Failed;
            }
        }
        self.pretends = pretend.unwrap_or(true);
        self.eat(food, person, carried)
    }

    /// Ends it.
    pub fn stop(&self, person: &mut impl Resident) {
        person.act(Deed::StopIdle);
        person.act(Deed::SetEating(false));
    }

    /// Decides what to eat.
    fn choose(&mut self, wanted: &Wanted, forms: &Forms) {
        match wanted.target {
            // Only the usual food can be a list.
            Some(TargetChoice::Object(object)) => {
                self.food = object.filter(|object| forms.type_of(object.id) != Some(FormList::TAG));
            }
            Some(TargetChoice::Kind(kind)) => self.kind = kind,
            Some(TargetChoice::Myself) => self.food = wanted.best,
            Some(
                TargetChoice::Reference(_)
                | TargetChoice::Linked(_)
                | TargetChoice::Alias(_)
                | TargetChoice::Aliases(_)
                | TargetChoice::Interrupt(_)
                | TargetChoice::Keyword(_)
                | TargetChoice::Nobody,
            ) => self.food = wanted.base,
            None => {}
        }
    }

    /// Eats for a frame, or waits until that is possible. Nobody who is far away eats: it counts as done.
    pub fn eat(
        &mut self,
        food: Food<'_>,
        person: &mut impl Resident,
        carried: impl FnOnce() -> Vec<FormId>,
    ) -> Outcome {
        match person.closeness() {
            Some(closeness) if closeness.is_near() => {}
            Some(Closeness::MiddleLow | Closeness::Low) => return Outcome::Succeeded,
            _ => return Outcome::Continues,
        }
        let sits = person.rest() == Posture::Sitting;
        if person.is_eating() {
            if person.is_walking() && !sits || person.is_time_skipped() {
                person.act(Deed::StopIdle);
                person.act(Deed::SetEating(false));
            }
            return Outcome::Continues;
        }
        let stands = person.rest() == Posture::Up && !person.is_walking();
        if person.is_talking() || !(sits || stands) || person.is_time_skipped() {
            return Outcome::Continues;
        }

        if self.pretends || self.has_eaten {
            self.food = self.food.or(food.usual).and_then(|usual| one_of(usual, food.forms, person));
            if self.food.is_none() {
                return Outcome::Failed;
            }
            person.act(Deed::FinishAction);
        } else {
            if !carried().into_iter().any(|object| self.would_do(object, food.forms)) {
                self.food = None;
                return Outcome::Failed;
            }
            person.act(Deed::FinishAction);
            // The original looks for food of a kind, but does not note what it found, so nothing is eaten up.
            if let Some(food) = self.food {
                person.act(Deed::Eat(food));
            }
            self.has_eaten = true;
        }
        if let Some(food) = self.food
            && person.play_eating(food)
        {
            person.act(Deed::SetEating(true));
        }
        Outcome::Continues
    }

    /// Whether something that the person has is what they want to eat.
    fn would_do(&self, object: FormId, forms: &Forms) -> bool {
        match self.food {
            Some(food) => food.id == object,
            None => ObjectKind::from_number(self.kind).is_some_and(|kind| kind.has(forms, object)),
        }
    }
}

/// One food of a list, by chance, or the food itself. Nothing if that is nothing to eat.
fn one_of(food: Link<Any>, forms: &Forms, person: &mut impl Resident) -> Option<Link<Any>> {
    let food = match forms.get(Link::<FormList>::new(food.id)) {
        Some(list) => {
            let place = person.random().below(list.data.forms.len() as u32);
            (*list.data.forms.get(place as usize)?)?
        }
        None => food,
    };
    forms.type_of(food.id).is_some_and(|tag| [Ingredient::TAG, Ingestible::TAG].contains(&tag)).then_some(food)
}
