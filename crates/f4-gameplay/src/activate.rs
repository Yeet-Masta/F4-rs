//! Using things: doors, containers, furniture, plants, terminals, switches, and what else stands around or lies there.
//!
//! [`Activation::activate`] decides whether somebody can use something and what follows from it. What belongs to the
//! world of things changes at once: locks, whether a plant is harvested, and who used what. Everything else comes out
//! as a list of [`Request`]s, in the order in which it has to happen: menus to open, lines to say, crimes that somebody
//! may have seen, people who sit down.
//!
//! What other parts of the game know, such as what is in somebody's pockets, is asked through [`Surroundings`].
//!
//! - [`Activation::text`] is what the crosshair says about a thing, and [`Activation::is_crime`] whether using it is one.
//! - [`Activation::refusal`] is why a companion does not use something that the player points at.
//! - [`parents`] has things that are used together with others, such as all lamps of a switch.
//!
//! # Not here
//!
//! - People and mines: [`Outcome::Elsewhere`].
//! - Doors that lead to another place each time. No plugin of the game has any.

mod crosshair;
mod doors;
mod items;
mod locks;
pub mod parents;
mod refusal;
mod request;
mod seats;
mod surroundings;
#[cfg(test)]
mod tests;
mod things;
mod words;

use f4_core::name::Name;
use f4_formats::plugin::Tag;
use f4_forms::{
    Any, FormId, FormType, Forms, Link,
    activator::{Activator, Flora, Furniture, TalkingActivator, Terminal},
    furnishing::{Container, Door, IdleMarker, MovableStatic, Static, StaticCollection},
    item::{Book, Holotape, Key, MiscItem},
    keyword::Keyword,
    landscape::Tree,
    light::Light,
    person::Person,
    projectile::Projectile,
};
use f4_world::{ActorKey, Reference, ReferenceKey, References, events::Event, lock::LockLevels};
use slotmap::SecondaryMap;

pub use self::{
    parents::Parents,
    refusal::Refusal,
    request::{Arrival, Notice, Remark, Request},
    surroundings::{CellBehind, Fade, Player, Surroundings, User},
    words::Word,
};
use crate::furnishings::opening::{OPENS_BY_ITSELF, Opening};

/// What using things leaves behind, besides what [`References`] has.
#[derive(Clone, Debug, Default)]
pub struct Uses {
    /// What scripts forbid: bits such as [`IS_BLOCKED`](Self::IS_BLOCKED).
    pub limits: SecondaryMap<ReferenceKey, u32>,
    /// Who used something whose own use is turned off, so that only scripts do something.
    pub last_users: SecondaryMap<ReferenceKey, Option<ReferenceKey>>,
    /// Who opens or closes something at the moment.
    pub openers: SecondaryMap<ReferenceKey, ReferenceKey>,
    /// What is used together with what.
    pub parents: Parents,
}

impl Uses {
    /// Nobody can use it, but scripts hear of whoever tries.
    pub const IS_BLOCKED: u32 = 1;
    /// Nobody can use it, and nobody hears of it.
    pub const IS_IGNORED: u32 = 1 << 3;

    /// Forgets everything about something that is not in the world any more.
    pub fn remove(&mut self, key: ReferenceKey, id: FormId) {
        let Self { limits, last_users, openers, parents } = self;
        limits.remove(key);
        last_users.remove(key);
        openers.remove(key);
        parents.remove(key, id);
    }

    fn has_limit(&self, thing: ReferenceKey, limit: u32) -> bool {
        self.limits.get(thing).is_some_and(|limits| limits & limit != 0)
    }
}

/// The forms that the rules look for. Plugins say which ones they are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Labels {
    /// What is left of somebody who turned to ashes, or the like.
    pub ash_pile: Option<Link<Keyword>>,
    /// What nobody can use.
    pub blocks_use: Option<Link<Keyword>>,
    /// A workbench that is used like other furniture.
    pub is_no_workbench: Option<Link<Keyword>>,
    /// Furniture that one can use in a fight.
    pub allowed_in_combat: Option<Link<Keyword>>,
    /// Power armor that stands there.
    pub power_armor: Option<Link<Keyword>>,
    /// Furniture at which the player cannot sit down. It only moves.
    pub not_for_player: Option<Link<Keyword>>,
    /// Furniture that one does not "sit" on, although it is a seat.
    pub is_no_seat: Option<Link<Keyword>>,
    /// Items of which a message tells when one takes them.
    pub is_featured: Option<Link<Keyword>>,
    /// What opens locks.
    pub lockpick: Option<Link<MiscItem>>,
}

