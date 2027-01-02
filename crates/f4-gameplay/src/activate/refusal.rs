//! Why a companion does not use something that the player points at.

use f4_formats::plugin::Tag;
use f4_forms::{
    FormType,
    activator::{Activator, Flora, Furniture, TalkingActivator, Terminal},
    furnishing::{Container, Door},
    person::Person,
};
use f4_world::{ActorKey, ReferenceKey, lock::Difficulty};

use super::{Activation, Surroundings, seats::CAN_SLEEP};

/// Why somebody does not do what the player wants. They say something about it, unless they cannot open doors at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Refusal {
    /// The door leads somewhere else, and they go nowhere without the player.
    LeadsElsewhere,
    /// They cannot do it.
    Impossible,
    /// Their race cannot open doors.
    NoDoors,
    /// It is a crime, and they do not do that.
    Crime,
    /// It belongs to somebody, and so they do not lie down in it. To the game that is [`Impossible`](Self::Impossible).
    OthersBed,
}

/// What a companion thinks of crimes, above which they do nothing that is one.
const HONEST: f32 = 2.0;

impl<S: Surroundings> Activation<'_, S> {
    /// Why `who` does not use a thing, or nothing if they do.
    ///
    /// `is_owned` says whether it belongs to others. `honesty` is how much they mind crimes. `skill` is their skill with
    /// locks. People have rules of their own, which are not here.
    pub fn refusal(
        &self,
        who: ActorKey,
        thing: ReferenceKey,
        is_owned: bool,
        honesty: f32,
        skill: f32,
    ) -> Option<Refusal> {
        const SWITCHES: [Tag; 2] = [Activator::TAG, TalkingActivator::TAG];

        let is_crime = is_owned && honesty > HONEST;
        let base = self.base(thing)?;
        match self.forms.type_of(base.id)? {
            Door::TAG => self.refusal_of_door(who, thing, is_crime, skill),
            Furniture::TAG => {
                let is_bed = self.furniture(base.id).is_some_and(|bed| bed.flags & CAN_SLEEP != 0);
                if is_owned && is_bed {
                    return Some(Refusal::OthersBed);
                }
                let can = self.can_interact(who, thing)
                    && self.surroundings.has_free_place(thing)
                    && self.surroundings.knows_how_to_use(who, thing);
                (!can).then_some(Refusal::Impossible)
            }
            Person::TAG => None,
            _ if is_crime => Some(Refusal::Crime),
            Container::TAG | Terminal::TAG => {
                let holds = self.locked(thing).is_some() && !self.surroundings.may_use(who, thing, true);
                holds.then_some(Refusal::Impossible)
            }
            kind if SWITCHES.contains(&kind) => (!self.can_interact(who, thing)).then_some(Refusal::Impossible),
            Flora::TAG => None,
            _ => None,
        }
    }

    fn refusal_of_door(&self, who: ActorKey, door: ReferenceKey, is_crime: bool, skill: f32) -> Option<Refusal> {
        if self.surroundings.user(who).cannot_open_doors {
            return Some(Refusal::NoDoors);
        }
        let Some(lock) = self.locked(door) else {
            return self.references.extra.doors.contains_key(door).then_some(Refusal::LeadsElsewhere);
        };
        if is_crime {
            return Some(Refusal::Crime);
        }
        let only_key_helps = lock.key.is_some()
            && !self.has_key(who, lock.key)
            && self.difficulty(&lock, Some(door)) == Difficulty::NeedsKey;
        let level = lock.level_at(self.surroundings.level(Some(door)), &self.lock_levels);
        let can_pick = || {
            let lockpick = self.labels.lockpick;
            lockpick.is_some_and(|pick| self.surroundings.has_item(who, f4_forms::Link::new(pick.id)))
                && skill >= level as f32
        };
        let can_open = !only_key_helps && (self.surroundings.may_use(who, door, true) || can_pick());
        (!can_open).then_some(Refusal::Impossible)
    }

    /// Whether somebody can use an activator, furniture or a terminal: the conditions of its record are true, and if it
    /// is furniture, it stands upright.
    pub fn can_interact(&self, who: ActorKey, thing: ReferenceKey) -> bool {
        let forms = self.forms;
        let Some(base) = self.base(thing) else { return false };
        let conditions = match forms.type_of(base.id) {
            Some(Activator::TAG) => forms.activators.get(base.id).map(|it| &it.data.conditions),
            Some(Furniture::TAG | Terminal::TAG) if !self.surroundings.is_upright(thing) => return false,
            Some(Furniture::TAG | Terminal::TAG) => self.furniture(base.id).map(|it| &it.activator.conditions),
            _ => None,
        };
        conditions.is_none_or(|conditions| self.surroundings.conditions_hold(conditions, who, thing))
    }

    /// Whether somebody can open a container: it is not locked, or they have the key, or the player lets them pick it,
    /// or it is theirs.
    pub fn can_open_container(&self, who: ActorKey, container: ReferenceKey, can_pick: bool) -> bool {
        let Some(lock) = self.locked(container) else { return true };
        let is_player = who == self.player.key;
        let has_lockpick = || {
            let lockpick = self.labels.lockpick;
            lockpick.is_some_and(|pick| self.surroundings.has_item(who, f4_forms::Link::new(pick.id)))
        };
        !is_player && self.surroundings.may_use(who, container, true)
            || self.has_key(who, lock.key)
            || can_pick && has_lockpick()
    }
}
