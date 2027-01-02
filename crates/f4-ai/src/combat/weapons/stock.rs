//! Finding out what somebody has for a fight: one item for each thing and each place where they can hold it.

use std::{cmp::Ordering, collections::HashSet};

use f4_formats::plugin::Tag;
use f4_forms::{
    Any, FormType, Forms, Link,
    equipment::{Ammo, Armor, Weapon, WeaponKind},
    instance::MadeWeapon,
    light::Light,
    magic::{Ingestible, Spell, SpellKind},
    projectile::Projectile,
};

use super::{
    Gun, Hand, Item, Kind, Object, Rules, Shot, Stack, Use, Weapons, Wielder, hands,
    item::torch_score,
    magic::{Magic, Vessel},
    rating::{gun_score, melee_score, projectile, spell_factor},
};
use crate::combat::controller::KeptKey;

/// The type of records of scrolls, which the game has no more.
const SCROLL: Tag = Tag(*b"SCRL");

impl Weapons {
    /// Adds everything that somebody has, whether it is there already or not.
    pub(super) fn add_all(&mut self, wielder: &mut impl Wielder, rules: &Rules) {
        let stacks = wielder.stacks();
        for object in objects(&stacks) {
            self.add_held(object, &stacks, wielder, rules);
        }
        for spell in wielder.spells() {
            self.add(Object::plain(spell), wielder, rules);
        }
        let unarmed = wielder.unarmed();
        self.add(unarmed, wielder, rules);
        if let Some(slot) = wielder.block_slot().filter(|_| wielder.can_hold_weapons()) {
            let block = Item::new(Object::plain(unarmed.form), 1.0, Use::Near(Hand::WeaponBlock, 0.0));
            self.add_item(block, slot, wielder, rules);
        }
    }

    /// Adds what is new, and takes away what somebody does not have any more.
    pub(super) fn take_stock(&mut self, wielder: &mut impl Wielder, rules: &Rules) {
        let items = self.by_category.iter().flatten().filter_map(|&key| self.items[key].object);
        let ammo = self.ammo.iter().map(|&ammo| Object::plain(ammo));
        let mut gone: HashSet<_> = items.chain(self.guns.iter().copied()).chain(ammo).collect();
        self.counts.clear();
        self.fixed.clear();

        let stacks = wielder.stacks();
        for object in objects(&stacks) {
            if gone.remove(&object) {
                self.count_all(object, &stacks, wielder);
            } else {
                self.add_held(object, &stacks, wielder, rules);
            }
        }
        let spells = wielder.spells().into_iter().map(Object::plain);
        for object in spells.chain([wielder.unarmed()]) {
            if !gone.remove(&object) {
                self.add(object, wielder, rules);
            }
        }
        let is_gone = |object: Object| gone.contains(&object);
        let items = &self.items;
        for list in &mut self.by_category {
            list.retain(|&key| {
                let item = &items[key];
                let ammo = item.ammo().map(Object::plain);
                !item.object.into_iter().chain(ammo).any(is_gone)
            });
        }
        self.guns.retain(|&gun| !is_gone(gun));
        self.ammo.retain(|&ammo| !is_gone(Object::plain(ammo)));
    }

    /// Rates all items anew, and puts the best ones first.
    pub(super) fn rate_all(&mut self, wielder: &impl Wielder, rules: &Rules) {
        let hands = hands(wielder);
        let Self { items, by_category, .. } = self;
        for list in by_category {
            for &key in &*list {
                let score = items[key].rate(&hands, wielder, rules);
                items[key].score = score;
            }
            list.sort_by(|&one, &other| compare(&items[one], &items[other]));
        }
    }

    /// How many there are of a thing. Nothing if nobody counted it, as for spells.
    pub(super) fn count(&self, object: Object) -> Option<u32> {
        self.counts.iter().find(|(other, _)| *other == object).map(|&(_, count)| count)
    }

