//! What effects look like: textures, art, impacts, hazards, explosions, debris and precipitation.

use std::{
    collections::BTreeMap,
    ffi::{CStr, c_void},
};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    Form, FormType,
    effect::{AddonNode, ArtKind, ArtObject, Debris, Precipitation, ReferenceEffect},
    explosion::{Explosion, Hazard},
    impact::{Impact, ImpactSet},
    material::{Decal, TextureSet},
    model::ModelFiles,
    physics::MaterialType,
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, compare,
    labels::{OTHERS, make_labels},
    linked, list, map_entries,
    models::{same_model, same_path, same_swapped_model},
    number_field, raw, read, shown,
    sounds::sound_level,
    text,
};

pub const SPECIAL: Special = Special { size_in_version, ..Special::NONE };

fn size_in_version(record: Tag, field: Tag, version: u16, _: usize) -> Option<usize> {
    let has = |since, size| if version >= since { size } else { 0 };
    match (&record.0, &field.0) {
        (b"EXPL", b"DATA") => Some(56 + has(70, 4) + has(91, 4) + has(97, 4) + has(112, 20)),
        _ => None,
    }
}

/// Compares a decal with the `DecalData` at this address.
fn same_decal(ours: &Decal, address: usize) {
    let Decal { width, height, depth, shininess, parallax_scale, parallax_passes, flags, color } = ours;
    let numbers = [width[0], width[1], height[0], height[1], *depth, *shininess, *parallax_scale];
    // SAFETY: the callers know that there is one.
    let (their_numbers, bytes, their_color) = unsafe {
        let theirs = GameForm { address };
        (theirs.get::<[u32; 7]>(0), theirs.get::<[u8; 2]>(0x1c), theirs.get::<[u8; 4]>(0x20))
    };
    assert_eq!((numbers.map(f32::to_bits), [*parallax_passes, *flags], *color), (their_numbers, bytes, their_color));
}

