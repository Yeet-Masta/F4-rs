//! Prices.

use crate::settings::settings;

/// Which way an item goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deal {
    /// The player buys it.
    Buy,
    /// The player sells it.
    Sell,
}

settings! {
    /// How the player's charisma changes prices.
    pub struct Barter {
        /// Factor for the price of what the player buys with a charisma of 10.
        min_factor: f32 = Game("fBarterMin", 1.5),
        /// Factor for the price of what the player buys without charisma.
        max_factor: f32 = Game("fBarterMax", 2.5),
        /// Least factor, after perks, for what the player buys.
        min_buy_factor: f32 = Game("fBarterBuyMax", 1.05),
        /// Greatest factor, after perks, for what the player sells.
        max_sell_factor: f32 = Game("fBarterSellMax", 0.95),
    }
}

impl Barter {
    /// Price of an item of `value` for the player, whose `perks` change it.
    pub fn price(&self, value: f32, charisma: f32, deal: Deal, perks: impl FnOnce(f32) -> f32) -> f32 {
        let factor = self.max_factor - (self.max_factor - self.min_factor) * charisma * 0.1;
        match deal {
            Deal::Buy => {
                let price = perks(if factor >= 1.0 { factor } else { 1.0 } * value);
                if price / value >= self.min_buy_factor { price } else { self.min_buy_factor * value }
            }
            Deal::Sell => {
                let factor = 1.0 / factor;
                let price = perks(if (0.0..=1.0).contains(&factor) { factor } else { 1.0 } * value);
                if price / value > self.max_sell_factor { self.max_sell_factor * value } else { price }
            }
        }
    }
}

settings! {
    /// What an enchantment adds to the value of an item that uses up charges.
    pub struct EnchantedValue {
        /// Factor for the item's charge.
        charge_factor: f32 = Game("fEnchantmentPointsMult", 0.4),
        /// Factor for the cost of the enchantment.
        cost_factor: f32 = Game("fEnchantmentEffectPointsMult", 0.4),
    }
}

impl EnchantedValue {
    /// Value of an item that is worth `value` without its enchantment. Worthless items stay so.
    pub fn of(&self, value: f32, charge: f32, cost: f32) -> f32 {
        if value == 0.0 { 0.0 } else { self.charge_factor * charge + value + self.cost_factor * cost }
    }
}

#[cfg(test)]
mod tests {
    use super::{Barter, Deal};

    #[test]
    fn charisma_improves_prices() {
        let barter = Barter::default();
        let price = |charisma, deal| barter.price(100.0, charisma, deal, |price| price);
        assert!(price(1.0, Deal::Buy) > price(10.0, Deal::Buy));
        assert!(price(1.0, Deal::Sell) < price(10.0, Deal::Sell));
        assert!(price(20.0, Deal::Buy) > price(20.0, Deal::Sell));
    }

    #[test]
    fn perks_cannot_make_trade_a_source_of_money() {
        let barter = Barter::default();
        assert_eq!(barter.price(100.0, 5.0, Deal::Buy, |_| 1.0), barter.min_buy_factor * 100.0);
        assert_eq!(barter.price(100.0, 5.0, Deal::Sell, |_| 1000.0), barter.max_sell_factor * 100.0);
    }
}
