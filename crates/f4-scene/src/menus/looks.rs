//! What a form looks like in a menu.

use std::borrow::Cow;

use f4_forms::{
    FormId, FormType, Forms, Link,
    equipment::{Ammo, Weapon, extra::Sex},
    item::Book,
    light::Light,
    magic::{MagicEffect, Spell},
    material::MaterialSwap,
    model::SwappedModel,
    transform::Transform,
};

use crate::model::model;

/// A thing as menus show it.
#[derive(Clone, Debug, PartialEq)]
pub struct Exhibit<'a> {
    /// Its model, in the folder `Meshes`.
    pub path: Cow<'a, str>,
    /// The materials that it has in the place of others.
    pub swap: Option<Link<MaterialSwap>>,
    /// The place in the texture with the colors of a palette, if that of the material does not count.
    pub color: Option<f32>,
    /// How its form wants to be shown.
    pub preview: Option<&'a Transform>,
    /// Whether the player can turn it.
    pub can_turn: bool,
    /// Whether its model shows how many of them there are.
    pub shows_count: bool,
}

/// What a menu shows for a form, or nothing if it has no model.
///
/// Weapons are shown as the person sees them who holds them. `exists` says whether there is such a file in the folder
/// `Meshes`. `sex` is that of the player, as armor can have two models.
pub fn exhibit<'a>(id: FormId, sex: Sex, forms: &'a Forms, exists: impl Fn(&str) -> bool) -> Option<Exhibit<'a>> {
    let id = stand_in(id, forms)?;
    let (path, swap, color) = match (forms.weapons.get(id), forms.armor.get(id)) {
        (Some(weapon), _) => weapon_look(&weapon.data, exists)?,
        (_, Some(armor)) => parts(&armor.data.models[sex as usize])?,
        _ => {
            let (model, swap, color) = model(id, forms)?;
            (Cow::Borrowed(named(model.path.as_deref())?), swap, color)
        }
    };
    let shows_count = forms.ammo.get(id).is_some_and(|ammo| ammo.data.flags & Ammo::SHOWS_COUNT != 0);
    let preview = preview(id, forms).and_then(|link| forms.get(link)).map(|form| &form.data);
    let can_turn = forms.type_of(id) != Some(Light::TAG);
    Some(Exhibit { path, swap, color, preview, can_turn, shows_count })
}

/// What is shown for a form. Magic has a thing for this, and so has a book without a text, or it is not shown.
pub fn stand_in(id: FormId, forms: &Forms) -> Option<FormId> {
    match forms.type_of(id)? {
        Spell::TAG => Some(forms.spells.get(id)?.data.menu_object?.id),
        MagicEffect::TAG => Some(forms.magic_effects.get(id)?.data.menu_object?.id),
        Book::TAG => {
            let book = &forms.books.get(id)?.data;
            let has_text = book.text.as_ref().is_some_and(|text| !text.is_empty());
            if has_text { Some(id) } else { Some(book.menu_model?.id) }
        }
        _ => Some(id),
    }
}

type Look<'a> = (Cow<'a, str>, Option<Link<MaterialSwap>>, Option<f32>);

/// The model through the eyes of who holds the weapon. Without one, there can be a file that is called like the other
/// model with `_1` behind it.
fn weapon_look(weapon: &Weapon, exists: impl Fn(&str) -> bool) -> Option<Look<'_>> {
    if let Some((path, swap, _)) = weapon.first_person_model.as_deref().and_then(parts) {
        return Some((path, swap, None));
    }
    // The original forgets the color of the model here.
    let (path, swap, _) = parts(&weapon.model)?;
    let near = first_person_path(&path).filter(|near| exists(near));
    Some((near.map_or(path, Cow::Owned), swap, None))
}

/// The file that a model has for who holds it, if it has one.
pub fn first_person_path(path: &str) -> Option<String> {
    const END: &str = ".nif";
    let end = path.to_ascii_lowercase().find(END)?;
    Some(format!("{}_1.nif", &path[..end]))
}

fn parts(look: &SwappedModel) -> Option<Look<'_>> {
    Some((Cow::Borrowed(named(look.model.path.as_deref())?), look.swap, look.color))
}

fn named(path: Option<&str>) -> Option<&str> {
    path.filter(|path| !path.is_empty())
}

/// How a form wants to be shown.
fn preview(id: FormId, forms: &Forms) -> Option<Link<Transform>> {
    macro_rules! first {
        ($($table:ident),* $(,)?) => {
            None$(.or_else(|| forms.$table.get(id).map(|form| form.preview)))*
        };
    }
    first!(
        weapons,
        armor,
        misc_items,
        ammo,
        ingestibles,
        books,
        keys,
        holotapes,
        lights,
        statics,
        static_collections,
        movable_statics,
        doors,
        containers,
        activators,
        talking_activators,
        furniture,
        terminals,
        flora,
        trees,
    )
    .flatten()
}
