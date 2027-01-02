//! What one gets for a thing of a settlement that is scrapped.

use f4_core::formulas::items::Scrapping;
use f4_forms::{Form, FormId, instance::Assembly, part::Recipe};

use super::{
    building::{ScrapPart, Scrapped, scrap},
    handling::Item,
    recipes::Recipes,
};
use crate::crafting::Catalog;

/// The scrap in something that stands in a settlement: of each kind, how much.
///
/// `count` is how many things lie there as one, and `assembly` has the parts of a weapon or armor. `perks` change the
/// part that is left.
pub fn scrap_of(
    item: &Item,
    assembly: Option<&Assembly>,
    count: u32,
    scrapping: &Scrapping,
    perks: impl Fn(f32) -> f32,
    recipes: &Recipes<'_>,
    catalog: &Catalog<'_>,
) -> Vec<(FormId, u32)> {
    let forms = catalog.forms;
    let base = item.base;
    let Some(base_type) = forms.type_of(base) else { return Vec::new() };
    let scrapped = Scrapped {
        base: base_type,
        is_item: forms.can_be_carried(base),
        has_scrap_recipe: recipes.scrapping(base).is_some(),
    };
    let parts = contents(item, assembly, recipes, catalog).into_iter().map(|(ingredient, count)| {
        let component = forms.components.get(ingredient).map(|component| &component.data);
        let factor = component.map(|component| {
            /// What is left if the component names no variable.
            const ALL: f32 = 1.0;
            component.scrap_factor.and_then(|factor| forms.get(factor)).map_or(ALL, |factor| factor.data.value)
        });
        let item = component.and_then(|component| component.scrap).map_or(ingredient, |scrap| scrap.id);
        ScrapPart { item, count, component_factor: factor }
    });
    scrap(scrapped, count, parts, scrapping, perks)
}

/// Everything that went into a thing, each ingredient once.
fn contents(
    item: &Item,
    assembly: Option<&Assembly>,
    recipes: &Recipes<'_>,
    catalog: &Catalog<'_>,
) -> Vec<(FormId, u32)> {
    let mut contents: Vec<(FormId, u32)> = Vec::new();
    let mut add = |ingredient: FormId, count: u32| match contents.iter_mut().find(|(other, _)| *other == ingredient) {
        Some((_, sum)) => *sum = sum.wrapping_add(count),
        None => contents.push((ingredient, count)),
    };
    if let Some(junk) = catalog.forms.misc_items.get(item.base) {
        let components = junk.data.components.iter().filter(|(part, _)| catalog.forms.get(*part).is_some());
        components.for_each(|&(part, count)| add(part.id, count));
    } else if let Some(recipe) = recipe_of(item, recipes, catalog) {
        recipe.data.ingredients.iter().for_each(|&(ingredient, count)| add(ingredient.id, count));
    }
    let attached = assembly.into_iter().flat_map(|assembly| &assembly.parts).filter(|attached| !attached.is_disabled);
    let recipes_of_parts = attached.filter_map(|attached| catalog.recipe_for(attached.part.id));
    for recipe in recipes_of_parts.filter(|recipe| !recipe.is_deleted()) {
        recipe.data.ingredients.iter().for_each(|&(ingredient, count)| add(ingredient.id, count));
    }
    contents
}

/// The recipe that says what is in something: the one for scrapping it, the one by which it is built, or for an item the
/// one for taking it apart at a workbench.
fn recipe_of<'a>(item: &Item, recipes: &Recipes<'a>, catalog: &Catalog<'a>) -> Option<&'a Form<Recipe>> {
    let base = item.base;
    if !recipes.is_product(base) {
        return None;
    }
    recipes.scrapping(base).or_else(|| recipes.building(base)).or_else(|| {
        let recipe = catalog.recipe_for(base).filter(|_| item.can_be_carried(catalog.forms))?;
        let is_scrap = |label| recipe.data.categories.contains(&Some(label));
        catalog.bench_forms.scrap_recipe.is_some_and(is_scrap).then_some(recipe)
    })
}
