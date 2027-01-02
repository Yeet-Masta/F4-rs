//! Putting things on, and what comes off for them.

use f4_forms::{
    Form, FormId, Link,
    combat::EquipSlot,
    equipment::{Armor, WeaponKind},
    magic::{Casting, Delivery, Enchantment},
};

use super::{
    Body, Deed, Dressing, InUse, Message, Noise, Place, TakeOff, Waiting, is_changed, is_worn, made_armor, made_weapon,
    mark_in, slot_of, weapon_kind,
};
use crate::inventory::{Held, Marks, Particulars, Stack, Wearing, moving::Delivery as Received, worth::Carried};
use crate::magic::MagicItem;

/// What is to be put on, or used if one eats or drinks it.
#[derive(Clone, Debug, PartialEq)]
pub struct PutOn {
    /// What it is.
    pub object: FormId,
    /// The place of the stack that is meant.
    pub stack: usize,
    /// How many of them. Of ammunition, 0 stands for all.
    pub count: u32,
    /// The slot, if it is not the one that such things have.
    pub slot: Option<Link<EquipSlot>>,
    /// Whether it can wait until its model is read.
    pub may_wait: bool,
    /// Whether it also takes the place of what cannot be taken off. It then cannot be taken off either.
    pub is_forced: bool,
    /// Whether the player hears it.
    pub is_heard: bool,
    /// Whether whoever wears it cannot take it off from now on.
    pub is_fixed: bool,
}

impl PutOn {
    /// One of a stack, which whoever wears it can take off again.
    pub fn new(object: FormId, stack: usize) -> Self {
        Self {
            object,
            stack,
            count: 1,
            slot: None,
            may_wait: false,
            is_forced: false,
            is_heard: false,
            is_fixed: false,
        }
    }
}

impl<B: Body> Dressing<'_, '_, B> {
    /// Puts something on, after what is in its way came off. Gives whether that was possible.
    ///
    /// Food is eaten, if it has no animation that does so later.
    pub fn put_on(&mut self, wanted: &PutOn) -> bool {
        let object = wanted.object;
        let stacks = self.inventory.get(object).map_or(&[][..], Held::stacks);
        let meant = stacks.get(wanted.stack).map(|stack| stack.particulars.clone()).unwrap_or_default();
        let wanted = PutOn { slot: wanted.slot.or_else(|| self.wanted_slot(object, &meant)), ..wanted.clone() };
        let is_used = !wanted.is_forced && self.is_used_with_animation(object, &meant);
        let is_done = !is_used && self.replace(&wanted, &meant);
        if is_done && wanted.is_fixed && is_worn(self.inventory, object) {
            let forms = self.forms();
            self.inventory.set_fixed(object, true, forms);
        }
        self.tell(Deed::Asked { object, is_on: true });
        is_done
    }

    /// The slot for a weapon or a shield. Others find theirs later.
    fn wanted_slot(&self, object: FormId, meant: &Particulars) -> Option<Link<EquipSlot>> {
        let forms = self.forms();
        let is_shield = || {
            let part = u32::try_from(self.wearer.race.numbers.shield).ok().and_then(|part| 1_u32.checked_shl(part));
            part.is_some_and(|part| forms.armor.get(object).is_some_and(|armor| armor.data.body_parts & part != 0))
        };
        let has_own = forms.weapons.get(object).is_some() || is_shield();
        has_own.then(|| slot_of(object, meant.assembly.as_ref(), forms)).flatten()
    }

    fn is_used_with_animation(&mut self, object: FormId, meant: &Particulars) -> bool {
        let thing = Carried::find(self.forms(), object);
        let labels = thing.map(|thing| thing.labels(meant.assembly.as_ref(), self.forms()));
        let label = self.special.used_with_animation;
        let has_animation = labels.zip(label).is_some_and(|(labels, label)| labels.contains(&label));
        has_animation && self.body.uses_with_animation(object)
    }

