//! What can be made at a workbench, and which perks that needs.

use std::cmp::Ordering;

use f4_forms::{
    Any, Form, FormId, Forms, Link,
    condition::{Condition, Conditions},
    keyword::{Keyword, KeywordKind},
    part::Recipe,
    perk::Perk,
};

use super::{Catalog, Judge, Needs, bench::Bench, ingredients, sorting::sort, title_of};
use crate::inventory::moving::Supply as Chance;

/// The number of the function for conditions that says which rank of a perk somebody has.
const HAS_PERK: u16 = 448;

/// What can be cooked or brewed at a workbench.
#[derive(Clone, Debug, Default)]
pub struct Menu<'a> {
    /// The categories by name.
    pub categories: Vec<&'a Form<Keyword>>,
    /// The recipes by the name of what they make.
    pub recipes: Vec<&'a Form<Recipe>>,
}

/// A recipe as the menu offers it.
#[derive(Clone, Debug)]
pub struct Offer<'a> {
    /// The recipe.
    pub recipe: &'a Form<Recipe>,
    /// What it makes.
    pub product: FormId,
    /// What it takes.
    pub ingredients: Vec<(Link<Any>, u32)>,
    /// The perks that it needs.
    pub perks: Vec<NeededPerk>,
}

/// A perk that a recipe needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NeededPerk {
    /// The perk of the lowest rank.
    pub lowest: Link<Perk>,
    /// Which rank it has to be, from 1.
    pub rank: u32,
}

impl<'a> Menu<'a> {
    /// What can be made at a workbench with these labels.
    ///
    /// Recipes for which only a perk is missing are there too. What has no name or no category is not.
    pub fn of(labels: &[Link<Keyword>], judge: Judge<'_>, forms: &'a Forms) -> Self {
        let mut menu = Self::default();
        for recipe in &forms.recipes {
            let Recipe { workbench, categories, conditions, .. } = &recipe.data;
            let is_here = workbench.is_some_and(|label| labels.contains(&label));
            let has_name = recipe.data.product.is_some_and(|product| !title_of(product.id, forms).is_empty());
            if categories.is_empty() || !is_here || !is_shown(conditions, judge) || !has_name {
                continue;
            }
            menu.recipes.push(recipe);
            for category in categories_of(&recipe.data, forms) {
                if menu.categories.iter().all(|other| other.id != category.id) {
                    menu.categories.push(category);
                }
            }
        }
        let category_title = |category: &Form<Keyword>| category.data.title.clone().unwrap_or_default();
        sort(&mut menu.categories, |left, right| by_title(&category_title(left), &category_title(right)));
        sort(&mut menu.recipes, |left, right| by_title(product_title(left, forms), product_title(right, forms)));
        menu
    }

    /// The recipes of a category. Those that need higher ranks of perks come later, otherwise they are sorted by name.
    ///
    /// `chance` decides if an ingredient comes from a leveled list.
    pub fn offers(&self, category: Link<Keyword>, chance: &mut dyn Chance, catalog: &Catalog<'_>) -> Vec<Offer<'a>> {
        /// What is made here has no rank.
        const RANK: u8 = 0;
        let forms = catalog.forms;
        let is_in = |recipe: &&&Form<Recipe>| categories_of(&recipe.data, forms).any(|other| other.id == category.id);
        let offers = self.recipes.iter().filter(is_in).filter_map(|recipe| {
            // Lists are for settlements, where one chooses what of it to build.
            let product = recipe.data.product.filter(|product| forms.lists.get(product.id).is_none())?;
            Some(Offer {
                recipe,
                product: product.id,
                ingredients: ingredients(&recipe.data, RANK, chance, catalog),
                perks: needed_perks(&recipe.data.conditions, forms),
            })
        });
        let mut offers: Vec<_> = offers.collect();
        let rank = |offer: &Offer<'_>| offer.perks.iter().map(|perk| perk.rank).max().unwrap_or(0);
        sort(&mut offers, |left, right| {
            let names = || by_title(title_of(left.product, forms), title_of(right.product, forms));
            rank(left).cmp(&rank(right)).then_with(names)
        });
        offers
    }
}

impl Offer<'_> {
    /// Whether it can be made.
    pub fn can_be_made(&self, bench: &Bench, judge: Judge<'_>, catalog: &Catalog<'_>) -> bool {
        self.recipe.data.conditions.hold(judge) && bench.has(&Needs::new(&self.ingredients), catalog)
    }
}

/// Whether a recipe is offered: all conditions must be true but those about perks.
pub fn is_shown(conditions: &Conditions, judge: Judge<'_>) -> bool {
    conditions.hold(|condition| condition.function == HAS_PERK || judge(condition))
}

/// The perks that conditions ask for, in their order.
pub fn needed_perks(conditions: &Conditions, forms: &Forms) -> Vec<NeededPerk> {
    let perk = |condition: &Condition| forms.perks.get(condition.parameters[0].form);
    let perks = conditions.0.iter().filter(|condition| condition.function == HAS_PERK).filter_map(perk);
    perks.map(|perk| NeededPerk::new(perk, forms)).collect()
}

