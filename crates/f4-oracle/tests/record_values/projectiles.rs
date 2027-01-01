//! Projectiles and shaders of effects.

use std::collections::HashSet;

use f4_formats::plugin::{Fields, Tag};
use f4_forms::{
    Form, FormType,
    projectile::Projectile,
    shader::{EffectShader, Glow},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, compare, each_record, field,
    models::{same_destructible, same_model, same_path},
    raw, read, shown,
    sounds::sound_level,
    text,
};

pub const SPECIAL: Special = Special { size_in_version, ..Special::NONE };

fn size_in_version(record: Tag, field: Tag, version: u16, _: usize) -> Option<usize> {
    let has = |since, size| if version >= since { size } else { 0 };
    match (&record.0, &field.0) {
        (b"PROJ", b"DNAM") => Some(89 + has(64, 4)),
        (b"EFSH", b"DNAM") => Some(if version < 106 { 395 } else { 157 }),
        _ => None,
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn projectiles_and_shaders_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    let same_projectile = |ours: &Form<Projectile>, theirs: &GameForm| unsafe {
        let data = &ours.data;
        assert_eq!(shown(&data.title), text(theirs, 0x70));
        same_model(&data.model, theirs, 0x78);
        same_destructible(&data.destructible, theirs, 0xb0);
        same_model(&data.muzzle_model, theirs, 0x150);
        assert_eq!(data.flags, theirs.get::<u32>(0xc0));
        assert_eq!([data.gravity, data.speed, data.range].map(f32::to_bits), theirs.get::<[u32; 3]>(0xc4));
        assert_eq!([raw(data.light), raw(data.muzzle_light)], theirs.get::<[u64; 2]>(0xd0));
        assert_eq!([data.explosion_distance, data.explosion_time].map(f32::to_bits), theirs.get::<[u32; 2]>(0xe0));
        assert_eq!([raw(data.explosion), raw(data.sound)], theirs.get::<[u64; 2]>(0xe8));
        assert_eq!([data.muzzle_time, data.fade_time, data.force].map(f32::to_bits), theirs.get::<[u32; 3]>(0xf8));
        let links = [raw(data.countdown_sound), raw(data.deactivation_sound), raw(data.weapon)];
        assert_eq!(links, theirs.get::<[u64; 3]>(0x108));
        let numbers = [data.spread, data.radius, data.lifetime, data.relaunch_time].map(f32::to_bits);
        assert_eq!(numbers, theirs.get::<[u32; 4]>(0x120));
        assert_eq!([raw(data.decal), raw(data.layer), raw(data.vats)], theirs.get::<[u64; 3]>(0x130));
        assert_eq!(data.tracer_interval, theirs.get::<u8>(0x148));
        assert_eq!(data.sound_level as u32, sound_level(theirs.get(0x180)));
    };
    let empty = game().load_form(Projectile::TAG, 131, &[]);
    same_projectile(&read(131, &[], None), &empty);
    let texts = [b"FULL", b"MODL", b"MODT", b"NAM1", b"NAM2", b"DMDL", b"DMDT", b"DSTA"];
    compare(&texts, &[], false, same_projectile);

    // Too few projectiles break. These are all that breaks in other records, with one more stage that there is no
    // place for.
    let mut parts = HashSet::new();
    let tags = [b"DEST", b"DAMC", b"DSTD", b"DMDL", b"DMDT", b"DMDS", b"DMDC", b"DSTA", b"DSTF"];
    each_record(
        |tag| tags_that_break().contains(&tag),
        |record| {
            let data = record.data().unwrap();
            let fields = Fields::new(&data).map(Result::unwrap).filter(|field| tags.contains(&&field.tag.0));
            parts.insert(fields.flat_map(|part| field(part.tag, part.data)).collect::<Vec<u8>>());
        },
    );
    let mut old = (read(131, &[], None), empty);
    for part in &parts {
        let mut more = field(Tag(*b"DSTD"), &[1, 250, 2, 3, 4, 0, 0, 0, 5, 0, 0, 0, 6, 0, 0, 0, 7, 0, 0, 0]);
        // Fields of the form again, as the stage is not there.
        more.extend(field(Tag(*b"MODL"), b"Other.nif\0"));
        more.extend(field(Tag(*b"DAMC"), &[1, 0, 0, 0, 2, 0, 1, 0, 0, 0, 0, 0, 9, 0, 0, 0, 1, 0, 0, 0, 3, 0, 0, 0]));
        // No other size counts.
        let wrong = field(Tag(*b"DEST"), &[9; 12]);
        // The end is not there, so the model is a field of the stage.
        let open = [&field(Tag(*b"DSTD"), &[0; 20])[..], &field(Tag(*b"MODL"), b"Third.nif\0")].concat();
        for (version, data) in [
            (131, part.clone()),
            (131, [&part[..], &more].concat()),
            (90, [&part[..], &more].concat()),
            // The original takes the number of the materials for their address when it removes the model.
            (131, if part.windows(4).any(|tag| tag == b"DMDS") { part.clone() } else { [&part[..], &wrong].concat() }),
            (131, [&part[..], &open].concat()),
        ] {
            let new = game().load_form(Projectile::TAG, version, &data);
            same_projectile(&read(version, &data, None), &new);
            old.0 = read(version, &data, Some(&old.0));
            game().load_form_again(&old.1, Projectile::TAG, version, &data);
            same_projectile(&old.0, &old.1);
        }
    }
    println!("{} ways to break", parts.len());
    assert!(parts.len() > 100);

    compare::<EffectShader>(&[b"MODL", b"MODT", b"ICON", b"NAM7", b"NAM8"], &[], false, |ours, theirs| unsafe {
        let data = &ours.data;
        same_model(&data.model, theirs, 0x20);
        for (ours, offset) in [(&data.texture, 0xf8), (&data.holes, 0x108), (&data.palette, 0x118)] {
            same_path(ours, theirs, offset + 8);
        }
        let glow = |glow: &Glow| {
            let Glow { fade_in, full_time, fade_out, lasting, pulse, pulse_frequency, full } = *glow;
            ([fade_in, full_time, fade_out, lasting, pulse, pulse_frequency].map(f32::to_bits), full.to_bits())
        };
        let [source, operation, destination] = data.blend;
        assert_eq!([source, operation, data.depth_test], theirs.get::<[u32; 3]>(0x50));
        assert_eq!(data.fill_colors[0], theirs.get::<[u8; 4]>(0x5c));
        assert_eq!(glow(&data.fill), (theirs.get(0x60), theirs.get(0xa0)));
        assert_eq!(data.texture_speed.map(f32::to_bits), theirs.get::<[u32; 2]>(0x78));
        assert_eq!((data.edge_falloff.to_bits(), data.edge_color), (theirs.get(0x80), theirs.get(0x84)));
        assert_eq!(glow(&data.edge), (theirs.get(0x88), theirs.get(0xa4)));
        assert_eq!(destination, theirs.get::<u32>(0xa8));
        assert_eq!(
            [data.hole_times, data.hole_sizes].map(|two| two.map(f32::to_bits)),
            theirs.get::<[[u32; 2]; 2]>(0xac)
        );
        assert_eq!(raw(data.sound), theirs.get::<u64>(0xc0));
        assert_eq!(data.fill_colors[1..], theirs.get::<[[u8; 4]; 2]>(0xc8));
        assert_eq!(
            [data.fill_scales, data.fill_times].map(|all| all.map(f32::to_bits)),
            theirs.get::<[[u32; 3]; 2]>(0xd0)
        );
        assert_eq!((data.flags, data.texture_scale.map(f32::to_bits)), (theirs.get(0xe8), theirs.get(0xec)));
        assert_eq!(data.bone_depth, theirs.get::<u8>(0xf4));
    });
}

/// The records that can say how something breaks.
fn tags_that_break() -> [Tag; 9] {
    [b"PROJ", b"MSTT", b"DOOR", b"FURN", b"ACTI", b"CONT", b"MISC", b"FLOR", b"TERM"].map(|&tag| Tag(tag))
}