    /// Empties the slot, and puts the thing there.
    fn replace(&mut self, wanted: &PutOn, meant: &Particulars) -> bool {
        /// The flag of races whose crippled limbs do not matter for what they hold.
        const HOLDS_ANYWAY: u32 = 1 << 19;

        let forms = self.forms();
        let PutOn { object, .. } = *wanted;
        let is_waiting = self.has_to_wait(object, wanted.may_wait);
        let mut wanted = PutOn { may_wait: is_waiting, ..wanted.clone() };
        let mut slot = slot_of(object, meant.assembly.as_ref(), forms);
        if slot.is_some() {
            if self.wearer.race.numbers.more_flags & HOLDS_ANYWAY == 0 {
                wanted.slot = wanted.slot.or(slot);
                slot = wanted.slot;
                if slot.is_some_and(|slot| self.is_hurt(slot)) {
                    self.say(Message::ArmIsCrippled);
                    return false;
                }
            }
            let is_free = |slot| self.gear.in_slot(slot, forms).all(|item| self.can_take_off(item));
            if !wanted.is_forced && !slot.is_none_or(is_free) {
                self.say(Message::CannotTakeOff);
                return false;
            }
        }
        let place = self.place_of(slot);
        let is_held = forms.weapons.get(object).is_some() || forms.ammo.get(object).is_some();
        if !is_waiting && is_held && self.body.is_attacking(place) {
            self.tell(Deed::AttackStopped);
        }

        let parents = slot.and_then(|slot| forms.get(slot)).map_or(0, |slot| slot.data.parents.len());
        let is_for_items = slot.is_some_and(|slot| self.slots.for_items.contains(&slot));
        let mut gets_back = Vec::new();
        if let Some(slot) = slot {
            let is_for_both = self.wearer.is_player() && is_for_items && parents > 1;
            let before: Vec<InUse> =
                if is_for_both { self.gear.in_slot(slot, forms).cloned().collect() } else { Vec::new() };
            self.replacing = Some(slot);
            self.empty(slot, is_waiting, wanted.is_forced);
            if !is_waiting {
                self.use_in(object, meant, slot, place);
                if is_for_both {
                    self.gear.one_handed = before.into_iter().filter(|item| self.is_for_one_hand(item.slot)).collect();
                } else if self.wearer.is_player() && is_for_items {
                    gets_back = std::mem::take(&mut self.gear.one_handed);
                    gets_back.retain(|item| item.slot != slot);
                }
            }
        }
        if is_waiting {
            self.wait_to_put_on(&wanted);
        } else {
            self.wear(&wanted, meant);
        }
        self.tell(Deed::Listed(object));
        self.replacing = None;
        if !is_waiting {
            if is_for_items {
                self.tell(Deed::AnimationsChanged);
            }
            for item in gets_back {
                self.hold_again(&item);
            }
            self.tell(Deed::DamageChanged);
        }
        true
    }

    /// Whether a limb is crippled that is needed for a slot. It does not matter in furniture from which one can fight.
    fn is_hurt(&self, slot: Link<EquipSlot>) -> bool {
        let Some(form) = self.forms().get(slot).map(|form| &form.data) else { return false };
        if !form.parents.is_empty() {
            let is_optional = self.slots.optional.contains(&slot);
            return !is_optional && form.parents.iter().flatten().any(|parent| self.is_hurt(*parent));
        }
        form.condition.is_some_and(|condition| self.body.is_crippled(condition)) && !self.wearer.fights_from_furniture
    }

    fn is_for_one_hand(&self, slot: Link<EquipSlot>) -> bool {
        self.forms().get(slot).is_some_and(|slot| slot.data.parents.len() < 2)
    }

    /// Notes what is in a slot now, and loads a weapon.
    fn use_in(&mut self, object: FormId, meant: &Particulars, slot: Link<EquipSlot>, place: Place) {
        if self.gear.in_use.is_none() {
            return;
        }
        let assembly = meant.assembly.clone();
        let weapon = made_weapon(object, assembly.as_ref(), self.forms());
        let ammo = weapon.as_ref().and_then(|weapon| weapon.stats.ammo).map(|ammo| ammo.id);
        let is_weapon = weapon.is_some();
        self.gear.insert(InUse { object, assembly, slot, place, ammo: None });
        if is_weapon {
            self.load(place, ammo);
            self.tell(Deed::WeaponChanged(place));
        }
    }

