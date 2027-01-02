//! Taking things off, and turning them on and off as menus do.

use f4_forms::{FormId, Link, combat::EquipSlot, equipment::Weapon, instance::Assembly};

use super::{
    Body, Deed, Dressing, InUse, Message, Noise, Place, PutOn, Waiting, is_changed, made_weapon, mark_in, slot_of,
};
use crate::inventory::{Held, Marks, Particulars, Stack, Wearing, moving::Removal, worth::Carried};

/// What is to be taken off.
#[derive(Clone, Debug, PartialEq)]
pub struct TakeOff {
    /// What it is.
    pub object: FormId,
    /// Its parts, where several weapons of a kind are in use.
    pub assembly: Option<Assembly>,
    /// How many of them.
    pub count: u32,
    /// The slot. Without one, it is that in which it is.
    pub slot: Option<Link<EquipSlot>>,
    /// The place of the stack that is meant. Without one, it is the one that is worn in the slot.
    pub stack: Option<usize>,
    /// Whether it can wait until other models are read.
    pub may_wait: bool,
    /// Whether it also comes off if whoever wears it cannot take it off.
    pub is_forced: bool,
    /// Whether the player hears it.
    pub is_heard: bool,
    /// The slot for which it makes room, if something else is put on.
    pub makes_room_in: Option<Link<EquipSlot>>,
}

impl TakeOff {
    /// One that is worn, if it can be taken off.
    pub fn new(object: FormId) -> Self {
        Self {
            object,
            assembly: None,
            count: 1,
            slot: None,
            stack: None,
            may_wait: false,
            is_forced: false,
            is_heard: false,
            makes_room_in: None,
        }
    }
}

impl<B: Body> Dressing<'_, '_, B> {
    /// Takes something off, or puts a weapon away.
    pub fn take_off(&mut self, wanted: &TakeOff) {
        let forms = self.forms();
        let object = wanted.object;
        let before = self.replacing;
        self.replacing = wanted.makes_room_in.or(before);
        let is_waiting = self.has_to_wait(object, wanted.may_wait);
        let own = slot_of(object, wanted.assembly.as_ref(), forms);
        let slot = wanted.slot.or_else(|| self.slot_in_use(wanted)).or(own);
        let wanted = TakeOff { slot, may_wait: is_waiting, ..wanted.clone() };
        let is_held = forms.weapons.get(object).is_some() || forms.ammo.get(object).is_some();
        if !is_waiting && is_held && self.body.is_attacking(self.place_of(own)) {
            self.tell(Deed::AttackStopped);
        }
        let mut gets_back = false;
        if let Some(slot) = slot.filter(|_| own.is_some() && !is_waiting) {
            self.stop_using(object, Some(slot));
            if self.slots.for_items.contains(&slot) && self.replacing.is_none() {
                self.tell(Deed::AnimationsChanged);
                let parents = forms.get(slot).map_or(0, |slot| slot.data.parents.len());
                gets_back = self.wearer.is_player() && parents > 1;
            }
        }
        if is_waiting {
            if self.gear.in_use.is_some() {
                self.gear.wait(Waiting::Off(TakeOff { makes_room_in: self.replacing, ..wanted }));
            }
        } else {
            self.stop_wearing(&wanted);
        }
        self.tell(Deed::Listed(object));
        if !is_waiting {
            if gets_back {
                for item in std::mem::take(&mut self.gear.one_handed) {
                    self.hold_again(&item);
                }
            }
            self.tell(Deed::DamageChanged);
        }
        self.tell(Deed::Asked { object, is_on: false });
        self.replacing = before;
    }

    /// The slot in which something is used. Of several, the last one counts.
    fn slot_in_use(&self, wanted: &TakeOff) -> Option<Link<EquipSlot>> {
        let parts = is_changed(wanted.assembly.as_ref());
        let is_it = |item: &&InUse| {
            item.object == wanted.object && (parts.is_none() || is_changed(item.assembly.as_ref()) == parts)
        };
        self.gear.in_use().iter().rfind(is_it).map(|item| item.slot)
    }

    /// Takes off all that cannot be used together with something in a slot. Gives false if something of it cannot be
    /// taken off, and nothing changes then.
    pub fn empty(&mut self, slot: Link<EquipSlot>, may_wait: bool, is_forced: bool) -> bool {
        let items: Vec<InUse> = self.gear.in_slot(slot, self.forms()).cloned().collect();
        if !is_forced && !items.iter().all(|item| self.can_take_off(item)) {
            return false;
        }
        for InUse { object, assembly, slot, .. } in items {
            let all = TakeOff { assembly, count: u32::MAX, slot: Some(slot), may_wait, ..TakeOff::new(object) };
            self.take_off(&TakeOff { is_forced: true, ..all });
        }
        true
    }

