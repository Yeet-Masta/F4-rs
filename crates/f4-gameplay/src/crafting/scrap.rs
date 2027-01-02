//! What one gets for a weapon or armor that is taken apart.

use f4_core::formulas::items::Scrapping;
use f4_forms::{
    Any, FormId, Forms, Link,
    instance::{Assembly, Attached},
};

use super::Catalog;
use crate::inventory::{Particulars, worth::Carried};

/// Whether something can be taken apart. Some things have a label that forbids it.
pub fn can_be_scrapped(object: FormId, particulars: &Particulars, catalog: &Catalog<'_>) -> bool {
    let labels = Carried::find(catalog.forms, object)
        .map(|object| object.labels(particulars.assembly.as_ref(), catalog.forms).into_owned());
    let (Some(labels), Some(forbids)) = (labels, catalog.bench_forms.not_scrap) else { return true };
    !labels.contains(&forbids)
}

/// What somebody gets for one weapon or armor: what its parts took to be made, and what the recipe for taking apart such
/// things says. Of all that, only some is left.
///
/// `perks` change the part that is left, before the game's data say how much of each component that is.
pub fn scrap(
    object: FormId,
    assembly: Option<&Assembly>,
    scrapping: &Scrapping,
    perks: &dyn Fn(f32) -> f32,
    catalog: &Catalog<'_>,
) -> Vec<(FormId, u32)> {
    let attached = assembly.map_or(&[][..], |assembly| &assembly.parts);
    let from_parts = attached.iter().filter(|part| !part.is_disabled).filter_map(|part| recipe_of_part(part, catalog));
    let ingredients = from_parts.chain(catalog.scrap_recipe_for(object).map(|recipe| &recipe.data.ingredients[..]));
    let mut all = Vec::new();
    for &(ingredient, count) in ingredients.flatten() {
        add(&mut all, ingredient.id, count);
    }

    let mut gains = Vec::new();
    for (ingredient, count) in all {
        let count = scrapping.count(count, true, left_of_component(ingredient, catalog.forms), perks);
        add(&mut gains, catalog.scrap_of(ingredient), count);
    }
    gains
}

/// What it took to make a part.
fn recipe_of_part<'a>(attached: &Attached, catalog: &Catalog<'a>) -> Option<&'a [(Link<Any>, u32)]> {
    let part = catalog.forms.get(attached.part)?;
    Some(&catalog.recipe_for(part.id)?.data.ingredients)
}

/// The part of a component that is left, as a global variable says. Other things have none.
fn left_of_component(ingredient: FormId, forms: &Forms) -> Option<f32> {
    /// What is left if the component names no variable.
    const ALL: f32 = 1.0;
    let factor = forms.components.get(ingredient)?.data.scrap_factor;
    Some(factor.and_then(|factor| forms.get(factor)).map_or(ALL, |factor| factor.data.value))
}

/// Adds so many things to a list in which each kind is only once.
fn add(list: &mut Vec<(FormId, u32)>, object: FormId, count: u32) {
    match list.iter_mut().find(|(other, _)| *other == object) {
        _ if count == 0 => {}
        Some((_, sum)) => *sum = sum.wrapping_add(count),
        None => list.push((object, count)),
    }
}

#[cfg(test)]
mod tests {
    use f4_core::formulas::items::Scrapping;
    use f4_forms::{
        Link,
        instance::{Assembly, Attached},
    };

    use super::{can_be_scrapped, scrap};
    use crate::{
        crafting::made_up::{AXE, LONG_GRIP, STEEL_SCRAP, SWORD, WOOD_SCRAP, catalog, forms},
        inventory::Particulars,
    };

    #[test]
    fn half_of_everything_is_left() {
        let forms = forms();
        let catalog = catalog(&forms);
        let long_grip = Attached { part: Link::new(LONG_GRIP), index: 0, rank: 1, is_disabled: false };
        let axe = Assembly { template: None, parts: vec![long_grip] };
        let gains = |perks: &dyn Fn(f32) -> f32| scrap(AXE, Some(&axe), &Scrapping::default(), perks, &catalog);
        // The axe has 6 steel, and the grip 4 and 1 wood.
        assert_eq!(gains(&|part| part), [(STEEL_SCRAP, 5)]);
        assert_eq!(gains(&|part| part * 2.0), [(STEEL_SCRAP, 10), (WOOD_SCRAP, 1)]);
        assert_eq!(scrap(SWORD, None, &Scrapping::default(), &|part| part, &catalog), []);
    }

    #[test]
    fn a_label_forbids_it() {
        let forms = forms();
        let catalog = catalog(&forms);
        assert!(can_be_scrapped(AXE, &Particulars::default(), &catalog));
        assert!(!can_be_scrapped(SWORD, &Particulars::default(), &catalog));
    }
}
