//! Giving things to somebody, taking them away, and what others have to hear of it.

use f4_core::random::Random;
use f4_forms::{
    Any, Form, FormId, Forms, Link,
    draw::{Conditions, Taken},
    instance::{Assembler, Assembly, Buildable, MadeWeapon, Wanted},
    part::Part,
};
use f4_world::{
    assembly::loose_part,
    ownership::{Owner, Who},
};

use super::{
    Inventory, Marks, Then,
    stack::{Particulars, Stack, UniqueNumber},
    worth::Carried,
};

/// The player.
pub const PLAYER: FormId = FormId(0x14);
/// The person that the player is.
pub(crate) const PERSON_OF_PLAYER: FormId = FormId(7);
/// Caps.
pub const CAPS: FormId = FormId(0xf);

/// Who or what an inventory belongs to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Holder {
    /// The number of the reference.
    pub id: FormId,
    /// What it is one of.
    pub base: FormId,
    /// What it is.
    pub kind: HolderKind,
    /// Who owns it, as [`References::owner`](f4_world::References::owner) says.
    pub owner: Option<Who>,
    /// The level for what is taken from leveled lists: that of an actor, or that of the place.
    pub level: u16,
}

/// What a [`Holder`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HolderKind {
    /// Somebody who lives, among them the player.
    Living,
    /// Somebody who is dead.
    Dead,
    /// A container.
    Container,
}

impl Holder {
    fn is_player(&self) -> bool {
        self.id == PLAYER
    }

    fn is_actor(&self) -> bool {
        match self.kind {
            HolderKind::Living | HolderKind::Dead => true,
            HolderKind::Container => false,
        }
    }
}

/// Gives what chance decides about new things.
pub trait Supply {
    /// Puts something together from parts, or nothing if its form has no templates.
    fn assemble(&mut self, object: FormId, conditions: Option<&Conditions>) -> Option<Assembly>;

    /// Takes something from a leveled list so many times.
    fn draw(&mut self, list: FormId, level: u16, count: u16) -> Vec<Taken<'_>>;

    /// Decides how good a part is that a leveled list gives as a loose one, for the level of what it gives. Without
    /// dice, it is an ordinary one.
    fn rank(&mut self, _part: &Form<Part>, _level: u32) -> u8 {
        1
    }
}

/// The dice of the game, with the leveled lists and templates.
#[derive(Debug)]
pub struct Dice<'a> {
    /// Chooses the parts.
    pub assembler: Assembler<'a>,
    /// The dice.
    pub random: &'a mut Random,
}

impl Supply for Dice<'_> {
    fn assemble(&mut self, object: FormId, conditions: Option<&Conditions>) -> Option<Assembly> {
        let object = Buildable::find(self.assembler.draw.forms, object)?;
        let anything = Conditions::default();
        self.assembler.choose(object, conditions.unwrap_or(&anything), Wanted::Fitting, self.random)
    }

    fn draw(&mut self, list: FormId, level: u16, count: u16) -> Vec<Taken<'_>> {
        self.assembler.draw.take(list, level, count, self.random)
    }

    fn rank(&mut self, part: &Form<Part>, level: u32) -> u8 {
        self.assembler.loose_rank(part, level, self.random)
    }
}

/// What others have to hear of: scripts, statistics and menus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Things came to somebody, left somebody, or both.
    Moved(Moved),
    /// A single thing has another number for scripts than before, or none any more.
    Renumbered {
        /// What it is.
        object: FormId,
        /// The number that it had.
        before: Option<UniqueNumber>,
        /// The number that it has.
        after: Option<UniqueNumber>,
    },
    /// The player sold a single thing that scripts know.
    Sold(UniqueNumber),
    /// Somebody has to take something off, as they have none of it any more.
    TakenOff {
        /// Who wore or held it.
        holder: FormId,
        /// What it is.
        object: FormId,
        /// How many of them.
        count: u32,
    },
}

