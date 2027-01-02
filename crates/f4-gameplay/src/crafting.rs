//! Making things at workbenches: weapons and armor with other parts, food, drugs, and taking things apart.
//!
//! - [`stock`] has what there is to make things of. Junk counts as the components that it can be taken apart into.
//! - [`bench`](mod@bench) chooses what is used up for something, and says what is left over of the junk.
//! - [`recipes`] says what can be made at which workbench, and which perks it needs.
//! - [`parts`] says which parts a weapon or armor can get, and puts them on.
//! - [`scrap`] says what one gets for a weapon or armor.
//! - [`tags`] has what the player looks for.
//!
//! Who is where and what perks do is not known here: whether a condition is true comes in as a function.

pub mod bench;
#[cfg(test)]
pub(crate) mod made_up;
pub mod parts;
pub mod recipes;
pub mod scrap;
mod sorting;
pub mod stock;
pub mod tags;

use std::collections::HashMap;

use f4_core::name::Name;
use f4_forms::{
    Any, Form, FormId, Forms, Link,
    condition::Condition,
    item::MiscItem,
    keyword::Keyword,
    list::FormList,
    part::{Part, Recipe},
    store::Stored,
};

use crate::inventory::{moving::Supply as Chance, worth::Carried};

/// Says whether a condition is true.
pub type Judge<'a> = &'a dyn Fn(&Condition) -> bool;

/// What something takes to be made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Needs<'a> {
    /// The components and things, and how many of each. None is there twice.
    pub ingredients: &'a [(Link<Any>, u32)],
    /// The part of them that is enough, if something is only repaired: `fWorkshopRepairComponentMult`.
    pub repair_factor: Option<f32>,
}

impl<'a> Needs<'a> {
    /// What it takes to make something new.
    pub fn new(ingredients: &'a [(Link<Any>, u32)]) -> Self {
        Self { ingredients, repair_factor: None }
    }

    /// How many it takes of an ingredient that is there so many times. Repairs take one at least.
    fn count(&self, count: u32) -> u32 {
        let Some(factor) = self.repair_factor else { return count };
        let part = count as f32 * factor;
        if part < 1.0 { 1 } else { part as i64 as u32 }
    }
}

/// The forms that the rules of workbenches are about, from the default objects of the plugins.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BenchForms {
    /// The label of parts that stand for having none. One does not get them back when another one takes their place.
    pub no_part: Option<Link<Keyword>>,
    /// The label of recipes that say what things give that are taken apart.
    pub scrap_recipe: Option<Link<Keyword>>,
    /// The label of things that cannot be taken apart.
    pub not_scrap: Option<Link<Keyword>>,
    /// Labels of weapons, armor and parts for which the player makes better parts.
    pub skill_labels: Option<Link<FormList>>,
    /// The ranks that each of these labels adds, as global variables.
    pub skill_ranks: Option<Link<FormList>>,
}

impl BenchForms {
    /// Finds them by the names and keys of the default objects.
    pub fn find(forms: &Forms) -> Self {
        /// The key of "Keyword - nullptr MOD".
        const NO_PART: &[u8; 4] = b"CNMK";
        fn find<T: Stored>(name: &str, forms: &Forms) -> Option<Link<T>> {
            let object = forms.default_objects.get(forms.named(Name::new(name))?)?.data.form?;
            forms.get(Link::<T>::new(object.id)).map(|form| Link::new(form.id))
        }
        let keyed = forms.default_object_lists.iter().filter_map(|list| *list.data.forms.get(NO_PART)?).next_back();
        let no_part = keyed.and_then(|label| forms.keywords.get(label.id));
        Self {
            no_part: no_part.map(|label| Link::new(label.id)),
            scrap_recipe: find("WorkbenchScrappableKeyword", forms),
            not_scrap: find("UnscrappableObject_DO", forms),
            skill_labels: find("ModCreationSkillKeywordList_DO", forms),
            skill_ranks: find("ModCreationSkillGlobalList_DO", forms),
        }
    }
}

