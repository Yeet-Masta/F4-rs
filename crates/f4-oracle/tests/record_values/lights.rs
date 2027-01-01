//! Light: templates, rays, flares and lamps.

use std::ffi::{CStr, c_char};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    Form, FormType,
    light::{AmbientLight, GodRays, LensFlare, Light, LightingTemplate, RoomLight},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special,
    actor_values::same_properties,
    compare, compare_one, field,
    labels::{make_labels, same_keywords},
    models::{same_destructible, same_path, same_swapped_model},
    raw, read, shown,
};

pub const SPECIAL: Special = Special { least, ..Special::NONE };

fn least(tag: Tag) -> Vec<u8> {
    match &tag.0 {
        // It refuses to read a lens without a number of pictures.
        b"LENS" => field(Tag(*b"LFSP"), &[0; 4]),
        _ => Vec::new(),
    }
}

/// Compares with the `BGSDirectionalAmbientLightingColors` there.
fn same_ambient(ours: &AmbientLight, theirs: &GameForm, offset: usize) {
    // SAFETY: the places and types are those of the original's class.
    unsafe {
        assert_eq!(ours.colors, theirs.get::<[[[u8; 4]; 2]; 3]>(offset));
        assert_eq!((ours.shine, ours.fresnel.to_bits()), (theirs.get(offset + 0x18), theirs.get(offset + 0x1c)));
    }
}

