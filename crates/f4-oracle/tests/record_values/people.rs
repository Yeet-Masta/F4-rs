//! People.

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    Form, FormType,
    person::{Attacks, Looks, Person, TintLook},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special,
    actor_values::same_properties,
    compare_records, field,
    furnishings::same_contents,
    labels::{ATTACH_POINT, make_labels, same_keywords, same_places},
    linked, map_entries,
    models::same_destructible,
    parts::same_object,
    raw, raw_all, read, shown, text,
};

pub const SPECIAL: Special = Special { size_in_version, least_version, ..Special::NONE };

fn size_in_version(record: Tag, field: Tag, _: u16, _: usize) -> Option<usize> {
    match (&record.0, &field.0) {
        (b"NPC_", b"ATKD") => Some(44),
        _ => None,
    }
}

fn least_version(tag: Tag) -> u16 {
    match &tag.0 {
        b"NPC_" => 0x47,
        _ => 0,
    }
}

/// Compares attacks with the `BGSAttackDataMap` at an address, or with none.
pub fn same_attacks(ours: &Attacks, address: usize) {
    if address == 0 {
        return assert_eq!(*ours, Attacks::default());
    }
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!([raw(ours.default_race)], GameForm { address }.get::<[u64; 1]>(0x40));
        let attack_of = |entry: GameForm| {
            let attack = GameForm { address: entry.get(8) };
            let data: [u32; 14] = attack.get(0x18);
            let slots: [u64; 2] = attack.get(0x50);
            (text(&attack, 0x10).to_lowercase(), data, slots)
        };
        let mut theirs: Vec<_> = map_entries(address + 0x10, 0x10).into_iter().map(attack_of).collect();
        let ours = ours.attacks.iter().map(|(name, attack)| {
            let number = f32::to_bits;
            let data = [
                number(attack.damage_factor),
                number(attack.chance),
                raw(attack.spell) as u32,
                0,
                attack.flags,
                number(attack.attack_angle),
                number(attack.strike_angle),
                attack.stagger as u32,
                raw(attack.kind) as u32,
                0,
                number(attack.knockdown),
                number(attack.recovery_seconds),
                number(attack.action_points_factor),
            ];
            (name.to_lowercase(), data, [raw(attack.weapon_slot), raw(attack.required_slot)])
        });
        let mut ours: Vec<_> = ours.collect();
        ours.sort();
        theirs.sort();
        // The last number is a gap.
        let theirs = theirs.into_iter().map(|(name, data, slots)| (name, data[..13].try_into().unwrap(), slots));
        assert_eq!(ours, theirs.collect::<Vec<_>>());
    }
}

/// Compares what a person looks like.
fn same_looks(ours: &Looks, theirs: &GameForm) {
    // SAFETY: the places and types are those of the original's classes, and the signature that of its function.
    unsafe {
        let weight = ours.weight.map(f32::to_bits);
        assert_eq!((weight, ours.height.map(f32::to_bits)), (theirs.get(0x278), theirs.get(0x284)));
        let parts = GameForm { address: theirs.get(0x2d0) };
        let parts: Vec<u64> = (0..theirs.get::<u8>(0x2e8).into()).map(|place: usize| parts.get(place * 8)).collect();
        assert_eq!(raw_all(&ours.head_parts), parts);
        let head = GameForm { address: theirs.get(0x248) };
        let head = if head.address == 0 { [0; 3] } else { head.get::<[u64; 3]>(0) };
        assert_eq!([raw(ours.hair_color), raw(ours.beard_color), raw(ours.face)], head);
        assert_eq!(ours.body_tint, theirs.get::<[u8; 4]>(0x2ea));
        let map = |place, next| match theirs.get::<usize>(place) {
            0 => Vec::new(),
            address => map_entries(address, next),
        };
        let mut shapes: Vec<_> = map(0x2f8, 8).iter().map(|entry| entry.get::<[u32; 2]>(0)).collect();
        shapes.sort_unstable();
        let mut our_shapes: Vec<_> = ours.face_shapes.iter().map(|&(key, value)| [key, value.to_bits()]).collect();
        our_shapes.sort_unstable();
        assert_eq!(our_shapes, shapes);
        let mut bones: Vec<_> = map(0x2e0, 0x28).iter().map(|entry| entry.get::<[u32; 10]>(0)).collect();
        bones.sort_unstable();
        let our_bones = ours.face_bones.iter().map(|(key, shape)| {
            let numbers = [shape.position, shape.rotation, shape.scale].concat().into_iter().map(f32::to_bits);
            std::iter::once(*key).chain(numbers).collect::<Vec<_>>().try_into().unwrap()
        });
        let mut our_bones: Vec<[u32; 10]> = our_bones.collect();
        our_bones.sort_unstable();
        assert_eq!(our_bones, bones);
        let factor = game().function::<extern "win64" fn(usize) -> f32>(0x1_405b_4da0)(theirs.address);
        assert_eq!(ours.face_bones_factor.to_bits(), factor.to_bits());
        let regions = GameForm { address: theirs.get(0x2d8) };
        let regions = (regions.address != 0).then(|| regions.array::<u32>(0));
        assert_eq!(ours.body_shapes.map(|shapes| shapes.map(f32::to_bits).to_vec()), regions);
        let tints = GameForm { address: theirs.get(0x300) };
        let tints = if tints.address == 0 { Vec::new() } else { tints.array::<usize>(0) };
        assert_eq!(ours.tints.len(), tints.len());
        for (ours, address) in ours.tints.iter().zip(tints) {
            let theirs = GameForm { address };
            assert_eq!((ours.id, ours.strength), (theirs.get(0x10), theirs.get(0x12)));
            if let TintLook::Palette(color, id) = ours.look {
                assert_eq!((color, id), (theirs.get(0x18), theirs.get(0x1c)));
            }
        }
    }
}

