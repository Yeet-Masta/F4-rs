//! What the player looks for: components that are marked wherever they are found.

use std::collections::BTreeSet;

use f4_forms::{Any, FormId, Link};

use super::{Catalog, Needs, stock::Stock, title_of};

/// The components and things that the player has tagged.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tags(BTreeSet<FormId>);

/// What the button for tagging does with the ingredients of a recipe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// It tags all that there is not enough of.
    Tag,
    /// Nothing more can be tagged, so it takes the tags away.
    Untag,
}

impl Tags {
    /// All that is tagged, by number.
    pub fn iter(&self) -> impl Iterator<Item = FormId> {
        self.0.iter().copied()
    }

    /// Whether something is tagged itself.
    pub fn has(&self, object: FormId) -> bool {
        self.0.contains(&object)
    }

    /// Tags something, or takes its tag away. Says whether it is tagged now.
    pub fn toggle(&mut self, object: FormId) -> bool {
        let is_new = self.0.insert(object);
        if !is_new {
            self.0.remove(&object);
        }
        is_new
    }

    /// Whether a thing is marked, as it is tagged or something in it is.
    pub fn marks(&self, object: FormId, catalog: &Catalog<'_>) -> bool {
        let components = catalog.junk(object).map_or(&[][..], |junk| &junk.components);
        self.has(object) || components.iter().any(|(component, _)| self.has(component.id))
    }

    /// What the button does for a recipe, or nothing if there is nothing to tag.
    pub fn action(&self, needs: &Needs<'_>, stock: &Stock, catalog: &Catalog<'_>) -> Option<Action> {
        let mut can_untag = false;
        for (ingredient, is_missing) in named(needs, stock, catalog) {
            if self.has(ingredient) {
                can_untag = true;
            } else if is_missing {
                return Some(Action::Tag);
            }
        }
        can_untag.then_some(Action::Untag)
    }

    /// Presses the button for a recipe. Gives what changed.
    pub fn press(&mut self, needs: &Needs<'_>, stock: &Stock, catalog: &Catalog<'_>) -> Vec<FormId> {
        let Some(action) = self.action(needs, stock, catalog) else { return Vec::new() };
        let changes = |(ingredient, is_missing): &(FormId, bool)| match action {
            Action::Tag => *is_missing && !self.has(*ingredient),
            Action::Untag => self.has(*ingredient),
        };
        let changed: Vec<_> = named(needs, stock, catalog).filter(changes).map(|(ingredient, _)| ingredient).collect();
        for &ingredient in &changed {
            self.toggle(ingredient);
        }
        changed
    }
}

impl FromIterator<FormId> for Tags {
    fn from_iter<T: IntoIterator<Item = FormId>>(tagged: T) -> Self {
        Self(tagged.into_iter().collect())
    }
}

/// The ingredients that have a name, and whether there is less of them than needed.
fn named<'a>(needs: &Needs<'a>, stock: &Stock, catalog: &Catalog<'_>) -> impl Iterator<Item = (FormId, bool)> {
    let has_name = |(ingredient, _): &&(Link<Any>, u32)| !title_of(ingredient.id, catalog.forms).is_empty();
    let ingredients = needs.ingredients.iter().filter(has_name);
    ingredients.map(|&(ingredient, count)| (ingredient.id, stock.amount_of(ingredient, catalog) < count))
}

#[cfg(test)]
mod tests {
    use super::{Action, Tags};
    use crate::crafting::{
        Needs,
        made_up::{HAMMER, LIST, POT, STEEL, WOOD, catalog, forms, ingredients, inventory},
        stock::Stock,
    };

    #[test]
    fn the_button_tags_what_is_missing_and_then_takes_it_back() {
        let forms = forms();
        let catalog = catalog(&forms);
        let stock = Stock::of([&inventory(&[(HAMMER, 1)], &forms)], &catalog);
        // There is one wood. The list has no name.
        let needs = ingredients(&[(STEEL, 3), (WOOD, 1), (LIST, 1)]);
        let needs = Needs::new(&needs);
        let mut tags = Tags::default();
        assert_eq!(tags.action(&needs, &stock, &catalog), Some(Action::Tag));
        assert_eq!(tags.press(&needs, &stock, &catalog), [STEEL]);
        assert!(tags.marks(STEEL, &catalog) && tags.marks(POT, &catalog) && !tags.marks(WOOD, &catalog));
        assert_eq!(tags.action(&needs, &stock, &catalog), Some(Action::Untag));
        assert_eq!(tags.press(&needs, &stock, &catalog), [STEEL]);
        assert_eq!(tags, Tags::default());
        let enough = ingredients(&[(WOOD, 1)]);
        assert_eq!(tags.action(&Needs::new(&enough), &stock, &catalog), None);
    }
}
