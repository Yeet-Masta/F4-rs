//! What all that is worn does together: how well it protects, what it weighs, and how rich one looks in it.

use f4_core::{formulas::items::Condition, settings};
use f4_forms::{
    Form, FormId, Forms, Link, actor_value::ActorValue, class::Properties, combat::DamageType, equipment::Armor,
    instance::MadeArmor, keyword::Keyword,
};

use super::{made_armor, made_weapon};
use crate::inventory::{
    Held, Inventory, Stack,
    worth::{Carried, WeightRules},
};

/// What decides how well armor protects.
#[derive(Clone, Copy)]
pub struct Protection<'a> {
    /// What the condition of armor does.
    pub condition: &'a Condition,
    /// The label of armor for the chest: [`SpecialForms::chest`](super::SpecialForms::chest).
    pub chest: Option<Link<Keyword>>,
    /// The actor value `ArmorPerks` of whoever wears it. 0 counts as 1.
    pub factor: f32,
    /// What perks make of the points of a piece.
    pub perks: &'a dyn Fn(&MadeArmor<'_>, f32) -> f32,
}

// Functions cannot be shown, so this cannot be derived.
impl std::fmt::Debug for Protection<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { condition, chest, factor, perks: _ } = self;
        f.debug_struct("Protection")
            .field("condition", condition)
            .field("chest", chest)
            .field("factor", factor)
            .finish_non_exhaustive()
    }
}

impl Protection<'_> {
    /// How much usual damage armor stops, in whole points. Without a stack, its parts do not count.
    ///
    /// As in the original, the condition and what perks look at are those of the first stack, whichever is meant.
    pub fn of_piece(&self, held: &Held, stack: Option<usize>, forms: &Forms) -> Option<f32> {
        let armor = forms.armor.get(held.object())?;
        let first = &held.stacks().first()?.particulars;
        let made_first = made_armor(armor, first.assembly.as_ref(), forms);
        let meant = stack.and_then(|stack| held.stacks().get(stack)).map(|stack| &stack.particulars);
        let rating = made_armor(armor, meant.and_then(|own| own.assembly.as_ref()), forms).rating;
        let health = first.item.health().filter(|health| *health > 1.0).unwrap_or(1.0);
        let is_for_chest = self.chest.is_some_and(|chest| made_first.additions.keywords.as_slice().contains(&chest));
        let bonus = self.condition.armor_factor(health, is_for_chest);
        let factor = if self.factor == 0.0 { 1.0 } else { self.factor };
        let points = (f32::from(rating) + bonus) * factor;
        // Without the sum, what is a little below 0 would become -0.
        Some((self.perks)(&made_first, points.ceil() + 0.0))
    }

    /// How much usual damage all armor stops that is worn.
    pub fn of_worn(&self, inventory: &Inventory, forms: &Forms) -> f32 {
        let pieces = worn(inventory).filter_map(|held| self.of_piece(held, Some(0), forms));
        pieces.fold(0.0, |all, piece| piece + all)
    }

    /// How good armor is for somebody who chooses what to wear: how much it stops, with the parts of the stack that is
    /// worn. Those of armor that is not worn do not count.
    pub fn desirability(&self, held: &Held, forms: &Forms) -> f32 {
        self.of_piece(held, held.stacks().iter().position(Stack::is_worn), forms).unwrap_or(0.0)
    }
}

/// What is worn or held. That is always the first stack.
fn worn(inventory: &Inventory) -> impl Iterator<Item = &Held> {
    inventory.held().iter().filter(|held| held.stacks().first().is_some_and(Stack::is_worn))
}

/// How much somebody stops of each kind of damage beside the usual one: the base of the actor value for it.
///
/// It is what all armor stops that is worn, and what the properties of race, class and person say. The order is that of
/// the kinds of damage.
pub fn resistances(
    inventory: &Inventory,
    properties: [Option<&Properties>; 3],
    forms: &Forms,
) -> Vec<(Link<ActorValue>, f32)> {
    let mut stopped: Vec<(Link<DamageType>, i32)> = Vec::new();
    for held in worn(inventory) {
        let Some(armor) = forms.armor.get(held.object()) else { continue };
        let first = held.stacks().first().and_then(|stack| stack.particulars.assembly.as_ref());
        for &(kind, amount) in made_armor(armor, first, forms).damage_types.iter() {
            match stopped.iter_mut().find(|(other, _)| *other == kind) {
                Some((_, sum)) => *sum = sum.wrapping_add(amount.cast_signed()),
                None => stopped.push((kind, amount.cast_signed())),
            }
        }
    }
    let of = |properties: &Properties, value| properties.0.iter().find(|(other, _)| *other == value).map(|pair| pair.1);
    let kinds = forms.damage_types.iter().filter_map(|kind: &Form<DamageType>| {
        let value = kind.data.resistance.filter(|value| forms.get(*value).is_some())?;
        let worn = stopped.iter().find(|(other, _)| other.id == kind.id).map_or(0, |(_, amount)| *amount);
        let own = properties.map(|properties| properties.and_then(|properties| of(properties, value)).unwrap_or(0.0));
        Some((value, worn as f32 + (own[0] + own[1] + own[2])))
    });
    kinds.collect()
}

