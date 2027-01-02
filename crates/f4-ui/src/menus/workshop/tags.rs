//! Looking for what is missing: the player can mark the ingredients of a recipe, and sees then what gives them.

use f4_forms::{FormId, Link, part::Recipe};

use super::{
    WorkshopMenu,
    host::{Host, Row},
};

/// What the key for marking does now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Change {
    /// It takes the marks of all ingredients away, as one has one.
    Clear,
    /// It marks all ingredients of which there are not enough.
    Mark,
}

fn ingredients(host: &impl Host, recipe: Link<Recipe>) -> Vec<(FormId, u32)> {
    let recipe = host.forms().get(recipe);
    recipe
        .map_or_else(Vec::new, |recipe| recipe.data.ingredients.iter().map(|(form, count)| (form.id, *count)).collect())
}

/// The recipe of what is chosen in the tree.
pub(super) fn chosen_recipe(host: &impl Host) -> Option<Link<Recipe>> {
    host.rows().get(host.row()).and_then(Row::chosen_place)?.recipe
}

/// What the key does. The first ingredient that has a mark or is missing decides.
pub(super) fn change(host: &impl Host) -> Option<Change> {
    ingredients(host, chosen_recipe(host)?).into_iter().find_map(|(form, count)| {
        if host.is_tagged(form) { Some(Change::Clear) } else { (host.owned(form) < count).then_some(Change::Mark) }
    })
}

impl WorkshopMenu {
    /// Does what the key does.
    pub(super) fn change_tags(host: &mut impl Host) {
        let (Some(recipe), Some(change)) = (chosen_recipe(host), change(host)) else { return };
        for (form, count) in ingredients(host, recipe) {
            let is_wanted = match change {
                Change::Clear => host.is_tagged(form),
                Change::Mark => !host.is_tagged(form) && host.owned(form) < count,
            };
            // One cannot look for what has no name.
            if is_wanted && !host.title(form).is_empty() {
                host.toggle_tag(form);
            }
        }
    }
}
