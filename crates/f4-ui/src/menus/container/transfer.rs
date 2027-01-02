//! Moving things between the player and a container.
//!
//! [`Transfer`] decides what happens, and asks an [`Exchange`] to do it, one [`Deed`] after the other.

use f4_forms::{Any, FormId, Forms, Link, equipment::Ammo, keyword::Keyword};

use super::{Mode, Side, is_explosive};
use crate::items::{KnownForms, Object, Thing, list::Entry};

/// Something that the menu lets the game do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Deed {
    /// Tells the player why something does not work.
    Tell(Refusal),
    /// Plays the sound of a thing that is taken or put down.
    PlaySound {
        /// The form.
        object: FormId,
        /// Whether it is taken.
        is_taken: bool,
    },
    /// Lets the player pick up so many of a thing that lies in the world, and was only shown in the container.
    PickUp {
        /// The reference.
        reference: FormId,
        /// How many.
        count: u32,
    },
    /// Takes the core out of somebody's power armor, who has to get out of it then.
    StealCore,
    /// Notes that the player got a thing in this way, for scripts.
    Acquire(FormId, Acquired),
    /// Notes for statistics that a pocket was picked, and whether that was the first time here.
    PickedPocket(bool),
    /// Notes for statistics that a container was opened.
    OpenedContainer,
    /// Notes for statistics that so many things were stolen.
    Stole(u32),
    /// From now on, whoever wears the thing could take it off.
    Unfix(Entry),
    /// Moves things.
    Move(Move),
    /// Takes the cores out of a frame of power armor, as another one comes in.
    EjectCores,
    /// Puts a part on a frame of power armor, or takes it off.
    ChangePowerArmor(Entry),
    /// Draws somebody anew, and whether they wore what they gave away.
    Redraw(bool),
    /// Lets a companion choose anew what they wear.
    ChooseClothes,
    /// Shows the player a special thing that they found.
    Inspect(FormId),
    /// Closes the menu.
    Close,
}

/// Why something cannot be moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The container is not for such things: `sCantPlaceItemInContainer`.
    WrongThing,
    /// Nobody can wear it as long as it is broken: `sCantEquipBrokenItem`.
    Broken,
    /// A quest needs it: `sDropQuestItemWarning`.
    Needed,
    /// The companion can carry no more: their name and `sTeammateOverencumbered`.
    TooHeavy,
}

/// How the player got a thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Acquired {
    /// By stealing it.
    Stolen,
    /// Out of a pocket.
    FromPocket,
    /// Out of a container.
    FromContainer,
    /// From somebody dead.
    FromBody,
}

/// Things that go from one to the other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Move {
    /// Who has them now.
    pub from: Side,
    /// The form.
    pub object: FormId,
    /// From which stacks they are taken, in this order.
    pub stacks: Vec<u16>,
    /// How many.
    pub count: u32,
    /// Why, which scripts can hear.
    pub reason: Reason,
    /// Whether the other one gets them. Otherwise they are gone, as the player has them already, or as they are a
    /// grenade that is hidden now.
    pub is_kept: bool,
}

/// Why things change hands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Nothing special.
    None,
    /// They are stolen.
    Theft,
    /// They go into a container or out of it.
    Storage,
    /// A companion carries them, or did.
    Companion,
}

/// How a transfer ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Such things cannot be moved at all.
    Impossible,
    /// This one cannot be moved as it is.
    Unfit,
    /// Somebody noticed a hand in their pocket.
    Caught,
    /// A quest needs it.
    Needed,
    /// It was moved.
    Done,
}

/// What a container is.
#[derive(Clone, Copy, Debug, Default)]
pub struct Container<'a> {
    /// The labels and forms that it is for, if not for all.
    pub only: Option<&'a [Option<Link<Any>>]>,
    /// Whether it is a frame of power armor.
    pub is_power_armor: bool,
    /// Whether it is somebody.
    pub is_actor: bool,
    /// Whether that somebody is dead.
    pub is_dead: bool,
    /// What power armor uses if nothing else is known: `PowerArmorDefaultBatteryObject_DO`.
    pub usual_core: Option<Link<Ammo>>,
}

