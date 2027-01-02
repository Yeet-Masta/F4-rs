//! What things weigh and cost, and how many there are with a label.

use std::borrow::Cow;

use f4_core::formulas::{items::Condition, trade::EnchantedValue};
use f4_forms::{
    Form, FormId, Forms, Link,
    equipment::{Ammo, Armor, Equipment, Weapon},
    instance::{Assembly, MadeArmor, MadeWeapon},
    item::{Book, Holotape, Key, MiscItem},
    keyword::Keyword,
    light::Light,
    magic::{Casting, Ingestible, Ingredient},
};

use super::{
    Held, Inventory,
    stack::{Particulars, Stack},
};

/// The form of something that can be carried.
#[derive(Clone, Copy, Debug)]
pub enum Carried<'a> {
    /// Bullets and other ammunition.
    Ammo(&'a Form<Ammo>),
    /// Clothes and armor.
    Armor(&'a Form<Armor>),
    /// Something to read.
    Book(&'a Form<Book>),
    /// A tape.
    Holotape(&'a Form<Holotape>),
    /// Food, drinks and drugs.
    Ingestible(&'a Form<Ingestible>),
    /// An ingredient.
    Ingredient(&'a Form<Ingredient>),
    /// A key.
    Key(&'a Form<Key>),
    /// A lamp or a torch.
    Light(&'a Form<Light>),
    /// Junk, loose parts and caps.
    Misc(&'a Form<MiscItem>),
    /// A weapon.
    Weapon(&'a Form<Weapon>),
}

/// Does the same with the form of whatever it is.
macro_rules! of_any {
    ($carried:expr, $form:ident => $result:expr) => {
        match $carried {
            Carried::Ammo($form) => $result,
            Carried::Armor($form) => $result,
            Carried::Book($form) => $result,
            Carried::Holotape($form) => $result,
            Carried::Ingestible($form) => $result,
            Carried::Ingredient($form) => $result,
            Carried::Key($form) => $result,
            Carried::Light($form) => $result,
            Carried::Misc($form) => $result,
            Carried::Weapon($form) => $result,
        }
    };
}

impl<'a> Carried<'a> {
    /// The form with this number, if it can be carried.
    pub fn find(forms: &'a Forms, id: FormId) -> Option<Self> {
        None.or_else(|| forms.misc_items.get(id).map(Self::Misc))
            .or_else(|| forms.ammo.get(id).map(Self::Ammo))
            .or_else(|| forms.armor.get(id).map(Self::Armor))
            .or_else(|| forms.weapons.get(id).map(Self::Weapon))
            .or_else(|| forms.ingestibles.get(id).map(Self::Ingestible))
            .or_else(|| forms.books.get(id).map(Self::Book))
            .or_else(|| forms.holotapes.get(id).map(Self::Holotape))
            .or_else(|| forms.keys.get(id).map(Self::Key))
            .or_else(|| forms.ingredients.get(id).map(Self::Ingredient))
            .or_else(|| forms.lights.get(id).map(Self::Light))
    }

    /// The flags of its record.
    pub fn flags(self) -> u32 {
        of_any!(self, form => form.flags)
    }

    /// How much health it has when it is new, or 0 if such things have none. For ammunition that is used up bit by bit,
    /// it is how many shots one has.
    pub fn full_health(self) -> u32 {
        match self {
            Self::Armor(form) => form.data.health,
            Self::Ammo(form) => form.data.health,
            _ => 0,
        }
    }

    /// Its labels, with those of its parts.
    pub fn labels(self, assembly: Option<&Assembly>, forms: &'a Forms) -> Cow<'a, [Link<Keyword>]> {
        let of_form: &[_] = match self {
            Self::Ammo(form) => &form.data.item.keywords.0,
            Self::Armor(form) => &form.data.equipment.keywords.0,
            Self::Book(form) => &form.data.item.keywords.0,
            Self::Holotape(_) => &[],
            Self::Ingestible(form) => &form.data.magic.keywords.0,
            Self::Ingredient(form) => &form.data.magic.keywords.0,
            Self::Key(form) => &form.data.0.item.keywords.0,
            Self::Light(form) => &form.data.keywords.0,
            Self::Misc(form) => &form.data.item.keywords.0,
            Self::Weapon(form) => &form.data.equipment.keywords.0,
        };
        let made = assembly.and_then(|assembly| match self {
            Self::Armor(form) => Some(MadeArmor::new(form, assembly, forms).additions.keywords.as_slice().to_vec()),
            Self::Weapon(form) => Some(MadeWeapon::new(form, assembly, forms).additions.keywords.as_slice().to_vec()),
            _ => None,
        });
        made.map_or(Cow::Borrowed(of_form), Cow::Owned)
    }

    /// What one weighs with its parts.
    pub fn weight(self, assembly: Option<&Assembly>, rules: &WeightRules, forms: &Forms) -> f32 {
        match self {
            // Only in survival does this weigh anything.
            Self::Ammo(form) => {
                if rules.is_survival {
                    form.data.item.worth.weight
                } else {
                    0.0
                }
            }
            Self::Ingestible(form) => {
                if rules.is_survival || !rules.light_aid.contains(&Some(form.id)) {
                    form.data.weight
                } else {
                    0.0
                }
            }
            Self::Armor(form) => {
                or_of_form(assembly.map(|assembly| MadeArmor::new(form, assembly, forms).weight), form.data.weight)
            }
            Self::Weapon(form) => or_of_form(
                assembly.map(|assembly| MadeWeapon::new(form, assembly, forms).stats.weight),
                form.data.stats.weight,
            ),
            Self::Book(form) => form.data.item.worth.weight,
            Self::Holotape(form) => form.data.worth.weight,
            Self::Ingredient(form) => form.data.worth.weight,
            Self::Key(form) => form.data.0.item.worth.weight,
            Self::Light(form) => form.data.weight,
            Self::Misc(form) => form.data.item.worth.weight,
        }
    }

    /// What one costs with its parts, as long as it is whole and has no magic.
    ///
    /// `magic_cost` says what the magic of food, drugs and ingredients costs.
    pub fn price(self, assembly: Option<&Assembly>, magic_cost: impl Fn(FormId) -> f32, forms: &Forms) -> i32 {
        const OF_FORM: u32 = u32::MAX;
        let price = match self {
            Self::Ingestible(_) | Self::Ingredient(_) => return to_whole(magic_cost(self.id())),
            Self::Ammo(form) => return form.data.item.worth.price,
            Self::Book(form) => return form.data.item.worth.price,
            Self::Holotape(form) => return form.data.worth.price,
            Self::Key(form) => return form.data.0.item.worth.price,
            Self::Light(form) => return form.data.value,
            Self::Misc(form) => return form.data.item.worth.price,
            Self::Armor(form) => assembly
                .map(|assembly| MadeArmor::new(form, assembly, forms).price)
                .filter(|&price| price != OF_FORM)
                .unwrap_or(form.data.price),
            Self::Weapon(form) => assembly
                .map(|assembly| MadeWeapon::new(form, assembly, forms).stats.price)
                .filter(|&price| price != OF_FORM)
                .unwrap_or(form.data.stats.price),
        };
        price.cast_signed()
    }

    /// The number of its form.
    pub fn id(self) -> FormId {
        of_any!(self, form => form.id)
    }

    /// What weapons and armor have in common.
    fn equipment(self) -> Option<&'a Equipment> {
        match self {
            Self::Armor(form) => Some(&form.data.equipment),
            Self::Weapon(form) => Some(&form.data.equipment),
            _ => None,
        }
    }
}

/// The weight with parts, or that of the form if those leave it open.
fn or_of_form(made: Option<f32>, of_form: f32) -> f32 {
    const OPEN: f32 = -1.0;
    made.filter(|&weight| weight != OPEN).unwrap_or(of_form)
}

/// A float without what is behind the point. What does not fit becomes the lowest number, as on x86.
fn to_whole(number: f32) -> i32 {
    const LIMIT: f32 = 2_147_483_648.0;
    if (-LIMIT..LIMIT).contains(&number) { number as i32 } else { i32::MIN }
}

/// A price rounded to whole caps, where half a cap counts as one.
fn to_caps(price: f32) -> i32 {
    let whole = to_whole(price);
    if price - whole as f32 >= 0.5 { to_whole(whole.wrapping_add(1) as f32) } else { to_whole(whole as f32) }
}

/// What decides which things weigh nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WeightRules {
    /// Whether the player plays in survival.
    pub is_survival: bool,
    /// The stimpak and the kit for robots, which weigh nothing otherwise.
    pub light_aid: [Option<FormId>; 2],
}

/// What a thing weighs for somebody with perks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Perceived {
    /// Each of the stack weighs this.
    Each(f32),
    /// One of the stack weighs this, such as the one that is worn. The others weigh what they do for everybody.
    One(f32),
}

/// What decides about the price of things.
#[derive(Clone, Copy)]
pub struct PriceRules<'a> {
    /// What the condition of an item does.
    pub condition: &'a Condition,
    /// What an enchantment adds.
    pub enchanted: &'a EnchantedValue,
    /// What the magic of a form costs.
    pub magic_cost: &'a dyn Fn(FormId) -> f32,
    /// What a merchant makes of the price of a whole one. It stays the same if nobody trades.
    pub deal: &'a dyn Fn(f32) -> f32,
}

// Functions cannot be shown, so this cannot be derived.
impl std::fmt::Debug for PriceRules<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { condition, enchanted, magic_cost: _, deal: _ } = self;
        f.debug_struct("PriceRules").field("condition", condition).field("enchanted", enchanted).finish_non_exhaustive()
    }
}

/// What one of a stack costs.
pub fn price(object: Carried<'_>, particulars: &Particulars, rules: &PriceRules<'_>, forms: &Forms) -> i32 {
    let condition = particulars.item.health().unwrap_or(1.0);
    let condition = if condition < 1.0 { 1.0 } else { condition };
    let whole = object.price(particulars.assembly.as_ref(), rules.magic_cost, forms);
    let price = rules.condition.value((rules.deal)(whole as f32), condition);
    let caps = to_caps(if price > 0.0 && price < 1.0 { price.ceil() } else { price });

    let (equipment, own) = (object.equipment(), particulars.item.enchantment);
    // Only weapons and armor have magic of their form, but all can have some of their own.
    let enchantment = equipment.and_then(|equipment| equipment.enchantment).or(own.map(|(enchantment, _)| enchantment));
    let Some(enchantment) = enchantment.and_then(|enchantment| forms.get(enchantment)).filter(|_| caps > 0) else {
        return caps;
    };
    let cost = (rules.magic_cost)(enchantment.id);
    if enchantment.data.casting == Some(Casting::AsLongAsWorn) {
        return caps.wrapping_add(to_caps(cost));
    }
    let amount = equipment.map(|equipment| equipment.enchantment_amount).filter(|&amount| amount != 0);
    let amount = amount.or(own.map(|(_, amount)| amount)).unwrap_or(0);
    to_whole(rules.enchanted.of(caps as f32, amount.into(), cost))
}

impl Held {
    /// What all of them cost.
    pub fn price(&self, rules: &PriceRules<'_>, forms: &Forms) -> i32 {
        let Some(object) = Carried::find(forms, self.object()) else { return 0 };
        let of_stack =
            |stack: &Stack| price(object, &stack.particulars, rules, forms).wrapping_mul(stack.count.cast_signed());
        self.stacks().iter().map(of_stack).fold(0, i32::wrapping_add)
    }

    /// What all of them weigh. Things that a quest needs weigh nothing.
    ///
    /// `perceived` says what one of a stack weighs for whoever has it, by what it weighs for everybody.
    pub fn weight(
        &self,
        rules: &WeightRules,
        perceived: impl Fn(&Self, &Stack, f32) -> Perceived,
        forms: &Forms,
    ) -> f32 {
        let object = Carried::find(forms, self.object());
        let of_stack = |stack: &Stack| {
            if stack.particulars.is_needed_by_quest(forms) {
                return 0.0;
            }
            // What is no item weighs nothing.
            let weight = object.map_or(0.0, |object| object.weight(stack.particulars.assembly.as_ref(), rules, forms));
            let weight = if weight >= 0.0 { weight } else { 0.0 };
            let (changed, count) = match perceived(self, stack, weight) {
                _ if stack.count == 0 => (0.0, 0),
                Perceived::Each(changed) => (changed, stack.count),
                Perceived::One(changed) => (changed, 1),
            };
            (stack.count - count) as f32 * weight + count as f32 * changed
        };
        self.stacks().iter().map(of_stack).fold(0.0, |all, weight| all + weight)
    }

    /// How many shots are in it. Some ammunition has several in one piece, and `factor` is what perks do to that.
    pub fn shots(&self, factor: f32, forms: &Forms) -> u32 {
        let in_one = forms.ammo.get(self.object()).map_or(0, |ammo| ammo.data.health);
        if in_one == 0 {
            return self.count();
        }
        let in_stack = |stack: &Stack| {
            let health = stack.particulars.item.health().filter(|&health| health >= 0.0).unwrap_or(1.0);
            lowest_bytes(in_one as f32 * (stack.count as f32 * health) * factor)
        };
        self.stacks().iter().map(in_stack).fold(0, u32::wrapping_add)
    }
}

/// The lowest bytes of a whole number with 64 bits. Like in the original, they are 0 if the number does not fit.
pub(super) fn lowest_bytes(number: f32) -> u32 {
    const LIMIT: f32 = (1_u64 << 63) as f32;
    if number.abs() < LIMIT { number as i64 as u32 } else { 0 }
}

impl Stack {
    /// Whether they have a label: by their form, their parts, or a name that they have in a quest.
    fn has_label(&self, label: Link<Keyword>, object: Option<Carried<'_>>, forms: &Forms) -> bool {
        let Particulars { assembly, aliases, .. } = &self.particulars;
        aliases.iter().any(|alias| alias.gives_label(label, forms))
            || object.is_some_and(|object| object.labels(assembly.as_ref(), forms).contains(&label))
    }
}

impl Inventory {
    /// What all in it costs.
    pub fn price(&self, rules: &PriceRules<'_>, forms: &Forms) -> i32 {
        self.held().iter().map(|held| held.price(rules, forms)).fold(0, i32::wrapping_add)
    }

    /// What all in it weighs. See [`Held::weight`].
    pub fn weight(
        &self,
        rules: &WeightRules,
        perceived: impl Fn(&Held, &Stack, f32) -> Perceived,
        forms: &Forms,
    ) -> f32 {
        self.held().iter().map(|held| held.weight(rules, &perceived, forms)).fold(0.0, |all, weight| all + weight)
    }

    /// How many things with a label there are, among those of which `counts` is true.
    pub fn count_with_label(&self, label: Link<Keyword>, counts: impl Fn(&Held, &Stack) -> bool, forms: &Forms) -> u32 {
        let stacks = self.held().iter().flat_map(|held| {
            let object = Carried::find(forms, held.object());
            held.stacks().iter().map(move |stack| (held, object, stack))
        });
        let fitting =
            stacks.filter(|(held, object, stack)| counts(held, stack) && stack.has_label(label, *object, forms));
        fitting.fold(0, |count, (_, _, stack)| count.saturating_add(stack.count))
    }
}

#[cfg(test)]
mod tests {
    use super::{Perceived, WeightRules, to_caps, to_whole};
    use crate::inventory::{
        Inventory, Particulars, Stack,
        made_up::{ARMOR, JUNK, LOOT, alias, forms},
    };

    #[test]
    fn half_a_cap_counts_as_one() {
        assert_eq!([1.49, 1.5, 0.0, -1.5].map(to_caps), [1, 2, 0, -1]);
        // What does not fit is the lowest number, as on x86.
        assert_eq!([3e9, f32::NAN].map(to_whole), [i32::MIN; 2]);
    }

    #[test]
    fn what_a_quest_needs_weighs_nothing() {
        let forms = forms();
        let mut inventory = Inventory::default();
        let needed = Particulars { aliases: vec![alias(1)], ..Particulars::default() };
        inventory.add(LOOT, Stack::new(3, needed), &forms);
        inventory.add(JUNK, Stack::new(4, Particulars::default()), &forms);
        inventory.add(ARMOR, Stack::new(2, Particulars::default()), &forms);
        let rules = WeightRules::default();
        // 4 of 1.5 and 2 of 2.
        assert_eq!(inventory.weight(&rules, |_, _, weight| Perceived::Each(weight), &forms), 10.0);
        // Armor that is worn can weigh nothing with a perk.
        let perceived = |held: &super::Held, _: &_, weight| {
            if held.object() == ARMOR { Perceived::One(0.0) } else { Perceived::Each(weight) }
        };
        assert_eq!(inventory.weight(&rules, perceived, &forms), 8.0);
        assert!(inventory.has_needed_by_quests(&forms));
        assert_eq!(inventory.count_needed_by_quests(LOOT, &forms), 3);
    }
}
