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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{forms, record};

    fn path(id: u32, sex: Sex, forms: &Forms) -> Option<String> {
        exhibit(FormId(id), sex, forms, |path| path == "bat_1.nif").map(|exhibit| exhibit.path.into_owned())
    }

    #[test]
    fn weapons_are_shown_as_their_owner_sees_them() {
        let forms = forms(&[
            record("WEAP", 0x800, 0, &[("MODL", b"gun.nif\0"), ("MOD4", b"near.nif\0")]),
            record("WEAP", 0x801, 0, &[("MODL", b"bat.nif\0")]),
            record("WEAP", 0x802, 0, &[("MODL", b"knife.nif\0")]),
            record("WEAP", 0x803, 0, &[]),
        ]);
        let shown = [0x800, 0x801, 0x802, 0x803].map(|id| path(id, Sex::Male, &forms));
        let expected = [Some("near.nif"), Some("bat_1.nif"), Some("knife.nif"), None];
        assert_eq!(shown, expected.map(|path| path.map(str::to_owned)));
    }

    #[test]
    fn armor_depends_on_who_wears_it() {
        let forms = forms(&[record("ARMO", 0x800, 0, &[("MOD2", b"his.nif\0"), ("MOD4", b"hers.nif\0")])]);
        assert_eq!(path(0x800, Sex::Male, &forms).as_deref(), Some("his.nif"));
        assert_eq!(path(0x800, Sex::Female, &forms).as_deref(), Some("hers.nif"));
    }

    #[test]
    fn magic_and_books_without_a_text_have_a_thing_for_menus() {
        let thing = 0x900_u32.to_le_bytes();
        let forms = forms(&[
            record("STAT", 0x900, 0, &[("MODL", b"thing.nif\0")]),
            record("SPEL", 0x801, 0, &[("MDOB", &thing)]),
            record("SPEL", 0x802, 0, &[]),
            record("MGEF", 0x803, 0, &[("MDOB", &thing)]),
            record("BOOK", 0x804, 0, &[("MODL", b"book.nif\0"), ("DESC", b"Words\0"), ("INAM", &thing)]),
            record("BOOK", 0x805, 0, &[("MODL", b"book.nif\0"), ("INAM", &thing)]),
        ]);
        let stands = [0x801, 0x802, 0x803, 0x804, 0x805, 0x999].map(|id| stand_in(FormId(id), &forms));
        let thing = Some(FormId(0x900));
        assert_eq!(stands, [thing, None, thing, Some(FormId(0x804)), thing, None]);
        assert_eq!(path(0x801, Sex::Male, &forms).as_deref(), Some("thing.nif"));
    }

    #[test]
    fn lamps_do_not_turn_and_forms_say_how_they_are_shown() {
        let numbers = [1.0_f32, 2.0, 3.0, 0.0, 0.0, 0.5, 1.0, -2.0, 2.0].map(f32::to_le_bytes);
        let preview = 0x900_u32.to_le_bytes();
        let forms = forms(&[
            record("TRNS", 0x900, 0, &[("DATA", numbers.as_flattened())]),
            record("LIGH", 0x801, 0, &[("MODL", b"lamp.nif\0")]),
            record("MISC", 0x802, 0, &[("PTRN", &preview), ("MODL", b"cup.nif\0")]),
        ]);
        let shown = |id| exhibit(FormId(id), Sex::Male, &forms, |_| false).unwrap();
        assert!(!shown(0x801).can_turn && shown(0x801).preview.is_none());
        let cup = shown(0x802);
        assert!(cup.can_turn && !cup.shows_count);
        assert_eq!(cup.preview.map(|preview| preview.zoom), Some([-2.0, 2.0]));
    }

    #[test]
    fn the_file_for_who_holds_it_ends_otherwise() {
        assert_eq!(first_person_path(r"Weapons\Bat.NIF").as_deref(), Some(r"Weapons\Bat_1.nif"));
        assert_eq!(first_person_path("bat"), None);
    }
}