    fn add_held(&mut self, object: Object, stacks: &[Stack], wielder: &mut impl Wielder, rules: &Rules) {
        let is_potion = wielder.forms().type_of(object.form.id) == Some(Ingestible::TAG);
        let is_needed = || stacks.iter().any(|stack| stack.object.form == object.form && stack.is_needed);
        // Nobody drinks what a quest needs.
        if !(is_potion && is_needed()) && self.add(object, wielder, rules) {
            self.count_all(object, stacks, wielder);
        }
    }

    /// Counts a thing in all stacks. Staffs without enough charge for one use do not count, but empty ones do.
    fn count_all(&mut self, object: Object, stacks: &[Stack], wielder: &impl Wielder) {
        let weapon = wielder.weapon(object);
        let is_staff = weapon.is_some_and(|weapon| weapon.stats.kind == Some(WeaponKind::Staff));
        let cost = if is_staff { wielder.charge_cost(object) } else { 0.0 };
        let mut count = 0_u32;
        for stack in stacks.iter().filter(|stack| stack.object == object) {
            if cost <= 0.0 || stack.charge <= 0.0 || stack.charge >= cost {
                count = count.wrapping_add(stack.count);
            }
            if stack.is_fixed {
                self.fixed.push(object);
            }
        }
        match self.counts.iter_mut().find(|(other, _)| *other == object) {
            Some((_, known)) => *known = count,
            None => self.counts.push((object, count)),
        }
    }

    /// Adds the items for a thing. Says whether it is good for anything.
    fn add(&mut self, object: Object, wielder: &mut impl Wielder, rules: &Rules) -> bool {
        match wielder.forms().type_of(object.form.id) {
            Some(Weapon::TAG) => self.add_weapon(object, wielder, rules),
            Some(Ammo::TAG) => {
                self.ammo.push(object.form);
                for gun in self.guns.clone() {
                    self.add_loaded(gun, object.form, wielder, rules);
                }
                true
            }
            Some(Armor::TAG) => {
                wielder.is_shield(object) && {
                    let score = wielder.armor_rating(object).into();
                    self.add_near(object, Hand::Shield, score, wielder, rules)
                }
            }
            Some(Light::TAG) => {
                let score = torch_score(wielder);
                self.add_near(object, Hand::Torch, score, wielder, rules)
            }
            Some(Ingestible::TAG) => self.add_magic(object, Vessel::Potion, wielder, rules),
            Some(Spell::TAG) => {
                let kind = wielder.forms().get(Link::<Spell>::new(object.form.id)).and_then(|spell| spell.data.kind);
                matches!(kind, Some(SpellKind::Spell | SpellKind::Poison))
                    && wielder.knows_enough(object.form)
                    && self.add_magic(object, Vessel::Spell, wielder, rules)
            }
            Some(SCROLL) => self.add_magic(object, Vessel::Scroll, wielder, rules),
            _ => false,
        }
    }

    fn add_weapon(&mut self, object: Object, wielder: &mut impl Wielder, rules: &Rules) -> bool {
        let Some(weapon) = wielder.weapon(object) else { return false };
        let has_ammo = weapon.stats.ammo.is_some_and(|ammo| wielder.forms().get(ammo).is_some());
        match weapon.stats.kind {
            Some(WeaponKind::Staff) => {
                let has_magic = has_magic(&weapon, wielder.forms());
                let object = Object::plain(object.form);
                has_magic && wielder.can_use(object) && self.add_magic(object, Vessel::Staff, wielder, rules)
            }
            Some(WeaponKind::Bow | WeaponKind::Gun | WeaponKind::Grenade) if has_ammo => {
                self.guns.push(object);
                for ammo in self.ammo.clone() {
                    self.add_loaded(object, ammo, wielder, rules);
                }
                true
            }
            Some(WeaponKind::Bow | WeaponKind::Gun | WeaponKind::Grenade) => self.add_gun(object, None, wielder, rules),
            Some(WeaponKind::Mine) => false,
            _ => {
                wielder.can_use(object) && {
                    let score = melee_score(object, wielder, rules);
                    self.add_near(object, Hand::Weapon, score, wielder, rules)
                }
            }
        }
    }