    /// Puts ammunition into the weapon at a place, or takes it out.
    pub(super) fn load(&mut self, place: Place, ammo: Option<FormId>) {
        let forms = self.forms();
        let weapons = self.gear.in_use.iter_mut().flatten().filter(|item| forms.weapons.get(item.object).is_some());
        let Some(weapon) = weapons.into_iter().find(|weapon| weapon.place == place) else { return };
        if weapon.ammo != ammo {
            weapon.ammo = ammo;
            self.tell(Deed::AmmoChanged(place, ammo));
        }
    }

    /// Takes something into one hand again, after something for both hands is gone.
    pub(super) fn hold_again(&mut self, item: &InUse) {
        let count = self.inventory.count(item.object);
        if count == 0 || (count == 1 && is_worn(self.inventory, item.object)) {
            return;
        }
        let stacks = self.inventory.get(item.object).map_or(&[][..], Held::stacks);
        let stack = stacks.iter().position(|stack| super::has_parts(stack, item.assembly.as_ref())).unwrap_or(0);
        self.put_on(&PutOn { slot: Some(item.slot), is_heard: true, ..PutOn::new(item.object, stack) });
    }

    /// The stack that is meant, after other changes could have moved it.
    fn find_again(&self, object: FormId, place: usize, meant: &Particulars) -> Option<usize> {
        let stacks = self.inventory.get(object)?.stacks();
        if is_changed(meant.assembly.as_ref()).is_none() {
            // As in the original, things without parts are only known by their place.
            let is_plain = |stack: &Stack| super::has_parts(stack, None);
            let is_there = stacks.get(place).is_some_and(is_plain);
            return if is_there { Some(place) } else { stacks.iter().position(is_plain) };
        }
        let is_there = stacks.get(place).is_some_and(|stack| stack.particulars == *meant);
        if is_there { Some(place) } else { stacks.iter().position(|stack| stack.particulars == *meant) }
    }

