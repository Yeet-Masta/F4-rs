//! Using things up at a workbench.

use f4_forms::FormId;

use super::{
    Catalog, Needs,
    stock::{Choice, Order, Stock, Supply},
};
use crate::inventory::{
    Inventory,
    moving::{Exchange, Holder, Removal},
};

/// What somebody at a workbench can use.
///
/// The original takes the cheapest junk first until something was chosen once, and from then on the dearest. That may
/// not be meant, but decides what players lose, so it is the same here.
#[derive(Clone, Debug, Default)]
pub struct Bench {
    /// All things, with loose parts at the end.
    stock: Stock,
    /// The same in the order in which they are used.
    sorted: Stock,
    order: Order,
}

/// What something costs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bill {
    /// What is used up.
    pub used: Vec<(FormId, u32)>,
    /// What is left over of junk that had more in it than needed. It goes into the container of the workbench, or to
    /// the player if there is none, before anything is taken. The same thing can be there more than once.
    pub left_over: Vec<(FormId, u32)>,
}

impl Bench {
    /// Somebody begins to use a workbench. The things in all these containers can be used.
    ///
    /// In a settlement, those are the workbench, the container of the settlement, the one that the workbench is linked
    /// to, those of settlements with a supply line, and the player. Elsewhere, they are the workbench, the one that it
    /// is linked to, and the player.
    pub fn new<'a>(inventories: impl IntoIterator<Item = &'a Inventory>, catalog: &Catalog<'_>) -> Self {
        let mut new = Self::default();
        new.refresh(inventories, catalog);
        new
    }

    /// Looks at the containers again, after something in them changed.
    pub fn refresh<'a>(&mut self, inventories: impl IntoIterator<Item = &'a Inventory>, catalog: &Catalog<'_>) {
        self.stock = Stock::of(inventories, catalog);
        self.sorted = self.stock.sorted(self.order, catalog);
    }

    /// All things that can be used.
    pub fn stock(&self) -> &Stock {
        &self.stock
    }

    /// Whether there is enough for something.
    pub fn has(&self, needs: &Needs<'_>, catalog: &Catalog<'_>) -> bool {
        self.sorted.choose(needs, catalog).is_enough
    }

    /// Chooses what is used up for something.
    ///
    /// If there is enough, it is chosen again among what was chosen, now with the dearest first. So junk that is not
    /// needed any more, as another has all that it has, is left out.
    pub fn choose(&mut self, needs: &Needs<'_>, catalog: &Catalog<'_>) -> Choice {
        let choice = self.sorted.choose(needs, catalog);
        if !choice.is_enough {
            return choice;
        }
        self.order = Order::DearestFirst;
        Stock::from_choice(&choice).sorted(self.order, catalog).choose(needs, catalog)
    }

    /// What something costs, or nothing if there is not enough for it.
    ///
    /// As in the original, it does not matter if [`Self::choose`] finds less than enough. That happens if a recipe takes
    /// junk as it is and also a component that is in it.
    pub fn bill(&mut self, needs: &Needs<'_>, catalog: &Catalog<'_>) -> Option<Bill> {
        self.has(needs, catalog).then(|| {
            let used = self.choose(needs, catalog).things;
            Bill { left_over: left_over(needs, &used, catalog), used }
        })
    }
}

impl Stock {
    /// Only what was chosen. As in the original, there is room for 65,535 of each.
    fn from_choice(choice: &Choice) -> Self {
        let supply = |&(object, count): &(FormId, u32)| Supply {
            object,
            count: u32::from(count as u16),
            needed_by_quests: 0,
            is_kept: false,
            part_rank: 0,
        };
        Self::from_supplies(choice.things.iter().map(supply).collect())
    }
}

/// What is left over of things that are used up, if more components are in them than needed.
pub fn left_over(needs: &Needs<'_>, used: &[(FormId, u32)], catalog: &Catalog<'_>) -> Vec<(FormId, u32)> {
    let mut junk = used.to_vec();
    // What is used as it is leaves nothing over. As in the original, if some of the same kind is also taken apart, all of
    // it counts as if it were.
    junk.retain(|&(object, used)| {
        needs.ingredients.iter().all(|&(ingredient, count)| (ingredient.id, count) != (object, used))
    });

    let mut rest: Vec<(FormId, u32)> = Vec::new();
    for &(ingredient, count) in needs.ingredients {
        let mut missing = needs.count(count);
        let mut more: u32 = 0;
        for &(object, used) in &junk {
            let amount = used.wrapping_mul(catalog.content(object, ingredient.id));
            more = more.wrapping_add(amount.saturating_sub(missing));
            missing = missing.saturating_sub(amount);
        }
        if more != 0 {
            rest.push((ingredient.id, more));
        }
    }
    for &(object, used) in &junk {
        let components = catalog.junk(object).map_or(&[][..], |junk| &junk.components);
        let others = components
            .iter()
            .filter(|(component, _)| needs.ingredients.iter().all(|(ingredient, _)| ingredient.id != component.id));
        rest.extend(others.map(|(component, count)| (component.id, used.wrapping_mul(*count))));
    }
    rest.retain(|&(_, count)| count != 0);
    for (object, _) in &mut rest {
        *object = catalog.scrap_of(*object);
    }
    rest
}