/// Things that came to somebody or left somebody.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moved {
    /// What they are.
    pub object: FormId,
    /// How many.
    ///
    /// Things that differ from each other come one by one. As in the original, each time this has the number of all.
    pub count: u32,
    /// Who had them.
    pub from: Option<FormId>,
    /// Who has them.
    pub to: Option<FormId>,
    /// The reference that a single thing was in the world.
    pub reference: Option<FormId>,
    /// The number by which scripts know a single thing.
    pub unique: Option<u16>,
}

/// What a change of inventories needs to know, and where it says what happened.
pub struct Exchange<'a> {
    /// All forms.
    pub forms: &'a Forms,
    /// For parts, and the ammunition that comes with weapons.
    pub supply: &'a mut dyn Supply,
    /// What happened, in order.
    pub events: &'a mut Vec<Event>,
}

// The supply cannot be shown, so this cannot be derived.
impl std::fmt::Debug for Exchange<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { forms: _, supply: _, events } = self;
        f.debug_struct("Exchange").field("events", events).finish_non_exhaustive()
    }
}

/// Things that somebody gets.
#[derive(Clone, Debug, PartialEq)]
pub struct Delivery {
    /// What they are.
    pub object: FormId,
    /// How many.
    pub count: u32,
    /// What makes them differ from others of their kind.
    pub particulars: Particulars,
    /// Who had them before.
    pub from: Option<FormId>,
    /// What their parts depend on, if they have none yet.
    pub conditions: Option<Conditions>,
    /// The reference that somebody picks up, with the flags of its record.
    pub picked_up: Option<(FormId, u32)>,
}

impl Delivery {
    /// So many new things that are as their form says.
    pub fn new(object: FormId, count: u32) -> Self {
        Self { object, count, particulars: Particulars::default(), from: None, conditions: None, picked_up: None }
    }
}

/// Why things are taken from somebody.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Nothing that matters for the things.
    Ordinary,
    /// The player steals them.
    Stealing,
    /// The player sells them.
    Selling,
    /// The player gives them to a companion, but still owns them.
    Lending,
}

/// Things that are taken from somebody.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Removal<'a> {
    /// What they are.
    pub object: FormId,
    /// How many at most.
    pub count: u32,
    /// The places of the stacks that they are taken from, in this order. Without any, the first one is used until there
    /// are enough.
    pub stacks: &'a [usize],
}

/// Things that lie in the world now, which somebody has to put there.
#[derive(Clone, Debug, PartialEq)]
pub struct Dropped {
    /// What they are.
    pub object: FormId,
    /// How many.
    pub count: u32,
    /// The reference that it was before, if it was one. That comes back.
    pub reference: Option<FormId>,
    /// How large it was then.
    pub scale: Option<f4_world::Scale>,
    /// What makes them differ from others of their kind.
    pub particulars: Particulars,
}

impl Dropped {
    /// Tells others of it, as soon as it has a reference. A number for scripts is not needed any more then.
    pub fn announce(&mut self, from: FormId, reference: FormId, events: &mut Vec<Event>) {
        if let Some(before) = self.particulars.unique.take() {
            events.push(Event::Renumbered { object: self.object, before: Some(before), after: None });
        }
        events.push(Event::Moved(Moved {
            object: self.object,
            count: self.count,
            from: Some(from),
            to: None,
            reference: Some(reference),
            unique: None,
        }));
    }
}

/// The flag of the record of something that there is only once, which gets a number for scripts.
const IS_UNIQUE: u32 = 1 << 22;

