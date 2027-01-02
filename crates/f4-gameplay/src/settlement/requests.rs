//! What the player is asked before a thing of a settlement is repaired or scrapped.

use f4_forms::{Form, Forms, part::Recipe};

use super::{handling::Item, recipes::Recipes};

/// What the game says when the player wants to have something repaired.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RepairAnswer {
    /// It asks whether that is meant, and shows what it takes. Then [`RepairCosts::bill`](super::building::RepairCosts)
    /// says what goes.
    Ask,
    /// It shows what is missing.
    NotEnough,
}

/// What the player hears about repairing a thing, and the recipe by which it was built. Nothing if it is not broken, or
/// if nobody can build it.
///
/// `possible` says how often everything is there that repairing takes, as
/// [`possible_count`](super::building::possible_count) does. As in the original, something that takes nothing can only
/// be repaired where building is free.
pub fn ask_repair<'a>(
    item: &Item,
    is_free: bool,
    recipes: &Recipes<'a>,
    possible: impl FnOnce(&Recipe) -> Option<u32>,
) -> Option<(&'a Form<Recipe>, RepairAnswer)> {
    let recipe = recipes.building(item.base).filter(|_| item.needs_repair(recipes))?;
    let is_enough = is_free || possible(&recipe.data).is_some_and(|count| count != 0 && count != u32::MAX);
    Some((recipe, if is_enough { RepairAnswer::Ask } else { RepairAnswer::NotEnough }))
}

/// Whether the player can choose to scrap what they look at. `is_in_reach` is whether it is in the area of the
/// settlement or in the player's hands, and `is_alone` whether it is not moved together with others.
///
/// `only_scrap` leaves out what can also be moved, as a button for that is shown instead.
pub fn offers_scrapping(
    item: &Item,
    is_in_reach: bool,
    is_alone: bool,
    only_scrap: bool,
    recipes: &Recipes<'_>,
    forms: &Forms,
) -> bool {
    is_in_reach
        && is_alone
        && item.can_be_scrapped(true, recipes, forms)
        && !(only_scrap && item.can_be_selected(recipes))
}
