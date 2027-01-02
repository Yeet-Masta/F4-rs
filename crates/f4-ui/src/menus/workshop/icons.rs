//! What is shown for each place of the tree.
//!
//! Most places show what one can build there. For others there are pictures, which are art objects: for labels, for people
//! and turrets, for wires, and for recipes that name one. A picture belongs to whatever has one of its keywords.

use f4_forms::{Form, FormId, Forms, Link, effect::ArtObject, keyword::Keyword, part::Recipe};

use super::host::{Place, Row};

/// Something that is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Exhibit {
    /// What has the model.
    pub form: FormId,
    /// The row that it is in.
    pub row: usize,
    /// Which place of that row it is for.
    pub place: usize,
    /// Where it stands in the row.
    pub column: usize,
}

/// Finds what is shown for all rows. `wire` is the keyword of the picture for wires.
pub(super) fn exhibits(rows: &[Row], forms: &Forms, wire: Option<FormId>) -> Vec<Exhibit> {
    let finder = Finder { forms, wire };
    let mut exhibits = Vec::new();
    for (row, places) in rows.iter().enumerate() {
        // A label without a picture leaves no gap: the labels behind it move up.
        let mut shown = 0;
        for (place, chosen) in places.places.iter().enumerate() {
            let (form, column) = if let Some(recipe) = chosen.recipe {
                (finder.for_recipe(chosen, recipe), place)
            } else {
                (finder.for_label(chosen, &rows[..row]), shown)
            };
            if let Some(form) = form {
                exhibits.push(Exhibit { form, row, place, column });
                shown += 1;
            }
        }
    }
    exhibits
}

struct Finder<'a> {
    forms: &'a Forms,
    wire: Option<FormId>,
}

impl Finder<'_> {
    fn for_recipe(&self, place: &Place, recipe: Link<Recipe>) -> Option<FormId> {
        let recipe = &self.forms.get(recipe)?.data;
        let product = recipe.product.map(|product| product.id);
        // A list of things has a place for each.
        let shown = place.form.or(product)?;
        if let Some(art) = recipe.art {
            return Some(art.id);
        }
        if let Some(person) = self.forms.people.get(shown) {
            return self.picture(&person.data.keywords.0);
        }
        if self.wire.is_some() && product == self.wire {
            return self.picture(&[Link::new(product?)]);
        }
        Some(shown)
    }

    /// Looks for a picture of a label, or of the ones above it.
    fn for_label(&self, place: &Place, above: &[Row]) -> Option<FormId> {
        let above = above.iter().rev().filter_map(Row::chosen_place);
        std::iter::once(place).chain(above).find_map(|place| {
            let label = place.label?;
            self.picture(&[label]).or_else(|| self.for_recipes(place, label))
        })
    }

    /// What the first recipe with a label builds, if the label has no picture.
    fn for_recipes(&self, place: &Place, label: Link<Keyword>) -> Option<FormId> {
        let has_label = |recipe: &&Form<Recipe>| !recipe.is_deleted() && recipe.data.categories.contains(&Some(label));
        let recipe = &self.forms.recipes.iter().find(has_label)?.data;
        let product = recipe.product?.id;
        let Some(list) = self.forms.lists.get(product) else { return Some(place.first_below.unwrap_or(product)) };
        let labels: Vec<_> = recipe.categories.iter().copied().flatten().collect();
        self.picture(&labels).or_else(|| Some(list.data.forms.first().copied().flatten()?.id))
    }

    /// The first picture that has one of these keywords.
    fn picture(&self, keywords: &[Link<Keyword>]) -> Option<FormId> {
        let fits = |art: &&Form<ArtObject>| keywords.iter().any(|keyword| art.data.keywords.0.contains(keyword));
        self.forms.art_objects.iter().find(fits).map(|art| art.id)
    }
}