/// What the player wants to move.
#[derive(Clone, Copy, Debug)]
pub struct Wish<'a> {
    /// The entry of a list.
    pub entry: &'a Entry,
    /// How many of the things in it. If there are fewer, it is all of them.
    pub amount: u32,
    /// Who has them now.
    pub from: Side,
}

/// What only the game knows when things are moved.
pub trait Exchange {
    /// Does something.
    fn perform(&mut self, deed: Deed);

    /// Tries to take things out of a pocket or to put them in, and says whether nobody noticed. If somebody did, they
    /// do about it what they want.
    fn pick_pocket(&mut self, wish: Wish<'_>) -> bool;

    /// Puts a live grenade into the pocket, where only its name is seen. Says whether that worked.
    fn plant(&mut self, grenade: FormId) -> bool;

    /// The reference in the world for which one of these stacks stands, if it can still be picked up.
    fn lying(&self, entry: &Entry) -> Option<FormId>;

    /// Whether a quest that needs a thing of the player needs the container too, so that the thing can go there.
    fn shares_quest(&self, entry: &Entry) -> bool;

    /// What the owner of the container loses if the player takes so many, or gives them.
    fn steal_value(&self, wish: Wish<'_>) -> u32;

    /// Whether things of this kind in the container belong to the player. The original looks at the first stack of all
    /// that belongs to anybody, whichever the player takes.
    fn is_own(&self, object: FormId) -> bool;
}

/// What the menu remembers while it is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Visit {
    /// Whether the player took something already.
    pub has_taken: bool,
    /// Whether the player planted a grenade.
    pub has_planted: bool,
    /// What the player stole, in caps, for when the menu closes.
    pub stolen: u32,
}

/// What decides about a transfer.
pub struct Transfer<'a> {
    /// What the menu is open for.
    pub mode: Mode,
    /// What the container is.
    pub container: Container<'a>,
    /// Whether perks and the other one let the player plant a grenade now, if there is none yet.
    pub can_plant: bool,
    /// The labels that decide.
    pub known: &'a KnownForms,
    /// All forms.
    pub forms: &'a Forms,
}