/// What all weighs that is worn and held. Ammunition does not count, and of other things than weapons only one does.
///
/// `perks` says what they make of the weight of armor.
pub fn weight_worn(
    inventory: &Inventory,
    rules: &WeightRules,
    perks: impl Fn(&MadeArmor<'_>, f32) -> f32,
    forms: &Forms,
) -> f32 {
    let weights = worn(inventory).filter_map(|held| {
        let object = Carried::find(forms, held.object())?;
        let assembly = held.stacks().first()?.particulars.assembly.as_ref();
        let weight = object.weight(assembly, rules, forms);
        Some(match object {
            Carried::Armor(armor) => perks(&made_armor(armor, assembly, forms), weight),
            Carried::Weapon(_) => held.used_slots() as f32 * weight,
            Carried::Ammo(_) => 0.0 * weight,
            _ => weight,
        })
    });
    weights.fold(0.0, |all, weight| weight + all)
}

/// What one thing weighs for whoever has it, by what it weighs for everybody.
///
/// Broken pieces of power armor weigh nothing, and neither does the one that is worn in power armor: then, only that one
/// of the stack is meant. What else is worn can weigh less by perks.
pub fn weight_for(
    (held, stack): (&Held, &Stack),
    weight: f32,
    (power_armor, is_in_power_armor): (Option<Link<Keyword>>, bool),
    perks: impl Fn(&MadeArmor<'_>, f32) -> f32,
    forms: &Forms,
) -> crate::inventory::worth::Perceived {
    use crate::inventory::worth::Perceived::{Each, One};

    let Some(armor) = forms.armor.get(held.object()) else { return One(weight) };
    let is_piece = power_armor.is_some_and(|label| armor.data.equipment.keywords.0.contains(&label));
    let is_broken = stack.particulars.item.health().is_some_and(|health| health <= 0.0);
    let is_nothing = is_piece && ((is_in_power_armor && stack.is_worn()) || is_broken);
    let weight = if is_nothing { 0.0 } else { weight };
    let weight = if stack.is_worn() {
        perks(&made_armor(armor, stack.particulars.assembly.as_ref(), forms), weight)
    } else {
        weight
    };
    if is_nothing && is_broken { Each(weight) } else { One(weight) }
}

settings! {
    /// How rich somebody looks by what they wear.
    pub struct Clothing {
        /// For each cap that it costs.
        per_cap: f32 = Game("fClothingArmorScale", 0.25),
        /// For each piece.
        per_piece: f32 = Game("fClothingArmorBase", 0.0),
    }
}

impl Clothing {
    /// How rich somebody looks, up to 100. `magic_cost` is as for [`Carried::price`].
    pub fn impression(
        &self,
        inventory: &Inventory,
        condition: &Condition,
        magic_cost: impl Fn(FormId) -> f32,
        forms: &Forms,
    ) -> f32 {
        const HIGHEST: f32 = 100.0;
        let pieces = worn(inventory).filter_map(|held| {
            let armor: &Form<Armor> = forms.armor.get(held.object())?;
            let own = &held.stacks().first()?.particulars;
            let price = Carried::Armor(armor).price(own.assembly.as_ref(), &magic_cost, forms);
            let health = own.item.health().filter(|health| *health > 1.0).unwrap_or(1.0);
            // In tenths of a cap.
            let tenths = condition.value(price as f32, health) * 10.0;
            let whole = tenths as i32;
            let whole = if tenths - whole as f32 >= 0.5 { whole.wrapping_add(1) } else { whole };
            Some(whole as f32 * 0.1 * self.per_cap + self.per_piece)
        });
        let sum = pieces.fold(0.0, |all, piece| piece + all);
        if sum > HIGHEST { HIGHEST } else { sum }
    }
}

/// Whether the player has more than they can carry. Both are cut to whole numbers.
///
/// It does not matter while they ride, or if nothing can hurt them.
pub fn is_overloaded(weight: f32, can_carry: f32) -> bool {
    // As in the original, who can carry less than nothing by some magic carries a huge amount.
    let whole = |weight: f32| weight as i64 as u32;
    whole(weight) > whole(can_carry)
}

/// How far somebody reaches with their fists.
pub fn reach_unarmed(unarmed: FormId, forms: &Forms) -> Option<f32> {
    made_weapon(unarmed, None, forms).map(|weapon| weapon.stats.reach)
}