    /// Forgets that something is in a slot, or in any.
    fn stop_using(&mut self, object: FormId, slot: Option<Link<EquipSlot>>) {
        let forms = self.forms();
        let Some(in_use) = &mut self.gear.in_use else { return };
        let is_it =
            |item: &mut InUse| item.object == object && slot.is_none_or(|slot| super::conflict(item.slot, slot, forms));
        let gone: Vec<InUse> = in_use.extract_if(.., is_it).collect();
        self.tell_of_weapons(&gone);
    }

    fn tell_of_weapons(&mut self, items: &[InUse]) {
        let forms = self.forms();
        for item in items.iter().filter(|item| forms.weapons.get(item.object).is_some()) {
            self.tell(Deed::WeaponChanged(item.place));
        }
    }

    /// Takes off what is marked as worn in the inventory.
    fn stop_wearing(&mut self, wanted: &TakeOff) {
        let forms = self.forms();
        let object = wanted.object;
        let stacks = self.inventory.get(object).map_or(&[][..], Held::stacks);
        let is_worn = |stack: &Stack| match wanted.slot {
            Some(slot) => mark_in(object, stack.particulars.assembly.as_ref(), Some(slot), forms)
                .is_some_and(|mark| stack.marks.contains(mark)),
            None => stack.marks.contains(Marks::FIRST_SLOT),
        };
        let stack = wanted.stack.filter(|place| *place < stacks.len()).or_else(|| stacks.iter().position(is_worn));
        let Some((place, stack)) = stack.and_then(|place| Some((place, stacks.get(place)?.clone()))) else { return };
        let own = &stack.particulars;
        if stack.marks.contains(Marks::IS_FIXED) && !wanted.is_forced && !self.wearer.is_dead() {
            self.say(Message::CannotTakeOff);
            return;
        }
        let at = self.place_of(wanted.slot);
        let mut is_gone = true;
        match Carried::find(forms, object) {
            Some(Carried::Armor(armor)) => {
                self.change_values(object, Some(own), -1.0);
                self.tell(Deed::MagicEnds(object));
                self.remove_worn(object, place, at, wanted.is_forced);
                if wanted.is_heard {
                    self.let_hear(object, Noise::PutDown);
                }
                self.tell(Deed::ResistancesChanged);
                let labels = Carried::Armor(armor).labels(own.assembly.as_ref(), forms);
                let has_light = self.special.own_light.is_some_and(|label| labels.contains(&label));
                if self.wearer.is_player() && self.wearer.shines && has_light {
                    self.tell(Deed::LightOff);
                }
                let label = self.special.power_armor;
                let is_piece = label.is_some_and(|label| armor.data.equipment.keywords.0.contains(&label));
                if self.wearer.is_in_power_armor && is_piece {
                    self.tell(Deed::PowerArmorChanged { object, condition: None });
                }
            }
            Some(Carried::Weapon(_)) => {
                is_gone = self.put_away(wanted, (place, own), at);
                if is_gone {
                    self.tell(Deed::MagicEnds(object));
                    self.remove_worn(object, place, at, wanted.is_forced);
                }
            }
            Some(Carried::Light(_) | Carried::Ammo(_)) => self.remove_worn(object, place, at, false),
            _ => is_gone = false,
        }
        if is_gone && wanted.is_heard && forms.armor.get(object).is_none() {
            self.let_hear(object, Noise::PutDown);
        }
        self.tell(Deed::WeightChanged);
    }

    /// Ends what goes on with a weapon. Gives false if it stays on the back or the belt.
    fn put_away(&mut self, wanted: &TakeOff, (stack, own): (usize, &Particulars), at: Place) -> bool {
        let forms = self.forms();
        let object = wanted.object;
        self.change_values(object, Some(own), -1.0);
        let Some(weapon) = made_weapon(object, own.assembly.as_ref(), forms) else { return false };
        let can_stay = self.wearer.wears_weapons && wanted.is_forced;
        let stays = if !can_stay || weapon.stats.flags & Weapon::IS_NOT_PLAYABLE != 0 {
            false
        } else if self.wearer.is_player() {
            let is_favorite = own.item.favorite_key.is_some();
            if is_favorite && at == Place::MAIN {
                // It is not in the hand any more, but still one of those that one sees.
                self.unmark(object, stack, wanted.slot, false);
            }
            is_favorite && at == Place::MAIN
        } else {
            self.shown.as_ref().is_some_and(|shown| shown.weapons < self.wearer.shown_weapons)
        };
        self.tell(Deed::WeaponDone(object, at));
        if let Some(ammo) = weapon.stats.ammo.map(|ammo| ammo.id) {
            // The weapon itself is not in use any more.
            if !self.gear.in_use().iter().any(|item| item.ammo == Some(ammo)) {
                if self.special.is_stand_in(Some(ammo)) {
                    let count = self.inventory.count(ammo);
                    self.inventory.discard(
                        self.wearer.holder,
                        Removal { object: ammo, count, stacks: &[] },
                        self.exchange,
                    );
                    if count > 0 {
                        self.tell(Deed::Listed(ammo));
                    }
                } else {
                    self.take_off(&TakeOff { slot: wanted.slot, is_heard: true, ..TakeOff::new(ammo) });
                }
            }
        }
        !stays
    }