/// Takes things out of several containers, beginning with the first. They are gone then.
pub fn take_from<'a>(
    containers: impl IntoIterator<Item = (&'a Holder, &'a mut Inventory)>,
    object: FormId,
    count: u32,
    exchange: &mut Exchange<'_>,
) {
    let mut left = count;
    for (holder, inventory) in containers {
        if left == 0 {
            return;
        }
        let count = inventory.count(object).min(left);
        inventory.discard(holder, Removal { object, count, stacks: &[] }, exchange);
        left -= count;
    }
}

#[cfg(test)]
mod tests {
    use super::{Bench, Bill, left_over, take_from};
    use crate::{
        crafting::{
            Needs,
            made_up::{
                HAMMER, Hammers, POT, STEEL, STEEL_SCRAP, WOOD, WOOD_SCRAP, catalog, forms, ingredients, inventory,
            },
        },
        inventory::moving::{Exchange, Holder, HolderKind},
    };

    #[test]
    fn what_is_left_of_junk_comes_back() {
        let forms = forms();
        let catalog = catalog(&forms);
        let things = inventory(&[(HAMMER, 3), (STEEL_SCRAP, 1)], &forms);
        let needs = ingredients(&[(STEEL, 4)]);
        let bill = Bench::new([&things], &catalog).bill(&Needs::new(&needs), &catalog);
        // One from the scrap, and three from two hammers with two each.
        let used = vec![(STEEL_SCRAP, 1), (HAMMER, 2)];
        assert_eq!(bill, Some(Bill { used, left_over: vec![(STEEL_SCRAP, 1), (WOOD_SCRAP, 2)] }));
    }

    #[test]
    fn nothing_costs_anything_if_something_is_missing() {
        let forms = forms();
        let catalog = catalog(&forms);
        let things = inventory(&[(HAMMER, 1)], &forms);
        let needs = ingredients(&[(STEEL, 2), (WOOD, 2)]);
        assert_eq!(Bench::new([&things], &catalog).bill(&Needs::new(&needs), &catalog), None);
    }

    /// In the original too. It is the same as in the test against the game, where nobody can see why.
    #[test]
    fn the_dearest_junk_goes_first_after_something_was_chosen() {
        let forms = forms();
        let catalog = catalog(&forms);
        let things = inventory(&[(POT, 5), (HAMMER, 5)], &forms);
        let needs = ingredients(&[(STEEL, 2)]);
        let needs = Needs::new(&needs);
        let mut bench = Bench::new([&things], &catalog);
        assert_eq!(bench.choose(&needs, &catalog).things, [(HAMMER, 1)]);
        bench.refresh([&things], &catalog);
        assert_eq!(bench.choose(&needs, &catalog).things, [(POT, 1)]);
    }

    #[test]
    fn repairs_take_a_part_but_one_at_least() {
        let forms = forms();
        let catalog = catalog(&forms);
        let needs = ingredients(&[(STEEL, 25), (WOOD, 2)]);
        let needs = Needs { repair_factor: Some(0.1), ..Needs::new(&needs) };
        // Two and one are needed.
        assert_eq!(left_over(&needs, &[(HAMMER, 2)], &catalog), [(STEEL_SCRAP, 2), (WOOD_SCRAP, 1)]);
    }

    #[test]
    fn the_first_container_is_emptied_first() {
        let forms = forms();
        let holder = Holder { id: HAMMER, base: HAMMER, kind: HolderKind::Container, owner: None, level: 1 };
        let mut containers = [1, 0, 4].map(|count| inventory(&[(POT, count)], &forms));
        let mut events = Vec::new();
        let exchange = &mut Exchange { forms: &forms, supply: &mut Hammers, events: &mut events };
        take_from(containers.iter_mut().map(|container| (&holder, container)), POT, 3, exchange);
        assert_eq!(containers.map(|container| container.count(POT)), [0, 0, 2]);
    }
}
