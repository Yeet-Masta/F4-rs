//! What references have and are.

use std::ffi::c_void;

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, FormType,
    acoustics::AcousticSpace,
    cell::Cell,
    equipment::{Armor, Weapon},
    furnishing::{Container, Door},
    item::MiscItem,
    light::Light,
    magic::Enchantment,
    person::Person,
    placed::Radio,
    sound::PlacedSound,
    world::World,
};
use f4_world::{ownership::Ownership, references::Lit};

use crate::{
    field, get, group, load, put, record,
    stage::{CELL, Stage, alone},
};

/// Kinds of extra data, and where each has its value.
mod kind {
    pub const RANK: u8 = 0x23;
    pub const TIME_LEFT: u8 = 0x27;
    pub const CHARGE: u8 = 0x28;
    pub const SPAWN_CONTAINER: u8 = 0x43;
    pub const STATION: u8 = 0x64;
    pub const ACOUSTIC_PARENT: u8 = 0xbc;
}
const VALUE: usize = 0x18;

#[test]
#[ignore = "needs the game's executable"]
fn things_are_charged_the_same() {
    let game = alone();
    let mut random = Random::new(1);
    let charged = |amount: u16| field(b"EAMT", &amount.to_le_bytes());
    let bases = [
        (Weapon::TAG, charged(0)),
        (Weapon::TAG, charged(500)),
        (Armor::TAG, charged(300)),
        (Armor::TAG, Vec::new()),
        (MiscItem::TAG, Vec::new()),
    ];
    let enchantment = game.load_form(Enchantment::TAG, 131, &[]).address;
    let mut kept = [0; 2];
    for _ in 0..600 {
        let mut stage = Stage::new(&game, &bases);
        let base = random.below(5) as usize;
        let thing = stage.add(Some(base));
        let key = stage.keys[thing];
        for _ in 0..6 {
            if random.below(4) == 0 {
                let charge = [0, 200, 500][random.below(3) as usize];
                let link = FormId(0x900).link().unwrap();
                stage.ours.item_mut(key).unwrap().enchantment = Some((link, charge));
                call!(game, 0x1_4009_8ec0, fn(usize, usize, u16, bool), stage.list(thing), enchantment, charge, false);
            } else {
                let charge = [-1.0, 0.0, 200.0, 300.0, 500.0, 0.5][random.below(6) as usize];
                stage.ours.set_charge(key, charge, &stage.forms);
                call!(game, 0x1_4047_e460, fn(usize, f32), stage.theirs[thing], charge);
            }
            let theirs = call!(game, 0x1_4047_e410, fn(usize) -> f32, stage.theirs[thing]);
            assert_eq!(stage.ours.charge(key, &stage.forms).to_bits(), theirs.to_bits());
            let own = stage.ours.extra.items.get(key).and_then(|item| item.charge);
            let theirs = stage.extra(thing, kind::CHARGE).map(|extra| get::<f32>(extra, VALUE));
            assert_eq!(own, theirs);
            kept[usize::from(own.is_some())] += 1;
        }
    }
    println!("{kept:?} without and with an own charge");
    assert!(kept.iter().all(|&count| count > 300));
}

