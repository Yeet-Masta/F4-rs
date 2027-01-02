//! What things cost.

use std::fmt;

use f4_core::formulas::{
    items::Condition,
    trade::{Barter, Deal, EnchantedValue},
};
use f4_forms::{FormId, Forms};

use crate::inventory::{
    stack::Particulars,
    worth::{self, Carried, PriceRules},
};

/// What decides about the prices of a merchant.
#[derive(Clone, Copy)]
pub struct Prices<'a> {
    /// The settings for trade.
    pub barter: &'a Barter,
    /// What the condition of an item does.
    pub condition: &'a Condition,
    /// What an enchantment adds.
    pub enchanted: &'a EnchantedValue,
    /// The player's charisma.
    pub charisma: f32,
    /// What the magic of a form costs.
    pub magic_cost: &'a dyn Fn(FormId) -> f32,
    /// What the player's perks make of a price (`Mod Buy Prices` and `Mod Sell Prices`). They can depend on the
    /// merchant.
    pub perks: &'a dyn Fn(Deal, f32) -> f32,
}

// Functions cannot be shown, so this cannot be derived.
impl fmt::Debug for Prices<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { barter, charisma, condition: _, enchanted: _, magic_cost: _, perks: _ } = self;
        f.debug_struct("Prices").field("barter", barter).field("charisma", charisma).finish_non_exhaustive()
    }
}

impl Prices<'_> {
    /// What the player pays for a thing, or gets for it. Nothing if it cannot be carried. For what a merchant offers,
    /// [`Offer::price`](super::Offer::price) has one more rule.
    ///
    /// What the player invested does not change prices: it only gives the merchant more caps.
    pub fn of(&self, object: FormId, particulars: &Particulars, deal: Deal, forms: &Forms) -> Option<i32> {
        let Self { barter, condition, enchanted, charisma, magic_cost, perks } = *self;
        let bargained = |price: f32| barter.price(price, charisma, deal, |price| perks(deal, price));
        let rules = PriceRules { condition, enchanted, magic_cost, deal: &bargained };
        Some(worth::price(Carried::find(forms, object)?, particulars, &rules, forms))
    }
}