impl Inventory {
    /// Gives somebody things. Things with parts come one by one, and weapons bring ammunition if they are not for the
    /// player alone.
    pub fn receive(&mut self, holder: &Holder, delivery: Delivery, exchange: &mut Exchange<'_>) {
        let Delivery { object, count, mut particulars, from, conditions, picked_up } = delivery;
        let is_unique_kind = exchange.flags_of(object) & IS_UNIQUE != 0;
        let gets_number = picked_up.map_or(is_unique_kind, |(_, flags)| flags & IS_UNIQUE != 0);
        let mut left = count;
        while left > 0 {
            let is_new =
                particulars.assembly.is_none() && exchange.assemble(object, conditions.as_ref(), &mut particulars);
            let needs_number = gets_number || particulars.unique.is_some();
            let is_single = is_new || (needs_number && is_unique_kind);
            let (now, others) = if is_single {
                (1, Particulars { assembly: None, ..particulars.clone() })
            } else {
                (left, Particulars::default())
            };
            if needs_number {
                self.give_number(holder, object, &mut particulars, exchange);
            }
            if holder.is_player() && is_of_player(&particulars) {
                particulars.ownership.owner = None;
            }
            // The original keeps only two bytes of the number here.
            let in_stack = u32::from(now as u16);
            let moved = Moved {
                object,
                count,
                from,
                to: Some(holder.id),
                reference: particulars.origin,
                unique: particulars.unique.map(|unique| unique.number),
            };
            let ammunition = is_new.then(|| ammunition_with(holder, object, &particulars, exchange.forms)).flatten();
            self.add(object, Stack::new(in_stack, particulars), exchange.forms);
            exchange.events.push(Event::Moved(moved));
            if let Some(list) = ammunition {
                self.receive_drawn(holder, list.id, exchange);
            }
            left -= now;
            particulars = others;
        }
    }

    /// Gives somebody what comes from a leveled list for their level, and says what that is. Where it comes from is
    /// noted.
    pub fn receive_drawn(&mut self, holder: &Holder, list: FormId, exchange: &mut Exchange<'_>) -> Vec<FormId> {
        let mut came = Vec::new();
        for mut delivery in exchange.draw(list, holder.level, 1, Some(list)) {
            came.push(delivery.object);
            // Each of them gets its own parts.
            let conditions = delivery.conditions.take();
            if let Some(part) = loose_part(delivery.object, exchange.forms) {
                let level = conditions.as_ref().map_or(0, |conditions| conditions.level);
                delivery.particulars.part_rank = Some(exchange.supply.rank(part, level).into());
            }
            for _ in 0..delivery.count {
                let mut single = Delivery { count: 1, conditions: conditions.clone(), ..delivery.clone() };
                if !exchange.assemble(single.object, single.conditions.as_ref(), &mut single.particulars) {
                    self.receive(holder, delivery, exchange);
                    break;
                }
                if let Some(list) = ammunition_with(holder, single.object, &single.particulars, exchange.forms) {
                    self.receive_drawn(holder, list.id, exchange);
                }
                self.receive(holder, single, exchange);
            }
        }
        came
    }

    /// Gives a single thing the next free number for scripts.
    fn give_number(&self, holder: &Holder, object: FormId, particulars: &mut Particulars, exchange: &mut Exchange<'_>) {
        let after = Some(UniqueNumber { number: self.next_number(), container: holder.id });
        let before = std::mem::replace(&mut particulars.unique, after);
        exchange.events.push(Event::Renumbered { object, before, after });
    }

    /// The lowest number from 1 that no single thing in it has, or 0 if all are taken.
    fn next_number(&self) -> u16 {
        let stacks = || self.held().iter().flat_map(super::Held::stacks);
        let is_taken =
            |number| stacks().any(|stack| stack.particulars.unique.is_some_and(|unique| unique.number == number));
        (1..=u16::MAX).find(|&number| !is_taken(number)).unwrap_or(0)
    }

    /// Takes things away from somebody, and they are gone.
    pub fn discard(&mut self, holder: &Holder, removal: Removal<'_>, exchange: &mut Exchange<'_>) {
        self.take_out(holder, removal, exchange, |stack, count, exchange| {
            if stack.marks.contains(Marks::IS_TEMPORARY) {
                return;
            }
            let Stack { particulars, .. } = &stack;
            exchange.events.push(Event::Moved(Moved {
                object: removal.object,
                count,
                from: Some(holder.id),
                to: None,
                reference: particulars.origin,
                unique: particulars.unique.map(|unique| unique.number),
            }));
            if let Some(before) = particulars.unique {
                let object = removal.object;
                exchange.events.push(Event::Renumbered { object, before: Some(before), after: None });
            }
        });
    }

