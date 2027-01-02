//! What there is to make things of.

use std::cmp::Ordering;

use f4_forms::{Any, FormId, Link, item::MiscItem};

use super::{Catalog, Needs, sorting::sort};
use crate::inventory::{Inventory, Stack};

/// All things that somebody can use at a workbench.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stock {
    supplies: Vec<Supply>,
}

/// So many things of one kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Supply {
    /// What they are.
    pub object: FormId,
    /// How many there are.
    pub count: u32,
    /// How many of them a quest needs.
    pub needed_by_quests: u32,
    /// Whether a quest needs those of the first stack. Then none of them is taken apart.
    pub is_kept: bool,
    /// How good the part is, if it is a loose one. Of several, the first that says so counts.
    pub part_rank: u32,
}

/// Which junk is used first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    /// What costs least.
    #[default]
    CheapestFirst,
    /// What costs most. Then what is not junk comes before all junk.
    DearestFirst,
}

/// What is used up for something.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    /// The things, and how many of each.
    pub things: Vec<(FormId, u32)>,
    /// Whether that is enough. If not, `things` still has the junk that there is.
    pub is_enough: bool,
}

impl Stock {
    /// What is in some containers together, such as those of a settlement and what the player carries. Loose parts
    /// are at the end.
    pub fn of<'a>(inventories: impl IntoIterator<Item = &'a Inventory>, catalog: &Catalog<'_>) -> Self {
        let mut all = Inventory::default();
        for held in inventories.into_iter().flat_map(Inventory::held) {
            for stack in held.stacks() {
                all.add(held.object(), stack.clone(), catalog.forms);
            }
        }
        let is_needed = |stack: &Stack| stack.particulars.is_needed_by_quest(catalog.forms);
        let supplies = all.held().iter().map(|held| Supply {
            object: held.object(),
            count: held.stacks().iter().fold(0, |count, stack| stack.count.wrapping_add(count)),
            needed_by_quests: all.count_needed_by_quests(held.object(), catalog.forms),
            is_kept: held.stacks().first().is_some_and(is_needed),
            part_rank: held
                .stacks()
                .iter()
                .filter_map(|stack| stack.particulars.part_rank)
                .find(|&rank| rank != 0)
                .unwrap_or(0),
        });
        let mut supplies: Vec<_> = supplies.collect();
        let is_part = |supply: &Supply| catalog.is_loose_part(supply.object);
        sort(&mut supplies, |left, right| is_part(left).cmp(&is_part(right)));
        Self { supplies }
    }

    pub(super) fn from_supplies(supplies: Vec<Supply>) -> Self {
        Self { supplies }
    }

    /// All things, in the order in which they are used.
    pub fn supplies(&self) -> &[Supply] {
        &self.supplies
    }

    /// The same things in another order.
    #[must_use]
    pub fn sorted(&self, order: Order, catalog: &Catalog<'_>) -> Self {
        let mut supplies = self.supplies.clone();
        sort(&mut supplies, |left, right| {
            let [left, right] = [left, right].map(|supply| catalog.junk(supply.object));
            match order {
                Order::CheapestFirst => by_price(left, right),
                Order::DearestFirst => by_price(left, right).reverse(),
            }
        });
        Self { supplies }
    }

    /// How many things of a kind there are.
    pub fn count(&self, object: FormId) -> u32 {
        self.supplies.iter().find(|supply| supply.object == object).map_or(0, |supply| supply.count)
    }

    /// How much there is of an ingredient, for menus. Of a component, this is what all junk together gives.
    pub fn amount_of(&self, ingredient: Link<Any>, catalog: &Catalog<'_>) -> u32 {
        let supplies = self.supplies.iter().filter(|supply| !supply.is_kept);
        supplies.fold(0, |sum, supply| {
            let of_one = match catalog.forms.components.get(ingredient.id) {
                Some(_) => catalog.content(supply.object, ingredient.id),
                None => (supply.object == ingredient.id).into(),
            };
            sum.wrapping_add(supply.count.wrapping_mul(of_one))
        })
    }

    /// Chooses things for what something takes, from the first on.
    ///
    /// Of a component, its own scrap is used before other junk. Junk with several components counts for all of them.
    /// Things that a quest needs are not used.
    pub fn choose(&self, needs: &Needs<'_>, catalog: &Catalog<'_>) -> Choice {
        let mut choice = Choice { things: Vec::new(), is_enough: true };
        for &(ingredient, count) in needs.ingredients {
            let count = needs.count(count);
            let is_enough = match catalog.forms.components.get(ingredient.id) {
                Some(component) => {
                    self.choose_junk(component.data.scrap, ingredient, count, needs, &mut choice, catalog)
                }
                None => self.choose_things(ingredient.id, count, &mut choice),
            };
            choice.is_enough &= is_enough;
        }
        choice
    }

    /// Chooses things that are used as they are, and says whether there are enough.
    fn choose_things(&self, object: FormId, count: u32, choice: &mut Choice) -> bool {
        let supply = self.supplies.iter().find(|supply| supply.object == object);
        let free = supply.map_or(0, |supply| supply.count.wrapping_sub(supply.needed_by_quests));
        let is_enough = free >= count;
        if is_enough {
            choice.raise(object, count, count);
        }
        is_enough
    }

    /// Chooses junk for a component, and says whether there is enough.
    fn choose_junk(
        &self,
        scrap: Option<Link<Any>>,
        component: Link<Any>,
        count: u32,
        needs: &Needs<'_>,
        choice: &mut Choice,
        catalog: &Catalog<'_>,
    ) -> bool {
        let mut left = count;
        for is_scrap in [true, false] {
            for supply in &self.supplies {
                let in_one = catalog.content(supply.object, component.id);
                let is_meant = (scrap.map(|scrap| scrap.id) == Some(supply.object)) == is_scrap;
                if in_one != 0 && is_meant && !supply.is_kept {
                    // What is an ingredient itself is not taken apart. As in the original, that goes wrong if there is
                    // less of it than needed: then it counts as if there were any number.
                    let itself = needs.ingredients.iter().find(|(ingredient, _)| ingredient.id == supply.object);
                    let itself = itself.map_or(0, |(_, count)| *count);
                    let mut used = supply.count.wrapping_sub(itself);
                    let amount = used.wrapping_mul(in_one);
                    if left > amount {
                        left -= amount;
                    } else {
                        used = left.div_ceil(in_one);
                        left = 0;
                    }
                    choice.raise(supply.object, used.wrapping_add(itself), used);
                }
                if left == 0 {
                    break;
                }
            }
        }
        left == 0
    }
}

