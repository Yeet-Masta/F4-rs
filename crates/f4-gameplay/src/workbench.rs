//! What happens when somebody does something at a workbench, without the menu for it.
//!
//! [`crafting`](crate::crafting) says what can be made and what that takes. Here it is done: a [`Workbench`] takes the
//! materials away, gives what is left over of them, and changes what lies on it.
//!
//! - [`places`] says which places for parts the menu shows.
//! - [`changing`] changes the parts of something that somebody carries, as scripts want it.
//! - [`scripts`] has the functions for scripts that do so, also for things in the world.

pub mod changing;
pub mod places;
pub mod scripts;
#[cfg(test)]
mod tests;

use std::fmt;

use f4_core::formulas::items::Scrapping;
use f4_forms::{Any, Form, FormId, Link, part::Part};
use f4_world::events::Event;

use crate::{
    crafting::{
        Catalog, Needs,
        bench::{Bench, take_from},
        ingredients,
        parts::{Offer, PlayerParts, Subject},
        recipes,
        scrap::scrap,
        worth,
    },
    inventory::{
        Inventory, Marks, Particulars, Stack, Wearing,
        moving::{Delivery, Exchange, Holder, Removal},
    },
};

/// Something with things in it.
#[derive(Debug)]
pub struct Stocked<'a> {
    /// Whose things they are.
    pub holder: Holder,
    /// The things.
    pub inventory: &'a mut Inventory,
}

/// Everything at a workbench that has things in it.
#[derive(Debug)]
pub struct Workbench<'a> {
    /// The player.
    pub player: Stocked<'a>,
    /// The containers whose things can be used, in the order in which they are emptied.
    pub containers: Vec<Stocked<'a>>,
    /// Whether the player's own things are used after those of the containers. They are not in a settlement, where the
    /// containers belong together.
    pub uses_own_things: bool,
    /// Which of the containers gets what is left over of materials: the one that the workbench is linked to, or else the
    /// workbench itself. Without any, the player gets it.
    pub rest_goes_to: Option<usize>,
}

/// What everything at workbenches depends on.
#[derive(Clone, Copy)]
pub struct Rules<'a> {
    /// What the plugins say.
    pub catalog: &'a Catalog<'a>,
    /// How good parts are that the player makes.
    pub parts: PlayerParts,
    /// How much is left of what is taken apart.
    pub scrapping: Scrapping,
    /// What the magic of food, drugs and ingredients costs, on which the worth of recipes depends.
    pub magic_cost: &'a dyn Fn(FormId) -> f32,
}

// The cost of magic cannot be shown, so this cannot be derived.
impl fmt::Debug for Rules<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { catalog: _, parts, scrapping, magic_cost: _ } = self;
        f.debug_struct("Rules").field("parts", parts).field("scrapping", scrapping).finish_non_exhaustive()
    }
}

/// Which thing of the player lies on a workbench.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chosen {
    /// What it is.
    pub object: FormId,
    /// The place of its stack.
    pub stack: usize,
}

/// What was done at a workbench, for those who have to hear of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Built {
    /// What the recipe is worth, on which the [experience](crate::progress::experience::Deed::Making) for it depends.
    /// Nothing if a loose part was used: that is no work, and does not count as
    /// [something made](crate::statistics::event::Event::ItemCrafted).
    pub worth: Option<u32>,
    /// Whether the player wears or holds the thing. Who shows the player has to show it anew.
    pub is_worn: bool,
    /// What scripts are told.
    pub event: Option<Event>,
}

