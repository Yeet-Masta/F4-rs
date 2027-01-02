//! What changes for somebody when things leave them, and when they pick something up.

use f4_core::settings;
use f4_forms::{
    Any, FormId, Forms, Link,
    equipment::{Ammo, Weapon, WeaponKind},
    instance::Assembly,
};

use super::{
    Body, Deed, Dressing, InUse, Message, Noise, Place, PutOn, TakeOff,
    choosing::{Judge, best_weapon},
    is_worn, made_weapon, weapon_kind,
};
use crate::inventory::{
    Inventory, Marks, Stack,
    moving::{Dropped, Exchange, Holder, PERSON_OF_PLAYER, Removal},
    stack::Particulars,
    worth::Carried,
};

/// Things of one kind that leave somebody.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Leaving {
    /// What they are.
    pub object: FormId,
    /// How many.
    pub count: u32,
    /// The place of the stack. Without one, it is the first one until there are enough.
    pub stack: Option<usize>,
}

settings! {
    /// Whose things are that somebody drops on somebody's property.
    pub struct Giving {
        /// What costs more caps than this is still of whoever drops it. The player may take the rest.
        free_up_to: f32 = Game("fValueofItemForNoOwnership", 45.0),
    }
}

/// Whether the player can pick something up. Weapons and ammunition that are not for players stay where they are.
pub fn can_pick_up(object: FormId, assembly: Option<&Assembly>, forms: &Forms) -> bool {
    let is_ammo_for_all = || forms.ammo.get(object).is_none_or(|ammo| ammo.data.flags & Ammo::IS_NOT_PLAYABLE == 0);
    match made_weapon(object, assembly, forms) {
        Some(made) => made.stats.flags & Weapon::IS_NOT_PLAYABLE == 0,
        None => is_ammo_for_all(),
    }
}