/// Compares what a person has in common with other types. The game finds these forms with the functions of the
/// parts, and the others in one function that also asks templates, which the tests in `templates.rs` are about. Which
/// attacks and packages stay is for the tests of packages.
fn same_parts(data: &Person, theirs: &GameForm) {
    same_contents(&data.contents, theirs.address + 0xd0);
    same_destructible(&data.destructible, theirs, 0x138);
    same_keywords(&data.keywords, theirs, 0x158);
    same_properties(&data.properties, theirs, 0x1a8);
    same_places(&data.attach_points, ATTACH_POINT, theirs, 0x228);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!([raw(data.death_items), raw(data.voice), raw(data.templates.base)], theirs.get::<[u64; 3]>(0x88));
        let parts = GameForm { address: theirs.get(0xa0) };
        let parts = (parts.address != 0).then(|| parts.get::<[u64; 13]>(0));
        assert_eq!(data.templates.parts.map(|parts| parts.map(raw)), parts);
        let legendary = [raw(data.templates.legendary_chance), raw(data.templates.legendary)];
        assert_eq!(legendary, theirs.get::<[u64; 2]>(0xa8));
        let factions = theirs.array::<(u64, i8)>(0xb8);
        let our_factions = data.factions.iter().map(|&(faction, rank)| (raw(Some(faction)), rank));
        assert_eq!(our_factions.collect::<Vec<_>>(), factions);

        let spells = GameForm { address: theirs.get(0xf0) };
        let spells: Vec<u64> = if spells.address == 0 {
            Vec::new()
        } else {
            // Lists of spells are behind the spells, once the game has looked at them.
            let list = |kind: usize| {
                let list = GameForm { address: spells.get(kind * 8) };
                (0..spells.get::<u32>(0x18 + kind * 4) as usize).map(move |place| list.get(place * 8))
            };
            list(0).chain(list(1)).collect()
        };
        assert_eq!(raw_all(&data.spells), spells);
        assert_eq!([raw(data.skin)], theirs.get::<[u64; 1]>(0x150));
        let perks = GameForm { address: theirs.get(0x190) };
        let perks = (0..theirs.get::<u32>(0x198) as usize).map(|place| perks.get::<(u64, u8)>(place * 0x10));
        let our_perks = data.perks.iter().map(|&(perk, rank)| (raw(perk), rank));
        assert_eq!(our_perks.collect::<Vec<_>>(), perks.collect::<Vec<_>>());
        assert_eq!([raw(data.race)], theirs.get::<[u64; 1]>(0x1b8));
        let special = &data.special_packages;
        let lists =
            [special.spectator, special.sees_body, special.guard_warns, special.enters_combat, special.follower_order];
        assert_eq!(lists.map(raw), theirs.get::<[u64; 5]>(0x1c8));
        assert_eq!([raw(special.elevator)], theirs.get::<[u64; 1]>(0x1f0));
        assert_eq!([raw(data.location_type), raw(data.terminal)], [theirs.get::<u64>(0x200), theirs.get(0x210)]);
    }
}