    /// Takes the mark of being worn from a stack, and lets its model go.
    fn remove_worn(&mut self, object: FormId, stack: usize, at: Place, is_forced: bool) {
        let forms = self.forms();
        let found = self.inventory.get(object).and_then(|held| held.stacks().get(stack));
        let Some(Stack { marks, particulars, .. }) = found else { return };
        let is_kept = marks.contains(Marks::IS_FIXED) && !is_forced && !self.wearer.is_dead();
        self.tell(Deed::ScriptsTold {
            object,
            unique: particulars.unique.map(|unique| unique.number),
            reference: particulars.origin,
            is_on: false,
        });
        if is_kept {
            return;
        }
        if forms.armor.get(object).is_some() {
            self.tell(Deed::BodyChanged);
        } else {
            self.tell(Deed::Hidden(object, at));
        }
        if forms.ammo.get(object).is_some() {
            self.load(at, None);
        }
        let slot = at.slot(self.wearer.race, forms);
        self.unmark(object, stack, slot, is_forced);
    }

    fn unmark(&mut self, object: FormId, stack: usize, slot: Option<Link<EquipSlot>>, is_forced: bool) {
        let forms = self.forms();
        let stack = self.inventory.get(object).and_then(|held| held.stacks().get(stack));
        let Some(own) = stack.map(|stack| stack.particulars.clone()) else { return };
        let slot = mark_in(object, own.assembly.as_ref(), slot, forms).unwrap_or(Marks::FIRST_SLOT);
        self.inventory.take_off(object, Wearing { like: Some(&own), slot, is_fixed: false, is_forced }, forms);
    }

    /// Takes off all that is worn and held, as far as that can be taken off. What cannot be loses its mark too.
    pub fn take_all_off(&mut self) {
        let worn = self.inventory.held().iter().filter_map(|held| {
            let first = held.stacks().first().filter(|stack| stack.is_worn())?;
            Some((held.object(), first.particulars.assembly.clone()))
        });
        for (object, assembly) in worn.collect::<Vec<_>>() {
            self.take_off(&TakeOff { assembly, is_heard: true, ..TakeOff::new(object) });
        }
        let forms = self.forms();
        self.inventory.take_all_off(forms);
        let is_for_items = |item: &InUse| self.slots.for_items.contains(&item.slot);
        let was_held = self.gear.in_use().iter().any(is_for_items);
        self.stop_using_all();
        if was_held {
            self.tell(Deed::AnimationsChanged);
        }
    }

    pub(super) fn stop_using_all(&mut self) {
        let gone = self.gear.in_use.as_mut().map(std::mem::take).unwrap_or_default();
        self.tell_of_weapons(&gone);
    }

    /// Takes off each thing that is worn, from each slot in which it is. What cannot be taken off loses its mark too, but
    /// nobody is told of that.
    pub fn take_each_off(&mut self) {
        let forms = self.forms();
        let objects: Vec<FormId> = self.inventory.held().iter().map(Held::object).collect();
        for object in objects {
            let stacks = self.inventory.get(object).map_or(&[][..], Held::stacks);
            let worn = stacks.iter().filter(|stack| stack.is_worn()).flat_map(|stack| {
                let own = slot_of(object, stack.particulars.assembly.as_ref(), forms);
                let taken = own.map_or_else(Vec::new, |own| f4_forms::body::slots::base_slots(own, forms));
                let slots = (0..3).filter(|slot| stack.marks.contains(Marks::of_slot(*slot)));
                slots.map(|slot| taken.get(slot).copied()).collect::<Vec<_>>()
            });
            for slot in worn.collect::<Vec<_>>() {
                self.take_off(&TakeOff { slot, is_heard: true, ..TakeOff::new(object) });
            }
            self.inventory.unmark(object, forms);
        }
    }