/// What the plugins say about making things, in the way in which workbenches look for it.
#[derive(Clone, Debug)]
pub struct Catalog<'a> {
    /// All forms.
    pub forms: &'a Forms,
    /// The forms that the rules are about.
    pub bench_forms: BenchForms,
    /// The part that each loose part is.
    loose_parts: HashMap<FormId, Link<Part>>,
    /// The first recipe for each thing.
    recipes: HashMap<FormId, Link<Recipe>>,
    /// The recipe that says what each thing gives.
    scrap_recipes: HashMap<FormId, Link<Recipe>>,
}

impl<'a> Catalog<'a> {
    /// Reads all recipes and parts.
    pub fn new(forms: &'a Forms, bench_forms: BenchForms) -> Self {
        let loose_parts = forms.parts.iter().filter_map(|part| {
            let item = part.data.loose_item.filter(|item| forms.misc_items.get(item.id).is_some())?;
            Some((item.id, Link::new(part.id)))
        });
        let mut recipes = HashMap::new();
        // The lists of things that are taken apart in the same way, each with its last recipe.
        let mut scrap_lists: Vec<(&Form<FormList>, Link<Recipe>)> = Vec::new();
        for recipe in &forms.recipes {
            let Some(product) = recipe.data.product else { continue };
            let link = Link::new(recipe.id);
            recipes.entry(product.id).or_insert(link);
            let Some(list) = forms.lists.get(product.id) else { continue };
            let is_scrap = !recipe.is_deleted()
                && bench_forms.scrap_recipe.is_some_and(|label| recipe.data.categories.contains(&Some(label)));
            for item in list.data.forms.iter().flatten() {
                recipes.entry(item.id).or_insert(link);
            }
            if is_scrap {
                match scrap_lists.iter_mut().find(|(other, _)| other.id == list.id) {
                    Some((_, recipe)) => *recipe = link,
                    None => scrap_lists.push((list, link)),
                }
            }
        }
        // Some things are in several lists. In the original, it depends on a hash table which one counts, so that other
        // lists of a mod can change it. For all things of the official plugins, it is the first one.
        let mut scrap_recipes = HashMap::new();
        for (list, recipe) in scrap_lists {
            for item in list.data.forms.iter().flatten() {
                scrap_recipes.entry(item.id).or_insert(recipe);
            }
        }
        // Of several parts with the same loose item, the last one counts.
        Self { forms, bench_forms, loose_parts: loose_parts.collect(), recipes, scrap_recipes }
    }

    /// The part that junk is, if it is a loose one.
    pub fn loose_part(&self, item: FormId) -> Option<Link<Part>> {
        self.loose_parts.get(&item).copied()
    }

    /// Whether junk is a loose part, as its record or a part says.
    pub(crate) fn is_loose_part(&self, item: FormId) -> bool {
        const IS_LOOSE_PART: u32 = 1 << 7;
        self.loose_parts.contains_key(&item)
            || self.forms.misc_items.get(item).is_some_and(|item| item.flags & IS_LOOSE_PART != 0)
    }

    /// The first recipe that makes something.
    pub fn recipe_for(&self, product: FormId) -> Option<&'a Form<Recipe>> {
        self.forms.get(*self.recipes.get(&product)?)
    }

    /// The recipe that says what something gives that is taken apart.
    pub fn scrap_recipe_for(&self, object: FormId) -> Option<&'a Form<Recipe>> {
        self.forms.get(*self.scrap_recipes.get(&object)?)
    }

    fn junk(&self, object: FormId) -> Option<&'a MiscItem> {
        self.forms.misc_items.get(object).map(|item| &item.data)
    }

    /// How much of a component is in one thing of a kind. Only junk can be taken apart.
    pub fn content(&self, object: FormId, component: FormId) -> u32 {
        let components = self.junk(object).map_or(&[][..], |junk| &junk.components);
        components.iter().find(|(other, _)| other.id == component).map_or(0, |(_, count)| *count)
    }

    /// What one gets if something is given back: for a component its scrap, and otherwise the thing itself.
    fn scrap_of(&self, object: FormId) -> FormId {
        let component = self.forms.components.get(object);
        let scrap = component.and_then(|component| component.data.scrap);
        scrap.filter(|scrap| self.forms.misc_items.get(scrap.id).is_some()).map_or(object, |scrap| scrap.id)
    }
}

