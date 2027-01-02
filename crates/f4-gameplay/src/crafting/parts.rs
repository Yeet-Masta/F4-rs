//! Which parts a weapon or armor can get, and what happens when it gets one.

use std::cmp::Ordering;

use f4_core::settings::settings;
use f4_forms::{
    Any, Form, FormId, Link,
    instance::{Assembly, Attached, Buildable},
    keyword::{Keyword, KeywordKind},
    list::FormList,
    part::{Part, Recipe},
};

use super::{
    Catalog, Judge, Needs,
    bench::Bench,
    ingredients,
    recipes::{NeededPerk, is_shown, needed_perks},
    sorting::sort,
    stock::Stock,
    to_whole,
};
use crate::inventory::{Particulars, moving::Supply as Chance, worth::Carried};

settings! {
    /// How good parts are that players make.
    pub struct PlayerParts {
        /// The highest rank.
        highest_rank: i32 = Game("iLootJoyMaxRankDefault", 4),
    }
}

/// A weapon or armor that lies on a workbench.
#[derive(Clone, Debug)]
pub struct Subject<'a> {
    object: Carried<'a>,
    buildable: Buildable<'a>,
    assembly: Assembly,
    /// Its labels, with those of its parts.
    labels: Vec<Link<Keyword>>,
}

/// A part that somebody can put on.
#[derive(Clone, Debug)]
pub struct Offer<'a> {
    /// The part.
    pub part: &'a Form<Part>,
    /// How good it is, from 1. Loose parts that say nothing about it have 0.
    pub rank: u8,
    /// How it is made. Without a recipe, one needs the loose part.
    pub recipe: Option<&'a Form<Recipe>>,
    /// What it takes to make it.
    pub ingredients: Vec<(Link<Any>, u32)>,
    /// The perks that making it needs.
    pub perks: Vec<NeededPerk>,
    /// The loose part, if there is one that is as good.
    pub loose: Option<FormId>,
}

/// All parts for one place of a weapon or armor.
#[derive(Clone, Debug, Default)]
pub struct Offers<'a> {
    /// The parts in the order of the menu.
    pub parts: Vec<Offer<'a>>,
    /// The part that stands for having none there.
    pub none: Option<&'a Form<Part>>,
}

impl<'a> Subject<'a> {
    /// Looks at a thing, or gives nothing if it has no places for parts.
    pub fn new(object: FormId, particulars: &Particulars, catalog: &Catalog<'a>) -> Option<Self> {
        let forms = catalog.forms;
        let object = Carried::find(forms, object)?;
        let buildable = Buildable::find(forms, object.id())?;
        let labels = object.labels(particulars.assembly.as_ref(), forms).into_owned();
        Some(Self { object, buildable, assembly: particulars.assembly.clone().unwrap_or_default(), labels })
    }

