//! What merchants trade, and when.

use f4_forms::{FormId, Forms, faction::Vendor};

use super::{
    Held, Inventory,
    stack::{Particulars, Stack},
    worth::Carried,
};

/// What the player wants from a merchant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    /// To buy something from them.
    Buy,
    /// To sell them something that the player owns, or something stolen.
    Sell {
        /// Whether it is stolen.
        is_stolen: bool,
    },
}

/// Whether a merchant works at an hour of the day, where and if the place and other conditions are right.
pub fn is_open(vendor: &Vendor, hour: f32) -> bool {
    let [start, end] = vendor.hours.map(f32::from);
    hour > start && hour < end
}

/// Whether members of a faction trade at all.
pub fn is_trader(vendor: &Vendor) -> bool {
    vendor.list.is_some() || vendor.list_is_exceptions
}

/// Whether a merchant trades something.
///
/// Their list has labels of the things that they trade, or of those that they do not. Junk counts as its components
/// too. Nobody trades keys.
pub fn will_trade(vendor: &Vendor, object: FormId, wish: Wish, forms: &Forms) -> bool {
    let Some(object) = Carried::find(forms, object).filter(|object| !matches!(object, Carried::Key(_))) else {
        return false;
    };
    let list = vendor.list.and_then(|list| forms.get(list)).map(|list| &list.data.forms);
    if !is_trader(vendor) {
        return false;
    }
    let is_on_list = |form: FormId| list.is_some_and(|list| list.iter().flatten().any(|other| other.id == form));
    let has_labels = !matches!(object, Carried::Holotape(_));
    let is_named = has_labels && object.labels(None, forms).iter().any(|label| is_on_list(label.id));
    let mut is_traded = has_labels && is_named != vendor.list_is_exceptions;
    if let Carried::Misc(junk) = object
        && !is_named
        && junk.data.components.iter().any(|(component, _)| is_on_list(component.id))
    {
        is_traded = !vendor.list_is_exceptions;
    }
    is_traded
        && match wish {
            Wish::Buy => true,
            Wish::Sell { is_stolen: true } => vendor.buys_stolen,
            Wish::Sell { is_stolen: false } => vendor.buys_owned,
        }
}

/// What a merchant offers: what they have themselves, and what is in their containers and lies in their shop.
///
/// It is a copy. [`Particulars::lent_by`] says where each thing really is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offer {
    inventory: Inventory,
}

impl Offer {
    /// The things.
    pub fn inventory(&self) -> &Inventory {
        &self.inventory
    }

    /// Adds what the merchant has on them, but nothing of a kind that they wear.
    pub fn add_own(&mut self, merchant: FormId, things: &Inventory, forms: &Forms) {
        self.add_all(merchant, things.held().iter().filter(|held| !held.stacks()[0].is_worn()), forms);
    }

    /// Adds all that is in a container of the merchant.
    pub fn add_container(&mut self, container: FormId, things: &Inventory, forms: &Forms) {
        self.add_all(container, things.held().iter(), forms);
    }

    /// Adds something that lies in the shop and belongs to the faction of the merchant.
    pub fn add_lying(
        &mut self,
        reference: FormId,
        object: FormId,
        count: u32,
        particulars: Particulars,
        forms: &Forms,
    ) {
        let mut particulars = Particulars { lent_by: Some(reference), ..particulars };
        particulars.ownership.owner = None;
        self.inventory.add(object, Stack::new(count, particulars), forms);
    }

    fn add_all<'a>(&mut self, from: FormId, things: impl Iterator<Item = &'a Held>, forms: &Forms) {
        for held in things {
            for stack in held.stacks() {
                self.inventory.add(held.object(), stack.clone(), forms);
            }
        }
        // Only now, as things of the same one join.
        for stack in self.inventory.held.iter_mut().flat_map(|held| &mut held.stacks) {
            stack.particulars.lent_by.get_or_insert(from);
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::{Forms, faction::Vendor};

    use super::{Offer, is_open};
    use crate::inventory::{
        Inventory, Marks, Particulars, Stack,
        made_up::{CHEST, JUNK, LOOT},
    };

    #[test]
    fn a_merchant_works_between_their_hours() {
        let vendor = Vendor { hours: [8, 20], ..Vendor::default() };
        assert_eq!([8.0, 8.1, 19.9, 20.0].map(|hour| is_open(&vendor, hour)), [false, true, true, false]);
    }

    #[test]
    fn an_offer_says_where_things_are() {
        let forms = Forms::default();
        let merchant = f4_forms::FormId(0x950);
        let (mut own, mut chest) = (Inventory::default(), Inventory::default());
        own.add(JUNK, Stack::new(2, Particulars::default()), &forms);
        own.add(LOOT, Stack { marks: Marks::FIRST_SLOT, ..Stack::new(1, Particulars::default()) }, &forms);
        chest.add(JUNK, Stack::new(3, Particulars::default()), &forms);
        let mut offer = Offer::default();
        offer.add_own(merchant, &own, &forms);
        offer.add_container(CHEST.id, &chest, &forms);
        let junk = offer.inventory().get(JUNK).unwrap().stacks().iter();
        let junk: Vec<_> = junk.map(|stack| (stack.count, stack.particulars.lent_by)).collect();
        assert_eq!(junk, [(2, Some(merchant)), (3, Some(CHEST.id))]);
        assert_eq!(offer.inventory().count(LOOT), 0);
    }
}
