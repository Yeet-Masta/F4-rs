//! To get something: to pick it up, to take it out of something or from somebody, or to steal it.

use f4_formats::Result;
use f4_forms::{Any, Link, faction::Faction};
use f4_save::{Reader, Writer};
use f4_world::ReferenceKey;

use super::{
    Given,
    activation::{Activation, Deed, Goal, Habits, Handler, WayKeeper},
};
use crate::packages::{
    places::{Area, Kind, Surroundings, saves::save_link},
    targets::found::Access,
    tree::Outcome,
};

/// Somebody who can take things.
pub trait Taker: Handler {
    /// The area at a reference, as [`Inputs::area`](crate::packages::inputs::Inputs::area) finds it for an input that is
    /// that reference.
    fn area_at(&self, reference: ReferenceKey) -> Option<Area>;
    /// All factions that they are in.
    fn factions(&self) -> Vec<Link<Faction>>;
    /// The faction that something belongs to, or all those of the person that it belongs to, also if they have left them.
    /// Nothing if it has no owner.
    fn factions_of_owner(&self, thing: ReferenceKey) -> Option<Vec<Link<Faction>>>;
    /// Whether the members of a faction are friends or allies of those of another one.
    fn are_friends(&self, faction: Link<Faction>, other: Link<Faction>) -> bool;

    /// Whether they sneak now. Nobody does who rides, or who swims without power armor.
    fn is_sneaking(&self) -> bool;
    /// Lets them always sneak, or not any more.
    fn sneak(&mut self, sneaks: bool);
    /// Whether they are in furniture. Those who ride do not count, nor those who are just getting in or out.
    fn is_resting(&self) -> bool;
    /// Begins a fight with somebody.
    fn attack(&mut self, who: ReferenceKey);
}

/// What somebody is to get, and how far they go for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Order {
    /// How many they need. If the package does not say it, it is one.
    pub count: Option<i32>,
    /// Whether they take what lies around and belongs to others.
    pub may_steal: bool,
    /// Whether they take it out of somebody's pocket.
    pub may_pickpocket: bool,
    /// Whether they kill for it.
    pub may_kill: bool,
}

impl From<Given<'_>> for Order {
    fn from(given: Given<'_>) -> Self {
        Self {
            count: given.int(1),
            may_steal: given.is_on(2),
            may_pickpocket: given.is_on(3),
            may_kill: given.is_on(4),
        }
    }
}

/// What is remembered of somebody who gets something.
#[derive(Clone, Debug, PartialEq)]
pub struct Taking<W> {
    /// How many they still need. Nothing if it is not known yet.
    pub remaining: Option<u32>,
    /// What they take now, or who or what has it.
    pub reference: Option<ReferenceKey>,
    /// What they have to do to get it.
    pub access: Access,
    /// What they want. Nothing if they have not chosen anything.
    pub object: Option<Link<Any>>,
    /// How far they are with taking it.
    pub activation: Option<Activation<W>>,
}

impl<W> Default for Taking<W> {
    fn default() -> Self {
        Self { remaining: None, reference: None, access: Access::Own, object: None, activation: None }
    }
}

/// The input that says what they want.
const WANTED: Goal = Goal::Input(0);

impl<W: Clone + PartialEq> Taking<W> {
    /// Goes on for a frame, which took `seconds`.
    pub fn go_on(&mut self, order: &Order, habits: &Habits, seconds: f32, person: &mut impl Taker<Way = W>) -> Outcome {
        let chosen = self.choose(order, person);
        if self.object.is_none() {
            return if chosen == Outcome::Succeeded { chosen } else { Outcome::Failed };
        }
        let taken = self.take(order, habits, seconds, person);
        // Whoever has enough is done, whatever comes of the rest.
        match (chosen, taken) {
            (Outcome::Succeeded, _) | (_, Outcome::Succeeded) => Outcome::Succeeded,
            (Outcome::Failed, _) | (_, Outcome::Failed) => Outcome::Failed,
            _ => Outcome::Continues,
        }
    }

    /// Chooses something to take, if there is nothing yet or it is gone.
    fn choose(&mut self, order: &Order, person: &mut impl Taker<Way = W>) -> Outcome {
        // The original has no sign for a count, so that one below zero is a very high one.
        let remaining = *self.remaining.get_or_insert(order.count.unwrap_or(1) as u32);
        if remaining == 0 {
            return Outcome::Succeeded;
        }
        if self.object.is_some() && self.target(person).is_some() {
            return Outcome::Continues;
        }
        let mut is_chosen = self.choose_if_allowed(order, person);
        while !is_chosen && WANTED.has_next(person) {
            WANTED.go_on(person);
            is_chosen = self.choose_if_allowed(order, person);
        }
        if is_chosen && self.object.is_some() { Outcome::Continues } else { Outcome::Failed }
    }

    /// Chooses what the input stands for now, if the person may take it.
    fn choose_if_allowed(&mut self, order: &Order, person: &impl Taker<Way = W>) -> bool {
        let Some(target) = person.target(0) else { return false };
        let reference = target.reference;
        let is_allowed = match target.access {
            Access::Own | Access::Free | Access::FreeInside => true,
            Access::Theft => order.may_steal && would_steal(reference, person),
            Access::TheftInside => (order.may_kill || order.may_pickpocket) && would_steal(reference, person),
            Access::TheftWorn => order.may_kill && would_steal(reference, person),
            Access::Unknown => false,
        };
        if is_allowed {
            (self.reference, self.access, self.object) = (Some(reference), target.access, target.object);
            // If the last one was gone before they had it, they go on with this one.
            if let Some(activation) = &mut self.activation {
                activation.goal = Goal::Only(Some(reference));
            }
        }
        is_allowed
    }

