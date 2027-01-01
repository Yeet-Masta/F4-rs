//! Parts of bodies.

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    Form,
    body::{BodyPart, BodyParts, Breaking, HitReaction},
};
use f4_oracle::records::GameForm;

use crate::{
    Special, compare, compare_one, field,
    models::{same_model, same_path},
    raw, shown, text,
};

pub const SPECIAL: Special = Special { size_in_version, least_version, ..Special::NONE };

fn size_in_version(record: Tag, field: Tag, version: u16, _: usize) -> Option<usize> {
    let has = |since, size| if version >= since { size } else { 0 };
    match (&record.0, &field.0) {
        (b"BPTD", b"BPND") => Some(78 + has(95, 22) + has(100, 1)),
        _ => None,
    }
}

fn least_version(tag: Tag) -> u16 {
    match &tag.0 {
        b"BPTD" => 0x4e,
        _ => 0,
    }
}

fn same_reaction(ours: &HitReaction, theirs: &GameForm, offset: usize) {
    same_path(&ours.first_bone, theirs, offset);
    same_path(&ours.last_bone, theirs, offset + 8);
    for (place, axis) in ["X", "Y", "Z"].iter().enumerate() {
        let name = ours.variables.as_ref().map(|start| format!("{start}{axis}Twist"));
        same_path(&name, theirs, offset + 0x10 + place * 8);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn body_parts_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    let same_breaking = |ours: &Breaking, theirs: &GameForm, links: usize, impacts: usize, counts: [usize; 2]| unsafe {
        let Breaking { debris, debris_count, debris_scale, explosion, impacts: ours_impacts, decal_count } = ours;
        assert_eq!([raw(*debris), raw(*explosion)], theirs.get::<[u64; 2]>(links));
        assert_eq!(debris_scale.to_bits(), theirs.get::<u32>(links + 0x10));
        assert_eq!(raw(*ours_impacts), theirs.get::<u64>(impacts));
        assert_eq!([*debris_count, *decal_count], counts.map(|place| theirs.get::<u8>(place)));
    };
    let same_part = |ours: &BodyPart, theirs: &GameForm| unsafe {
        same_path(&ours.bone, theirs, 0);
        same_path(&ours.target, theirs, 8);
        same_path(&ours.reaction.variables, theirs, 0x10);
        same_reaction(&ours.reaction, theirs, 0x18);
        assert_eq!(shown(&ours.title), text(theirs, 0x40));
        same_path(&ours.gore, theirs, 0x48);
        same_model(&ours.debris, theirs, 0x50);
        let links = [raw(ours.torn_blood), raw(ours.blood_material), raw(ours.crippled_blood_material)];
        assert_eq!(links, theirs.get::<[u64; 3]>(0x128));
        let textures = [raw(ours.wound_textures), raw(ours.wound_border_textures)];
        assert_eq!(textures, theirs.get::<[u64; 2]>(0x140));

        let theirs = GameForm { address: theirs.address + 0x80 };
        let ours = &ours.numbers;
        assert_eq!(ours.damage.to_bits(), theirs.get::<u32>(0));
        same_breaking(&ours.exploding, &theirs, 8, 0x70, [0x9c, 0x9f]);
        same_breaking(&ours.tearing, &theirs, 0x20, 0x68, [0x9a, 0x9d]);
        same_breaking(&ours.crippling, &theirs, 0x38, 0x78, [0x9b, 0x9e]);
        let gore = [ours.gore_position, ours.gore_angles].map(|numbers| numbers.map(f32::to_bits));
        assert_eq!(gore, theirs.get::<[[u32; 3]; 2]>(0x4c));
        assert_eq!([raw(ours.actor_value), raw(ours.crippled_art)], theirs.get::<[u64; 2]>(0x80));
        assert_eq!(ours.debris_scale.to_bits(), theirs.get::<u32>(0x90));
        let small = [ours.flags, ours.kind, ours.health, ours.hit_chance, ours.explosion_chance];
        assert_eq!((small, ours.nonlethal_tear_chance), (theirs.get(0x94), theirs.get(0x99)));
        assert_eq!(ours.segment, theirs.get::<u8>(0xa0));
    };
    let same_body = |ours: &Form<BodyParts>, theirs: &GameForm| unsafe {
        let ours = &ours.data;
        same_model(&ours.skeleton, theirs, 0x20);
        same_reaction(&ours.reaction, theirs, 0x128);
        for (kind, address) in theirs.get::<[usize; 26]>(0x58).into_iter().enumerate() {
            let part = ours.parts.iter().find(|part| usize::from(part.numbers.kind) == kind);
            assert_eq!(part.is_some(), address != 0, "{kind}");
            if let Some(part) = part {
                same_part(part, &GameForm { address });
            }
        }
    };
    let texts = [b"MODL", b"MODT", b"BPTN", b"BPNN", b"BPNT", b"NAM1", b"NAM4", b"NAM5", b"ENAM", b"FNAM", b"DNAM"];
    compare::<BodyParts>(&texts, &[], false, same_body);
    let mut random = Random::new(1);
    for _ in 0..1000 {
        let mut data = Vec::new();
        for _ in 0..random.below(6) {
            // Some have no name for players.
            if random.below(2) == 0 {
                data.extend(field(Tag(*b"BPTN"), &random.below(9).to_le_bytes()));
            }
            data.extend(field(Tag(*b"BPNN"), &[b'a' + random.below(9) as u8, 0]));
            data.extend(field(Tag(*b"BPNT"), &[b'a' + random.below(9) as u8, 0]));
            let mut numbers = [0; 101];
            numbers[60] = random.below(8) as u8;
            numbers[61] = random.below(5) as u8;
            data.extend(field(Tag(*b"BPND"), &numbers));
            for tag in [b"NAM1", b"NAM4", b"NAM5", b"ENAM", b"FNAM", b"DNAM"] {
                let name = [b'a' + random.below(9) as u8, 0];
                data.extend(field(Tag(*tag), if tag == b"NAM5" { &[] } else { &name }));
            }
        }
        compare_one(131, &data, same_body);
    }
}