impl Labels {
    /// Those that the plugins name.
    pub fn new(forms: &Forms) -> Self {
        /// The item that opens locks. The list of default objects has one as well, which the original does not ask for.
        const LOCKPICK: FormId = FormId(0xA);
        let object = |name: &str| {
            let id = forms.named(Name::new(name))?;
            forms.default_objects.get(id)?.data.form
        };
        let keyword = |name| object(name).map(|form| Link::new(form.id));
        let listed = |letters: &[u8; 4]| {
            forms.default_object_lists.iter().rev().find_map(|list| list.data.forms.get(letters).copied())
        };
        Self {
            ash_pile: keyword("IsAshPile_DO"),
            blocks_use: keyword("ActivationBlockedKeywordObject"),
            is_no_workbench: keyword("IgnoreWorkbenchDataKeyword_DO"),
            allowed_in_combat: keyword("CanUseThisFurnitureForCombat_DO"),
            power_armor: keyword("PowerArmorKeyword_DO"),
            is_featured: keyword("FeaturedItem_DO"),
            not_for_player: listed(b"AFNP").flatten().map(|form| Link::new(form.id)),
            is_no_seat: listed(b"SPFK").flatten().map(|form| Link::new(form.id)),
            lockpick: forms.misc_items.get(LOCKPICK).map(|item| Link::new(item.id)),
        }
    }
}

/// How somebody uses something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Use {
    /// Who, or what, as a switch uses what belongs to it. Scripts can leave it out.
    pub by: Option<ReferenceKey>,
    /// What they want to have out of it, if it is something with items.
    pub item: Option<Link<Any>>,
    /// How many of it.
    pub count: i32,
    /// Whether scripts do not hear of it, and nothing that they turned off holds it up.
    pub only_usual: bool,
    /// Whether a script does it. Then most of what forbids it does not count.
    pub from_script: bool,
    /// Whether an animation does it again and again.
    pub is_repeated: bool,
}

impl Use {
    /// Somebody uses something by hand.
    pub fn by(user: ReferenceKey) -> Self {
        Self { by: Some(user), item: None, count: 1, only_usual: false, from_script: false, is_repeated: false }
    }
}

/// What came of it when somebody used something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It did what it does.
    Done,
    /// Nothing happened, or only scripts were told.
    Refused,
    /// It is a person or a mine. Whoever decides about those has to do it, and the rest is up to them as well.
    Elsewhere,
}

impl From<bool> for Outcome {
    fn from(is_done: bool) -> Self {
        if is_done { Self::Done } else { Self::Refused }
    }
}

/// What is needed to use things.
///
/// It lives only as long as things are used: it borrows what it changes.
pub struct Activation<'a, S> {
    /// What the plugins say.
    pub forms: &'a Forms,
    /// What is in the world.
    pub references: &'a mut References,
    /// What is known about earlier uses.
    pub uses: &'a mut Uses,
    /// What the rest of the game knows.
    pub surroundings: &'a S,
    /// The player.
    pub player: Player,
    /// See [`Labels`].
    pub labels: Labels,
    /// How hard locks are.
    pub lock_levels: LockLevels,
    /// How much harder terminals get with their place.
    pub terminals: TerminalLevels,
    /// What has to happen, in this order.
    pub requests: &'a mut Vec<Request>,
}

pub use self::locks::TerminalLevels;

/// Something that is used, and who does it, as all kinds of things need it.
#[derive(Clone, Copy, Debug)]
struct Task {
    /// The thing.
    thing: ReferenceKey,
    /// Who or what uses it.
    by: Option<ReferenceKey>,
    /// The same, if it is somebody.
    actor: Option<ActorKey>,
    /// Whether it is the player.
    is_player: bool,
    item: Option<Link<Any>>,
    count: i32,
}