    /// Takes off things of a kind, such as all lamps: all that `is_meant` is true for, or only the first one. What cannot
    /// be taken off is left out.
    pub fn take_off_where(&mut self, is_meant: impl Fn(FormId) -> bool, takes_all: bool) {
        let can_go = |held: &&Held| {
            let stacks = held.stacks();
            is_meant(held.object())
                && stacks.first().is_some_and(Stack::is_worn)
                && !stacks.iter().any(|stack| stack.marks.contains(Marks::IS_FIXED))
        };
        let limit = if takes_all { usize::MAX } else { 1 };
        let meant: Vec<FormId> = self.inventory.held().iter().filter(can_go).map(Held::object).take(limit).collect();
        for object in meant {
            self.take_off(&TakeOff { is_heard: true, ..TakeOff::new(object) });
        }
    }
}

/// How something in a menu is turned on or off.
#[derive(Clone, Copy, Debug)]
pub struct Toggle {
    /// What it is.
    pub object: FormId,
    /// The place of its stack.
    pub stack: usize,
    /// The slot that the player chose, if they did.
    pub slot: Option<Link<EquipSlot>>,
    /// Whether what is on can come off.
    pub can_take_off: bool,
    /// Whether this also puts on what cannot be taken off.
    pub is_forced: bool,
}

impl<B: Body> Dressing<'_, '_, B> {
    /// Puts something on, or takes it off if it is on. With a slot that is another one, it goes there.
    ///
    /// Gives whether that was allowed, and not whether the slot could be emptied.
    pub fn toggle(&mut self, toggle: Toggle) -> bool {
        use super::rules::Obstacle;

        let forms = self.forms();
        let Toggle { object, mut stack, slot, can_take_off, is_forced } = toggle;
        let meant = self.inventory.get(object).and_then(|held| Some((held.stacks().len(), held.stacks().get(stack)?)));
        if let Some((before, meant)) = meant.map(|(count, meant)| (count, meant.clone()))
            && self.inventory.join(object, forms) != before
        {
            let stacks = self.inventory.get(object).map_or(&[][..], Held::stacks);
            stack = stacks.iter().position(|stack| stack.can_join(&meant, forms)).unwrap_or(0);
        }
        let stacks = self.inventory.get(object).map_or(&[][..], Held::stacks);
        let Some(Stack { count, marks, particulars }) = stacks.get(stack).cloned() else { return true };
        let amount = if forms.ammo.get(object).is_some() { count } else { 1 };
        let own = slot_of(object, particulars.assembly.as_ref(), forms);
        let choices = own.map_or(1, |own| f4_forms::body::slots::choices(own, forms).len());
        let used = marks.intersection(Marks::WORN).bits().count_ones();
        let obstacle = self.obstacle(object, stack);
        if let Some(obstacle) = obstacle.filter(|obstacle| *obstacle != Obstacle::IsFixed || !is_forced) {
            self.tell(Deed::Said(match obstacle {
                Obstacle::IsLoosePart => Message::CannotPutOnPart,
                Obstacle::NeedsPowerArmor => Message::NeedsPowerArmor,
                Obstacle::IsInPowerArmor => Message::IsInPowerArmor,
                Obstacle::IsBroken => Message::IsBroken,
                Obstacle::Useless | Obstacle::NotForPlayer | Obstacle::IsFixed if used != 0 => Message::CannotTakeOff,
                Obstacle::Useless | Obstacle::NotForPlayer | Obstacle::IsFixed => Message::CannotPutOn,
            }));
            return false;
        }
        let assembly = particulars.assembly;
        let on = PutOn {
            count: amount,
            slot,
            may_wait: true,
            is_forced,
            is_heard: true,
            is_fixed: is_forced,
            ..PutOn::new(object, stack)
        };
        let off = TakeOff { assembly, count: amount, may_wait: true, is_heard: true, ..TakeOff::new(object) };
        let taken = own.map_or_else(Vec::new, |own| f4_forms::body::slots::base_slots(own, forms));
        if used == 0 {
            self.put_on(&on);
        } else if choices > 1 && choices == used as usize {
            if !can_take_off {
                return false;
            }
            if slot.is_some() {
                self.take_off(&TakeOff { slot, ..off });
            } else {
                for place in (0..3).filter(|place| marks.contains(Marks::of_slot(*place))) {
                    self.take_off(&TakeOff { slot: taken.get(place).copied(), ..off.clone() });
                }
            }
        } else {
            let first = (0..3).find(|place| marks.contains(Marks::of_slot(*place))).unwrap_or(0);
            let old = taken.get(first).copied();
            let changes_slot = slot.is_some() && slot != old && choices > 1;
            if count > used && changes_slot {
                self.put_on(&on);
            } else if can_take_off {
                self.take_off(&TakeOff { slot: old, is_forced, ..off });
                if changes_slot {
                    self.put_on(&on);
                }
            } else {
                return false;
            }
        }
        true
    }
}
