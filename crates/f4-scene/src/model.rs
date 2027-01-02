//! What placed things look like.

use f4_forms::{
    Forms, Link,
    form::FormId,
    material::MaterialSwap,
    model::{Model, SwappedModel},
    placed::PlacedObject,
};

/// The model of a thing with the materials that it has there.
#[derive(Clone, Copy, Debug)]
pub struct Appearance<'a> {
    /// The file, in the folder `Meshes`.
    pub path: &'a str,
    /// The other materials.
    swap: Option<&'a MaterialSwap>,
    /// The place in the texture with the colors of a palette.
    color: Option<f32>,
}

impl<'a> Appearance<'a> {
    /// What a thing looks like, if one can see it at all.
    pub fn of(thing: &PlacedObject, forms: &'a Forms) -> Option<Self> {
        let (model, base_swap, color) = model(thing.base?.id, forms)?;
        let path = model.path.as_deref().filter(|path| !path.is_empty())?;
        // Its own materials are used instead of those that all things of its kind have.
        let swap = thing.material_swap.or(base_swap).and_then(|swap| forms.get(swap));
        Some(Self { path, swap: swap.map(|swap| &swap.data), color })
    }

    /// What a model looks like by itself, such as a part of a body. Nothing if it has no file.
    pub fn of_model(look: &'a SwappedModel, forms: &'a Forms) -> Option<Self> {
        let path = look.model.path.as_deref().filter(|path| !path.is_empty())?;
        let swap = look.swap.and_then(|swap| forms.get(swap));
        Some(Self { path, swap: swap.map(|swap| &swap.data), color: look.color })
    }

    /// What takes the place of a material, or nothing if it stays. Neither name has the folder `Materials`.
    pub fn material(&self, material: &str) -> Option<String> {
        self.swap?.material(material).filter(|new| !new.is_empty())
    }

    /// The place in the texture with the colors of a palette, if that of the material does not count.
    pub fn color(&self, material: &str) -> Option<f32> {
        self.swap.and_then(|swap| swap.color(material)).or(self.color)
    }
}

pub(crate) type Found<'a> = (&'a Model, Option<Link<MaterialSwap>>, Option<f32>);

/// The model of a form, unless only editors show it.
pub(crate) fn model(id: FormId, forms: &Forms) -> Option<Found<'_>> {
    /// Flag of the records of such forms.
    const IS_MARKER: u32 = 0x80_0000;
    const MARKER: &str = "EditorMarker.NIF";
    /// Looks into one table after the other.
    macro_rules! first {
        ($($table:ident: $($field:ident).+),* $(,)?) => {
            None$(.or_else(|| forms.$table.get(id).map(|form| (form.flags, &form.data.$($field).+))))*
        };
    }
    if let Some(SwappedModel { model, swap, color }) = forms.lights.get(id).map(|form| &form.data.model) {
        return Some((model, *swap, *color));
    }
    let found: Option<(u32, &SwappedModel)> = first!(
        statics: model,
        static_collections: model,
        movable_statics: model,
        doors: model,
        containers: model,
        activators: model,
        talking_activators: activator.model,
        furniture: activator.model,
        terminals: furniture.activator.model,
        flora: activator.model,
        trees: model,
        misc_items: item.model,
        books: item.model,
        ammo: item.model,
        weapons: model,
        ingestibles: model,
    );
    let key = || forms.keys.get(id).map(|form| (form.flags, &form.data.0.item.model));
    let armor = || forms.armor.get(id).map(|form| (form.flags, &form.data.models[0]));
    let holotape = || forms.holotapes.get(id).map(|form| (form.flags, (&form.data.model, None, None)));
    let found = found.or_else(key).or_else(armor);
    let (flags, found) = found.map(|(flags, look)| (flags, (&look.model, look.swap, look.color))).or_else(holotape)?;
    let is_marker =
        flags & IS_MARKER != 0 || found.0.path.as_ref().is_some_and(|path| path.eq_ignore_ascii_case(MARKER));
    (!is_marker).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{forms, record};

    #[test]
    fn things_have_the_model_of_their_kind() {
        const MARKER: u32 = 0x80_0000;
        let [first, second] = [0x900_u32, 0x901].map(u32::to_le_bytes);
        let line = |line: f32| line.to_le_bytes();
        let forms = forms(&[
            record("MSWP", 0x900, 0, &[("BNAM", b"wall.bgsm\0"), ("SNAM", b"red.bgsm\0"), ("CNAM", &line(0.25))]),
            record("MSWP", 0x901, 0, &[("BNAM", b"wall.bgsm\0"), ("SNAM", b"blue.bgsm\0")]),
            record("STAT", 0x810, 0, &[("MODL", b"wall.nif\0"), ("MODC", &line(0.5)), ("MODS", &first)]),
            record("STAT", 0x811, MARKER, &[("MODL", b"marker.nif\0")]),
            record("STAT", 0x812, 0, &[("EDID", b"Nothing\0")]),
            record("FURN", 0x813, 0, &[("MODL", b"chair.nif\0"), ("MODS", &second)]),
            record("LIGH", 0x814, MARKER, &[("MODL", b"lamp.nif\0")]),
            record("ACTI", 0x815, 0, &[("MODL", b"editormarker.nif\0")]),
            record("KEYM", 0x816, 0, &[("MODL", b"key.nif\0")]),
            record("NOTE", 0x817, 0, &[("MODL", b"tape.nif\0")]),
        ]);
        let look = |id, swap: Option<u32>| {
            let mut thing = PlacedObject::default();
            thing.base = Some(Link::new(FormId(id)));
            thing.material_swap = swap.map(|swap| Link::new(FormId(swap)));
            let look = Appearance::of(&thing, &forms)?;
            Some((look.path, look.material("Wall.bgsm"), look.color("wall.bgsm"), look.color("other.bgsm")))
        };
        let [red, blue] = ["red.bgsm", "blue.bgsm"].map(|name| Some(name.to_owned()));
        assert_eq!(look(0x810, None), Some(("wall.nif", red, Some(0.25), Some(0.5))));
        assert_eq!(look(0x810, Some(0x901)), Some(("wall.nif", blue.clone(), Some(0.5), Some(0.5))));
        assert_eq!(look(0x811, None), None);
        assert_eq!(look(0x812, None), None);
        assert_eq!(look(0x813, None), Some(("chair.nif", blue, None, None)));
        assert_eq!(look(0x814, None), Some(("lamp.nif", None, None, None)));
        assert_eq!(look(0x815, None), None);
        assert_eq!(look(0x816, None), Some(("key.nif", None, None, None)));
        assert_eq!(look(0x817, None), Some(("tape.nif", None, None, None)));
        assert_eq!(look(0x999, None), None);
    }
}