const MODEL: [&[u8; 4]; 2] = [b"MODL", b"MODT"];

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn looks_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    // The original also looks for the textures among those that it shows.
    extern "win64" fn has_no_textures(_: *const c_void, _: *mut c_void) -> bool {
        false
    }
    // SAFETY: the signature is that of the original.
    unsafe { game().replace(0x1_41c9_6fb0, has_no_textures as *const c_void) };
    let textures = [b"TX00", b"TX01", b"TX02", b"TX03", b"TX04", b"TX05", b"TX06", b"TX07", b"MNAM"];
    compare::<TextureSet>(&textures, &[], true, |ours, theirs| unsafe {
        let TextureSet { textures, material, decal, is_dull, is_face, has_model_normals } = &ours.data;
        let ours = [
            &textures.color,
            &textures.normal,
            &textures.glow,
            &textures.height,
            &textures.environment,
            &textures.wrinkles,
            &textures.inner,
            &textures.shine,
        ];
        for (place, ours) in ours.into_iter().enumerate() {
            same_path(ours, theirs, 0x88 + 0x10 * place);
        }
        same_path(material, theirs, 0x78);
        let flags = theirs.get::<u16>(0x108);
        assert_eq!([*is_dull, *is_face, *has_model_normals], [1, 2, 4].map(|flag| flags & flag != 0));
        let theirs = theirs.get::<usize>(0x100);
        assert_eq!(decal.is_some(), theirs != 0);
        decal.iter().for_each(|decal| same_decal(decal, theirs));
    });
    let model = [b"MODL", b"MODT", b"KSIZ", b"KWDA"];
    compare::<ArtObject>(&model, &[b"MODS", b"MODC", b"MODD"], true, |ours, theirs| unsafe {
        same_swapped_model(&ours.data.model, theirs, 0x88);
        // Without a field for it, the original has any number.
        if let Some(kind) = ours.data.kind {
            let kinds = [ArtKind::Casting, ArtKind::Hit, ArtKind::Enchantment];
            assert_eq!(kinds.get(theirs.get::<u32>(0xc8) as usize), Some(&kind));
        }
    });
    compare::<AddonNode>(&MODEL, &[b"MODS", b"MODC"], true, |ours, theirs| unsafe {
        let AddonNode { model, index, sound, light, particle_limit, flags } = &ours.data;
        same_swapped_model(model, theirs, 0x68);
        assert_eq!([raw(*sound), raw(*light)], theirs.get::<[u64; 2]>(0xb0));
        assert_eq!((*index, *particle_limit, *flags), (theirs.get(0xa8), theirs.get(0xc0), theirs.get(0xc2)));
    });
    // Where fields are too short for some of these, the original has whatever was in memory.
    compare::<ReferenceEffect>(&[], &[], false, |ours, theirs| unsafe {
        let ReferenceEffect { art, shader, faces_target, is_on_camera, turns_with_object } = ours.data;
        assert_eq!([raw(art), raw(shader)], theirs.get::<[u64; 2]>(0x20));
        let flags = theirs.get::<u32>(0x30);
        assert_eq!([faces_target, is_on_camera, turns_with_object], [1, 2, 4].map(|flag| flags & flag != 0));
    });
    // For a link that is too short, the original takes the one before it.
    compare::<Impact>(&MODEL, &[b"NAM3"], false, |ours, theirs| unsafe {
        let data = &ours.data;
        same_model(&data.model, theirs, 0x20);
        let direction = theirs.get::<u32>(0x54);
        assert_eq!(data.direction as u32, if direction < 3 { direction } else { 0 });
        let numbers = [data.duration, data.angle, data.radius].map(f32::to_bits);
        assert_eq!(numbers, [0x50, 0x58, 0x5c].map(|at| theirs.get::<u32>(at)));
        assert_eq!(data.sound_level as u32, sound_level(theirs.get(0x60)));
        assert_eq!((data.uses_decal_of_textures, data.result), (theirs.get::<u8>(0x64) & 1 != 0, theirs.get(0x65)));
        let [first, second] = data.sounds;
        let links = [raw(data.textures), raw(data.other_textures), raw(first), raw(second)];
        assert_eq!(links, theirs.get::<[u64; 4]>(0x68));
        assert_eq!([raw(data.explosion), raw(data.hazard)], theirs.get::<[u64; 2]>(0x88));
        same_decal(&data.decal, theirs.address + 0x98);
        assert_eq!(data.step_distance.to_bits(), theirs.get::<u32>(0xbc));
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn effects_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    let same_hazard = |ours: &Form<Hazard>, theirs: &GameForm| unsafe {
        let data = &ours.data;
        assert_eq!(shown(&data.title), text(theirs, 0x70));
        same_model(&data.model, theirs, 0x78);
        assert_eq!(raw(data.image_modifier), theirs.get::<u64>(0xb8));
        let numbers = [data.radius, data.lifetime, data.image_radius, data.interval].map(f32::to_bits);
        let [radius, lifetime, image_radius, interval] = numbers;
        let numbers = [data.limit, radius, lifetime, image_radius, interval, data.flags];
        assert_eq!(numbers, theirs.get::<[u32; 6]>(0xc0));
        let links = [raw(data.spell), raw(data.light), raw(data.impacts), raw(data.sound)];
        assert_eq!(links, theirs.get::<[u64; 4]>(0xd8));
        let numbers = [data.full_radius, data.taper_weight, data.taper_curve].map(f32::to_bits);
        assert_eq!(numbers, theirs.get::<[u32; 3]>(0xf8));
    };
    let empty = game().load_form(Hazard::TAG, 131, &[]);
    same_hazard(&read(131, &[], None), &empty);
    compare(&[b"FULL", b"MODL", b"MODT"], &[b"MNAM"], false, same_hazard);
    compare::<Explosion>(&[b"FULL", b"MODL", b"MODT"], &[b"EITM", b"EAMT", b"MNAM"], false, |ours, theirs| unsafe {
        let data = &ours.data;
        assert_eq!(shown(&data.title), text(theirs, 0x70));
        same_model(&data.model, theirs, 0x78);
        assert_eq!((raw(data.enchantment), data.charge), (theirs.get(0xb0), theirs.get(0xba)));
        assert_eq!(raw(data.image_modifier), theirs.get::<u64>(0xd0));
        let [first, second] = data.sounds;
        let links =
            [raw(data.light), raw(first), raw(second), raw(data.impacts), raw(data.placed), raw(data.projectile)];
        assert_eq!(links, theirs.get::<[u64; 6]>(0xd8));
        assert_eq!(data.throw.direction.map(f32::to_bits), theirs.get::<[u32; 3]>(0x108));
        assert_eq!((data.throw.spread.to_bits(), data.throw.count), (theirs.get(0x114), theirs.get(0x118)));
        let radius = [data.inner_radius, data.outer_radius, data.image_radius];
        let numbers = [data.force, data.damage, radius[0], radius[1], radius[2], data.vertical_offset];
        assert_eq!(numbers.map(f32::to_bits), theirs.get::<[u32; 6]>(0x11c));
        assert_eq!([data.flags, data.sound_level as u32], [theirs.get(0x134), sound_level(theirs.get(0x138))]);
        assert_eq!((data.fade_delay.to_bits(), data.stagger), (theirs.get(0x13c), theirs.get(0x140)));
    });
    compare::<Debris>(&[b"DATA", b"MODT"], &[], true, |ours, theirs| unsafe {
        let theirs = list(theirs, 0x28);
        assert_eq!(ours.data.pieces.len(), theirs.len());
        for (ours, theirs) in ours.data.pieces.iter().zip(&theirs) {
            assert_eq!(ours.model, CStr::from_ptr(theirs.get(0x48)).to_str().unwrap());
            let ModelFiles { textures, colors, addons, materials } = &ours.files;
            for (ours, offset) in [(textures, 0), (materials, 0x18)] {
                let ours: Vec<_> = ours.iter().map(|hash| [hash.file, hash.extension, hash.folder]).collect();
                assert_eq!(ours, theirs.array::<[u32; 3]>(offset));
            }
            assert_eq!((addons, *colors as u8), (&theirs.array::<u32>(0x30), theirs.get(0x50)));
            assert_eq!((ours.percentage, ours.has_collision), (theirs.get(0x51), theirs.get::<u8>(0x52) & 1 != 0));
        }
    });
    compare::<Precipitation>(&[b"MNAM"], &[], false, |ours, theirs| unsafe {
        let data = &ours.data;
        same_path(&data.material, theirs, 0x48);
        let theirs: Vec<_> = theirs.array::<[u32; 2]>(0x20).iter().map(|number| number[0]).collect();
        let [[width, height], [near, far]] = [data.size, data.middle];
        let numbers = [data.fall_speed, data.turn_speed, width, height, near, far, data.start_turn];
        assert_eq!(numbers.map(f32::to_bits), theirs[..7]);
        assert_eq!((data.pictures, data.is_snow), ([theirs[7], theirs[8]], theirs[9] == 1));
        assert_eq!([data.box_size, data.density.to_bits()], theirs[10..]);
    });
}

/// Compares what happens on surfaces.
fn same_impacts(ours: &Form<ImpactSet>, theirs: &GameForm, number: impl Fn(usize) -> u32) {
    /// The map of a set from materials to impacts.
    const IMPACTS: usize = 0x28;

    let ours: BTreeMap<_, _> =
        ours.data.impacts.iter().map(|(material, impact)| (material.id.0, impact.id.0)).collect();
    // SAFETY: the place and the types are those of `BGSImpactDataSet`, whose entries have two pointers.
    let theirs =
        unsafe { map_entries(theirs.address + IMPACTS, 0x10).into_iter().map(|entry| entry.get::<[usize; 2]>(0)) };
    assert_eq!(ours, theirs.map(|[material, impact]| (number(material), number(impact))).collect());
}

#[test]
#[ignore = "needs the game's executable and files"]
fn sets_of_impacts_mean_the_same() {
    linked::compare::<ImpactSet>(|ours, theirs| same_impacts(ours, theirs, |number| number as u32));

    // Made-up ones, which the game also reads again.
    const COUNT: u32 = 6;
    make_labels();
    for number in 1..=COUNT {
        let tag = if number % 2 == 0 { Impact::TAG } else { MaterialType::TAG };
        let form = game().create_form(tag).unwrap();
        OTHERS.with_borrow_mut(|others| others.insert(number, form));
    }
    // SAFETY: all forms have their number there.
    let number = |address| unsafe { GameForm { address }.get(0x14) };
    let mut random = Random::new(1);
    let old = game().load_form(ImpactSet::TAG, 131, &[]);
    let mut ours = read::<ImpactSet>(131, &[], None);
    for _ in 0..300 {
        let pairs = (0..random.below(6)).map(|_| {
            let [material, impact] = [random.below(COUNT / 2) * 2 + 1, random.below(COUNT / 2) * 2 + 2];
            number_field(b"PNAM", &[material, impact])
        });
        let data = pairs.collect::<Vec<_>>().concat();
        same_impacts(&read(131, &data, None), &game().load_form(ImpactSet::TAG, 131, &data), number);
        ours = read(131, &data, Some(&ours));
        game().load_form_again(&old, ImpactSet::TAG, 131, &data);
        same_impacts(&ours, &old, number);
    }
}
