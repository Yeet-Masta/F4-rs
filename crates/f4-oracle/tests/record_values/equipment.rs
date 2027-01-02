//! Weapons and armor.

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    Form, FormType,
    equipment::{Armor, ArmorModel, Equipment, Shooting, Weapon, WeaponSounds, WeaponStats},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special,
    actor_values::same_properties,
    compare, field,
    labels::{ATTACH_POINT, make_labels, same_keywords, same_places},
    linked,
    models::{same_destructible, same_model, same_swapped_model},
    parts::same_object,
    raw, raw_all, read, shown, text,
};

pub const SPECIAL: Special = Special { size_in_version, least_version, ..Special::NONE };

fn size_in_version(record: Tag, field: Tag, version: u16, _: usize) -> Option<usize> {
    let has = |since, size| if version >= since { size } else { 0 };
    match (&record.0, &field.0) {
        (b"WEAP", b"DNAM") => {
            let old = if version < 0x57 { 4 } else { 0 };
            let bonus = if version < 0x6c { 4 } else { 1 };
            Some(115 + old + bonus + has(0x7b, 4) + has(0x67, 4) + has(0x69, 4) + has(0x57, 4))
        }
        (b"WEAP", b"CRDT") => Some(10 + has(0x75, 2)),
        (b"WEAP", b"FNAM") => Some(21 + has(0x50, 4) + has(0x55, 4) + has(0x66, 4) + has(0x7e, 8)),
        (b"ARMO", b"FNAM") => Some(4 + has(0x63, 4)),
        _ => None,
    }
}

fn least_version(tag: Tag) -> u16 {
    match &tag.0 {
        b"WEAP" => 0x4e,
        _ => 0,
    }
}

/// The places in one of the original's classes of what weapons and armor have in common.
struct EquipmentPlaces {
    description: usize,
    destructible: usize,
    keywords: usize,
    sounds: usize,
    slot: usize,
    enchantment: usize,
    block: usize,
    naming_rules: usize,
    attach_points: usize,
    damage_types: usize,
    properties: usize,
}

/// Compares what weapons and armor have in common.
fn same_equipment(ours: &Equipment, theirs: &GameForm, places: &EquipmentPlaces) {
    assert_eq!(shown(&ours.title), text(theirs, 0x70));
    same_destructible(&ours.destructible, theirs, places.destructible);
    same_keywords(&ours.keywords, theirs, places.keywords);
    same_properties(&ours.properties, theirs, places.properties);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        // The game keeps where a description is in the file, not the text.
        assert_eq!(ours.description.is_some(), theirs.get::<u32>(places.description + 0xc) != 0);
        assert_eq!([raw(ours.sounds.pick_up), raw(ours.sounds.put_down)], theirs.get::<[u64; 2]>(places.sounds));
        assert_eq!([raw(ours.slot)], theirs.get::<[u64; 1]>(places.slot));
        assert_eq!([raw(ours.enchantment)], theirs.get::<[u64; 1]>(places.enchantment));
        assert_eq!(ours.enchantment_amount, theirs.get::<u16>(places.enchantment + 0xa));
        assert_eq!([raw(ours.block_impacts), raw(ours.block_material)], theirs.get::<[u64; 2]>(places.block));
        assert_eq!([raw(ours.naming_rules)], theirs.get::<[u64; 1]>(places.naming_rules));
        same_places(&ours.attach_points, ATTACH_POINT, theirs, places.attach_points + 8);
        let address = theirs.get::<usize>(places.damage_types);
        let damage = if address == 0 { Vec::new() } else { GameForm { address }.array::<[u32; 4]>(0) };
        let damage: Vec<_> = damage.into_iter().map(|[link, _, amount, _]| (link, amount)).collect();
        assert_eq!(ours.damage_types.iter().map(|(link, amount)| (link.id.0, *amount)).collect::<Vec<_>>(), damage);
    }
}