    /// What they take now, if it is still there.
    fn target(&self, person: &impl Surroundings) -> Option<ReferenceKey> {
        self.reference.filter(|&reference| person.presence(reference).is_some())
    }

    fn take(&mut self, order: &Order, habits: &Habits, seconds: f32, person: &mut impl Taker<Way = W>) -> Outcome {
        let Some(target) = self.target(person) else { return Outcome::Continues };
        if person.rest().is_done() {
            if person.is_resting() {
                person.act(Deed::StandUp);
            }
            return Outcome::Continues;
        }
        match self.access {
            Access::Own => self.finish_one(true, person),
            Access::Theft if order.may_steal => self.sneak_and_use(habits, seconds, person),
            Access::Theft => Outcome::Continues,
            Access::TheftInside | Access::TheftWorn if is_alive(target, person) => {
                if order.may_pickpocket {
                    return self.sneak_and_use(habits, seconds, person);
                }
                if order.may_kill {
                    person.attack(target);
                }
                Outcome::Continues
            }
            Access::TheftInside | Access::TheftWorn | Access::Free | Access::FreeInside | Access::Unknown => {
                self.use_it(habits, seconds, person)
            }
        }
    }

    fn sneak_and_use(&mut self, habits: &Habits, seconds: f32, person: &mut impl Taker<Way = W>) -> Outcome {
        person.sneak(true);
        if !person.is_sneaking() {
            return Outcome::Continues;
        }
        let outcome = self.use_it(habits, seconds, person);
        if outcome != Outcome::Continues {
            person.sneak(false);
        }
        outcome
    }

    /// Goes there and takes it.
    fn use_it(&mut self, habits: &Habits, seconds: f32, person: &mut impl Taker<Way = W>) -> Outcome {
        if self.activation.is_none() {
            let Some(target) = self.target(person) else { return Outcome::Continues };
            let count = person.count(0);
            self.activation = Some(Activation::with(Some(target), self.object, count, person.area_at(target)));
        }
        let Some(activation) = &mut self.activation else { return Outcome::Continues };
        match activation.go_on_as_ordered(habits, seconds, person) {
            outcome @ (Outcome::Continues | Outcome::Left) => outcome,
            outcome @ (Outcome::Succeeded | Outcome::Failed) => self.finish_one(outcome == Outcome::Succeeded, person),
        }
    }

    /// Goes on with the next thing if they need more, or ends.
    fn finish_one(&mut self, has_it: bool, person: &mut impl Taker<Way = W>) -> Outcome {
        let remaining = self.remaining.unwrap_or(u32::MAX);
        let count = person.count(0) as u32;
        let outcome = if has_it && count >= remaining {
            self.remaining = Some(0);
            Outcome::Succeeded
        } else {
            if has_it {
                self.remaining = Some(remaining - count);
            }
            if WANTED.has_next(person) {
                WANTED.go_on(person);
                Outcome::Continues
            } else {
                Outcome::Failed
            }
        };
        *self = Self { remaining: self.remaining, ..Self::default() };
        outcome
    }

    /// Ends it, as they do something else now.
    pub fn stop(self, person: &mut impl Taker<Way = W>) {
        person.sneak(false);
    }
}

/// Stands for a count that is not known yet, in saves.
const UNKNOWN: u32 = i32::MAX as u32;

impl<W> Taking<W> {
    /// Writes what is remembered.
    pub fn save<K: WayKeeper<Way = W> + Surroundings>(&self, keeper: &K, writer: &mut Writer<'_>) {
        writer.bytes(self.remaining.unwrap_or(UNKNOWN).to_le_bytes());
        writer.form(self.reference.and_then(|reference| keeper.id(reference)).unwrap_or_default());
        writer.bytes((self.access as u32).to_le_bytes());
        save_link(self.object, writer);
        writer.bytes([u8::from(self.activation.is_some())]);
        if let Some(activation) = &self.activation {
            activation.save(None, keeper, writer);
        }
    }

    /// Reads what is remembered.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load<K: WayKeeper<Way = W> + Surroundings>(keeper: &K, reader: &mut Reader<'_>) -> Result<Self> {
        let remaining = Some(reader.read()?).filter(|&remaining| remaining != UNKNOWN);
        let reference = keeper.reference(reader.form()?);
        let access = Access::from_number(reader.read()?);
        let object = reader.form()?.link();
        let is_using = reader.read::<u8>()? != 0;
        let activation = if is_using { Some(Activation::load(Goal::Only(reference), keeper, reader)?) } else { None };
        Ok(Self { remaining, reference, access, object, activation })
    }
}

fn is_alive(target: ReferenceKey, person: &impl Handler) -> bool {
    let is_actor = person.presence(target).is_some_and(|presence| presence.kind == Kind::Actor);
    is_actor && person.thing(target).is_some_and(|thing| !thing.is_dead)
}

/// Whether the person takes something that belongs to others: from nobody whom they would not attack, and nothing of
/// those who are friends of one of their factions.
fn would_steal(thing: ReferenceKey, person: &impl Taker) -> bool {
    if is_alive(thing, person) {
        return person.would_attack(thing);
    }
    let Some(owners) = person.factions_of_owner(thing) else { return true };
    !person.factions().into_iter().any(|own| owners.iter().any(|&owner| person.are_friends(own, owner)))
}