impl Choice {
    /// Makes sure that so many of a kind are used. If there is none yet, `first` are added.
    fn raise(&mut self, object: FormId, count: u32, first: u32) {
        match self.things.iter_mut().find(|(other, _)| *other == object) {
            Some((_, chosen)) => *chosen = count.max(*chosen),
            None => self.things.push((object, first)),
        }
    }

    /// How many are missing of an ingredient, for menus.
    pub fn missing(&self, ingredient: Link<Any>, count: u32, catalog: &Catalog<'_>) -> u32 {
        let chosen: u32 = if catalog.forms.components.get(ingredient.id).is_some() {
            let amount = |&(object, count): &(FormId, u32)| catalog.content(object, ingredient.id).wrapping_mul(count);
            self.things.iter().map(amount).fold(0, u32::wrapping_add)
        } else {
            self.things.iter().find(|(object, _)| *object == ingredient.id).map_or(0, |(_, count)| *count)
        };
        count.saturating_sub(chosen)
    }
}

/// Compares junk by price and then by weight, where the heavier comes first. Junk comes before all other things.
fn by_price(left: Option<&MiscItem>, right: Option<&MiscItem>) -> Ordering {
    match (left, right) {
        (Some(left), Some(right)) => {
            let (left, right) = (left.item.worth, right.item.worth);
            // As in the original, less than a whole unit of weight makes no difference.
            let by_weight = || ((right.weight - left.weight) as i32).cmp(&0);
            left.price.wrapping_sub(right.price).cmp(&0).then_with(by_weight)
        }
        (left, right) => right.is_some().cmp(&left.is_some()),
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::Link;

    use super::{Order, Stock};
    use crate::crafting::{
        Needs,
        made_up::{
            HAMMER, LOOSE_LONG_GRIP, POT, SOUP, STEEL, STEEL_SCRAP, WOOD, catalog, forms, ingredients, inventory,
        },
    };

    #[test]
    fn junk_counts_as_its_components() {
        let forms = forms();
        let catalog = catalog(&forms);
        let stock =
            Stock::of([&inventory(&[(HAMMER, 2)], &forms), &inventory(&[(POT, 1), (HAMMER, 1)], &forms)], &catalog);
        assert_eq!(stock.count(HAMMER), 3);
        assert_eq!(stock.amount_of(Link::new(STEEL), &catalog), 9);
        assert_eq!(stock.amount_of(Link::new(WOOD), &catalog), 3);
        assert_eq!(stock.amount_of(Link::new(POT), &catalog), 1);
    }

    #[test]
    fn scrap_goes_before_cheaper_junk_and_loose_parts_are_last() {
        let forms = forms();
        let catalog = catalog(&forms);
        let things = [(LOOSE_LONG_GRIP, 1), (SOUP, 1), (POT, 1), (HAMMER, 1), (STEEL_SCRAP, 1)];
        let stock = Stock::of([&inventory(&things, &forms)], &catalog);
        assert_eq!(stock.supplies().last().unwrap().object, LOOSE_LONG_GRIP);
        let sorted =
            |order| -> Vec<_> { stock.sorted(order, &catalog).supplies().iter().map(|supply| supply.object).collect() };
        assert_eq!(sorted(Order::CheapestFirst), [STEEL_SCRAP, HAMMER, POT, LOOSE_LONG_GRIP, SOUP]);
        assert_eq!(sorted(Order::DearestFirst), [SOUP, LOOSE_LONG_GRIP, POT, HAMMER, STEEL_SCRAP]);
        let needs = ingredients(&[(STEEL, 2)]);
        let choice = stock.sorted(Order::DearestFirst, &catalog).choose(&Needs::new(&needs), &catalog);
        assert_eq!(choice.things, [(STEEL_SCRAP, 1), (POT, 1)]);
    }

    #[test]
    fn what_is_missing_is_counted_in_components() {
        let forms = forms();
        let catalog = catalog(&forms);
        let stock = Stock::of([&inventory(&[(HAMMER, 1)], &forms)], &catalog);
        let needs = ingredients(&[(STEEL, 5), (POT, 2)]);
        let choice = stock.choose(&Needs::new(&needs), &catalog);
        assert!(!choice.is_enough);
        assert_eq!(needs.iter().map(|&(id, count)| choice.missing(id, count, &catalog)).collect::<Vec<_>>(), [3, 2]);
    }
}