/// Compares a weapon.
fn same_weapon(ours: &Form<Weapon>, theirs: &GameForm) {
    const PLACES: EquipmentPlaces = EquipmentPlaces {
        description: 0x170,
        destructible: 0xe0,
        keywords: 0x150,
        sounds: 0x128,
        slot: 0xf8,
        enchantment: 0xd0,
        block: 0x140,
        naming_rules: 0x190,
        attach_points: 0x2e8,
        damage_types: 0x198 + 0xb0,
        properties: 0x198 + 0xb8,
    };
    const MELEE_SPEED: usize = 0x1_4034_d280;

    same_object(ours, theirs);
    let data = &ours.data;
    same_equipment(&data.equipment, theirs, &PLACES);
    same_swapped_model(&data.model, theirs, 0x78);
    // SAFETY: the places and types are those of the original's classes, and the signature that of its function.
    unsafe {
        let first_person = theirs.get::<usize>(0x2d0);
        assert_eq!(data.first_person_model.is_some(), first_person != 0);
        if let Some(model) = &data.first_person_model {
            same_swapped_model(model, &GameForm { address: first_person }, 0);
        }
        assert_eq!([raw(data.base), raw(data.built_in_part)], theirs.get::<[u64; 2]>(0x2d8));
        let speed = game().function::<unsafe extern "win64" fn(usize) -> u32>(MELEE_SPEED)(theirs.address);
        assert_eq!(data.melee_speed, speed);

        let theirs = GameForm { address: theirs.address + 0x198 };
        let WeaponSounds { attack, attack_of_player, attack_loop, attack_fails, idle, equip, unequip, fast_equip } =
            data.noises;
        let sounds = [attack, attack_of_player, attack_loop, attack_fails, idle, equip, unequip, fast_equip];
        assert_eq!(sounds.map(raw), theirs.get::<[u64; 8]>(0x10));
        let WeaponStats { ammo, speed, reload_speed, reach, range, attack_delay, wear_factor, .. } = data.stats;
        let WeaponStats { out_of_range_factor, hit_behavior, skill, resistance, flags, capacity, .. } = data.stats;
        let WeaponStats { kind, secondary_damage, weight, price, damage, loudness, accuracy_bonus, .. } = data.stats;
        let WeaponStats { attack_seconds, rank, action_points, full_power_seconds, least_power, stagger, .. } =
            data.stats;
        let links = [raw(data.impacts), raw(data.ammo_for_others), raw(ammo)];
        assert_eq!(links, theirs.get::<[u64; 3]>(0x58));
        assert_eq!([raw(data.critical_effect)], theirs.get::<[u64; 1]>(0x78));
        assert_eq!([raw(data.aim), raw(data.zoom)], theirs.get::<[u64; 2]>(0x88));
        let numbers = [
            [attack_seconds, reload_speed, speed, reach, range[0], range[1]],
            [attack_delay, wear_factor, out_of_range_factor, secondary_damage, data.critical_charge_bonus, weight],
        ];
        assert_eq!(numbers.map(|row| row.map(f32::to_bits)), theirs.get::<[[u32; 6]; 2]>(0xc0));
        let numbers = [action_points, full_power_seconds, least_power];
        assert_eq!(numbers.map(f32::to_bits), theirs.get::<[u32; 3]>(0xf4));
        assert_eq!(data.critical_factor.to_bits(), theirs.get::<u32>(0x104));
        assert_eq!([stagger, price, flags, loudness, hit_behavior], theirs.get::<[u32; 5]>(0x108));
        assert_eq!([raw(skill), raw(resistance)], theirs.get::<[u64; 2]>(0x120));
        assert_eq!([capacity, damage, rank], theirs.get::<[u16; 3]>(0x130));
        let kind = kind.map_or(-1, |kind| kind as i8);
        assert_eq!((accuracy_bonus, kind), (theirs.get(0x136), theirs.get(0x137)));

        let address = theirs.get::<usize>(0x98);
        let Some(shooting) = data.shooting else { return assert_eq!(address, 0) };
        let theirs = GameForm { address };
        let Shooting { shot_seconds, rumble, rumble_seconds, reload_seconds, bolt_seconds, .. } = shooting;
        let Shooting { aim_seconds, projectiles, projectile, rumble_pattern, rumble_period, .. } = shooting;
        assert_eq!([raw(projectile)], theirs.get::<[u64; 1]>(0));
        let seconds = [rumble_seconds, reload_seconds, bolt_seconds, aim_seconds];
        let numbers = [shot_seconds, rumble[0], rumble[1], seconds[0], seconds[1], seconds[2], seconds[3]];
        assert_eq!(numbers.map(f32::to_bits), theirs.get::<[u32; 7]>(8));
        assert_eq!([rumble_period, rumble_pattern], theirs.get::<[u32; 2]>(0x24));
        assert_eq!(projectiles, theirs.get::<u8>(0x2c));
    }
}