    /// Takes things away from somebody and gives them to somebody else.
    pub fn hand_over(
        &mut self,
        holder: &Holder,
        removal: Removal<'_>,
        reason: Reason,
        (other, other_inventory): (&Holder, &mut Self),
        exchange: &mut Exchange<'_>,
    ) {
        let object = removal.object;
        self.take_out(holder, removal, exchange, |stack, count, exchange| {
            // The whole stack is not a favorite any more, so that no other one becomes it.
            stack.particulars.item.favorite_key = None;
            let mut particulars = stack.particulars.clone();
            if other.is_player() {
                particulars.item.leveled_list = None;
            }
            particulars.given_for = None;
            match reason {
                Reason::Stealing if object != CAPS => {
                    let owner = if holder.is_actor() { Some(Who::Base(Link::new(holder.base))) } else { holder.owner };
                    particulars.ownership.owner = owner.map(|who| Owner { who, is_no_crime: false });
                }
                Reason::Lending if holder.is_player() && particulars.ownership.owner.is_none() => {
                    let who = Who::Base(Link::<Any>::new(PERSON_OF_PLAYER));
                    particulars.ownership.owner = Some(Owner { who, is_no_crime: false });
                }
                Reason::Selling => {
                    particulars.ownership.owner = None;
                    exchange.events.extend(particulars.unique.map(Event::Sold));
                }
                Reason::Ordinary | Reason::Stealing | Reason::Lending => {}
            }
            // Back with its owner, nobody has to know whose it is.
            if particulars.ownership.owner.is_some_and(|owner| Some(owner.who) == other.owner) {
                particulars.ownership.owner = None;
            }
            let delivery = Delivery { particulars, from: Some(holder.id), ..Delivery::new(object, count) };
            other_inventory.receive(other, delivery, exchange);
        });
    }

    /// Takes things away from somebody to put them into the world.
    pub fn drop(&mut self, holder: &Holder, removal: Removal<'_>, exchange: &mut Exchange<'_>) -> Vec<Dropped> {
        let mut dropped = Vec::new();
        self.take_out(holder, removal, exchange, |stack, count, _| {
            let (reference, scale) = (stack.particulars.origin, stack.particulars.scale);
            stack.particulars.forget_container();
            let particulars = stack.particulars.clone();
            dropped.push(Dropped { object: removal.object, count, reference, scale, particulars });
        });
        dropped
    }