    /// Wears, holds or uses something for which there is room now.
    fn wear(&mut self, wanted: &PutOn, meant: &Particulars) {
        let forms = self.forms();
        let object = wanted.object;
        let Some(thing) = Carried::find(forms, object) else { return };
        let stacks = self.inventory.get(object).map_or(&[][..], Held::stacks);
        let found = self.find_again(object, wanted.stack, meant);
        let stack = found.and_then(|place| stacks.get(place)).cloned();
        let particulars = stack.as_ref().map(|stack| stack.particulars.clone());
        let told = Deed::ScriptsTold {
            object,
            unique: particulars.as_ref().and_then(|own| own.unique).map(|unique| unique.number),
            reference: particulars.as_ref().and_then(|own| own.origin),
            is_on: true,
        };
        let is_for_quest = particulars.as_ref().is_some_and(|own| own.is_needed_by_quest(forms));
        let (is_weapon, is_ammo) = (matches!(thing, Carried::Weapon(_)), matches!(thing, Carried::Ammo(_)));
        if is_ammo && is_for_quest {
            self.tell(told);
            return;
        }
        let marks = stack.as_ref().map_or(Marks::empty(), |stack| stack.marks);
        if marks.contains(Marks::IS_FIXED) && !wanted.is_forced {
            self.say(Message::CannotPutOn);
            return;
        }
        let assembly = meant.assembly.as_ref();
        let is_there = mark_in(object, assembly, wanted.slot, forms).is_some_and(|mark| marks.contains(mark));
        let all = self.inventory.count(object);
        if (!is_weapon && !is_ammo && is_there) || all == 0 {
            return;
        }
        let count = if is_ammo && wanted.count == 0 { all } else { wanted.count };
        let worn = Worn { object, count, place: self.place_of(wanted.slot), is_forced: wanted.is_forced };
        let own = particulars.as_ref();
        match thing {
            Carried::Weapon(_) => {
                if !self.hold_weapon(worn, own) {
                    return;
                }
            }
            Carried::Armor(armor) => {
                if !self.wear_armor(armor, worn, own) {
                    return;
                }
            }
            Carried::Light(_) => {
                self.tell(Deed::Heard(object, Noise::Lamp));
                self.add_worn(worn, own);
                self.tell(Deed::PutOn(object));
            }
            Carried::Ammo(_) => {
                self.add_worn(worn, own);
                self.tell(Deed::PutOn(object));
                self.load(worn.place, Some(object));
            }
            Carried::Ingredient(_) => {
                self.tell(told);
                if is_for_quest {
                    self.say(Message::QuestNeedsFood);
                    return;
                }
                self.body.consumes(object, found.unwrap_or(0));
                self.tell(Deed::Heard(object, Noise::Use));
                self.tell(Deed::PutOn(object));
                return;
            }
            Carried::Ingestible(form) => {
                if self.special.battery.is_some_and(|battery| form.data.magic.keywords.0.contains(&battery)) {
                    self.say(Message::IsNoFood);
                } else if is_for_quest {
                    self.say(Message::QuestNeedsFood);
                } else if MagicItem::new(&form.data, forms).is_poison() {
                    if self.wearer.is_player() {
                        self.tell(Deed::PoisonChosen(object));
                        return;
                    }
                } else {
                    self.tell(told);
                    if self.body.consumes(object, found.unwrap_or(0)) {
                        self.tell(Deed::Heard(object, Noise::Use));
                        self.tell(Deed::PutOn(object));
                    }
                    return;
                }
            }
            Carried::Book(_) | Carried::Holotape(_) => {}
            Carried::Key(_) | Carried::Misc(_) => self.say(Message::CannotPutOn),
        }
        if wanted.is_heard {
            self.let_hear(object, Noise::PickUp);
        }
        self.tell(Deed::WeightChanged);
        self.tell(told);
    }

    /// Takes a weapon into the hand. Gives false if its magic does not work for the player.
    fn hold_weapon(&mut self, worn: Worn, own: Option<&Particulars>) -> bool {
        /// The flag of weapons that are loaded by hand for each shot, such as the laser musket.
        const IS_CRANKED: u32 = 1 << 3;

        let forms = self.forms();
        let Worn { object, place, .. } = worn;
        if self.can_wear_magic_of(object, own) {
            self.add_worn(worn, own);
            self.tell(Deed::PutOn(object));
            let weapon = self.gear.weapon_at(place, forms).cloned();
            let stats = weapon
                .as_ref()
                .and_then(|weapon| Some(made_weapon(weapon.object, weapon.assembly.as_ref(), forms)?.stats));
            if let Some((weapon, stats)) = weapon.zip(stats) {
                self.begin_magic(weapon.object, own);
                let ammo = stats.ammo.map(|ammo| ammo.id);
                let is_stand_in = self.special.is_stand_in(ammo);
                if let Some(ammo) = ammo.filter(|_| is_stand_in) {
                    self.inventory.receive(self.wearer.holder, Received::new(ammo, 1), self.exchange);
                }
                self.load_from_inventory(place);
                if if is_stand_in { self.wearer.is_player() } else { stats.flags & IS_CRANKED == 0 } {
                    self.tell(Deed::AmmoCounted(place));
                }
            }
            self.tell(Deed::WeaponReady(object, place));
        } else if self.wearer.is_player() {
            self.tell(Deed::Said(Message::CannotUseMagic));
            return false;
        }
        self.change_values(object, own, 1.0);
        true
    }

