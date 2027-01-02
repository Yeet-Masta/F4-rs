//! Cameras, and what changes the whole picture.

use std::ffi::c_void;

use f4_formats::plugin::Tag;
use f4_forms::{
    Form, FormType,
    camera::{CameraPath, CameraShot},
    image::{Focus, ImageLight, ImageModifier, ImageSpace, Keys},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, compare,
    conditions::{conditions, same_conditions},
    field, list,
    models::{same_model, same_path},
    raw, read,
};

pub const SPECIAL: Special = Special::NONE;

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn cameras_and_images_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    compare::<CameraShot>(&[b"MODL", b"MODT", b"CTDA", b"CIS1", b"CIS2"], &[], true, |ours, theirs| unsafe {
        let data = &ours.data;
        same_model(&data.model, theirs, 0x20);
        same_conditions(&data.conditions, &conditions(theirs, 0xa0));
        assert_eq!(raw(data.image_modifier), theirs.get::<u64>(0x58));
        assert_eq!([data.action, data.location, data.target, data.flags], theirs.get::<[u32; 4]>(0x60));
        assert_eq!(data.time_factors.map(f32::to_bits), theirs.get::<[u32; 3]>(0x70));
        assert_eq!(data.time.map(f32::to_bits), theirs.get::<[u32; 2]>(0x7c));
        let numbers = [data.target_between, data.near_distance, data.location_spring, data.target_spring];
        assert_eq!(numbers.map(f32::to_bits), theirs.get::<[u32; 4]>(0x84));
        assert_eq!(data.rotation.map(f32::to_bits), theirs.get::<[u32; 3]>(0x94));
    });

    // The original also keeps a list of all paths, which is not there without the running game.
    extern "win64" fn is_in_no_list(_: *const c_void, _: *const c_void) -> i32 {
        -1
    }
    extern "win64" fn add_to_list(_: *mut c_void, _: *mut c_void) {}
    // SAFETY: the signatures are those of the original.
    unsafe {
        game().replace(0x1_401e_21a0, is_in_no_list as *const c_void);
        game().replace(0x1_404a_1f20, add_to_list as *const c_void);
    }
    compare::<CameraPath>(&[b"CTDA", b"CIS1", b"CIS2"], &[], true, |ours, theirs| unsafe {
        let data = &ours.data;
        same_conditions(&data.conditions, &conditions(theirs, 0x20));
        let shots: Vec<_> = list(theirs, 0x28).iter().map(|shot| shot.address as u64).collect();
        assert_eq!(data.shots.iter().map(|&shot| raw(Some(shot))).collect::<Vec<_>>(), shots);
        // The game looks for these two when it puts the path into the list of all, and not with the rest.
        let places = [data.parent, data.previous].map(|path| path.map_or(0, |path| path.id.0 & 0xff_ffff));
        let theirs_are = theirs.get::<[u64; 2]>(0x48).map(|id| id as u32 & 0xff_ffff);
        assert_eq!((data.flags, places), (theirs.get(0x38), theirs_are));
    });

    // The original also loads the texture.
    extern "win64" fn load_no_texture(_: *mut c_void, _: *const c_void) -> u32 {
        0
    }
    // SAFETY: the signature is that of the original.
    unsafe { game().replace(0x1_427d_b200, load_no_texture as *const c_void) };
    let same_image = |ours: &Form<ImageSpace>, theirs: &GameForm| unsafe {
        let ImageSpace { light, saturation, brightness, contrast, tint, focus, colors } = &ours.data;
        let ImageLight { adapt_speed, toe, bloom_threshold, bloom_scale, .. } = light;
        let [most, least] = light.exposure;
        let numbers = [
            [*adapt_speed, *toe, *bloom_threshold],
            [*bloom_scale, most, least],
            [light.sunlight_scale, light.sky_scale, light.average],
            [*saturation, *brightness, *contrast],
        ];
        assert_eq!(numbers.map(|three| three.map(f32::to_bits)), theirs.get::<[[u32; 3]; 4]>(0x20));
        assert_eq!(tint.map(f32::to_bits), theirs.get::<[u32; 4]>(0x50));
        let Focus { strength, distance, range, mode, vignette_radius, vignette_strength } = *focus;
        // The original leaves the mode as the memory was if the record does not say it.
        let mode = if mode == 0.0 { theirs.get(0x6c) } else { mode };
        let numbers = [strength, distance, range, mode, vignette_radius, vignette_strength];
        assert_eq!(numbers.map(f32::to_bits), theirs.get::<[u32; 6]>(0x60));
        same_path(colors, theirs, 0x80);
    };
    let old: Vec<u8> = (0..56).collect();
    let old = field(Tag(*b"ENAM"), &old);
    for data in [&[][..], &old] {
        let theirs = game().load_form(ImageSpace::TAG, 20, data);
        same_image(&read(20, data, None), &theirs);
    }
    compare(&[b"TX00"], &[], false, same_image);
}