    /// Takes things out of the stacks that `removal` names, and calls `each` for what comes from each of them, before it
    /// is gone. Changes of `each` are for the things that are taken.
    fn take_out(
        &mut self,
        holder: &Holder,
        removal: Removal<'_>,
        exchange: &mut Exchange<'_>,
        mut each: impl FnMut(&mut Stack, u32, &mut Exchange<'_>),
    ) {
        let Removal { object, count, stacks } = removal;
        let forms = exchange.forms;
        let mut left = count.min(self.count(object));
        let mut next = 0;
        let mut was_worn = false;
        while left > 0 && (stacks.is_empty() || next < stacks.len()) {
            let mut place = stacks.get(next).copied().unwrap_or(0);
            let Some(stack) = self.get(object).and_then(|held| held.stacks().get(place)) else { break };
            let in_stack = stack.count;
            let now = in_stack.min(left);
            // As in the original, this is not forgotten if others of the same look stay worn. Then the next stack that
            // goes counts as worn too.
            was_worn |= stack.is_worn();
            let is_whole = now == in_stack;
            if is_whole && was_worn && holder.is_actor() && self.is_last_of_its_look(object, place, forms) {
                exchange.events.push(Event::TakenOff { holder: holder.id, object, count: now });
                place = self.take_off_last(object, place, forms);
                was_worn = false;
            }
            let Some(stack) = self.get_mut(object).and_then(|held| held.stacks.get_mut(place)) else { break };
            if is_whole {
                each(stack, now, exchange);
            } else {
                each(&mut stack.clone(), now, exchange);
            }
            if !stacks.is_empty() {
                next += 1;
            }
            let then = if next < stacks.len() && left > in_stack { Then::Wait } else { Then::Join };
            // If a record names a kind twice, both give something here. The original counts that too.
            left = left.saturating_sub(self.remove(object, place, now, then, forms));
        }
    }

    /// Whether no other stack looks the same as one.
    pub(crate) fn is_last_of_its_look(&self, object: FormId, place: usize, forms: &Forms) -> bool {
        let stacks = self.get(object).map_or(&[][..], super::Held::stacks);
        let Some(stack) = stacks.get(place) else { return false };
        let others = stacks.iter().enumerate().filter(|&(other, _)| other != place).map(|(_, other)| other);
        !others.into_iter().any(|other| other.count != 0 && stack.looks_like(other, forms))
    }

    /// Takes a whole stack off, and gives the place where it is then.
    fn take_off_last(&mut self, object: FormId, place: usize, forms: &Forms) -> usize {
        let Some(held) = self.get_mut(object) else { return place };
        let Some(stack) = held.stacks.get_mut(place) else { return place };
        stack.marks.remove(Marks::WORN | Marks::IS_FIXED);
        let stack = stack.clone();
        super::stack::join(&mut held.stacks, forms);
        held.stacks.iter().position(|other| other.can_join(&stack, forms)).unwrap_or(held.stacks.len())
    }

    /// Gives somebody caps, as far as there are enough.
    pub fn pay(&mut self, holder: &Holder, caps: u32, to: (&Holder, &mut Self), exchange: &mut Exchange<'_>) {
        let removal = Removal { object: CAPS, count: caps, stacks: &[] };
        self.hand_over(holder, removal, Reason::Ordinary, to, exchange);
    }
}

impl Particulars {
    /// Forgets what only matters in a container, as it lies in the world now.
    fn forget_container(&mut self) {
        self.scale = None;
        self.origin = None;
        self.lent_by = None;
        self.given_for = None;
        self.is_known = false;
        self.item.is_not_to_wear = false;
        self.item.favorite_key = None;
        self.item.rounds = None;
    }
}

/// Whether it is noted that the player owns things.
fn is_of_player(particulars: &Particulars) -> bool {
    particulars.ownership.owner.is_some_and(|owner| match owner.who {
        Who::Base(base) => base.id == PERSON_OF_PLAYER,
        Who::Actor(actor) => actor == PLAYER,
    })
}

/// The list with the ammunition that somebody gets with a weapon. The dead get none.
fn ammunition_with(holder: &Holder, object: FormId, particulars: &Particulars, forms: &Forms) -> Option<Link<Any>> {
    if holder.kind == HolderKind::Dead {
        return None;
    }
    let weapon = forms.weapons.get(object)?;
    match &particulars.assembly {
        Some(assembly) => MadeWeapon::new(weapon, assembly, forms).ammo_for_others,
        None => weapon.data.ammo_for_others,
    }
}

impl Exchange<'_> {
    /// Gives a new thing its parts, if its form has templates, and says whether it has some now.
    fn assemble(&mut self, object: FormId, conditions: Option<&Conditions>, particulars: &mut Particulars) -> bool {
        particulars.assembly = self.supply.assemble(object, conditions);
        if let Some(assembly) = &particulars.assembly {
            particulars.item.name_after_parts(object, assembly, self.forms);
        }
        particulars.assembly.is_some()
    }