impl<S: Surroundings> Activation<'_, S> {
    /// How many things can use each other in a row. The original has no limit, and crashes if a mod lets things use each
    /// other in a circle.
    const LONGEST_CHAIN: u32 = 64;

    /// Lets somebody use something.
    pub fn activate(&mut self, thing: ReferenceKey, how: &Use) -> Outcome {
        self.activate_in_chain(thing, how, 0)
    }

    /// The same for the `link`th thing in a row.
    fn activate_in_chain(&mut self, thing: ReferenceKey, how: &Use, link: u32) -> Outcome {
        if link > Self::LONGEST_CHAIN {
            return Outcome::Refused;
        }
        let outcome = self.attempt(thing, how, link);
        if outcome == Outcome::Done {
            self.requests.push(Request::Finish { thing, by: how.by });
        }
        outcome
    }

    fn attempt(&mut self, thing: ReferenceKey, how: &Use, link: u32) -> Outcome {
        let Some(base) = self.base(thing) else { return Outcome::Refused };
        if self.labels.ash_pile.is_some_and(|label| self.surroundings.base_has_keyword(base.id, label))
            && let Some(body) = self.surroundings.body_of(thing)
        {
            let how = Use { from_script: false, is_repeated: false, ..*how };
            return Outcome::from(self.activate_in_chain(body, &how, link + 1) == Outcome::Done);
        }
        let actor = how.by.and_then(|by| self.references.actor(by));
        let user = actor.map(|actor| self.surroundings.user(actor)).unwrap_or_default();
        let task =
            Task { thing, by: how.by, actor, is_player: self.is_player(how.by), item: how.item, count: how.count };

        if !how.from_script {
            if task.is_player
                && let Some(outcome) = self.stop_player(thing, base)
            {
                return outcome;
            }
            if self.is_out_of_use(thing, base, actor.is_some()) || self.waits_for_others(thing, how.by) {
                return Outcome::Refused;
            }
        }
        // Somebody who is on the way through a door is not there any more for scripts.
        let is_noticed = how.by.is_some() && user.fade != Some(Fade::Leaving) && !how.only_usual;
        if is_noticed && !self.tell(&task, &user, how.from_script) {
            return Outcome::Refused;
        }
        self.requests.push(Request::TellGuards { thing, by: how.by });
        if !self.can_do_something(thing, base, task.is_player) {
            return Outcome::Refused;
        }
        let is_furniture = self.surroundings.is_furniture(thing);
        if !(task.is_player && is_furniture) {
            self.use_children(thing, how.by, link);
        }

        // What is done again and again is done with nothing in mind first.
        let again = how.is_repeated.then(|| self.repeat(base.id, &Task { item: None, count: 1, ..task }, link));
        let outcome = match again {
            Some(outcome) if outcome != Outcome::Refused => outcome,
            _ => self.use_as(base.id, &task, link),
        };
        if outcome == Outcome::Done
            && let Some(who) = actor
        {
            let Task { item, count, .. } = task;
            self.requests.push(Request::Used { who, thing, item, count, only_scripts: false });
            if !task.is_player {
                self.requests.push(Request::CheckQuestTargets { who });
            }
        }
        outcome
    }

    /// Does what something does as long as an animation with it goes on. Of furniture, only water does something, such as
    /// that of a pump from which somebody drinks.
    fn repeat(&mut self, base: FormId, task: &Task, link: u32) -> Outcome {
        let Some(furniture) = self.furniture(base) else { return self.use_as(base, task, link) };
        if let Some(water) = furniture.activator.water {
            self.requests.push(Request::CastWater { water, thing: task.thing, by: task.by });
        }
        Outcome::Done
    }

    /// What keeps the player from using something, or is done in place of it.
    fn stop_player(&mut self, thing: ReferenceKey, base: Link<Any>) -> Option<Outcome> {
        if self.player.cannot_use_anything || self.player.is_child && !self.is_for_children(base) {
            return Some(Outcome::Refused);
        }
        let companion = self.player.commanded?;
        let is_self = self.references.actor(thing) == Some(companion);
        let is_command = !self.surroundings.is_in_reach(thing) || is_self || self.player.is_choosing_target;
        let opens_by_itself = self.door(base.id).is_some_and(|door| door.flags & OPENS_BY_ITSELF != 0);
        if !is_command || opens_by_itself {
            return None;
        }
        // What the player can take is not left to the companion.
        let kind = self.forms.type_of(base.id)?;
        let can_be_taken = items::CAN_BE_TAKEN.contains(&kind) || [Container::TAG, Projectile::TAG].contains(&kind);
        if can_be_taken && self.surroundings.can_be_taken_from_here(thing) {
            return None;
        }
        self.requests.push(Request::Command { thing });
        Some(Outcome::Done)
    }

    /// Whether children can use things of a kind. The player is one before the war.
    fn is_for_children(&self, base: Link<Any>) -> bool {
        const IS_FOR_CHILDREN: u32 = 1 << 29;
        let (forms, id) = (self.forms, base.id);
        let flags = match forms.type_of(id) {
            Some(Activator::TAG) => forms.activators.get(id).map(|form| form.flags),
            Some(Furniture::TAG) => forms.furniture.get(id).map(|form| form.flags),
            Some(IdleMarker::TAG) => forms.idle_markers.get(id).map(|form| form.flags),
            Some(Terminal::TAG) => forms.terminals.get(id).map(|form| form.flags),
            _ => None,
        };
        flags.is_none_or(|flags| flags & IS_FOR_CHILDREN != 0)
    }

    /// Whether something is destroyed, or a door that never opens or is only there to be looked at. People leave doors
    /// without a name alone, unless a room is shown on the way through them.
    fn is_out_of_use(&self, thing: ReferenceKey, base: Link<Any>, by_actor: bool) -> bool {
        let Some(reference) = self.references.get(thing) else { return true };
        if reference.flags & IS_DESTROYED != 0 && self.references.actor(thing).is_none() {
            return true;
        }
        let Some(door) = self.door(base.id) else { return false };
        let has_way = self.references.extra.doors.get(thing).is_some_and(|door| door.cell.is_some());
        let has_no_name = door.title.as_deref().is_none_or(str::is_empty);
        by_actor && has_no_name && !has_way || reference.flags & IS_INACCESSIBLE != 0
    }

    /// Whether only others can use something, and this is none of them.
    fn waits_for_others(&self, thing: ReferenceKey, by: Option<ReferenceKey>) -> bool {
        let is_one = || by.and_then(|by| self.references.get(by)).map(Reference::id);
        self.uses.parents.is_only_for_parents(thing)
            && !is_one().is_some_and(|by| self.uses.parents.has_parent(thing, by))
    }

    /// Lets scripts know that somebody uses something, and says whether it goes on.
    fn tell(&mut self, task: &Task, user: &User, from_script: bool) -> bool {
        let &Task { thing, by, actor, item, count, .. } = task;
        if !from_script && self.uses.has_limit(thing, Uses::IS_IGNORED) {
            return false;
        }
        let id = |key: Option<ReferenceKey>| key.and_then(|key| self.references.get(key)).map(Reference::id);
        let by_id = id(by);
        let Some(thing_id) = id(Some(thing)) else { return false };
        let event = if user.has_mind && user.furniture == Some(thing) {
            Event::FurnitureLeft { furniture: thing_id, by: by_id }
        } else {
            Event::Activated { thing: thing_id, by: by_id }
        };
        self.requests.push(Request::Tell(event));

        let does_usual = self.references.get(thing).is_some_and(|reference| reference.actions & USE_DEFAULT != 0);
        let only_scripts = !self.is_player(Some(thing)) && !does_usual;
        if only_scripts {
            if let Some(reference) = self.references.get_mut(thing) {
                reference.actions |= WAS_USED;
            }
            self.uses.last_users.insert(thing, by);
            if let Some(who) = actor {
                self.requests.push(Request::Used { who, thing, item, count, only_scripts });
            }
        }
        // A companion who is told to take something can do it.
        let is_told = actor.is_some()
            && actor == self.player.commanded
            && !self.surroundings.can_be_taken_from_here(thing)
            && user.has_mind
            && user.is_told_to_take;
        !(only_scripts || !is_told && self.is_blocked(thing))
    }

    /// Whether nobody can use something at the moment, although scripts hear of it.
    pub fn is_blocked(&self, thing: ReferenceKey) -> bool {
        let has_label = || self.labels.blocks_use.is_some_and(|label| self.surroundings.has_keyword(thing, label));
        self.uses.has_limit(thing, Uses::IS_BLOCKED) || has_label()
    }

    /// Whether things of this kind do anything when they are used.
    fn can_do_something(&self, thing: ReferenceKey, base: Link<Any>, by_player: bool) -> bool {
        const ONLY_STANDS_THERE: [Tag; 4] = [Static::TAG, StaticCollection::TAG, MovableStatic::TAG, IdleMarker::TAG];
        match self.forms.type_of(base.id) {
            // Somebody goes through it just now.
            Some(Door::TAG) if by_player && self.references.extra.doors.contains_key(thing) => {
                !self.uses.openers.contains_key(thing)
            }
            Some(kind) => !ONLY_STANDS_THERE.contains(&kind),
            None => false,
        }
    }

    /// Does what things of a kind do. The thing itself can be of another kind, as furniture passes on what it does.
    fn use_as(&mut self, base: FormId, task: &Task, link: u32) -> Outcome {
        let forms = self.forms;
        let Some(kind) = forms.type_of(base) else { return Outcome::Refused };
        let is_done = match kind {
            Activator::TAG => forms.activators.get(base).is_some_and(|it| self.use_activator(&it.data, task)),
            Container::TAG => self.use_container(task, link),
            Door::TAG => forms.doors.get(base).is_some_and(|it| self.use_door(&it.data, task, link)),
            Furniture::TAG => forms.furniture.get(base).is_some_and(|it| self.use_furniture(&it.data, false, task)),
            Terminal::TAG => forms.terminals.get(base).is_some_and(|it| self.use_terminal(&it.data, task)),
            TalkingActivator::TAG => self.use_talking(task),
            Flora::TAG => forms.flora.get(base).is_some_and(|it| {
                let Flora { harvest_sound, product, .. } = it.data;
                self.harvest(product, harvest_sound, task)
            }),
            Tree::TAG => forms.trees.get(base).is_some_and(|it| {
                let Tree { title, harvest_sound, product, .. } = &it.data;
                title.as_deref().is_some_and(|title| !title.is_empty()) && self.harvest(*product, *harvest_sound, task)
            }),
            Light::TAG => forms.lights.get(base).is_some_and(|it| self.use_light(&it.data, task)),
            Book::TAG => forms.books.get(base).is_some_and(|it| self.use_book(&it.data, task)),
            Holotape::TAG => self.take_note(task),
            Person::TAG | Projectile::TAG => return Outcome::Elsewhere,
            _ => self.take(task),
        };
        is_done.into()
    }

    fn is_player(&self, key: Option<ReferenceKey>) -> bool {
        key == Some(self.player.key.into())
    }

    fn base(&self, thing: ReferenceKey) -> Option<Link<Any>> {
        self.references.get(thing)?.base
    }

    fn door(&self, base: FormId) -> Option<&Door> {
        self.forms.doors.get(base).map(|door| &door.data)
    }

    /// What a piece of furniture or a terminal has like other furniture.
    fn furniture(&self, base: FormId) -> Option<&Furniture> {
        let of_terminal = || self.forms.terminals.get(base).map(|terminal| &terminal.data.furniture);
        self.forms.furniture.get(base).map(|furniture| &furniture.data).or_else(of_terminal)
    }

    fn is_open(&self, thing: ReferenceKey) -> bool {
        self.opening(thing) == Some(Opening::Open)
    }

    /// Whether something is open, if it can be.
    fn opening(&self, thing: ReferenceKey) -> Option<Opening> {
        let reference = self.references.get(thing)?;
        let kind = self.forms.type_of(reference.base?.id)?;
        Opening::of(kind, reference.actions, self.surroundings.movement(thing))
    }

    /// Whether somebody has a key. Everything can have one, but not every lock does.
    fn has_key(&self, who: ActorKey, key: Option<Link<Key>>) -> bool {
        key.is_some_and(|key| self.surroundings.has_item(who, Link::new(key.id)))
    }
}

/// The flag of a reference that is broken for good.
const IS_DESTROYED: u32 = 1 << 23;
/// The flag of a door that never opens.
const IS_INACCESSIBLE: u32 = 1 << 8;
/// The action of something that does what is usual for what it is.
const USE_DEFAULT: u8 = f4_forms::placed::PlacedObject::USE_DEFAULT;
/// The action of something that somebody used while its own use was turned off.
const WAS_USED: u8 = 1 << 1;