/// A float without what is behind the point. What does not fit becomes the lowest number, as on x86.
fn to_whole(number: f32) -> i32 {
    const LIMIT: f32 = 2_147_483_648.0;
    if (-LIMIT..LIMIT).contains(&number) { number as i32 } else { i32::MIN }
}

/// The name that players see of something that can be carried, of a component or of a list. It is empty if it has none.
pub fn title_of(id: FormId, forms: &Forms) -> &str {
    let title = match Carried::find(forms, id) {
        Some(Carried::Ammo(form)) => &form.data.item.title,
        Some(Carried::Armor(form)) => &form.data.equipment.title,
        Some(Carried::Book(form)) => &form.data.item.title,
        Some(Carried::Holotape(form)) => &form.data.title,
        Some(Carried::Ingestible(form)) => &form.data.magic.title,
        Some(Carried::Ingredient(form)) => &form.data.magic.title,
        Some(Carried::Key(form)) => &form.data.0.item.title,
        Some(Carried::Light(form)) => &form.data.title,
        Some(Carried::Misc(form)) => &form.data.item.title,
        Some(Carried::Weapon(form)) => &form.data.equipment.title,
        None => match (forms.components.get(id), forms.lists.get(id)) {
            (Some(component), _) => &component.data.title,
            (_, Some(list)) => &list.data.title,
            (None, None) => return "",
        },
    };
    title.as_deref().unwrap_or_default()
}

/// What a recipe is worth, on which the experience for using it depends: its ingredients together.
///
/// `magic_cost` says what the magic of food, drugs and ingredients costs. As in the original, something without a
/// price, such as a leveled list, lowers the sum by 1 each.
pub fn worth(recipe: &Form<Recipe>, magic_cost: &dyn Fn(FormId) -> f32, forms: &Forms) -> i32 {
    const NO_PRICE: i32 = -1;
    let price = |id: FormId| match forms.components.get(id) {
        Some(component) => component.data.value,
        None => Carried::find(forms, id).map_or(NO_PRICE, |object| object.price(None, magic_cost, forms)),
    };
    let ingredients = recipe.data.ingredients.iter();
    ingredients
        .fold(0, |sum, (ingredient, count)| sum.wrapping_add(price(ingredient.id).wrapping_mul(count.cast_signed())))
}

/// What a recipe takes. Leveled lists give something for the rank of the part that is made, as if it were a level.
pub(crate) fn ingredients(
    recipe: &Recipe,
    rank: u8,
    chance: &mut dyn Chance,
    catalog: &Catalog<'_>,
) -> Vec<(Link<Any>, u32)> {
    let mut all: Vec<(Link<Any>, u32)> = Vec::new();
    let mut add = |ingredient: Link<Any>, count| match all.iter_mut().find(|(other, _)| *other == ingredient) {
        Some((_, sum)) => *sum = sum.wrapping_add(count),
        None => all.push((ingredient, count)),
    };
    for &(ingredient, count) in &recipe.ingredients {
        if catalog.forms.leveled_items.get(ingredient.id).is_some() {
            for taken in chance.draw(ingredient.id, rank.into(), count as u16) {
                add(Link::new(taken.form), taken.count.cast_unsigned());
            }
        } else {
            add(ingredient, count);
        }
    }
    all
}