    /// The flags of the record of something that can be carried.
    fn flags_of(&self, object: FormId) -> u32 {
        Carried::find(self.forms, object).map_or(0, |carried| carried.flags())
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::Link;
    use f4_world::ownership::{Owner, Who};

    use super::{CAPS, Delivery, Event, Exchange, Holder, HolderKind, PERSON_OF_PLAYER, PLAYER, Reason, Removal};
    use crate::inventory::{
        Inventory, Particulars, Stack,
        made_up::{Always, CHEST, FACTION, JUNK, LIST, forms},
    };

    const SOMEBODY: Holder =
        Holder { id: PLAYER, base: PERSON_OF_PLAYER, kind: HolderKind::Living, owner: None, level: 1 };

    fn owner_of(inventory: &Inventory) -> Option<Who> {
        inventory.get(JUNK)?.stacks()[0].particulars.ownership.owner.map(|owner| owner.who)
    }

    /// One thing from a leveled list moves for a reason. Gives the owner that it has then.
    fn owner_after(from: Holder, to: Holder, reason: Reason, before: Option<Who>) -> Option<Who> {
        let forms = forms();
        let mut events = Vec::new();
        let exchange = &mut Exchange { forms: &forms, supply: &mut Always { drawn: Vec::new() }, events: &mut events };
        let (mut here, mut there) = (Inventory::default(), Inventory::default());
        let mut particulars = Particulars::default();
        particulars.item.leveled_list = Some(LIST);
        particulars.ownership.owner = before.map(|who| Owner { who, is_no_crime: false });
        here.add(JUNK, Stack::new(1, particulars), &forms);
        let removal = Removal { object: JUNK, count: 1, stacks: &[] };
        here.hand_over(&from, removal, reason, (&to, &mut there), exchange);
        assert!(here.is_empty());
        let is_from_list = there.get(JUNK).unwrap().stacks()[0].particulars.item.leveled_list.is_some();
        assert_eq!(is_from_list, to.id != PLAYER);
        owner_of(&there)
    }

    #[test]
    fn stolen_things_belong_to_whom_they_were_taken_from() {
        let faction = Who::Base(Link::new(FACTION));
        let chest = Holder { owner: Some(faction), ..CHEST };
        assert_eq!(owner_after(chest, SOMEBODY, Reason::Stealing, None), Some(faction));
        let somebody = Holder { id: f4_forms::FormId(0x950), base: f4_forms::FormId(0x951), ..SOMEBODY };
        let person = Who::Base(Link::new(somebody.base));
        assert_eq!(owner_after(somebody, SOMEBODY, Reason::Stealing, None), Some(person));
        // Back in the chest, nobody has to note it.
        assert_eq!(owner_after(SOMEBODY, chest, Reason::Ordinary, Some(faction)), None);
        assert_eq!(owner_after(SOMEBODY, CHEST, Reason::Selling, Some(faction)), None);
    }

    #[test]
    fn the_player_still_owns_what_companions_carry() {
        let companion = Holder { id: f4_forms::FormId(0x950), base: f4_forms::FormId(0x951), ..SOMEBODY };
        let player = Who::Base(Link::new(PERSON_OF_PLAYER));
        assert_eq!(owner_after(SOMEBODY, companion, Reason::Lending, None), Some(player));
        assert_eq!(owner_after(companion, SOMEBODY, Reason::Ordinary, Some(player)), None);
    }

    #[test]
    fn one_cannot_pay_more_than_one_has() {
        let forms = forms();
        let mut events = Vec::new();
        let exchange = &mut Exchange { forms: &forms, supply: &mut Always { drawn: Vec::new() }, events: &mut events };
        let (mut here, mut there) = (Inventory::default(), Inventory::default());
        here.receive(&SOMEBODY, Delivery::new(CAPS, 30), exchange);
        here.pay(&SOMEBODY, 50, (&CHEST, &mut there), exchange);
        assert_eq!((here.count(CAPS), there.count(CAPS)), (0, 30));
        let counts: Vec<_> = events
            .iter()
            .map(|event| match event {
                Event::Moved(moved) => moved.count,
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(counts, [30, 30]);
    }
}