    /// What it is.
    pub(crate) fn buildable(&self) -> Buildable<'a> {
        self.buildable
    }

    /// The parts that it has.
    pub(crate) fn assembly(&self) -> &Assembly {
        &self.assembly
    }

    /// Whether a part can be put on.
    pub(crate) fn can_have(&self, part: &Part, catalog: &Catalog<'_>) -> bool {
        self.assembly.can_have(part, self.buildable, &self.labels, catalog.forms)
    }

    /// The parts for a place.
    ///
    /// Parts for which only a perk is missing are there too. `judge` has to know that conditions can be about this
    /// thing. `chance` decides if an ingredient comes from a leveled list, whose level is then the rank of the part.
    pub fn offers(
        &self,
        place: Link<Keyword>,
        stock: &Stock,
        rules: &PlayerParts,
        judge: Judge<'_>,
        chance: &mut dyn Chance,
        catalog: &Catalog<'a>,
    ) -> Offers<'a> {
        let forms = catalog.forms;
        let mut offers = Offers::default();
        for recipe in &forms.recipes {
            let part = recipe.data.product.and_then(|product| forms.parts.get(product.id));
            let Some(part) = part.filter(|part| !recipe.is_deleted() && is_for(&part.data, place, catalog)) else {
                continue;
            };
            if !is_shown(&recipe.data.conditions, judge) || !self.can_have(&part.data, catalog) {
                continue;
            }
            if catalog.bench_forms.no_part.is_some_and(|label| has_label(&part.data, label)) {
                offers.none = Some(part);
                continue;
            }
            let best =
                if recipe.data.ingredients.is_empty() { 1 } else { self.player_rank(&part.data, rules, catalog) };
            offers.parts.extend((1..=best).rev().map(|rank| Offer {
                part,
                rank,
                recipe: Some(recipe),
                ingredients: ingredients(&recipe.data, rank, chance, catalog),
                perks: needed_perks(&recipe.data.conditions, forms),
                loose: None,
            }));
        }
        self.add_loose(&mut offers.parts, place, stock, catalog);
        offers
    }

    /// Adds the loose parts that there are, sorts all, and notes which there are as loose ones.
    fn add_loose(&self, offers: &mut Vec<Offer<'a>>, place: Link<Keyword>, stock: &Stock, catalog: &Catalog<'a>) {
        let loose = |part, rank| Offer { part, rank, recipe: None, ingredients: vec![], perks: vec![], loose: None };
        let fits = |part: &&Form<Part>| is_for(&part.data, place, catalog) && self.can_have(&part.data, catalog);
        let fitting: Vec<_> = catalog.forms.parts.iter().filter(fits).collect();
        for supply in stock.supplies() {
            let is_it = |part: &&&Form<Part>| part.data.loose_item.is_some_and(|item| item.id == supply.object);
            for part in fitting.iter().filter(is_it) {
                if offers.iter().all(|offer| offer.part.id != part.id) {
                    offers.push(loose(part, 1));
                }
            }
        }
        sort(offers, |left, right| left.compare(right, catalog));
        for supply in stock.supplies() {
            let part = catalog.loose_part(supply.object).and_then(|part| catalog.forms.get(part));
            let Some(part) = part.filter(fits) else { continue };
            let is_it = |offer: &Offer<'_>| offer.part.id == part.id && u32::from(offer.rank) == supply.part_rank;
            if !offers.iter().any(is_it) {
                // As in the original, only the lowest byte of the rank counts.
                offers.push(loose(part, supply.part_rank as u8));
            }
            for offer in offers.iter_mut().filter(|offer| is_it(offer)) {
                offer.loose = Some(supply.object);
            }
        }
    }

    /// The best rank of a part that the player can make: the ranks of all labels together that the thing or the part has.
    fn player_rank(&self, part: &Part, rules: &PlayerParts, catalog: &Catalog<'_>) -> u8 {
        let list = |list: Link<FormList>| catalog.forms.get(list).map(|list| &list.data.forms[..]);
        let forms = catalog.bench_forms;
        let lists = forms.skill_labels.and_then(list).zip(forms.skill_ranks.and_then(list));
        let Some((labels, ranks)) = lists.filter(|(labels, ranks)| labels.len() == ranks.len()) else { return 1 };
        let ranks = labels.iter().zip(ranks).filter_map(|(label, rank)| {
            let label = Link::<Keyword>::new(catalog.forms.keywords.get((*label)?.id)?.id);
            let rank = to_whole(catalog.forms.globals.get((*rank)?.id)?.data.value);
            (self.object.labels(None, catalog.forms).contains(&label) || has_label(part, label)).then_some(rank)
        });
        let rank = ranks.fold(0, i32::wrapping_add).cast_unsigned();
        rank.min(rules.highest_rank.cast_unsigned()).max(1) as u8
    }

    /// Puts a part on, and gives the loose parts that come off: what they are and how good.
    ///
    /// A loose part that says nothing about its rank gets the best one that the player can make.
    pub fn attach(
        &self,
        offer: &Offer<'_>,
        particulars: &mut Particulars,
        rules: &PlayerParts,
        catalog: &Catalog<'_>,
    ) -> Vec<(FormId, u8)> {
        let rank = if offer.rank == 0 { self.player_rank(&offer.part.data, rules, catalog) } else { offer.rank };
        let new = Attached { part: Link::new(offer.part.id), index: 0, rank, is_disabled: false };
        let mut assembly = self.assembly.clone();
        assembly.attach(new, self.buildable, catalog.forms);
        let came_off = came_off(&self.assembly, &assembly, catalog);
        particulars.item.name_after_parts(self.object.id(), &assembly, catalog.forms);
        particulars.assembly = Some(assembly);
        came_off
    }
}

impl Offer<'_> {
    /// Whether the part can be made.
    pub fn can_be_made(&self, bench: &Bench, judge: Judge<'_>, catalog: &Catalog<'_>) -> bool {
        self.recipe.is_some_and(|recipe| recipe.data.conditions.hold(judge))
            && bench.has(&Needs::new(&self.ingredients), catalog)
    }

    /// The order in the menu: what there is only as a loose part, what takes nothing, and then the others by price of
    /// the loose part or by name.
    fn compare(&self, other: &Self, catalog: &Catalog<'_>) -> Ordering {
        let (Some(recipe), Some(other_recipe)) = (self.recipe, other.recipe) else {
            // As in the original, two loose parts are each before the other.
            return if self.recipe.is_none() { Ordering::Less } else { Ordering::Greater };
        };
        let takes_something = |recipe: &Form<Recipe>| !recipe.data.ingredients.is_empty();
        let by_cost = takes_something(recipe).cmp(&takes_something(other_recipe));
        if by_cost.is_ne() {
            return by_cost;
        }
        let price = |part: &Part| Some(catalog.junk(part.loose_item?.id)?.item.worth.price);
        match (price(&self.part.data), price(&other.part.data)) {
            (Some(price), Some(other)) if price != other => price.cmp(&other),
            _ => {
                let title = |offer: &Self| offer.part.data.title.clone().unwrap_or_default();
                title(self).cmp(&title(other)).then(self.rank.cmp(&other.rank))
            }
        }
    }
}