    /// Puts armor on. Gives false if its magic does not work for the player.
    fn wear_armor(&mut self, armor: &Form<Armor>, worn: Worn, own: Option<&Particulars>) -> bool {
        let object = armor.id;
        let works = self.can_wear_magic_of(object, own);
        if works && self.add_worn(Worn { count: worn.count.min(1), ..worn }, own) {
            if is_worn(self.inventory, object) {
                self.begin_magic(object, own);
            }
            self.tell(Deed::PutOn(object));
        }
        if !works && self.wearer.is_player() {
            self.tell(Deed::Said(Message::CannotUseMagic));
            return false;
        }
        self.tell(Deed::ResistancesChanged);
        self.change_values(object, own, 1.0);
        true
    }

    /// Whether all magic works for somebody that is on something as long as it is worn. That of the thing itself and
    /// not of its parts decides at last.
    fn can_wear_magic_of(&self, object: FormId, own: Option<&Particulars>) -> bool {
        let forms = self.forms();
        let is_lasting = |enchantment: &Link<Enchantment>| {
            forms.get(*enchantment).is_some_and(|Form { data, .. }| {
                data.casting == Some(Casting::AsLongAsWorn) && data.delivery == Some(Delivery::Caster)
            })
        };
        let magic = magic_of(object, own, forms);
        let last = magic.of_thing.filter(is_lasting);
        match last {
            Some(last) => self.body.can_wear_magic(last),
            None => magic.of_parts.into_iter().filter(is_lasting).all(|one| self.body.can_wear_magic(one)),
        }
    }

    fn begin_magic(&mut self, object: FormId, own: Option<&Particulars>) {
        self.tell(Deed::MagicBegins(object, Box::new(own.cloned().unwrap_or_default())));
    }

    /// Changes the actor values that something changes while it is worn.
    pub(super) fn change_values(&mut self, object: FormId, own: Option<&Particulars>, factor: f32) {
        let forms = self.forms();
        let assembly = own.and_then(|own| own.assembly.as_ref());
        let changes = match (forms.armor.get(object), made_weapon(object, assembly, forms)) {
            (Some(armor), _) => made_armor(armor, assembly, forms).actor_values.into_owned(),
            (None, Some(weapon)) => weapon.actor_values.into_owned(),
            (None, None) => return,
        };
        for (value, amount) in changes {
            if amount != 0 && forms.get(value).is_some() {
                self.tell(Deed::ValueChanged(value, amount as f32 * factor));
            }
        }
    }

    /// Loads the weapon at a place if nothing is in it. Gives whether something is.
    pub(super) fn load_from_inventory(&mut self, place: Place) -> bool {
        let forms = self.forms();
        let Some(weapon) = self.gear.weapon_at(place, forms) else { return false };
        if weapon.ammo.is_some() {
            return true;
        }
        let made = made_weapon(weapon.object, weapon.assembly.as_ref(), forms);
        let Some(ammo) = made.and_then(|weapon| forms.get(weapon.stats.ammo?)) else { return false };
        // Of batteries, the one with the most in it.
        let stacks = self.inventory.get(ammo.id).filter(|_| ammo.data.health > 0).map_or(&[][..], Held::stacks);
        let (mut fullest, mut best) = (0, 0.0);
        for (place, stack) in stacks.iter().enumerate() {
            let left = stack.particulars.item.health().unwrap_or(1.0);
            if left > best {
                (fullest, best) = (place, left);
            }
        }
        let slot = place.slot(self.wearer.race, forms);
        self.put_on(&PutOn { slot, is_heard: true, ..PutOn::new(ammo.id, fullest) })
    }
}

/// Something that is put on at a place.
#[derive(Clone, Copy, Debug)]
pub struct Worn {
    /// What it is.
    pub object: FormId,
    /// How many.
    pub count: u32,
    /// Where.
    pub place: Place,
    /// See [`PutOn::is_forced`].
    pub is_forced: bool,
}

