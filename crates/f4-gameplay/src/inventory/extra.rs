//! More questions about what somebody has.

use std::collections::BTreeSet;

use f4_forms::{
    Form, FormId, Forms, Link,
    equipment::Armor,
    instance::{Assembly, MadeArmor, MadeWeapon},
    magic::{Casting, Delivery, Enchantment},
};

use super::{
    Held, Inventory, Marks, Stack,
    worth::{Carried, WeightRules},
};

impl Held {
    /// The place of the first stack that is worn or held in a slot. Slots count from 0, as for [`Marks::of_slot`].
    pub fn worn_stack(&self, slot: usize) -> Option<usize> {
        let mark = Marks::of_slot(slot);
        self.stacks().iter().position(|stack| stack.marks.contains(mark))
    }

    /// Whether whoever wears a stack can take it off by themselves. Nothing if there is no such stack.
    pub fn can_take_off(&self, stack: usize) -> Option<bool> {
        Some(!self.stacks().get(stack)?.marks.contains(Marks::IS_FIXED))
    }

    /// What all of them cost as long as they are whole and have no magic. `magic_cost` is as for [`Carried::price`].
    pub fn plain_price(&self, magic_cost: impl Fn(FormId) -> f32, forms: &Forms) -> i32 {
        let Some(object) = Carried::find(forms, self.object()) else { return 0 };
        let price = |stack: &Stack| {
            let one = object.price(stack.particulars.assembly.as_ref(), &magic_cost, forms);
            one.wrapping_mul(stack.count.cast_signed())
        };
        self.stacks().iter().map(price).fold(0, i32::wrapping_add)
    }

    /// What all of them weigh for anybody, also if a quest needs them.
    pub fn plain_weight(&self, rules: &WeightRules, forms: &Forms) -> f32 {
        let Some(object) = Carried::find(forms, self.object()) else { return 0.0 };
        let weight =
            |stack: &Stack| object.weight(stack.particulars.assembly.as_ref(), rules, forms) * stack.count as f32;
        self.stacks().iter().map(weight).fold(0.0, |all, weight| all + weight)
    }

    /// The magic that is on the things of a stack: that of their parts, and then that of their form, or else their own.
    pub fn enchantments(&self, stack: usize, forms: &Forms) -> Vec<Link<Enchantment>> {
        let Some(Stack { particulars, .. }) = self.stacks().get(stack) else { return Vec::new() };
        let id = self.object();
        let none = Assembly::default();
        let assembly = particulars.assembly.as_ref().unwrap_or(&none);
        let (of_parts, of_form) = if let Some(weapon) = forms.weapons.get(id) {
            let made = MadeWeapon::new(weapon, assembly, forms);
            (made.additions.enchantments, weapon.data.equipment.enchantment)
        } else if let Some(armor) = forms.armor.get(id) {
            let made = MadeArmor::new(armor, assembly, forms);
            (made.additions.enchantments, armor.data.equipment.enchantment)
        } else {
            return Vec::new();
        };
        let own = || particulars.item.enchantment.map(|(enchantment, _)| enchantment);
        of_parts.into_iter().chain(of_form.or_else(own)).collect()
    }
}

impl Inventory {
    /// The numbers by which scripts know single things in it. A new one needs another number.
    pub fn used_numbers(&self) -> BTreeSet<u16> {
        let stacks = self.held().iter().flat_map(Held::stacks);
        stacks.filter_map(|stack| stack.particulars.unique).map(|unique| unique.number).collect()
    }

    /// Whether there is something of this form in it. With `reference`, it has to be the single thing that this was in
    /// the world.
    pub fn has(&self, object: FormId, reference: Option<FormId>) -> bool {
        let is_it = |stack: &Stack| reference.is_none() || stack.particulars.origin == reference;
        self.held().iter().filter(|held| held.object() == object).flat_map(Held::stacks).any(is_it)
    }

    /// All that is worn or held, each with the place of its first stack that is.
    pub fn worn(&self) -> impl Iterator<Item = (&Held, usize)> {
        self.held().iter().filter_map(|held| Some((held, held.stacks().iter().position(Stack::is_worn)?)))
    }

    /// The magic of all that is worn or held which works on whoever has it for as long as they do. It ends when they
    /// take the thing off.
    pub fn worn_magic(&self, forms: &Forms) -> Vec<(FormId, Vec<Link<Enchantment>>)> {
        let is_lasting = |enchantment: &Link<Enchantment>| {
            forms.get(*enchantment).is_some_and(|Form { data, .. }| {
                data.casting == Some(Casting::AsLongAsWorn) && data.delivery == Some(Delivery::Caster)
            })
        };
        let magic = self.worn().map(|(held, stack)| {
            (held.object(), held.enchantments(stack, forms).into_iter().filter(is_lasting).collect::<Vec<_>>())
        });
        magic.filter(|(_, magic)| !magic.is_empty()).collect()
    }

    /// The best armor for a part of the body, or for any, with the place of its stack.
    ///
    /// `desirability` says how good some is for whoever has it. For containers, that is its
    /// [rating](Armor::rating). Of several that are as good, the first one counts. What somebody wears there and cannot
    /// take off by themselves is the best, if `keeps_fixed`.
    pub fn best_armor(
        &self,
        part: Option<u32>,
        keeps_fixed: bool,
        desirability: impl Fn(&Form<Armor>, Option<&Assembly>) -> f32,
        forms: &Forms,
    ) -> Option<(FormId, usize)> {
        let mut best: Option<((FormId, usize), f32)> = None;
        for held in self.held() {
            let Some(armor) = forms.armor.get(held.object()) else { continue };
            if part.is_some_and(|part| armor.data.body_parts & 1_u32.checked_shl(part).unwrap_or(0) == 0) {
                continue;
            }
            let stacks = held.stacks();
            let is_worn = stacks.first().is_some_and(Stack::is_worn);
            if keeps_fixed && is_worn && stacks.iter().any(|stack| stack.marks.contains(Marks::IS_FIXED)) {
                return Some((held.object(), 0));
            }
            for (place, stack) in stacks.iter().enumerate() {
                let score = desirability(armor, stack.particulars.assembly.as_ref());
                if best.is_none_or(|(_, best)| score > best) {
                    best = Some(((held.object(), place), score));
                }
            }
        }
        best.map(|(armor, _)| armor)
    }

    /// The battery that has most left, with the place of its stack and how much that is. Of several that have as much, the
    /// first one counts. A new one has the `capacity`, and nobody looks further than to the first new one.
    pub fn best_battery(&self, is_battery: impl Fn(FormId) -> bool, capacity: f32) -> Option<(FormId, usize, f32)> {
        let mut best: Option<(FormId, usize, f32)> = None;
        let batteries = self.held().iter().filter(|held| is_battery(held.object()));
        for (object, place, stack) in batteries
            .flat_map(|held| held.stacks().iter().enumerate().map(|(place, stack)| (held.object(), place, stack)))
        {
            let left = stack.particulars.item.health().unwrap_or(capacity);
            if left > best.map_or(0.0, |(.., left)| left) {
                best = Some((object, place, left));
            }
            if left >= capacity {
                break;
            }
        }
        best
    }
}