/// The loose parts that one gets when the parts of a thing change, in the order in which they were on it.
fn came_off(before: &Assembly, after: &Assembly, catalog: &Catalog<'_>) -> Vec<(FormId, u8)> {
    let item = |old: &Attached| {
        let part = &catalog.forms.get(old.part)?.data;
        let item = catalog.forms.misc_items.get(part.loose_item?.id)?.id;
        let is_kept = after.parts.iter().any(|new| !new.is_disabled && new.part == old.part && new.rank == old.rank);
        let is_gone = catalog.bench_forms.no_part.is_some_and(|label| has_label(part, label));
        (!is_kept && !is_gone).then_some((item, old.rank))
    };
    before.parts.iter().filter(|old| !old.is_disabled).filter_map(item).collect()
}

/// Whether a part has a label.
pub(crate) fn has_label(part: &Part, label: Link<Keyword>) -> bool {
    part.labels.contains(&Some(label))
}

/// Whether a part belongs to a place.
pub(crate) fn is_for(part: &Part, place: Link<Keyword>, catalog: &Catalog<'_>) -> bool {
    let is_place = |label: &Form<Keyword>| label.data.kind == KeywordKind::AttachPoint;
    part.attach_point == Some(place) && catalog.forms.get(place).is_some_and(is_place)
}

#[cfg(test)]
mod tests {
    use f4_forms::{FormId, Link};

    use super::{Offers, PlayerParts, Subject};
    use crate::{
        crafting::{
            Catalog,
            bench::Bench,
            made_up::{
                AXE, GRIP, HAMMER, Hammers, LONG_GRIP, LOOSE_LONG_GRIP, LOOSE_SHORT_GRIP, NO_GRIP, SHORT_GRIP, SOUP,
                catalog, forms, inventory,
            },
            stock::Stock,
        },
        inventory::{Particulars, Stack},
    };

    fn offers<'a>(subject: &Subject<'a>, stock: &Stock, catalog: &Catalog<'a>) -> Offers<'a> {
        subject.offers(Link::new(GRIP), stock, &PlayerParts::default(), &|_| false, &mut Hammers, catalog)
    }

    #[test]
    fn loose_parts_are_offered_without_a_recipe() {
        let forms = forms();
        let catalog = catalog(&forms);
        let mut things = inventory(&[(HAMMER, 2)], &forms);
        for (item, rank) in [(LOOSE_SHORT_GRIP, 2), (LOOSE_LONG_GRIP, 1)] {
            let particulars = Particulars { part_rank: Some(rank), ..Particulars::default() };
            things.add(item, Stack::new(1, particulars), &forms);
        }
        let subject = Subject::new(AXE, &Particulars::default(), &catalog).unwrap();
        let bench = Bench::new([&things], &catalog);
        let offers = offers(&subject, bench.stock(), &catalog);
        assert_eq!(offers.none.unwrap().id, NO_GRIP);
        let rows: Vec<_> = offers.parts.iter().map(|offer| (offer.part.id, offer.rank, offer.loose)).collect();
        // What there is only as a loose part is there twice, if its rank is not 1.
        let short = [(SHORT_GRIP, 1, None), (SHORT_GRIP, 2, Some(LOOSE_SHORT_GRIP))];
        assert_eq!(rows, [short[0], (LONG_GRIP, 1, Some(LOOSE_LONG_GRIP)), short[1]]);
        let can_be_made: Vec<_> =
            offers.parts.iter().map(|offer| offer.can_be_made(&bench, &|_| true, &catalog)).collect();
        assert_eq!(can_be_made, [false, true, false]);
    }

    #[test]
    fn the_old_part_comes_off() {
        let forms = forms();
        let catalog = catalog(&forms);
        let rules = PlayerParts::default();
        let mut axe = Particulars::default();
        let mut put_on = |part: FormId| {
            let subject = Subject::new(AXE, &axe, &catalog).unwrap();
            let particulars = Particulars { part_rank: Some(3), ..Particulars::default() };
            let mut things = inventory(&[], &forms);
            things.add(LOOSE_SHORT_GRIP, Stack::new(1, particulars), &forms);
            let offers = offers(&subject, &Stock::of([&things], &catalog), &catalog);
            let offer = offers.parts.iter().rfind(|offer| offer.part.id == part).unwrap();
            subject.attach(offer, &mut axe, &rules, &catalog)
        };
        assert_eq!(put_on(SHORT_GRIP), []);
        assert_eq!(put_on(SHORT_GRIP), []);
        assert_eq!(put_on(LONG_GRIP), [(LOOSE_SHORT_GRIP, 3)]);
        assert_eq!(put_on(SHORT_GRIP), [(LOOSE_LONG_GRIP, 1)]);
        let parts = axe.assembly.unwrap().parts;
        assert_eq!(parts.iter().map(|part| (part.part.id, part.rank)).collect::<Vec<_>>(), [(SHORT_GRIP, 3)]);
        assert!(Subject::new(SOUP, &Particulars::default(), &catalog).is_none());
    }
}