impl NeededPerk {
    /// Each rank is a perk of its own, which names the next one, and the last one names the first. So the lowest is
    /// where the level that a perk needs falls.
    fn new(perk: &Form<Perk>, forms: &Forms) -> Self {
        /// The original does not end if the level never falls. Here, the perk counts as the lowest after so many.
        const MOST: usize = 256;
        let next = |perk: &&Form<Perk>| perk.data.next.and_then(|next| forms.get(next));
        let chain = |from| std::iter::successors(Some(from), next).take(MOST);
        // It is a signed byte in the original.
        let level = |perk: &Form<Perk>| perk.data.level.cast_signed();
        let falls = |(before, after): &(&Form<Perk>, &Form<Perk>)| level(before) > level(after);
        let lowest = chain(perk).zip(chain(perk).skip(1)).find(falls).map_or(perk, |(_, lowest)| lowest);
        let ranks_before = chain(lowest).take_while(|rank| rank.id != perk.id).count();
        // If the perk does not follow the lowest one, the last that does counts.
        let last = chain(lowest).count() - 1;
        Self { lowest: Link::new(lowest.id), rank: ranks_before.min(last) as u32 + 1 }
    }
}

/// The categories of a recipe that are some.
fn categories_of<'a>(recipe: &Recipe, forms: &'a Forms) -> impl Iterator<Item = &'a Form<Keyword>> {
    let categories = recipe.categories.iter().flatten().filter_map(|&category| forms.get(category));
    categories.filter(|category| category.data.kind == KeywordKind::RecipeFilter)
}

fn product_title<'a>(recipe: &Form<Recipe>, forms: &'a Forms) -> &'a str {
    recipe.data.product.map_or("", |product| title_of(product.id, forms))
}

/// Compares names without regard to upper and lower case, which only matters for the letters from A to Z.
fn by_title(left: &str, right: &str) -> Ordering {
    let lower = |title: &str| title.bytes().map(|letter| letter.to_ascii_lowercase()).collect::<Vec<_>>();
    lower(left).cmp(&lower(right))
}

#[cfg(test)]
mod tests {
    use f4_forms::{Link, condition::Condition};

    use super::{Menu, NeededPerk};
    use crate::crafting::{
        bench::Bench,
        made_up::{
            EQUAL_RANKS, HAMMER, Hammers, OTHER_FUNCTION, RANKS, SOUP, SOUPS, STEW, STOVE, WOOD, catalog, forms,
            inventory,
        },
    };

    #[test]
    fn what_only_a_perk_is_missing_for_is_shown() {
        let forms = forms();
        let catalog = catalog(&forms);
        let nothing = |_: &Condition| false;
        let other = |condition: &Condition| u32::from(condition.function) == OTHER_FUNCTION;
        let products = |menu: &Menu<'_>| -> Vec<_> {
            menu.offers(Link::new(SOUPS), &mut Hammers, &catalog).iter().map(|offer| offer.product).collect()
        };
        let stove = [Link::new(STOVE)];
        assert_eq!(products(&Menu::of(&stove, &nothing, &forms)), [SOUP]);
        let menu = Menu::of(&stove, &other, &forms);
        // By name the soup is first, but it needs a perk.
        assert_eq!(menu.recipes.iter().map(|recipe| recipe.data.product.unwrap().id).collect::<Vec<_>>(), [SOUP, STEW]);
        assert_eq!(products(&menu), [STEW, SOUP]);
        assert!(Menu::of(&[Link::new(SOUPS)], &other, &forms).recipes.is_empty());

        let offers = menu.offers(Link::new(SOUPS), &mut Hammers, &catalog);
        assert_eq!(offers[0].ingredients, [(Link::new(HAMMER), 2)]);
        assert_eq!(offers[1].ingredients, [(Link::new(WOOD), 2)]);
        let bench = Bench::new([&inventory(&[(HAMMER, 2)], &forms)], &catalog);
        assert!(offers[0].can_be_made(&bench, &other, &catalog));
        assert!(!offers[1].can_be_made(&bench, &other, &catalog));
        assert!(offers[1].can_be_made(&bench, &|_| true, &catalog));
    }

    #[test]
    fn ranks_count_from_the_perk_with_the_lowest_level() {
        let forms = forms();
        for (perk, rank) in RANKS.into_iter().zip(1..) {
            let perk = NeededPerk::new(forms.perks.get(perk).unwrap(), &forms);
            assert_eq!(perk, NeededPerk { lowest: Link::new(RANKS[0]), rank });
        }
        // The original would look for the lowest one without an end.
        let perk = NeededPerk::new(forms.perks.get(EQUAL_RANKS[1]).unwrap(), &forms);
        assert_eq!(perk, NeededPerk { lowest: Link::new(EQUAL_RANKS[1]), rank: 1 });
    }
}
