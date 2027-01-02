//! Models, and how things with them break.

use f4_forms::{
    destructible::Destructible,
    model::{Model, ModelFiles, SwappedModel},
};
use f4_oracle::records::GameForm;

use crate::{Special, raw, shown, text};

pub const SPECIAL: Special = Special::NONE;

/// Compares a path with the `BSFixedString` at this offset. If the game had the same text before in other case, it
/// uses that.
pub fn same_path(ours: &Option<String>, theirs: &GameForm, offset: usize) {
    let theirs = text(theirs, offset);
    assert!(shown(ours).eq_ignore_ascii_case(&theirs), "{ours:?} {theirs}");
}

/// Compares a model with the `TESModel` at this offset.
pub fn same_model(ours: &Model, theirs: &GameForm, offset: usize) {
    same_path(&ours.path, theirs, offset + 8);
    // SAFETY: the places and types are those of `TESModel`.
    unsafe {
        assert_eq!(ours.flags, theirs.get::<u8>(offset + 0x2c));
        let ModelFiles { textures, colors, addons, materials } = &ours.files;
        let counts = [textures.len() as u32, *colors, addons.len() as u32, materials.len() as u32];
        assert_eq!(counts.map(|count| count as u8), theirs.get::<[u8; 4]>(offset + 0x28));
        let [their_textures, their_materials, their_addons] = theirs.get::<[usize; 3]>(offset + 0x10);
        for (ours, theirs) in [(textures, their_textures), (materials, their_materials)] {
            for (place, ours) in ours.iter().enumerate() {
                let theirs = GameForm { address: theirs }.get::<[u32; 3]>(place * 12);
                assert_eq!([ours.file, ours.extension, ours.folder], theirs);
            }
        }
        for (place, ours) in addons.iter().enumerate() {
            assert_eq!(*ours, GameForm { address: their_addons }.get::<u32>(place * 4));
        }
    }
}

/// Compares a model with the `BGSModelMaterialSwap` at this offset.
pub fn same_swapped_model(ours: &SwappedModel, theirs: &GameForm, offset: usize) {
    same_model(&ours.model, theirs, offset);
    let theirs_address = theirs.address;
    // SAFETY: the places and types are those of `BGSModelMaterialSwap`.
    let theirs = unsafe { (theirs.get(offset + 0x30), theirs.get(offset + 0x38)) };
    assert_eq!((raw(ours.swap), ours.color.unwrap_or(f32::MAX).to_bits()), theirs);
    // Here it is still a number, but the original takes it for an address when it clears the form.
    // SAFETY: nothing else uses the form now.
    unsafe { ((theirs_address + offset + 0x30) as *mut usize).write(0) };
}

/// How something breaks. `offset` is that of the part of the form.
pub fn same_destructible(ours: &Option<Destructible>, theirs: &GameForm, offset: usize) {
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let theirs = GameForm { address: theirs.get(offset + 8) };
        assert_eq!(ours.is_none(), theirs.address == 0);
        let Some(ours) = ours else { return };
        assert_eq!((ours.health, ours.stages.len() as u8, ours.flags), (theirs.get(0), theirs.get(4), theirs.get(5)));
        let pairs = GameForm { address: theirs.get(0x10) };
        let pairs = if pairs.address == 0 { Vec::new() } else { pairs.array::<[u64; 2]>(0) };
        let resistances: Vec<_> =
            ours.resistances.iter().map(|&(link, number)| (u64::from(link.id.0), number)).collect();
        assert_eq!(resistances, pairs.iter().map(|&[link, number]| (link, number as u32)).collect::<Vec<_>>());
        for (place, ours) in ours.stages.iter().enumerate() {
            let theirs = GameForm { address: GameForm { address: theirs.get(8) }.get(place * 8) };
            assert_eq!([ours.model_stage, ours.health, ours.flags], theirs.get::<[u8; 3]>(0));
            assert_eq!((ours.self_damage, raw(ours.explosion)), (theirs.get(4), theirs.get(8)));
            assert_eq!((raw(ours.debris), ours.debris_count), (theirs.get(0x10), theirs.get(0x18)));
            assert_eq!(shown(&ours.sequence), text(&theirs, 0x28));
            let model = theirs.get::<usize>(0x20);
            assert_eq!(ours.model.is_none(), model == 0);
            if let Some(ours) = &ours.model {
                same_swapped_model(ours, &GameForm { address: model }, 0);
            }
        }
    }
}