#[test]
#[ignore = "needs the game's executable"]
fn lights_burn_as_long() {
    let game = alone();
    let mut random = Random::new(1);
    let light = |seconds: i32| (Light::TAG, field(b"DATA", &[&seconds.to_le_bytes()[..], &[0; 60]].concat()));
    let bases = [light(-1), light(240), light(0), (MiscItem::TAG, Vec::new())];
    for _ in 0..500 {
        let mut stage = Stage::new(&game, &bases);
        let thing = stage.add(Some(random.below(4) as usize));
        let key = stage.keys[thing];
        for _ in 0..5 {
            let seconds = [-1.0, 0.0, 17.5, 240.0][random.below(4) as usize];
            stage.ours.set_time_left(key, seconds, &stage.forms);
            call!(game, 0x1_4047_ec50, fn(usize, f32), stage.theirs[thing], seconds);
            let theirs = call!(game, 0x1_4047_ebc0, fn(usize) -> f32, stage.theirs[thing]);
            // What is no light says -1.
            assert_eq!(stage.ours.time_left(key, &stage.forms).unwrap_or(-1.0).to_bits(), theirs.to_bits());
            let own = stage.ours.extra.items.get(key).and_then(|item| item.time_left);
            let theirs = stage.extra(thing, kind::TIME_LEFT).map(|extra| get::<f32>(extra, VALUE));
            assert_eq!(own, theirs);
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn ranks_of_owners_are_the_same() {
    let game = alone();
    let mut random = Random::new(1);
    for _ in 0..500 {
        let mut stage = Stage::new(&game, &[(Door::TAG, Vec::new())]);
        let doors = [(); 3].map(|()| stage.add(Some(0)));
        stage.lead(doors[0], doors[1]);
        if random.below(2) == 0 {
            stage.lead(doors[1], doors[0]);
        }
        for _ in 0..5 {
            stage.forget_changes();
            let door = random.below(3) as usize;
            let rank = random.below(4) as i32 - 1;
            stage.ours.set_owner_rank(stage.keys[door], Some(rank).filter(|&rank| rank != -1));
            call!(game, 0x1_4047_f260, fn(usize, i32), stage.theirs[door], rank);
            stage.same_changes();
            for &door in &doors {
                let ours = stage.ours.extra.ownerships.get(stage.keys[door]).copied().unwrap_or_default();
                let theirs = stage.extra(door, kind::RANK).map(|extra| get::<i32>(extra, VALUE));
                assert_eq!(ours, Ownership { rank: theirs, ..Ownership::default() });
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn things_come_from_the_same_places() {
    let game = alone();
    let mut random = Random::new(1);
    let tags = [MiscItem::TAG, Container::TAG, PlacedSound::TAG, AcousticSpace::TAG, Person::TAG, Weapon::TAG];
    let bases = tags.map(|tag| (tag, Vec::new()));
    let mut counts = [0; 2];
    for _ in 0..1000 {
        let mut stage = Stage::new(&game, &bases);
        let things: Vec<_> = (0..tags.len()).map(|base| stage.add(Some(base))).collect();
        for _ in 0..20 {
            let thing = things[random.below(6) as usize];
            let other = (random.below(8) != 0).then(|| things[random.below(6) as usize]);
            let (key, other_key) = (stage.keys[thing], other.map(|other| stage.keys[other]));
            let handle = other.map_or(0, |other| stage.handle(other));
            if random.below(2) == 0 {
                stage.ours.set_spawn_container(key, other_key, &stage.forms);
                call!(game, 0x1_4048_0b90, fn(usize, *const u32), stage.theirs[thing], &raw const handle);
            } else {
                stage.ours.set_acoustic_parent(key, other_key, &stage.forms);
                call!(game, 0x1_4048_1210, fn(usize, *const u32), stage.theirs[thing], &raw const handle);
            }
            let (containers, parents) = (&stage.ours.extra.spawn_containers, &stage.ours.extra.acoustic_parents);
            for (place, (table, kind)) in
                [(containers, kind::SPAWN_CONTAINER), (parents, kind::ACOUSTIC_PARENT)].into_iter().enumerate()
            {
                let theirs = stage.extra(thing, kind).map_or(0, |extra| stage.held(get(extra, VALUE)));
                assert_eq!(table.get(key).map_or(0, |link| link.id.0), theirs);
                counts[place] += usize::from(theirs != 0);
            }
        }
    }
    println!("{counts:?} from containers and with a place for their sound");
    assert!(counts.iter().all(|&count| count > 100));
}

#[test]
#[ignore = "needs the game's executable"]
fn stations_change_the_same() {
    let game = alone();
    let mut random = Random::new(1);
    for _ in 0..500 {
        let mut stage = Stage::new(&game, &[(MiscItem::TAG, Vec::new())]);
        let thing = stage.add(Some(0));
        let (key, theirs) = (stage.keys[thing], stage.theirs[thing]);
        for _ in 0..random.below(4) {
            let value = random.below(10_000) as f32;
            match random.below(3) {
                0 => {
                    stage.ours.station_mut(key).unwrap().is_everywhere = value > 5000.0;
                    call!(game, 0x1_4047_cbc0, fn(usize, bool), theirs, value > 5000.0);
                }
                1 => {
                    stage.ours.station_mut(key).unwrap().weak_from = value;
                    call!(game, 0x1_4047_cd30, fn(usize, f32), theirs, value);
                }
                _ => {
                    stage.ours.station_mut(key).unwrap().weak_to = value;
                    call!(game, 0x1_4047_ceb0, fn(usize, f32), theirs, value);
                }
            }
        }
        let theirs = stage.extra(thing, kind::STATION).map(|extra| {
            let [frequency, weak_from, weak_to] = get::<[f32; 3]>(extra, VALUE);
            Radio { frequency, weak_from, weak_to, is_everywhere: get(extra, VALUE + 0xc) }
        });
        assert_eq!(stage.ours.extra.stations.get(key).copied(), theirs);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn light_treats_things_the_same() {
    /// Where a form has its type, as a number of the game.
    const TYPE: usize = 0x1a;
    extern "win64" fn same(thing: usize) -> usize {
        thing
    }
    let mut game = alone();
    let tags = Box::leak(Box::new(Vec::new()));
    // The types with a number, as the game names them.
    let all = ["ACTI", "TACT", "ARMO", "BOOK", "CONT", "DOOR", "INGR", "LIGH", "MISC", "STAT", "SCOL", "MSTT", "TREE"];
    let more = ["FLOR", "FURN", "WEAP", "AMMO", "NPC_", "KEYM", "ALCH", "IDLM", "NOTE", "TERM", "COBJ", "SOUN", "TXST"];
    tags.extend(all.into_iter().chain(more).map(|tag| Tag(tag.as_bytes().try_into().unwrap())));
    let mut stage = Stage::new(&game, &[(MiscItem::TAG, Vec::new())]);
    stage.add(Some(0));
    let (base, thing) = (stage.bases[0], stage.theirs[0]);
    let mut seen = [0; 7];
    // SAFETY: the stand-in has the signature of `FindReferenceFor3D`, and gets the thing itself as its model.
    unsafe {
        game.with_replaced(0x1_4040_8580, same as *const c_void, |game| {
            for &tag in tags.iter() {
                let number = call!(game, 0x1_4015_37f0, fn(Tag) -> u32, tag);
                assert_ne!(number, 0, "{tag}");
                put(base, TYPE, number as u8);
                let theirs = call!(game, 0x1_403f_3420, fn(usize) -> u32, thing);
                let ours = match Lit::of(tag) {
                    Lit::Building => 1,
                    Lit::Furnishing => 2,
                    Lit::Person => 3,
                    Lit::Gear => 4,
                    Lit::Item => 5,
                    Lit::Other => 6,
                };
                assert_eq!(ours, theirs, "{tag}");
                seen[ours as usize] += 1;
            }
        });
    }
    assert!(seen[1..].iter().all(|&count| count > 0));
}

#[test]
#[ignore = "needs the game's executable"]
fn things_are_outside_the_same() {
    /// Where a cell has its flags and its world, and a form its own flags.
    const CELL_FLAGS: usize = 0x40;
    const WORLD: usize = 0xc8;
    const FLAGS: usize = 0x10;
    const WORLD_NUMBER: u32 = 0x900;
    let game = alone();
    let mut counts = [0; 2];
    for choice in 0..64_u32 {
        let has = |bit: u32| choice & 1 << bit != 0;
        let mut stage = Stage::new(&game, &[(MiscItem::TAG, Vec::new())]);
        let thing = stage.add(Some(0));
        let is_room = u16::from(has(0));
        let flags = field(b"DATA", &is_room.to_le_bytes());
        let cell = game.load_form(Cell::TAG, 131, &flags).address;
        assert_eq!(get::<u16>(cell, CELL_FLAGS) & 1, is_room);
        put(cell, WORLD, usize::from(has(1)) * stage.bases[0]);
        if has(2) {
            put(stage.theirs[thing], CELL, cell);
        }
        let own = [has(3), has(4), has(5)];
        let bits = [5, 14, 11].into_iter().zip(own).fold(0, |all, (bit, is_set)| all | u32::from(is_set) << bit);
        put(stage.theirs[thing], FLAGS, get::<u32>(stage.theirs[thing], FLAGS) | bits);
        let ours = stage.ours.get_mut(stage.keys[thing]).unwrap();
        ours.flags |= bits;
        ours.cell = has(2).then(|| FormId(if has(1) { 0x901 } else { 0x902 }).link().unwrap());
        let theirs = call!(game, 0x1_403f_5360, fn(usize) -> bool, stage.theirs[thing]);
        // A cell is in the world whose group has it. The other one is in none.
        let inside = group(1, WORLD_NUMBER, &[record(Cell::TAG, 0x901, &flags)]);
        let forms = load(&[record(World::TAG, WORLD_NUMBER, &[]), inside, record(Cell::TAG, 0x902, &flags)]);
        assert_eq!(stage.ours.is_outside(stage.keys[thing], &forms), theirs, "{choice:b}");
        counts[usize::from(theirs)] += 1;
    }
    assert!(counts.iter().all(|&count| count > 1));
}