impl<'b, B: Body> Dressing<'_, 'b, B> {
    /// Lets things leave somebody, who takes them off before if nothing like them is left.
    ///
    /// `leave` is called for each stack, and takes it out of the inventory: with [`Inventory::drop`], for example, or
    /// [`Inventory::hand_over`]. Who has no weapon any more then takes the best one, unless they fight or are dead, or
    /// it is the player.
    pub fn lose(
        &mut self,
        leaving: Leaving,
        judge: &(impl Judge + ?Sized),
        leave: impl FnMut(&mut Inventory, &Holder, Removal<'_>, &mut Exchange<'b>),
    ) {
        let Leaving { object, stack, .. } = leaving;
        self.give_up(leaving, leave);
        if self.wearer.is_player() || self.wearer.is_dead() {
            return;
        }
        self.gear.forget(object, stack.unwrap_or(0));
        if weapon_kind(object, self.forms()).is_some() && !self.wearer.is_fighting {
            let best = best_weapon(self.inventory, self.wearer.race, None, false, judge, self.forms());
            if let Some(best) = best.filter(|best| !is_worn(self.inventory, best.weapon)) {
                let best = PutOn::new(best.weapon, best.stack);
                self.put_on(&PutOn { may_wait: true, is_heard: true, ..best });
            }
        }
    }

    /// Takes things off if nothing like them is left, and lets `leave` take them out of the inventory.
    pub(super) fn give_up(
        &mut self,
        leaving: Leaving,
        mut leave: impl FnMut(&mut Inventory, &Holder, Removal<'_>, &mut Exchange<'b>),
    ) {
        let Leaving { object, count, stack } = leaving;
        let has_any = self.inventory.get(object).is_some();
        let mut left = count.min(self.inventory.count(object));
        let mut was_worn = false;
        while left > 0 {
            let mut place = stack.unwrap_or(0);
            let Some(meant) = self.stack_at(object, place).cloned() else { break };
            was_worn |= meant.is_worn();
            let now = left.min(meant.count);
            if now == meant.count && was_worn && self.inventory.is_last_of_its_look(object, place, self.forms()) {
                let off = TakeOff { count: now, stack: Some(place), is_heard: true, ..TakeOff::new(object) };
                // What cannot be taken off goes too, so it has to come off.
                let off = TakeOff { is_forced: meant.marks.contains(Marks::IS_FIXED), ..off };
                self.take_off(&off);
                was_worn = false;
                place = self.place_of_same(object, &meant);
            }
            let before = self.inventory.count(object);
            leave(self.inventory, self.wearer.holder, Removal { object, count: now, stacks: &[place] }, self.exchange);
            left = left.saturating_sub(now);
            if stack.is_some() || self.inventory.count(object) == before {
                break;
            }
        }
        if has_any {
            self.tell(Deed::Listed(object));
        }
    }

    fn stack_at(&self, object: FormId, place: usize) -> Option<&Stack> {
        self.inventory.get(object)?.stacks().get(place)
    }

    /// Where a stack is after it was taken off, which can have joined it with another one.
    fn place_of_same(&self, object: FormId, before: &Stack) -> usize {
        let mut off = before.clone();
        off.marks.remove(Marks::WORN | Marks::IS_FIXED);
        let stacks = self.inventory.get(object).map_or(&[][..], crate::inventory::Held::stacks);
        stacks.iter().position(|stack| stack.can_join(&off, self.forms())).unwrap_or(stacks.len())
    }

    /// Lets somebody other than the player drop something. What comes of it has to be put into the world.
    ///
    /// `particulars` are those of what is meant, as far as its parts matter. `is_on_property` says whether the place
    /// where they are belongs to somebody.
    pub fn drop(
        &mut self,
        leaving: Leaving,
        particulars: &Particulars,
        is_on_property: bool,
        giving: &Giving,
        judge: &(impl Judge + ?Sized),
    ) -> Vec<Dropped> {
        let forms = self.forms();
        let Leaving { object, count, .. } = leaving;
        let assembly = particulars.assembly.as_ref();
        let is_weapon = forms.weapons.get(object).is_some();
        let mut weapon: Option<(Place, u32)> = None;
        self.gear.forget(object, 0);
        if is_worn(self.inventory, object) {
            let is_it = |item: &&InUse| item.object == object && item.assembly.as_ref() == assembly;
            let place = self.gear.in_use().iter().rfind(is_it).map(|item| item.place);
            // The game does not count the shots of what its race has no place for.
            weapon =
                place.filter(|place| is_weapon && *place != Place::NONE).map(|place| (place, self.body.rounds(place)));
            let off = TakeOff { assembly: assembly.cloned(), count, is_heard: true, ..TakeOff::new(object) };
            self.take_off(&off);
        }
        if self.wearer.is_dead() {
            self.inventory.set_owner(object, None, forms);
        } else if is_on_property && self.price_of_first(object) <= giving.free_up_to {
            self.inventory.set_owner(object, Some(Link::<Any>::new(PERSON_OF_PLAYER)), forms);
        }
        let mut dropped = Vec::new();
        self.lose(leaving, judge, |inventory, holder, removal, exchange| {
            dropped.extend(inventory.drop(holder, removal, exchange));
        });
        self.limit_rounds(object);
        let own_ammo = made_weapon(object, assembly, forms).and_then(|made| forms.get(made.stats.ammo?));
        if let (Some(last), Some((place, rounds @ 1..))) = (dropped.last_mut(), weapon)
            && own_ammo.is_none_or(|ammo| ammo.data.health == 0)
        {
            last.particulars.item.rounds = Some(rounds);
            self.tell(Deed::RoundsSet(place, 0));
        }
        if !self.wearer.is_dead() {
            self.after_dropping(object, judge);
            if !dropped.is_empty() {
                self.tell(Deed::Heard(object, Noise::PutDown));
            }
        }
        dropped
    }

    /// What the first stack costs each. What magic costs is not in it.
    fn price_of_first(&self, object: FormId) -> f32 {
        let Some(carried) = Carried::find(self.forms(), object) else { return 0.0 };
        let first = self.stack_at(object, 0).and_then(|stack| stack.particulars.assembly.as_ref());
        carried.price(first, |_| 0.0, self.forms()) as f32
    }

    /// Once some ammunition is gone, weapons have no more shots in them than there are left of it. Each weapon takes its
    /// own. What is counted by its charge stays as it is.
    fn limit_rounds(&mut self, object: FormId) {
        let forms = self.forms();
        if forms.ammo.get(object).is_none_or(|ammo| ammo.data.health != 0) {
            return;
        }
        let mut left = self.inventory.count(object);
        let loaded = self.gear.in_use().iter().filter(|item| item.ammo == Some(object));
        for place in loaded.map(|item| item.place).collect::<Vec<_>>() {
            let rounds = self.body.rounds(place).min(left);
            left -= rounds;
            self.tell(Deed::RoundsSet(place, rounds));
        }
    }

    /// What dropping a weapon or armor changes, whether it was worn or not.
    ///
    /// As in the original, the actor values that the next of its kind would change if it was worn change too, as if it
    /// was taken off. That only happens if it has parts.
    fn after_dropping(&mut self, object: FormId, judge: &(impl Judge + ?Sized)) {
        let forms = self.forms();
        let (is_weapon, is_armor) = (forms.weapons.get(object).is_some(), forms.armor.get(object).is_some());
        let next = self.stack_at(object, 0).map(|stack| stack.particulars.clone());
        if let Some(next) = next.filter(|next| (is_weapon || is_armor) && next.assembly.is_some()) {
            self.change_values(object, Some(&next), -1.0);
        }
        if is_weapon && !self.wearer.is_fighting {
            self.take_best_anyway(judge);
        }
        if is_armor {
            self.tell(Deed::ResistancesChanged);
        }
    }

    /// Lets the player drop something. What comes of it has to be put into the world.
    pub fn player_drops(&mut self, leaving: Leaving, judge: &(impl Judge + ?Sized)) -> Vec<Dropped> {
        let object = leaving.object;
        let before = self.ammo_at(Place::MAIN);
        let mut dropped = Vec::new();
        self.lose(leaving, judge, |inventory, holder, removal, exchange| {
            dropped.extend(inventory.drop(holder, removal, exchange));
        });
        if dropped.is_empty() {
            return dropped;
        }
        let ammo = self.ammo_at(Place::MAIN);
        let is_counted = |ammo| self.forms().ammo.get(ammo).is_some_and(|ammo| ammo.data.health == 0);
        if ammo == Some(object) && is_counted(object) {
            let rounds = self.body.rounds(Place::MAIN).min(self.inventory.count(object));
            self.tell(Deed::RoundsSet(Place::MAIN, rounds));
        } else if before.is_some() && ammo.is_none() {
            self.load_from_inventory(Place::MAIN);
        }
        if !self.wearer.is_dead() {
            self.tell(Deed::Heard(object, Noise::PutDown));
        }
        dropped
    }

    fn ammo_at(&self, place: Place) -> Option<FormId> {
        self.gear.at(place)?.ammo
    }

    /// What somebody does who has picked something up. The player loads a weapon that had no ammunition, and others take
    /// their best weapon, unless they fight.
    pub fn use_picked_up(&mut self, object: FormId, judge: &(impl Judge + ?Sized)) {
        let forms = self.forms();
        if self.wearer.is_player() {
            if forms.ammo.get(object).is_some() {
                self.load_from_inventory(Place::MAIN);
            }
            self.tell(Deed::Listed(object));
        } else if forms.weapons.get(object).is_some() && !self.wearer.is_fighting {
            self.take_best_anyway(judge);
        }
    }

    /// Takes the best weapon into the hand, also if it is there already.
    fn take_best_anyway(&mut self, judge: &(impl Judge + ?Sized)) {
        let best = best_weapon(self.inventory, self.wearer.race, None, false, judge, self.forms());
        if let Some(best) = best {
            self.put_on(&PutOn { is_heard: true, ..PutOn::new(best.weapon, best.stack) });
        }
    }

    /// Whether somebody can strike the weapon out of their hands. It has to be out, and one that magic made stays, as
    /// does one that a quest needs.
    ///
    /// Who cannot be hurt and who is marked never to lose their weapon is not asked here.
    pub fn can_be_disarmed(&self) -> bool {
        /// The flag of weapons that magic makes for a while.
        const IS_BOUND: u32 = 1 << 17;
        let forms = self.forms();
        self.wearer.has_weapon_out
            && !self.wearer.fights_from_furniture
            && !self.wearer.is_dead()
            && self.gear.in_use().iter().any(|item| {
                let made = made_weapon(item.object, item.assembly.as_ref(), forms);
                let is_needed =
                    || self.stack_at(item.object, 0).is_some_and(|stack| stack.particulars.is_needed_by_quest(forms));
                made.is_some_and(|made| made.stats.flags & IS_BOUND == 0) && !is_needed()
            })
    }

    /// Strikes the weapons out of somebody's hands. What they are about to throw also falls, other grenades and mines do
    /// not. With a weapon, they also put away what they hold in the other hand.
    ///
    /// `drop` lets go of each weapon, and gives whether it lies in the world then.
    pub fn disarm(&mut self, mut drop: impl FnMut(&mut Self, &InUse) -> bool) -> bool {
        if !self.can_be_disarmed() {
            return false;
        }
        let forms = self.forms();
        let held = self.gear.in_use().to_vec();
        let mut has_fallen = false;
        for item in &held {
            let Some(kind) = weapon_kind(item.object, forms) else { continue };
            let is_thrown = matches!(kind, WeaponKind::Grenade | WeaponKind::Mine);
            if !is_thrown || self.body.is_starting_attack(item.place) {
                has_fallen |= drop(self, item);
            }
        }
        if !has_fallen {
            return false;
        }
        for item in held {
            if forms.lights.get(item.object).is_some() || forms.armor.get(item.object).is_some() {
                self.take_off(&TakeOff { slot: Some(item.slot), is_heard: true, ..TakeOff::new(item.object) });
            }
        }
        self.say(Message::LostWeapon);
        self.tell(Deed::Disarmed);
        true
    }
}