impl Workbench<'_> {
    /// What can be used here.
    pub fn look(&self, catalog: &Catalog<'_>) -> Bench {
        Bench::new(self.stocks(), catalog)
    }

    fn stocks(&self) -> impl Iterator<Item = &Inventory> {
        let own = self.uses_own_things.then_some(&*self.player.inventory);
        self.containers.iter().map(|container| &*container.inventory).chain(own)
    }

    /// Puts a part on something, and gives the player the loose parts that come off. If there is such a part as a loose
    /// one, that is used, and otherwise it is made.
    ///
    /// If the thing has just this part already, the part is taken off, and `none` takes its place: the one that stands
    /// for having none there. That takes no materials.
    ///
    /// Nothing happens if there is no such thing, or not enough to make the part.
    pub fn build(
        &mut self,
        chosen: Chosen,
        offer: &Offer<'_>,
        none: Option<&Form<Part>>,
        bench: &mut Bench,
        rules: &Rules<'_>,
        exchange: &mut Exchange<'_>,
    ) -> Option<Built> {
        let (Chosen { object, stack }, catalog) = (chosen, rules.catalog);
        let particulars = self.player.inventory.get(object)?.stacks().get(stack)?.particulars.clone();
        let subject = Subject::new(object, &particulars, catalog)?;
        let is_on = subject.has(offer);
        let removed = none.filter(|_| is_on).map(|part| Offer { part, ..offer.clone() });
        let bill = match (&removed, offer.loose) {
            (None, None) => Some(bench.bill(&Needs::new(&offer.ingredients), catalog)?),
            _ => None,
        };

        let mut changed = particulars;
        let came_off = subject.attach(removed.as_ref().unwrap_or(offer), &mut changed, &rules.parts, catalog);
        for (item, rank) in came_off {
            let particulars = Particulars { part_rank: Some(rank.into()), ..Particulars::default() };
            let delivery = Delivery { particulars, ..Delivery::new(item, 1) };
            self.player.inventory.receive(&self.player.holder, delivery, exchange);
        }
        let is_worn = self.player.inventory.replace(chosen, changed, catalog);

        match (bill, offer.loose.filter(|_| removed.is_none())) {
            (Some(bill), _) => self.pay(&bill.used, &bill.left_over, exchange),
            (None, Some(loose)) => self.pay(&[(loose, 1)], &[], exchange),
            (None, None) => {}
        }
        bench.refresh(self.stocks(), catalog);
        let made = offer.recipe.filter(|_| offer.loose.is_none() || removed.is_some());
        Some(Built {
            worth: made.map(|recipe| worth(recipe, rules.magic_cost, catalog.forms).cast_unsigned()),
            is_worn,
            event: Some(Event::PlayerModifiedItem {
                item: Some(Link::new(object)),
                part: Some(Link::new(offer.part.id)),
            }),
        })
    }

    /// Makes food, drugs and the like, and gives them to the player. Nothing happens if there is not enough for it.
    pub fn cook(
        &mut self,
        offer: &recipes::Offer<'_>,
        bench: &mut Bench,
        rules: &Rules<'_>,
        exchange: &mut Exchange<'_>,
    ) -> Option<Built> {
        let catalog = rules.catalog;
        let bill = bench.bill(&Needs::new(&offer.ingredients), catalog)?;
        let made = Delivery::new(offer.product, offer.recipe.data.count.into());
        self.player.inventory.receive(&self.player.holder, made, exchange);
        self.pay(&bill.used, &bill.left_over, exchange);
        bench.refresh(self.stocks(), catalog);
        let worth = worth(offer.recipe, rules.magic_cost, catalog.forms).cast_unsigned();
        Some(Built { worth: Some(worth), is_worn: false, event: None })
    }

    /// Makes a damaged piece of power armor whole again, for what it takes to make a new one. Gives nothing if it is not
    /// damaged, if no recipe makes it, or if there is not enough for it.
    pub fn repair(
        &mut self,
        chosen: Chosen,
        bench: &mut Bench,
        rules: &Rules<'_>,
        exchange: &mut Exchange<'_>,
    ) -> Option<Built> {
        /// Leveled lists in such a recipe give something for this level.
        const LEVEL: u8 = 0;

        let (Chosen { object, stack }, catalog) = (chosen, rules.catalog);
        let stack_before = self.player.inventory.get(object)?.stacks().get(stack)?;
        let is_worn = stack_before.is_worn();
        let needs = Some(stack_before).filter(|stack| stack.particulars.item.is_damaged()).and_then(|_| {
            let recipe = catalog.forms.recipes.iter().find(|recipe| makes(&recipe.data.product, object))?;
            Some(ingredients(&recipe.data, LEVEL, exchange.supply, catalog))
        })?;
        let bill = bench.bill(&Needs::new(&needs), catalog)?;
        let heal = |stack: &mut Stack| stack.particulars.item.set_health(1.0);
        self.player.inventory.change_one(object, stack, catalog.forms, heal)?;
        self.pay(&bill.used, &bill.left_over, exchange);
        bench.refresh(self.stocks(), catalog);
        Some(Built { worth: None, is_worn, event: None })
    }

    /// Takes one thing apart, and gives the player what one gets for it. That is what comes back. `perks` is as for
    /// [`scrap`].
    pub fn take_apart(
        &mut self,
        chosen: Chosen,
        bench: &mut Bench,
        perks: &dyn Fn(f32) -> f32,
        rules: &Rules<'_>,
        exchange: &mut Exchange<'_>,
    ) -> Option<Vec<(FormId, u32)>> {
        let (Chosen { object, stack }, catalog) = (chosen, rules.catalog);
        let particulars = &self.player.inventory.get(object)?.stacks().get(stack)?.particulars;
        let gains = scrap(object, particulars.assembly.as_ref(), &rules.scrapping, perks, catalog);
        let Stocked { holder, inventory } = &mut self.player;
        for &(item, count) in &gains {
            inventory.receive(holder, Delivery::new(item, count), exchange);
        }
        inventory.discard(holder, Removal { object, count: 1, stacks: &[stack] }, exchange);
        bench.refresh(self.stocks(), catalog);
        Some(gains)
    }

    /// Gives back what is left over of materials, and takes what is used.
    fn pay(&mut self, used: &[(FormId, u32)], left_over: &[(FormId, u32)], exchange: &mut Exchange<'_>) {
        let keeper = self.rest_goes_to.and_then(|place| self.containers.get_mut(place)).unwrap_or(&mut self.player);
        for &(object, count) in left_over {
            keeper.inventory.receive(&keeper.holder, Delivery::new(object, count), exchange);
        }
        for &(object, count) in used {
            let own = self.uses_own_things.then_some(&mut self.player);
            let sources = self.containers.iter_mut().chain(own);
            take_from(sources.map(|source| (&source.holder, &mut *source.inventory)), object, count, exchange);
        }
    }
}

