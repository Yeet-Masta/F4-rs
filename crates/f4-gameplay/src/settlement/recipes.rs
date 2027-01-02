//! Which recipe builds each thing of a settlement, and which one says what it gives.

use std::collections::{HashMap, HashSet};

use f4_forms::{
    Any, Form, FormId, FormType, Forms, Link,
    keyword::Keyword,
    part::{Part, Recipe},
};

use crate::crafting::Judge;

/// The function of conditions that asks how many of something stand in the settlement.
const COUNT_BUILT: u16 = 691;
/// The function of conditions that asks for a perk.
const HAS_PERK: u16 = 448;

/// The labels of recipes that matter in settlements, which are default objects of the plugins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecipeLabels {
    /// `WorkshopScrappableKeyword`: the recipe says what something gives that stands there from the beginning.
    pub scrap: Option<Link<Keyword>>,
    /// `WorkshopAlwaysShowIcon`: the recipe is shown even if its conditions are not true.
    pub always_shown: Option<Link<Keyword>>,
}

/// The recipes of everything that can stand in a settlement.
#[derive(Clone, Debug)]
pub struct Recipes<'a> {
    forms: &'a Forms,
    labels: RecipeLabels,
    /// The recipe by which each thing is built, if one cannot carry it.
    building: HashMap<FormId, Link<Recipe>>,
    /// The recipe that says what each thing gives that cannot be built.
    scrapping: HashMap<FormId, Link<Recipe>>,
    /// Everything that any recipe makes, also what one can carry.
    products: HashSet<FormId>,
}

/// What a recipe makes. Some make anything in a list.
fn products<'a>(recipe: &Recipe, forms: &'a Forms) -> impl Iterator<Item = FormId> + use<'a> {
    let list = recipe.product.and_then(|product| forms.lists.get(product.id));
    let single = recipe.product.filter(|_| list.is_none());
    let of_list = list.into_iter().flat_map(|list| list.data.forms.iter().flatten());
    of_list.copied().chain(single).map(|product| product.id)
}

impl<'a> Recipes<'a> {
    /// Reads all recipes. Of several for the same thing, the last one counts.
    pub fn new(forms: &'a Forms, labels: RecipeLabels) -> Self {
        let (mut building, mut scrapping, mut all) = (HashMap::new(), HashMap::new(), HashSet::new());
        for recipe in forms.recipes.iter().filter(|recipe| !recipe.is_deleted()) {
            let is_scrap = labels.scrap.is_some() && recipe.data.categories.contains(&labels.scrap);
            for product in products(&recipe.data, forms) {
                all.insert(product);
                if is_scrap {
                    scrapping.insert(product, Link::new(recipe.id));
                } else if !forms.can_be_carried(product) {
                    building.insert(product, Link::new(recipe.id));
                }
            }
        }
        Self { forms, labels, building, scrapping, products: all }
    }

    /// The recipe by which something is built.
    pub fn building(&self, base: FormId) -> Option<&'a Form<Recipe>> {
        self.forms.get(*self.building.get(&base)?)
    }

    /// The recipe that says what something gives that cannot be built.
    pub fn scrapping(&self, base: FormId) -> Option<&'a Form<Recipe>> {
        self.forms.get(*self.scrapping.get(&base)?)
    }

    /// Whether any recipe makes this.
    pub fn is_product(&self, base: FormId) -> bool {
        self.products.contains(&base)
    }

    /// Whether the conditions of a recipe are true, however many of its product stand in the settlement already.
    ///
    /// Something that was built stays what it is when there are too many of it, so it can be stored.
    pub fn allows_storing(&self, recipe: &Recipe, judge: Judge<'_>) -> bool {
        recipe.conditions.hold(|condition| condition.function == COUNT_BUILT || judge(condition))
            || self.is_always_shown(recipe)
    }

    /// Whether the menu of a workbench shows a recipe. Missing perks do not hide it.
    ///
    /// `menu` is the label of the part of the menu, `labels` are those of the workbench, and `stored` is how many of the
    /// product are in the workbench.
    pub fn is_shown(
        &self,
        recipe: &Recipe,
        menu: Option<Link<Keyword>>,
        labels: &[Link<Keyword>],
        stored: u32,
        judge: Judge<'_>,
    ) -> bool {
        let is_allowed = || recipe.conditions.hold(|condition| condition.function == HAS_PERK || judge(condition));
        // Parts of weapons are the only products that are neither objects nor lists of them.
        let is_object = |product: Link<Any>| self.forms.type_of(product.id).is_some_and(|tag| tag != Part::TAG);
        let is_in_menu = match menu {
            Some(menu) => recipe.categories.contains(&Some(menu)),
            None => recipe.categories.is_empty(),
        };
        recipe.product.is_some_and(is_object)
            && is_in_menu
            && is_for(recipe, labels)
            && (stored > 0 || is_allowed() || self.is_always_shown(recipe))
    }

    fn is_always_shown(&self, recipe: &Recipe) -> bool {
        self.labels.always_shown.is_some() && recipe.categories.contains(&self.labels.always_shown)
    }
}

/// Whether a workbench with these labels has a recipe.
pub(super) fn is_for(recipe: &Recipe, labels: &[Link<Keyword>]) -> bool {
    recipe.workbench.is_some_and(|workbench| labels.contains(&workbench))
}