/// Compares armor.
fn same_armor(ours: &Form<Armor>, theirs: &GameForm) {
    const PLACES: EquipmentPlaces = EquipmentPlaces {
        description: 0x228,
        destructible: 0xa0,
        keywords: 0x208,
        sounds: 0xb8,
        slot: 0x1d8,
        enchantment: 0x90,
        block: 0x1f8,
        naming_rules: 0x248,
        attach_points: 0x2c8,
        damage_types: 0x280,
        properties: 0x288,
    };

    same_object(ours, theirs);
    let data = &ours.data;
    same_equipment(&data.equipment, theirs, &PLACES);
    same_swapped_model(&data.models[0], theirs, 0xd0);
    same_swapped_model(&data.models[1], theirs, 0x110);
    same_model(&data.constraint_model, theirs, 0x1a0);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!([raw(data.race)], theirs.get::<[u64; 1]>(0x80));
        assert_eq!(data.body_parts, theirs.get::<u32>(0x1e8));
        assert_eq!([raw(data.base)], theirs.get::<[u64; 1]>(0x2c0));
        assert_eq!([data.weight.to_bits()], theirs.get::<[u32; 1]>(0x290));
        assert_eq!([data.price, data.health, data.stagger], theirs.get::<[u32; 3]>(0x298));
        assert_eq!([data.rating, data.index], theirs.get::<[u16; 2]>(0x2a4));
        let worn = theirs.array::<(u16, u64)>(0x2a8);
        let ours: Vec<_> = data.worn.iter().map(|worn| (worn.index, raw(worn.model))).collect();
        assert_eq!(ours, worn);
    }
}

/// Compares what armor looks like on a body.
fn same_armor_model(ours: &Form<ArmorModel>, theirs: &GameForm) {
    let data = &ours.data;
    for (place, model) in data.models.iter().enumerate() {
        same_swapped_model(model, theirs, 0x50 + place * 0x40);
    }
    for (place, model) in data.first_person_models.iter().enumerate() {
        same_swapped_model(model, theirs, 0x150 + place * 0x40);
    }
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!([raw(data.race)], theirs.get::<[u64; 1]>(0x28));
        assert_eq!(data.body_parts, theirs.get::<u32>(0x38));
        assert_eq!([data.priorities, data.weights], theirs.get::<[[u8; 2]; 2]>(0x40));
        assert_eq!((data.loudness, data.weapon_distance.to_bits()), (theirs.get(0x46), theirs.get(0x48)));
        assert_eq!(data.skins.map(raw), theirs.get::<[u64; 2]>(0x1d0));
        assert_eq!(data.skin_swaps.map(raw), theirs.get::<[u64; 2]>(0x1e0));
        assert_eq!(raw_all(&data.other_races), theirs.array::<u64>(0x1f0));
        let footsteps = theirs.get::<u64>(0x208);
        // The original keeps a number that leads to no footsteps, and takes it for an address later.
        let is_lost = linked::is_linked() && raw(data.footsteps) == 0 && footsteps <= u32::MAX.into();
        assert_eq!(raw(data.footsteps), if is_lost { 0 } else { footsteps });
        assert_eq!(raw(data.art), theirs.get::<u64>(0x210));
        for (place, scales) in data.bone_scales.iter().enumerate() {
            let map = GameForm { address: theirs.get(0x218 + place * 8) };
            let count = if map.address == 0 { 0 } else { map.get::<u32>(0xc) as usize };
            let entries = (0..count).map(|place| GameForm { address: map.get::<usize>(0x28) + place * 0x20 });
            let used = entries.filter(|entry| entry.get::<usize>(0x18) != 0);
            // The game keeps the letters as they were when it first saw the name.
            let mut game_scales: Vec<_> =
                used.map(|entry| (text(&entry, 0).to_lowercase(), entry.get::<[u32; 3]>(8))).collect();
            game_scales.sort();
            let mut scales: Vec<_> =
                scales.iter().map(|(bone, scale)| (bone.to_lowercase(), scale.map(f32::to_bits))).collect();
            scales.sort();
            assert_eq!(scales, game_scales);
        }
    }
}

/// Fields of weapons and armor in which not every value is allowed.
const EQUIPMENT_TEXTS: [&[u8; 4]; 19] = [
    b"FULL", b"DESC", b"KSIZ", b"DMDL", b"DMDT", b"DSTA", b"MODL", b"MODT", b"MOD2", b"MO2T", b"MOD4", b"MO4T",
    b"BMCT", b"OBTE", b"OBTS", b"OBTF", b"STOP", b"MOD3", b"MO3T",
];