/// The keys that a form of the game has at `offset`, as numbers. Those of colors have five numbers and are one
/// number further in.
unsafe fn keys(theirs: &GameForm, offset: usize, is_color: bool) -> Vec<Vec<u32>> {
    // SAFETY: the caller has a form with keys there.
    unsafe {
        let [keys, size] = if is_color { [0x28, 5] } else { [0x20, 2] };
        let interpolator = GameForm { address: theirs.get(offset) };
        if interpolator.address == 0 {
            return Vec::new();
        }
        let data = GameForm { address: interpolator.get(keys) };
        let first = GameForm { address: data.get(0x18) };
        let key = |key| (0..size).map(|number| first.get((key * size + number) * 4)).collect();
        (0..data.get::<u32>(0x10) as usize).map(key).collect()
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn image_modifiers_mean_the_same() {
    let same = |ours: &Form<ImageModifier>, theirs: &GameForm| {
        let data = &ours.data;
        let bits = |ours: &Keys<f32>| ours.iter().map(|(time, value)| vec![time.to_bits(), value.to_bits()]).collect();
        // SAFETY, for all of these: the places and types are those of the original's classes.
        unsafe {
            assert_eq!((data.is_animated, data.duration.to_bits()), (theirs.get::<u8>(0x20) != 0, theirs.get(0x24)));
            for value in 0..ImageModifier::VALUES {
                for (ours, place) in [(&data.factors[value], 0), (&data.additions[value], 8)] {
                    let ours: Vec<_> = bits(ours);
                    assert_eq!(ours, keys(theirs, 0x120 + 16 * value + place, false), "{value} {place}");
                }
            }
            let (blur, focus) = (&data.radial_blur, &data.focus);
            for (ours, offset) in [
                (&data.blur, 0x270),
                (&data.double_vision, 0x278),
                (&blur.strength, 0x290),
                (&blur.ramp_up, 0x298),
                (&blur.start, 0x2a0),
                (&blur.ramp_down, 0x2a8),
                (&blur.down_start, 0x2b0),
                (&focus.strength, 0x2b8),
                (&focus.distance, 0x2c0),
                (&focus.range, 0x2c8),
                (&focus.vignette_radius, 0x2d0),
                (&focus.vignette_strength, 0x2d8),
                (&data.motion_blur, 0x2e0),
            ] {
                let ours: Vec<_> = bits(ours);
                assert_eq!(ours, keys(theirs, offset, false), "{offset:#x}");
            }
            for (ours, offset) in [(&data.tint, 0x280), (&data.fade, 0x288)] {
                let key = |(time, color): &(f32, [f32; 4])| {
                    [*time].iter().chain(color).map(|number| number.to_bits()).collect::<Vec<_>>()
                };
                assert_eq!(ours.iter().map(key).collect::<Vec<_>>(), keys(theirs, offset, true), "{offset:#x}");
            }
            assert_eq!(
                (blur.is_at_target, focus.is_at_target),
                (theirs.get::<u8>(0xe8) != 0, theirs.get::<u8>(0x100) != 0)
            );
            assert_eq!((blur.center.map(f32::to_bits), focus.mode), (theirs.get(0xec), theirs.get(0x101)));
        }
    };
    // The counts of keys stay, as the original trusts them.
    compare(&[b"DNAM"], &[], false, same);

    // Two keys that change nothing, and others like them.
    for (is_animated, count, value) in [(1, 1, 1.0), (1, 2, 1.0), (1, 2, 0.0), (0, 1, 1.0), (1, 3, 1.0)] {
        let start = [[is_animated, 0, 0, 0], [0, 0, 0, 64]];
        let counts = [[count, 0, 0, 0]; 61];
        let mut data = field(Tag(*b"DNAM"), [&start[..], &counts].concat().as_flattened());
        let numbers = |size: usize| {
            let number = |place| if place % size == 0 { 0.0 } else { value };
            (0..usize::from(count) * size).flat_map(|place| f32::to_le_bytes(number(place))).collect::<Vec<u8>>()
        };
        for tag in [b"\0IAD", b"@IAD", b"BNAM"] {
            data.extend(field(Tag(*tag), &numbers(2)));
        }
        let mut color = numbers(5);
        color.chunks_mut(20).for_each(|key| key[16..].fill(0));
        data.extend(field(Tag(*b"TNAM"), &color));
        let theirs = game().load_form(ImageModifier::TAG, 131, &data);
        same(&read(131, &data, None), &theirs);
    }
}