/// Compares with the `INTERIOR_DATA` there.
pub fn same_room_light(light: &RoomLight, theirs: &GameForm, offset: usize) {
    let theirs = GameForm { address: theirs.address + offset };
    let fog = &light.fog;
    let real = |values: [f32; 2]| values.map(f32::to_bits);
    // SAFETY: the places and types are those of the original's class.
    unsafe {
        assert_eq!([light.ambient_color, light.directional_color, fog.colors[0]], theirs.get::<[[u8; 4]; 3]>(0));
        assert_eq!(real(fog.distance), theirs.get::<[u32; 2]>(0xc));
        assert_eq!([light.direction, light.height], theirs.get::<[i32; 2]>(0x14));
        let numbers = [light.directional_fade, light.clip_distance, fog.power].map(f32::to_bits);
        assert_eq!(numbers, theirs.get::<[u32; 3]>(0x1c));
        same_ambient(&light.ambient, &theirs, 0x28);
        assert_eq!((fog.colors[1], fog.limit.to_bits()), (theirs.get(0x48), theirs.get(0x4c)));
        assert_eq!((real(light.light_fade), light.inherited), (theirs.get(0x50), theirs.get(0x58)));
        assert_eq!((real(fog.border), fog.high_colors), (theirs.get(0x5c), theirs.get(0x64)));
        assert_eq!((fog.high_density.to_bits(), real(fog.color_scales)), (theirs.get(0x6c), theirs.get(0x70)));
        assert_eq!((real(fog.high_color_scales), real(fog.far_border)), (theirs.get(0x78), theirs.get(0x80)));
        assert_eq!(light.offset, theirs.get::<u32>(0x88));
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn light_means_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    compare::<LightingTemplate>(&[], &[b"WGDR"], true, |ours, theirs| unsafe {
        let LightingTemplate { light, ambient, god_rays } = &ours.data;
        same_room_light(light, theirs, 0x20);
        assert_eq!(raw(*god_rays), theirs.get::<u64>(0xb0));
        same_ambient(ambient, theirs, 0xb8);
    });
    let same_rays = |ours: &Form<GodRays>, theirs: &GameForm| unsafe {
        let data = &ours.data;
        let colors = [data.air, data.back, data.forward].map(|color| color.map(f32::to_bits));
        assert_eq!((colors, data.intensity.to_bits()), (theirs.get(0x20), theirs.get(0x44)));
        assert_eq!(data.scatter.map(f32::to_bits), theirs.get::<[u32; 3]>(0x48));
        assert_eq!([data.back_phase, data.forward_phase].map(f32::to_bits), theirs.get::<[u32; 2]>(0x54));
    };
    compare(&[], &[], false, same_rays);
    // Old records end earlier.
    for size in [0, 44, 56, 60] {
        let data = field(Tag(*b"DATA"), &(1..=size).collect::<Vec<u8>>());
        let theirs = game().load_form(GodRays::TAG, 131, if size == 0 { &[] } else { &data });
        same_rays(&read(131, if size == 0 { &[] } else { &data }, None), &theirs);
    }
    let same_lens = |ours: &Form<LensFlare>, theirs: &GameForm| unsafe {
        let data = &ours.data;
        assert_eq!([data.fade_distance, data.color_influence].map(f32::to_bits), theirs.get::<[u32; 2]>(0x20));
        let sprites = theirs.array::<usize>(0x28);
        assert_eq!(data.sprites.len(), sprites.len());
        for (ours, &address) in data.sprites.iter().zip(&sprites) {
            let theirs = GameForm { address };
            same_path(&ours.texture, &theirs, 0x58);
            assert_eq!(ours.tint.map(f32::to_bits), theirs.get::<[u32; 3]>(0x10));
            let [width, height] = ours.size;
            let numbers = [width, height, ours.position, ours.angular_fade, ours.opacity].map(f32::to_bits);
            assert_eq!((numbers, ours.flags), (theirs.get(0x1c), theirs.get(0x30)));
        }
    };
    compare(&[b"FNAM", b"LFSP"], &[], false, same_lens);
    // No field of a picture must be there.
    let parts = [field(Tag(*b"DNAM"), b"Name\0"), field(Tag(*b"FNAM"), b"a.dds\0"), field(Tag(*b"LFSD"), &[1; 36])];
    let start = [field(Tag(*b"DNAM"), &[7; 4]), field(Tag(*b"LFSP"), &[3, 0, 0, 0])].concat();
    for order in [[0, 1, 2, 0, 1, 2, 0], [1, 2, 1, 2, 1, 2, 9], [0, 2, 0, 1, 1, 2, 9], [2, 2, 0, 9, 9, 9, 9]] {
        let parts: Vec<_> = order.iter().filter_map(|&part: &usize| parts.get(part)).flatten().copied().collect();
        let data = [&start[..], &parts].concat();
        let theirs = game().load_form(LensFlare::TAG, 131, &data);
        same_lens(&read(131, &data, None), &theirs);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn lights_mean_the_same() {
    const NAME: usize = 0x1_4015_99b0;

    make_labels();
    // SAFETY, for all of these: the places and types are those of the original's classes.
    let same_light = |ours: &Form<Light>, theirs: &GameForm| unsafe {
        let ours = &ours.data;
        // Few lights have a name, so the game has a list of them.
        let name = game().function::<unsafe extern "win64" fn(usize) -> *const c_char>(NAME)(theirs.address);
        assert_eq!(shown(&ours.title), f4_formats::reader::text(CStr::from_ptr(name).to_bytes()));
        same_swapped_model(&ours.model, theirs, 0x68);
        same_destructible(&ours.destructible, theirs, 0xf0);
        same_properties(&ours.properties, theirs, 0x118);
        same_keywords(&ours.keywords, theirs, 0x128);
        assert_eq!((ours.weight.to_bits(), ours.value), (theirs.get(0xd8), theirs.get(0xe8)));
        let color = u32::from_le_bytes(ours.color);
        assert_eq!((ours.time, [ours.radius, color, ours.flags]), (theirs.get(0x148), theirs.get(0x14c)));
        let beam = [ours.falloff_exponent, ours.field_of_view, ours.near_distance];
        let flicker = [ours.flicker_rate, ours.flicker_strength, ours.flicker_movement];
        assert_eq!((beam.map(f32::to_bits), flicker.map(f32::to_bits)), (theirs.get(0x158), theirs.get(0x164)));
        let attenuation = [ours.attenuation_constant, ours.attenuation_scalar, ours.attenuation_exponent];
        let last = [ours.god_rays_near, ours.fade].map(f32::to_bits);
        assert_eq!((attenuation.map(f32::to_bits), last), (theirs.get(0x170), theirs.get(0x17c)));
        assert_eq!(raw(ours.sound), theirs.get::<u64>(0x188));
        same_path(&ours.gobo, theirs, 0x198);
        assert_eq!([raw(ours.lens_flare), raw(ours.god_rays)], theirs.get::<[u64; 2]>(0x1b0));
    };
    let texts = [b"FULL", b"MODL", b"MODT", b"NAM0", b"KSIZ", b"DMDL", b"DMDT", b"DSTA"];
    compare::<Light>(&texts, &[b"MODS", b"MODC", b"MODD", b"SNAM"], false, same_light);
    let mut random = Random::new(1);
    let borders = [0.0, -0.0, -1.0, 1.0, 0.5, -0.5, 1.5, 2.0, f32::NAN, f32::INFINITY, 90.0];
    for _ in 0..3000 {
        let mut data = Vec::new();
        for _ in 0..=random.below(2) {
            let mut numbers: Vec<u8> = (0..16).flat_map(|_| borders[random.below(11) as usize].to_le_bytes()).collect();
            // Older versions have less.
            numbers.truncate([48, 56, 60, 64][random.below(4) as usize]);
            data.extend(field(Tag(*b"DATA"), &numbers));
        }
        compare_one(131, &data, same_light);
    }
}