fn makes(product: &Option<Link<Any>>, object: FormId) -> bool {
    product.is_some_and(|product| product.id == object)
}

impl Subject<'_> {
    /// Whether a part that is offered is on it already, and is as good.
    fn has(&self, offer: &Offer<'_>) -> bool {
        let mut parts = self.assembly().parts.iter().filter(|attached| !attached.is_disabled);
        parts.any(|attached| attached.part.id == offer.part.id && attached.rank == offer.rank)
    }
}

impl Inventory {
    /// Gives one thing of a stack other particulars, and says whether it is worn. If the others of its stack were worn
    /// with it, or were a favorite, only this one is from now on.
    fn replace(&mut self, chosen: Chosen, particulars: Particulars, catalog: &Catalog<'_>) -> bool {
        let (forms, Chosen { object, stack }) = (catalog.forms, chosen);
        let Some(before) = self.get(object).and_then(|held| held.stacks().get(stack)).cloned() else { return false };
        let slot = before.marks.intersection(Marks::WORN);
        let wearing = |like| Wearing { like: Some(like), slot, is_fixed: false, is_forced: true };
        if before.is_worn() {
            self.take_off(object, wearing(&before.particulars), forms);
        }
        // Stacks can have joined, and being a favorite does not keep them apart.
        let place = |inventory: &Self| {
            let stacks = inventory.get(object)?.stacks();
            stacks.iter().position(|stack| stack.particulars.can_join(&before.particulars, forms))
        };
        if before.is_favorite()
            && let Some(place) = place(self)
        {
            self.set_favorite(object, Some(place), None, forms);
        }
        if let Some(place) = place(self) {
            self.change_one(object, place, forms, |stack| stack.particulars = particulars.clone());
        }
        if before.is_worn() {
            let is_fixed = before.marks.contains(Marks::IS_FIXED);
            self.put_on(object, 1, Wearing { is_fixed, ..wearing(&particulars) }, forms);
        }
        before.is_worn()
    }

    /// Gives one thing of a stack a name that the player wrote.
    pub fn rename(&mut self, chosen: Chosen, name: &str, catalog: &Catalog<'_>) {
        let Chosen { object, stack } = chosen;
        self.change_one(object, stack, catalog.forms, |stack| stack.particulars.item.rename(name));
    }
}
