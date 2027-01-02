//! What a merchant offers.

use f4_core::formulas::trade::Deal;
use f4_forms::{
    Any, FormId, FormType, Forms, Link,
    faction::{Faction, Vendor},
    furnishing::Container,
    keyword::Keyword,
    list::FormList,
    location::Place,
};
use f4_world::{Reference, ownership::Ownership};

use super::Prices;
use crate::inventory::{
    Held, Inventory,
    stack::{Particulars, Stack},
    worth::Carried,
};

/// What a merchant offers: what they have themselves, and what is in their containers and lies in their shop.
///
/// It is a copy. [`Particulars::lent_by`] says where each thing really is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offer {
    inventory: Inventory,
    /// The references among them that lie in the shop.
    lying: Vec<FormId>,
}

/// Something that lies in a shop, and is for sale.
#[derive(Clone, Debug, PartialEq)]
pub struct Lying {
    /// The reference.
    pub reference: FormId,
    /// The flags of its record.
    pub flags: u32,
    /// What it is.
    pub object: FormId,
    /// How many.
    pub count: u32,
    /// What makes it differ from others of its kind. If the reference has to be kept when somebody has it, it is the
    /// [`origin`](Particulars::origin).
    pub particulars: Particulars,
}

/// How something in a shop is offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Display {
    /// It is for sale itself.
    Lying,
    /// What is in it is for sale.
    Container,
}

/// Where things for sale lie.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surroundings {
    /// The reference in the middle, or nothing if that is the merchant.
    pub middle: Option<Link<Any>>,
    /// How near they have to be. In rooms, the way through doors counts, and the land behind them belongs to it too.
    pub radius: f32,
}

/// Where the things lie that merchants of a faction sell, if it has a place with something around it.
pub fn surroundings(vendor: &Vendor) -> Option<Surroundings> {
    /// For a shop that is a whole cell.
    const AROUND_MERCHANT: f32 = 10_000.0;
    match vendor.location?.place {
        Place::Cell(Some(_)) => Some(Surroundings { middle: None, radius: AROUND_MERCHANT }),
        Place::Reference(middle @ Some(_)) => Some(Surroundings { middle, radius: vendor.radius as f32 }),
        _ => None,
    }
}

/// The containers with the things of a merchant, each once: that of the faction, and those that are linked to the
/// merchant with a keyword from the list `VendorKeywordLinkedRefFormList` of the default objects.
///
/// The original offers the things of a container twice that is both, but there is only one of each to sell.
pub fn containers(
    vendor: &Vendor,
    keywords: Option<&FormList>,
    linked: impl Fn(Link<Keyword>) -> Option<FormId>,
) -> Vec<FormId> {
    let keywords = keywords.into_iter().flat_map(|list| list.forms.iter().flatten());
    let linked = keywords.filter_map(|keyword| linked(Link::new(keyword.id)));
    let mut containers = Vec::new();
    for container in vendor.container.map(|chest| chest.id).into_iter().chain(linked) {
        if !containers.contains(&container) {
            containers.push(container);
        }
    }
    containers
}

/// How something near a merchant is offered, if it belongs to their faction and is there.
///
/// `owner` is who owns this thing. That the faction owns the whole cell is not enough.
pub fn display(
    thing: &Reference,
    owner: Option<FormId>,
    faction: Link<Faction>,
    vendor: &Vendor,
    forms: &Forms,
) -> Option<Display> {
    const IS_DELETED: u32 = 1 << 5;
    /// Nobody knows what this one says. The original leaves such things out.
    const IS_LEFT_OUT: u32 = 1 << 14;
    let is_gone = thing.flags & (IS_DELETED | IS_LEFT_OUT | Reference::DISABLED) != 0;
    let is_chest = vendor.container.is_some_and(|chest| chest.id == thing.id());
    if is_gone || is_chest || owner != Some(faction.id) {
        return None;
    }
    let object = thing.base?.id;
    if forms.type_of(object) == Some(Container::TAG) {
        return Some(Display::Container);
    }
    // Holotapes are never sold.
    Carried::find(forms, object).filter(|object| !matches!(object, Carried::Holotape(_))).map(|_| Display::Lying)
}

impl Offer {
    /// The things.
    pub fn inventory(&self) -> &Inventory {
        &self.inventory
    }

    /// The stack with this place among those of its kind.
    pub fn stack(&self, object: FormId, place: usize) -> Option<&Stack> {
        self.inventory.get(object)?.stacks().get(place)
    }

    /// What one of a stack costs, or what the player would get for it.
    ///
    /// As in the original, the parts of something that lies in the shop do not count, although one gets them.
    pub fn price(&self, object: FormId, place: usize, deal: Deal, prices: &Prices<'_>, forms: &Forms) -> Option<i32> {
        let stack = self.stack(object, place)?;
        if stack.particulars.lent_by.is_some_and(|lender| self.lying.contains(&lender)) {
            let without_parts = Particulars { assembly: None, ..stack.particulars.clone() };
            return prices.of(object, &without_parts, deal, forms);
        }
        prices.of(object, &stack.particulars, deal, forms)
    }

    /// Adds what the merchant has on them, but nothing of a kind whose first stack they wear. As in the original, a later
    /// stack does not count, so that they can sell the clothes that they wear.
    pub fn add_own(&mut self, merchant: FormId, things: &Inventory, forms: &Forms) {
        self.add_all(merchant, things.held().iter().filter(|held| !held.stacks()[0].is_worn()), forms);
    }

    /// Adds all that is in a container of the merchant.
    ///
    /// For one that stands in the shop, the original throws away all that it had found before, and forgets where the
    /// things of this one are: whoever buys them pays and gets nothing. Here it is a container as any other.
    pub fn add_container(&mut self, container: FormId, things: &Inventory, forms: &Forms) {
        self.add_all(container, things.held().iter(), forms);
    }

    /// Adds something that lies in the shop and belongs to the faction of the merchant.
    pub fn add_lying(&mut self, lying: &Lying, forms: &Forms) {
        let Lying { reference, object, count, ref particulars, .. } = *lying;
        let particulars = Particulars {
            lent_by: Some(reference),
            origin: None,
            ownership: Ownership { owner: None, ..particulars.ownership },
            ..particulars.in_container()
        };
        self.inventory.add(object, Stack::new(count, particulars), forms);
        self.lying.push(reference);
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

impl Particulars {
    /// What is kept of something in the world when it comes into a container.
    pub(super) fn in_container(&self) -> Self {
        let mut kept = Self { given_for: None, is_known: false, ..self.clone() };
        kept.item.rounds = None;
        kept
    }
}