/// Compares a person.
pub fn same_person(ours: &Form<Person>, theirs: &GameForm) {
    const ACTIVATE_TEXTS: usize = 0x1_4371_5398;

    let data = &ours.data;
    same_object(ours, theirs);
    assert_eq!([shown(&data.title), shown(&data.short_title)], [text(theirs, 0x128), text(theirs, 0x298)]);
    same_parts(data, theirs);
    same_looks(&data.looks, theirs);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        same_attacks(&data.attacks, theirs.get(0x180));
        let id: u32 = theirs.get(0x14);
        let texts = map_entries(ACTIVATE_TEXTS, 0x10);
        let entry = texts.into_iter().find(|entry| entry.get::<u32>(0) == id);
        assert_eq!(shown(&data.activate_text), entry.map(|entry| text(&entry, 8)).unwrap_or_default());

        let stats = &data.stats;
        assert_eq!(
            (stats.flags, stats.experience, stats.level),
            (theirs.get(0x70), theirs.get(0x74), theirs.get(0x76))
        );
        let numbers = [stats.least_level, stats.highest_level, stats.disposition, stats.from_templates];
        assert_eq!((numbers, stats.bleedout), (theirs.get(0x78), theirs.get(0x80)));
        assert_eq!([stats.health, stats.action_points], theirs.get::<[i16; 2]>(0x238));
        assert_eq!((stats.far_distance, stats.shown_weapons), (theirs.get(0x23c), theirs.get(0x23e)));

        let behavior = &data.behavior;
        let bits = u32::from(behavior.aggression)
            | u32::from(behavior.confidence) << 2
            | u32::from(behavior.energy) << 5
            | u32::from(behavior.morality) << 13
            | u32::from(behavior.assistance) << 18
            | u32::from(behavior.has_radii) << 20;
        // Without the three bits that are not used.
        assert_eq!(bits, theirs.get::<u32>(0x100) & 0x1f_7fff & !(7 << 15), "{behavior:?}");
        assert_eq!(behavior.radii, theirs.get::<[u16; 3]>(0x104));
        assert_eq!(behavior.has_no_slow_approach, theirs.get::<u32>(0x10c) & 1 != 0);
        let next = |node: &(u64, usize)| (node.1 != 0).then(|| GameForm { address: node.1 }.get(0));
        let packages = std::iter::successors(Some(theirs.get::<(u64, usize)>(0x110)), next);
        let packages: Vec<_> = packages.map(|node| node.0).filter(|package| *package != 0).collect();
        assert_eq!(data.packages.iter().map(|package| raw(Some(*package))).collect::<Vec<_>>(), packages);
        assert_eq!([raw(data.class), raw(data.gifts)], [theirs.get::<u64>(0x240), theirs.get(0x250)]);
        assert_eq!([raw(data.combat_style)], theirs.get::<[u64; 1]>(0x258));
        let clothes = [raw(data.far_skin), raw(data.power_armor), raw(data.outfit), raw(data.sleep_outfit)];
        assert_eq!(clothes, theirs.get::<[u64; 4]>(0x2a0));
        assert_eq!([raw(data.crime_faction)], theirs.get::<[u64; 1]>(0x2c8));

        assert_eq!(data.loudness, theirs.get::<u8>(0x2e9) & 0x7f);
        let sounds = theirs.get::<usize>(0x290);
        if let Some(ours) = &data.sounds {
            let theirs = GameForm { address: sounds & !1 };
            let loops: Vec<_> = ours.loops.iter().map(|sound| [raw(sound.sound), raw(sound.keyword)]).collect();
            assert_eq!(loops, theirs.array::<[u64; 2]>(0));
            assert_eq!(ours.stop_if_unconscious, theirs.get::<u8>(0x18) != 0);
        } else {
            assert_eq!(raw(data.sounds_of), sounds as u64);
        }
    }
}