impl Transfer<'_> {
    /// Whether moving this to the other one is planting a grenade.
    pub fn is_to_plant(&self, thing: &Thing<'_>, visit: &Visit) -> bool {
        self.mode == Mode::Pickpocket
            && self.can_plant
            && self.container.is_actor
            && !visit.has_planted
            && is_explosive(thing.object, self.forms)
    }

    /// Whether this is a grenade that the player planted, and that nobody can take any more.
    pub fn is_planted(&self, thing: &Thing<'_>) -> bool {
        self.mode == Mode::Pickpocket && thing.is_temporary && is_explosive(thing.object, self.forms)
    }

    /// Moves things to the other one. `things` are all that the one has who has them now.
    pub fn move_things(
        &self,
        wish: Wish<'_>,
        things: &[Thing<'_>],
        visit: &mut Visit,
        game: &mut dyn Exchange,
    ) -> Outcome {
        let Wish { entry, amount, from } = wish;
        let Some(first) = entry.first(things) else { return Outcome::Unfit };
        let is_taken = from == Side::Container;
        if !is_taken && self.container.only.is_some_and(|only| !self.accepts(only, first)) {
            game.perform(Deed::Tell(Refusal::WrongThing));
            return Outcome::Impossible;
        }
        if !is_taken && self.container.is_power_armor && first.item.is_broken() {
            game.perform(Deed::Tell(Refusal::Broken));
            return Outcome::Unfit;
        }

        let is_planting = !is_taken && self.is_to_plant(first, visit);
        let count = if is_planting { 1 } else { amount.min(entry.count(things)) };
        let (object, wish) = (entry.object, Wish { amount: count, ..wish });
        game.perform(Deed::PlaySound { object, is_taken });
        let moved = |reason, is_kept| {
            let stacks = worn_last(entry, things);
            Deed::Move(Move { from, object, stacks, count, reason, is_kept })
        };
        let is_special = is_taken && first.has_label(self.known.featured, self.forms);
        let was_worn = is_taken && first.is_worn();

        if let Some(reference) = game.lying(entry).filter(|_| is_taken) {
            game.perform(Deed::PickUp { reference, count });
            game.perform(moved(Reason::None, false));
        } else {
            if self.mode == Mode::Pickpocket && !game.pick_pocket(wish) {
                return Outcome::Caught;
            }
            if is_taken {
                self.note_taken(entry, things, visit, game);
                if matches!(self.mode, Mode::Steal | Mode::StealPowerArmor) && !game.is_own(object) {
                    visit.add_stolen(game.steal_value(wish));
                }
                if was_worn {
                    game.perform(Deed::Unfix(entry.clone()));
                }
                game.perform(moved(self.reason(), true));
            } else {
                if first.is_needed_by_quest && !game.shares_quest(entry) {
                    game.perform(Deed::Tell(Refusal::Needed));
                    return Outcome::Needed;
                }
                if self.container.is_power_armor && self.is_core(first) {
                    game.perform(Deed::EjectCores);
                    game.perform(Deed::Close);
                }
                if self.mode == Mode::StealPowerArmor {
                    visit.add_stolen(game.steal_value(wish));
                }
                visit.has_planted |= is_planting && game.plant(object);
                game.perform(moved(self.reason(), !(is_planting && visit.has_planted)));
            }
            if self.container.is_power_armor {
                game.perform(Deed::ChangePowerArmor(entry.clone()));
            }
            if self.container.is_actor {
                game.perform(Deed::Redraw(was_worn));
            }
        }
        if is_special {
            game.perform(Deed::Inspect(object));
        }
        if was_worn && self.mode == Mode::Companion && self.container.is_actor {
            game.perform(Deed::ChooseClothes);
        }
        Outcome::Done
    }

    /// Notes how the player got something.
    fn note_taken(&self, entry: &Entry, things: &[Thing<'_>], visit: &mut Visit, game: &mut dyn Exchange) {
        let object = entry.object;
        let is_first = !visit.has_taken;
        if self.mode == Mode::Pickpocket {
            let is_core = self.container.usual_core.is_some_and(|core| core.id == object);
            // The core of armor that somebody wears is only shown among their things.
            if is_core && self.container.is_actor && entry.things(things).any(|thing| thing.is_temporary) {
                game.perform(Deed::StealCore);
            }
            game.perform(Deed::Acquire(object, Acquired::FromPocket));
            game.perform(Deed::PickedPocket(is_first));
        } else if self.container.is_actor && self.container.is_dead {
            game.perform(Deed::Acquire(object, Acquired::FromBody));
        } else if matches!(self.mode, Mode::Steal | Mode::StealPowerArmor) {
            game.perform(Deed::Acquire(object, Acquired::Stolen));
        } else {
            game.perform(Deed::Acquire(object, Acquired::FromContainer));
            if is_first {
                game.perform(Deed::OpenedContainer);
            }
        }
        visit.has_taken = true;
    }

    fn reason(&self) -> Reason {
        match self.mode {
            Mode::Companion => Reason::Companion,
            Mode::Steal | Mode::Pickpocket | Mode::StealPowerArmor => Reason::Theft,
            Mode::Loot | Mode::PowerArmor | Mode::JunkJet | Mode::Workbench | Mode::Syringer => Reason::Storage,
        }
    }

    fn is_core(&self, thing: &Thing<'_>) -> bool {
        let can_be_core = matches!(thing.object, Object::Ammo(_) | Object::Ingestible(_) | Object::Misc(_));
        can_be_core && self.known.battery.is_some_and(|label| thing.object.labels().contains(&label))
    }

    /// Whether a container that is only for some things is for this one.
    fn accepts(&self, only: &[Option<Link<Any>>], thing: &Thing<'_>) -> bool {
        only.iter().flatten().any(|allowed| {
            let label = self.forms.get(Link::<Keyword>::new(allowed.id));
            match label {
                Some(label) => thing.has_label(Some(Link::new(label.id)), self.forms),
                None => allowed.id == thing.object.id(),
            }
        })
    }

    /// Does what the player wants, as far as the one who gets the things can carry them. `room` says for how many of so
    /// many there is room.
    ///
    /// Says whether the lists have to be made anew.
    pub fn move_chosen(
        &self,
        wish: Wish<'_>,
        things: &[Thing<'_>],
        room: impl Fn(&Thing<'_>, u32) -> u32,
        visit: &mut Visit,
        game: &mut dyn Exchange,
    ) -> bool {
        let Some(first) = wish.entry.first(things).filter(|first| !self.is_planted(first)) else { return false };
        let fitting = match (self.mode, room(first, wish.amount)) {
            (Mode::PowerArmor, fitting) => fitting.min(1),
            (_, fitting) => fitting,
        };
        if self.mode == Mode::Companion && fitting == 0 && wish.amount != 0 {
            game.perform(Deed::Tell(Refusal::TooHeavy));
            return false;
        }
        match self.move_things(Wish { amount: fitting, ..wish }, things, visit, game) {
            Outcome::Done => {
                // As in the original, giving something back counts as stealing too.
                if self.mode.is_theft() {
                    game.perform(Deed::Stole(fitting));
                }
                true
            }
            Outcome::Caught => {
                game.perform(Deed::Close);
                false
            }
            Outcome::Impossible | Outcome::Unfit | Outcome::Needed => false,
        }
    }

    /// Takes all entries out of the container, and closes the menu. It ends early if somebody notices.
    ///
    /// With `least_ratio`, the player leaves things there that are not worth so many caps for each pound
    /// (`fPackratRatio:Interface`).
    pub fn take_all(
        &self,
        entries: &[Entry],
        least_ratio: f32,
        things: &[Thing<'_>],
        visit: &mut Visit,
        game: &mut dyn Exchange,
    ) {
        for entry in &joined(entries) {
            let Some(first) = entry.first(things).filter(|first| !self.is_planted(first)) else { continue };
            let ratio = first.price as u32 as f32 / first.weight;
            if least_ratio != f32::MAX && first.weight > 0.0 && ratio <= least_ratio {
                continue;
            }
            let all = Wish { entry, amount: u32::MAX, from: Side::Container };
            match self.move_things(all, things, visit, game) {
                Outcome::Impossible | Outcome::Caught => break,
                Outcome::Unfit | Outcome::Needed | Outcome::Done => {}
            }
        }
        game.perform(Deed::Close);
    }

    /// Puts all junk of the player into the container, as far as it is for that.
    pub fn store_junk(&self, entries: &[Entry], things: &[Thing<'_>], visit: &mut Visit, game: &mut dyn Exchange) {
        for entry in &joined(entries) {
            let Some(first) = entry.first(things) else { continue };
            if first.is_needed_by_quest || first.object.components().is_empty() || self.is_planted(first) {
                continue;
            }
            let all = Wish { entry, amount: u32::MAX, from: Side::Player };
            if self.move_things(all, things, visit, game) == Outcome::Impossible {
                break;
            }
        }
    }
}

impl Visit {
    /// Adds to what the player stole. Everything is worth something to whoever loses it.
    fn add_stolen(&mut self, value: u32) {
        self.stolen = self.stolen.wrapping_add(value.max(1));
    }
}

/// Puts the entries of one kind together, in the place of the first one and with their stacks in order.
fn joined(entries: &[Entry]) -> Vec<Entry> {
    let mut joined: Vec<Entry> = Vec::new();
    for entry in entries {
        match joined.iter_mut().find(|other| other.object == entry.object) {
            Some(other) => {
                other.stacks.extend(&entry.stacks);
                other.stacks.sort_unstable();
            }
            None => joined.push(entry.clone()),
        }
    }
    joined
}

/// The stacks of an entry in the order in which they are taken: worn ones only if there is nothing else, and of the
/// others the last one first.
fn worn_last(entry: &Entry, things: &[Thing<'_>]) -> Vec<u16> {
    let stacks = |is_worn| {
        entry
            .things(things)
            .filter(move |thing| thing.is_worn() == is_worn)
            .map(|thing| thing.stack)
            .collect::<Vec<_>>()
    };
    stacks(false).into_iter().rev().chain(stacks(true)).collect()
}