impl<B: Body> Dressing<'_, '_, B> {
    /// Marks something as worn, whoever has it or gets it now, and lets it appear. Armor that one sees on the same parts
    /// of the body comes off. Gives false if that cannot be taken off.
    ///
    /// This asks nothing else. [`put_on`](Self::put_on) is the way for what people do.
    pub fn add_worn(&mut self, worn: Worn, own: Option<&Particulars>) -> bool {
        let forms = self.forms();
        let Worn { object, count, place, is_forced } = worn;
        let armor = forms.armor.get(object);
        if armor.is_some_and(|armor| !self.bare(armor, own, is_forced)) {
            return false;
        }
        if forms.ammo.get(object).is_some()
            && let Some(other) = self.gear.weapon_at(place, forms).and_then(|weapon| weapon.ammo)
            && other != object
        {
            let slot = place.slot(self.wearer.race, forms);
            self.take_off(&TakeOff { count: u32::MAX, slot, is_heard: true, ..TakeOff::new(other) });
        }
        if self.inventory.count(object) == 0 {
            let particulars = own.cloned().unwrap_or_default();
            let delivery = Received { particulars, ..Received::new(object, count) };
            self.inventory.receive(self.wearer.holder, delivery, self.exchange);
        }
        let assembly = own.and_then(|own| own.assembly.as_ref());
        let slot = self.mark_of(object, assembly, place);
        let wearing = Wearing { like: own, slot, is_fixed: is_forced, is_forced: false };
        self.inventory.put_on(object, count, wearing, forms);
        self.show(object, place, own);
        true
    }

    fn show(&mut self, object: FormId, place: Place, own: Option<&Particulars>) {
        let forms = self.forms();
        let held = self.gear.at(place).map(|item| (item.object, item.ammo));
        if let Some(kind) = weapon_kind(object, forms) {
            if self.wearer.is_player() && kind == WeaponKind::Bow {
                self.load_from_inventory(Place::MAIN);
            }
            let weapon = self.gear.weapon_at(place, forms).map(|weapon| weapon.object);
            let is_thrown = |weapon| matches!(weapon_kind(weapon, forms), Some(WeaponKind::Grenade | WeaponKind::Mine));
            if let Some(weapon) = weapon.filter(|weapon| !is_thrown(*weapon)) {
                self.tell(Deed::Shown(weapon, place));
            }
        } else if forms.lights.get(object).is_some() {
            if let Some((lamp, _)) = held.filter(|(held, _)| forms.lights.get(*held).is_some()) {
                self.tell(Deed::Shown(lamp, place));
            }
        } else if forms.ammo.get(object).is_some() {
            if let Some((_, Some(ammo))) = held {
                self.tell(Deed::Shown(ammo, place));
            }
        } else if let Some(armor) = forms.armor.get(object) {
            self.tell(Deed::BodyChanged);
            if let Some(own) = own.filter(|_| self.wearer.is_in_power_armor) {
                let labels = Carried::Armor(armor).labels(own.assembly.as_ref(), forms);
                let is_piece = self.special.power_armor.is_some_and(|label| labels.contains(&label));
                let condition = if is_piece { own.item.health().unwrap_or(1.0) } else { 0.0 };
                self.tell(Deed::PowerArmorChanged { object, condition: Some(condition) });
            }
        }
    }