    /// Adds a gun with bullets, if they fit. As in the original, that is never so for grenades with bullets.
    fn add_loaded(&mut self, gun: Object, ammo: Link<Any>, wielder: &mut impl Wielder, rules: &Rules) {
        let Some(weapon) = wielder.weapon(gun) else { return };
        let is_gun = matches!(weapon.stats.kind, Some(WeaponKind::Bow | WeaponKind::Gun));
        if is_gun && weapon.stats.ammo.is_some_and(|fitting| fitting.id == ammo.id) {
            self.add_gun(gun, Some(Link::new(ammo.id)), wielder, rules);
        }
    }

    fn add_gun(&mut self, object: Object, ammo: Option<Link<Ammo>>, wielder: &mut impl Wielder, rules: &Rules) -> bool {
        if !wielder.can_use(object) {
            return false;
        }
        let Some(weapon) = wielder.weapon(object) else { return false };
        let forms = wielder.forms();
        let range = rules.ranges.of_weapon(&weapon, ammo, wielder.scale(), rules, forms);
        let score = gun_score(object, ammo, range.max, wielder, rules);
        let shot = match weapon.stats.kind {
            Some(WeaponKind::Grenade) => {
                let explodes = projectile(&weapon, weapon.stats.ammo, forms).is_some_and(|projectile| {
                    projectile.flags & Projectile::HAS_OTHER_TRIGGER != 0 && projectile.explosion_time > 0.0
                });
                if explodes { Shot::Grenade } else { Shot::Thrown }
            }
            _ => Shot::Fired,
        };
        let has_scope = weapon.stats.flags & Weapon::HAS_SCOPE != 0;
        let optimal = rules.optimal.of_gun(range, weapon.stats.range, weapon.stats.out_of_range_factor, has_scope);
        self.add_in_slot(object, score, Use::Far(Gun { shot, ammo, range, optimal }), wielder, rules)
    }

    fn add_near(&mut self, object: Object, hand: Hand, score: f32, wielder: &mut impl Wielder, rules: &Rules) -> bool {
        let scale = wielder.scale();
        let range = match wielder.weapon(object) {
            Some(weapon) => rules.ranges.of_weapon(&weapon, None, scale, rules, wielder.forms()),
            None => rules.ranges.of_arm(scale, &rules.arms),
        };
        self.add_in_slot(object, score, Use::Near(hand, range.max), wielder, rules)
    }

    fn add_magic(&mut self, object: Object, vessel: Vessel, wielder: &mut impl Wielder, rules: &Rules) -> bool {
        let Some(appraisal) = wielder.appraise(object).filter(|it| it.is_affordable) else { return false };
        let range = rules.ranges.of_spell(appraisal.reach, rules, wielder.forms());
        let score = spell_factor(vessel, range.max, &wielder.style(), &rules.rating) * appraisal.worth;
        let magic = Magic {
            vessel,
            caster: appraisal.caster,
            effect: Some(appraisal.effect),
            duration: appraisal.duration,
            magnitude: appraisal.magnitude,
            cost: appraisal.cost,
            range,
        };
        self.add_in_slot(object, score, Use::Magic(magic), wielder, rules)
    }

    fn add_in_slot(
        &mut self,
        object: Object,
        score: f32,
        usage: Use,
        wielder: &mut impl Wielder,
        rules: &Rules,
    ) -> bool {
        let slot = if usage.kind() == Kind::Potion { wielder.potion_slot() } else { wielder.slot_of(object) };
        let slot = slot.filter(|slot| hands(wielder).have(*slot));
        slot.is_some_and(|slot| self.add_item(Item::new(object, score, usage), slot, wielder, rules))
    }

