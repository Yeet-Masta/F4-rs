//! Which things and places for parts a workbench shows.

use std::cmp::Ordering;

use f4_core::name::Name;
use f4_forms::{FormId, Forms, Link, keyword::Keyword, list::FormList};

use crate::{
    crafting::{
        Catalog, Judge,
        parts::{Subject, has_label, is_for},
        recipes::is_shown,
        stock::Stock,
    },
    inventory::{Particulars, worth::Carried},
};

/// The forms that decide what workbenches show, from the default objects of the plugins.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShownForms {
    /// The labels of all places for parts, in the order of the menu.
    pub places: Option<Link<FormList>>,
    /// The label of pieces of power armor.
    pub power_armor: Option<Link<Keyword>>,
}

impl ShownForms {
    /// Finds them by the names of the default objects.
    pub fn find(forms: &Forms) -> Self {
        let find = |name| Some(forms.default_objects.get(forms.named(Name::new(name))?)?.data.form?.id);
        let places = find("ModMenuSlotKeywordList").filter(|&list| forms.lists.get(list).is_some());
        let power_armor = find("PowerArmorArmorKeyword_DO").filter(|&keyword| forms.keywords.get(keyword).is_some());
        Self { places: places.map(Link::new), power_armor: power_armor.map(Link::new) }
    }

    /// Whether something is a piece of power armor. These are changed at a station of their own, which takes nothing
    /// else.
    pub fn is_power_armor(&self, object: FormId, particulars: &Particulars, forms: &Forms) -> bool {
        let armor = Carried::find(forms, object).filter(|object| matches!(object, Carried::Armor(_)));
        armor
            .zip(self.power_armor)
            .is_some_and(|(armor, label)| armor.labels(particulars.assembly.as_ref(), forms).contains(&label))
    }
}

impl Subject<'_> {
    /// The places for parts that the menu shows, in its order. They are those of the thing and of its parts that have a
    /// name and for which there [is a part](Self::shows).
    pub fn places(
        &self,
        stock: &Stock,
        judge: Judge<'_>,
        shown: &ShownForms,
        catalog: &Catalog<'_>,
    ) -> Vec<Link<Keyword>> {
        let forms = catalog.forms;
        let order = shown.places.and_then(|list| forms.get(list)).map_or(&[][..], |list| &list.data.forms);
        // What is not in the list comes last.
        let rank = |place: Link<Keyword>| {
            order.iter().position(|form| form.is_some_and(|form| form.id == place.id)).unwrap_or(usize::MAX)
        };
        let parts = self.assembly().parts.iter().filter(|attached| !attached.is_disabled);
        let of_parts = parts.filter_map(|attached| Some(&forms.get(attached.part)?.data.attach_points));
        let all = self.buildable().attach_points.iter().chain(of_parts.flatten()).flatten().copied();
        let has_title = |place: &Link<Keyword>| {
            forms.get(*place).is_some_and(|place| place.data.title.as_ref().is_some_and(|title| !title.is_empty()))
        };
        let mut places: Vec<Link<Keyword>> = Vec::new();
        for place in all.filter(|&place| has_title(&place) && self.shows(place, stock, judge, catalog)) {
            places.insert(insertion_place(&places, rank(place), rank), place);
        }
        places
    }

    /// Whether the menu shows a place: if a recipe makes a part for it, or if there is a loose one.
    ///
    /// Recipes for which only a perk is missing count. As in the original, loose parts only count if they come first in
    /// `stock`, before anything that is none.
    pub fn shows(&self, place: Link<Keyword>, stock: &Stock, judge: Judge<'_>, catalog: &Catalog<'_>) -> bool {
        self.has_loose_part(place, stock, catalog) || self.has_recipe(place, judge, catalog)
    }

    fn has_loose_part(&self, place: Link<Keyword>, stock: &Stock, catalog: &Catalog<'_>) -> bool {
        const IS_LOOSE_PART: u32 = 1 << 7;
        let forms = catalog.forms;
        let is_loose =
            |object: FormId| forms.misc_items.get(object).is_some_and(|item| item.flags & IS_LOOSE_PART != 0);
        let mut loose = stock.supplies().iter().map(|supply| supply.object).take_while(|&object| is_loose(object));
        loose.any(|object| {
            let mut parts =
                forms.parts.iter().filter(|part| part.data.loose_item.is_some_and(|item| item.id == object));
            parts.any(|part| is_for(&part.data, place, catalog) && self.can_have(&part.data, catalog))
        })
    }

    fn has_recipe(&self, place: Link<Keyword>, judge: Judge<'_>, catalog: &Catalog<'_>) -> bool {
        let forms = catalog.forms;
        let stands_for_none = |part: &_| catalog.bench_forms.no_part.is_some_and(|label| has_label(part, label));
        forms.recipes.iter().filter(|recipe| !recipe.is_deleted()).any(|recipe| {
            let part = recipe.data.product.and_then(|product| forms.parts.get(product.id)).map(|part| &part.data);
            part.is_some_and(|part| {
                is_for(part, place, catalog)
                    && !stands_for_none(part)
                    && is_shown(&recipe.data.conditions, judge)
                    && self.can_have(part, catalog)
            })
        })
    }
}

/// Where a place belongs among those that are there, by the search by halves of the original. Of several with the same
/// rank, such as those that are not in the list, this decides which one comes first.
fn insertion_place(places: &[Link<Keyword>], new: usize, rank: impl Fn(Link<Keyword>) -> usize) -> usize {
    let (mut begin, mut end) = (0, places.len());
    while let Some(&place) = places.get(begin..end).and_then(|between| between.get((between.len().max(1) - 1) / 2)) {
        let middle = begin + (end - begin - 1) / 2;
        match new.cmp(&rank(place)) {
            Ordering::Less => end = middle,
            Ordering::Equal => return middle,
            Ordering::Greater => begin = middle + 1,
        }
    }
    begin
}