/// Parts of a made-up person, with things that are there twice, in any order.
fn any_person(random: &mut Random) -> Vec<u8> {
    let few = |random: &mut Random| random.below(5).to_le_bytes();
    let any = |random: &mut Random, count: usize| (0..count).map(|_| random.below(256) as u8).collect::<Vec<_>>();
    let small =
        |random: &mut Random| ([-2.0, -0.5, 0.0, 0.0, 0.0, 0.5, 3.0][random.below(7) as usize] as f32).to_le_bytes();
    let mut data = Vec::new();
    if random.below(2) == 0 {
        // Not the flag of own sounds, which needs them.
        let mut stats = any(random, 20);
        stats[1] &= 0xfe;
        data.extend(field(Tag(*b"ACBS"), &stats));
    }
    if random.below(2) == 0 {
        data.extend(field(Tag(*b"SPCT"), &few(random)));
    }
    for _ in 0..random.below(20) {
        match random.below(11) {
            0 => data.extend(field(Tag(*b"SPLO"), &few(random))),
            1 => {
                let rank = [0xff, 0, 1, 2][random.below(4) as usize];
                data.extend(field(Tag(*b"SNAM"), &[&few(random)[..], &[rank]].concat()));
            }
            2 => {
                data.extend(field(Tag(*b"CS2H"), &few(random)));
                for _ in 0..random.below(4) {
                    if random.below(2) == 0 {
                        data.extend(field(Tag(*b"CS2K"), &few(random)));
                    }
                    data.extend(field(Tag(*b"CS2D"), &few(random)));
                }
                data.extend(field(Tag(*b"CS2E"), &[]));
                data.extend(field(Tag(*b"CS2F"), &[random.below(2) as u8]));
            }
            3 => data.extend(field(Tag(*b"CSCR"), &few(random))),
            4 => {
                data.extend(field(Tag(*b"ATKD"), &any(random, 44)));
                data.extend(field(
                    Tag(*b"ATKE"),
                    [&b"attackA\0"[..], b"ATTACKa\0", b"attackB\0"][random.below(3) as usize],
                ));
                for tag in [Tag(*b"ATKW"), Tag(*b"ATKS")] {
                    if random.below(2) == 0 {
                        data.extend(field(tag, &few(random)));
                    }
                }
            }
            5 => {
                let kind = random.below(3) as u8;
                data.extend(field(Tag(*b"TETI"), &[&[kind, 0], &any(random, 2)[..]].concat()));
                if random.below(4) != 0 {
                    let count = if kind == 1 { 7 } else { 1 };
                    data.extend(field(Tag(*b"TEND"), &any(random, count)));
                }
            }
            6 => {
                let count = random.below(5) as usize;
                data.extend(field(Tag(*b"MSDK"), &(0..count).flat_map(|_| few(random)).collect::<Vec<_>>()));
                data.extend(field(Tag(*b"MSDV"), &any(random, count * 4)));
            }
            7 => data.extend(field(Tag(*b"MRSV"), &(0..5).flat_map(|_| small(random)).collect::<Vec<_>>())),
            8 => {
                data.extend(field(Tag(*b"FMRI"), &few(random)));
                let numbers =
                    (0..9).flat_map(|_| if random.below(6) == 0 { f32::MAX.to_le_bytes() } else { small(random) });
                data.extend(field(Tag(*b"FMRS"), &numbers.collect::<Vec<_>>()));
            }
            9 => data.extend(field([Tag(*b"NAM4"), Tag(*b"NAM6")][random.below(2) as usize], &small(random))),
            _ => data.extend(field(Tag(*b"NAM9"), &any(random, 76))),
        }
    }
    data
}

#[test]
#[ignore = "needs the game's executable and files"]
fn people_mean_the_same() {
    /// The setting for heads that were made before. With them, the original leaves out most tints.
    const USES_MADE_HEADS: usize = 0x1_4373_3ce0;

    make_labels();
    // SAFETY: a byte, the value of a setting.
    unsafe { game().global::<u8>(USES_MADE_HEADS).write(0) };
    let texts: [&[u8; 4]; 25] = [
        b"FULL", b"SHRT", b"ATTX", b"KSIZ", b"KWDA", b"ATKE", b"DEST", b"DSTD", b"DSTF", b"OBTE", b"OBTS", b"OBTF",
        b"STOP", b"SPCT", b"PRKZ", b"CS2H", b"COCT", b"MSDK", b"TETI", b"TEND", b"APPR", b"CS2F", b"CS2E", b"DATA",
        b"MODT",
    ];
    // Not `ATKW` and `ATKS`: without an attack, the original writes them into the last one of another form.
    let rare: [&[u8; 4]; 10] =
        [b"BCLF", b"GNAM", b"SPOR", b"OCOR", b"GWOR", b"ECOR", b"FCPL", b"HEAD", b"ENAM", b"ATKR"];
    compare_records(&texts, &rare, false, same_person);
    linked::compare::<Person>(|ours, theirs| same_parts(&ours.data, theirs));
    let mut random = Random::new(1);
    let least = field(Tag(*b"PRPS"), &[0; 8]);
    let old = game().load_form(Person::TAG, 131, &least);
    let mut ours = read::<Person>(131, &least, None);
    same_person(&ours, &old);
    for round in 0..3000 {
        let version = [0x47, 86, 87, 131][round % 4];
        let data = [&least[..], &any_person(&mut random)].concat();
        let theirs = game().load_form(Person::TAG, version, &data);
        same_person(&read(version, &data, None), &theirs);
        ours = read(version, &data, Some(&ours));
        game().load_form_again(&old, Person::TAG, version, &data);
        same_person(&ours, &old);
    }
}