#[test]
#[ignore = "needs the game's executable and files"]
fn weapons_mean_the_same() {
    make_labels();
    let rare = [b"CNAM", b"SNAM", b"XNAM", b"NAM7", b"NAM8", b"NAM9", b"TNAM", b"VNAM", b"MASE", b"NNAM", b"BAMT"];
    let rare = [&rare[..], &[b"STCP", b"MODC", b"EAMT"]].concat();
    compare(&EQUIPMENT_TEXTS, &rare, false, same_weapon);
    let mut random = Random::new(1);
    for round in 0..2000 {
        // All versions that the port reads.
        let version = 0x4e + (round % 54) as u16;
        let numbers: Vec<u8> = (0..34).flat_map(|_| random.number().to_le_bytes()).collect();
        let mut stats = numbers[..crate::size_in_version(Weapon::TAG, Tag(*b"DNAM"), version, 0).unwrap()].to_vec();
        // Its kind, of which there are few.
        stats[if version < 0x57 { 58 } else { 54 }] = (round % 20) as u8;
        let parts = [
            field(Tag(*b"DNAM"), &stats),
            field(Tag(*b"VNAM"), &(round % 9_u32).to_le_bytes()),
            field(Tag(*b"UNAM"), &numbers[..4]),
            field(Tag(*b"AVMG"), &numbers[..24]),
            field(Tag(*b"DAMA"), &numbers[..32]),
            field(Tag(*b"MOD4"), b"Weapon.nif\0"),
            field(Tag(*b"MO4S"), &numbers[4..8]),
            field(Tag(*b"MO4C"), &numbers[8..12]),
        ];
        let data = parts[random.below(8) as usize..].concat();
        let theirs = game().load_form(Weapon::TAG, version, &data);
        same_weapon(&read(version, &data, None), &theirs);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn armor_means_the_same() {
    make_labels();
    let texts = [&EQUIPMENT_TEXTS[..18], &[b"MO3T"]].concat();
    let texts: Vec<_> = texts.into_iter().filter(|tag| **tag != *b"MODL").collect();
    let rare = [b"TNAM", b"EAMT", b"BAMT", b"ETYP", b"STCP", b"MO2C", b"MO4C", b"MO2S", b"MO4S", b"BMDT"];
    compare(&texts, &rare, false, same_armor);
    // Ratings of versions right before and after a change, and numbers of models that are too short.
    for version in [67, 68] {
        let numbers = [field(Tag(*b"FNAM"), &[0x34, 0x12, 5, 0]), field(Tag(*b"INDX"), &[7, 0])].concat();
        let models =
            [field(Tag(*b"MODL"), &[1, 0, 0, 0]), field(Tag(*b"INDX"), &[]), field(Tag(*b"MODL"), &[2, 0, 0, 0])];
        let data = [numbers, models.concat()].concat();
        let theirs = game().load_form(Armor::TAG, version, &data);
        same_armor(&read(version, &data, None), &theirs);
    }
    let texts = [b"MOD2", b"MO2T", b"MOD3", b"MO3T", b"MOD4", b"MO4T", b"MOD5", b"MO5T", b"BSMP", b"BSMB"];
    let rare = [b"NAM0", b"NAM1", b"NAM2", b"NAM3", b"MO2C", b"MO3C", b"MO4C", b"MO5C", b"MO2S", b"MO3S", b"MO4S"];
    let rare = [&rare[..], &[b"MO5S"]].concat();
    compare(&texts, &rare, false, same_armor_model);
    let bone = |name: &[u8], scale: [f32; 3]| {
        let scale: Vec<u8> = scale.into_iter().flat_map(f32::to_le_bytes).collect();
        [field(Tag(*b"BSMB"), name), field(Tag(*b"BSMS"), &scale)].concat()
    };
    let bones = [bone(b"Head\0", [1.0, 2.0, 3.0]), bone(b"Arm\0", [4.0; 3]), bone(b"HEAD\0", [5.0; 3])].concat();
    let old = field(Tag(*b"DATA"), &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
    let models = [2, 3, 4, 5].map(|place| field(Tag([b'M', b'O', b'0' + place, b'F']), &[place]));
    let sex = |sex: u32| field(Tag(*b"BSMP"), &sex.to_le_bytes());
    let data = [&bones[..], &sex(1), &bones, &old, &sex(0), &bone(b"Leg\0", [6.0; 3]), &models.concat()].concat();
    let theirs = game().load_form(ArmorModel::TAG, 131, &data);
    same_armor_model(&read(131, &data, None), &theirs);
}