    /// Takes off what one sees where new armor comes. Gives false if the last of it cannot be taken off.
    fn bare(&mut self, new: &Form<Armor>, own: Option<&Particulars>, is_forced: bool) -> bool {
        let forms = self.forms();
        let covers = |object: FormId, part: usize| {
            forms.armor.get(object).is_some_and(|armor| armor.data.body_parts & 1 << part != 0)
        };
        let mut can_wear = true;
        for part in (0..32).filter(|part| new.data.body_parts & 1 << part != 0) {
            for place in 0..32 {
                let Some(seen) = self.shown.as_ref().and_then(|shown| shown.armor[place]) else { continue };
                if Some(seen) == self.wearer.skin || !covers(seen, part) {
                    continue;
                }
                // What is taken off is the first thing that is worn there, which one does not have to see.
                let worn = self.inventory.worn().map(|(held, _)| held).filter(|held| held.stacks()[0].is_worn());
                // As in the original, a lamp in the hand counts as worn on every part of the body.
                let is_there = |held: &&Held| covers(held.object(), part) || forms.lights.get(held.object()).is_some();
                let Some(held) = worn.into_iter().find(is_there) else {
                    can_wear = true;
                    continue;
                };
                let object = held.object();
                let is_fixed = held.stacks().iter().any(|stack| stack.marks.contains(Marks::IS_FIXED));
                can_wear = is_forced || !is_fixed;
                if !can_wear {
                    continue;
                }
                let assembly = own.and_then(|own| own.assembly.as_ref());
                if !self.is_being_replaced(object, assembly) {
                    self.take_off(&TakeOff { is_forced, is_heard: true, ..TakeOff::new(object) });
                }
                if let Some(shown) = self.shown.as_mut().filter(|shown| shown.armor.contains(&Some(seen))) {
                    for armor in shown.armor.iter_mut().filter(|armor| **armor == Some(seen)) {
                        *armor = None;
                    }
                    self.tell(Deed::ArmorHidden(seen));
                }
            }
        }
        can_wear
    }

    /// Whether the slot of something is emptied for something else at this moment.
    fn is_being_replaced(&self, object: FormId, assembly: Option<&f4_forms::instance::Assembly>) -> bool {
        let slot = slot_of(object, assembly, self.forms());
        self.replacing.zip(slot).is_some_and(|(replacing, slot)| super::conflict(replacing, slot, self.forms()))
    }
}

/// The magic that is on something.
struct Magic {
    of_parts: Vec<Link<Enchantment>>,
    /// That of its form, or else its own.
    of_thing: Option<Link<Enchantment>>,
}

fn magic_of(object: FormId, own: Option<&Particulars>, forms: &f4_forms::Forms) -> Magic {
    let assembly = own.and_then(|own| own.assembly.as_ref());
    let (of_parts, of_form) = if let Some(armor) = forms.armor.get(object) {
        (made_armor(armor, assembly, forms).additions.enchantments, armor.data.equipment.enchantment)
    } else if let Some(weapon) = made_weapon(object, assembly, forms) {
        (weapon.additions.enchantments, weapon.form.data.equipment.enchantment)
    } else {
        (Vec::new(), None)
    };
    let of_form = of_form.filter(|enchantment| forms.get(*enchantment).is_some());
    let own = || own?.item.enchantment.map(|(enchantment, _)| enchantment);
    Magic { of_parts, of_thing: of_form.or_else(own) }
}

impl<B: Body> Dressing<'_, '_, B> {
    /// Whether something waits for its model rather than being put on or taken off at once.
    pub(super) fn has_to_wait(&self, object: FormId, may_wait: bool) -> bool {
        may_wait
            && match Carried::find(self.forms(), object) {
                Some(Carried::Armor(_) | Carried::Weapon(_) | Carried::Ammo(_) | Carried::Light(_)) => {
                    self.wearer.can_wait
                }
                Some(Carried::Book(_) | Carried::Ingredient(_) | Carried::Ingestible(_)) => false,
                // What cannot be put on waits too, and only then the player hears that.
                Some(Carried::Holotape(_) | Carried::Key(_) | Carried::Misc(_)) | None => true,
            }
    }

    fn wait_to_put_on(&mut self, wanted: &PutOn) {
        /// The player changes guns with an animation if it goes to a slot for items.
        fn is_for_items<B>(dressing: &Dressing<'_, '_, B>, slot: Option<Link<EquipSlot>>) -> bool {
            slot.is_some_and(|slot| dressing.slots.for_items.contains(&slot))
        }
        if self.gear.in_use.is_some() {
            self.gear.wait(Waiting::On(wanted.clone()));
        }
        let is_weapon = self.forms().weapons.get(wanted.object).is_some();
        if self.wearer.is_player() && is_weapon && self.wearer.has_weapon_out && is_for_items(self, wanted.slot) {
            self.tell(Deed::GunChanging);
        }
    }
}