    /// Adds an item for each place in which it can be held, such as either hand.
    fn add_item(
        &mut self,
        item: Item,
        slot: Link<f4_forms::combat::EquipSlot>,
        wielder: &mut impl Wielder,
        rules: &Rules,
    ) -> bool {
        let mut is_held = false;
        for slot in hands(wielder).choices(slot) {
            let hands = hands(wielder);
            let place = hands.place(slot);
            if place.used.is_empty() {
                continue;
            }
            let held = item.held_at(place, &hands, wielder, rules);
            let key = wielder.new_key();
            self.insert(key, held);
            is_held = true;
        }
        is_held
    }

    /// Puts an item where it belongs in the list of its category.
    fn insert(&mut self, key: KeptKey, item: Item) {
        let Self { items, by_category, .. } = self;
        let list = &mut by_category[item.category as usize];
        let place = list.partition_point(|&other| compare(&item, &items[other]) == Ordering::Greater);
        list.insert(place, key);
        items.insert(key, item);
    }
}

/// Each thing once, in the order of its first stack. A thing without parts of its own counts once for each kind.
fn objects(stacks: &[Stack]) -> Vec<Object> {
    let mut objects = Vec::new();
    for stack in stacks {
        if stack.object.parts.is_some() || !objects.contains(&stack.object) {
            objects.push(stack.object);
        }
    }
    objects
}

/// Which of two items stands first: the better one, and then the one with the greater numbers.
fn compare(one: &Item, other: &Item) -> Ordering {
    let numbers = |item: &Item| (item.object.map(Object::rank), item.place.slot.map(|slot| slot.id.0));
    // Adding 0 makes both zeros the same.
    (other.score + 0.0).total_cmp(&(one.score + 0.0)).then_with(|| numbers(other).cmp(&numbers(one)))
}

/// Whether a staff has magic that is made for staffs. Nothing else works in one.
fn has_magic(staff: &MadeWeapon<'_>, forms: &Forms) -> bool {
    let enchantment = staff.form.data.equipment.enchantment.and_then(|enchantment| forms.get(enchantment));
    enchantment.is_some_and(|enchantment| enchantment.data.kind == Some(SpellKind::StaffEnchantment))
}

/// How good something is that somebody does not have.
pub(super) fn score_of(object: Object, ammo: Option<Link<Ammo>>, wielder: &impl Wielder, rules: &Rules) -> f32 {
    let magic = |vessel: Vessel| {
        let Some(appraisal) = wielder.appraise(object) else { return -1.0 };
        let range = rules.ranges.of_spell(appraisal.reach, rules, wielder.forms());
        spell_factor(vessel, range.max, &wielder.style(), &rules.rating) * appraisal.worth
    };
    match wielder.forms().type_of(object.form.id) {
        Some(Weapon::TAG) => {
            let Some(weapon) = wielder.weapon(object) else { return 0.0 };
            match weapon.stats.kind {
                Some(WeaponKind::Bow | WeaponKind::Gun | WeaponKind::Grenade) => {
                    let range = rules.ranges.of_weapon(&weapon, ammo, wielder.scale(), rules, wielder.forms());
                    gun_score(object, ammo, range.max, wielder, rules)
                }
                Some(WeaponKind::Staff) if has_magic(&weapon, wielder.forms()) => magic(Vessel::Staff),
                Some(WeaponKind::Staff) => -1.0,
                _ => melee_score(object, wielder, rules),
            }
        }
        Some(Armor::TAG) => wielder.armor_rating(Object::plain(object.form)).into(),
        Some(Light::TAG) => torch_score(wielder),
        Some(Spell::TAG) => magic(Vessel::Spell),
        Some(Ingestible::TAG) => magic(Vessel::Potion),
        Some(SCROLL) => magic(Vessel::Scroll),
        _ => 0.0,
    }
}
