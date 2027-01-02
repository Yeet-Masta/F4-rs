//! The levels of people and places, and the areas that say them.

use std::ffi::c_void;

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    Form, FormId, FormType, Forms, Link,
    cell::Cell,
    levels::{LevelSettings, LevelVariation},
    person::Person,
    placed::PlacedPerson,
    territory::{NO_ZONE, Surroundings, Territories},
    world::World,
    world_location::WorldLocation,
    zone::EncounterZone,
    zone_state::{RespawnFactors, RespawnSettings, ZoneState},
};
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};

use crate::{
    compare,
    draws::{LEVELS, with_player},
    each_record, field,
    labels::make_labels,
    number_field,
    numbered::{GameForms, Numbered, forms, forms_of, records},
    people,
    placed::prepare_for_placed,
    read,
};

/// Where areas have what happened in them: the hours when the player left and came, when it was reset, and the level.
const ZONE_STATE: usize = 0x38;
const ZONE_LEVEL: usize = 0x44;
/// Where all forms have their flags, and the one of those that know all others.
const FLAGS: usize = 0x10;
const IS_FINISHED: u32 = 1 << 3;

/// Writes a part of a form.
fn write<T>(form: &GameForm, offset: usize, value: T) {
    // SAFETY: the callers name places of the original's classes that have this type.
    unsafe { ((form.address + offset) as *mut T).write_unaligned(value) };
}

/// Cuts forms like this one off the list of changes that the game saves, which it does not have here.
pub fn cut_off_saves(game: &mut Game, form: &GameForm) {
    extern "win64" fn nothing() {}
    // SAFETY: all forms have `AddChange` there in the table of their functions, and nobody uses its result.
    unsafe {
        let add_change: usize = GameForm { address: form.get(0) }.get(0x68);
        game.replace(add_change, nothing as *const c_void);
    }
}

/// The records of a type that the owner's plugins have, as the port and as the game read them.
fn each_form<T: FormType>(mut action: impl FnMut(&T, &GameForm)) -> usize {
    let mut records = Vec::new();
    each_record(
        |tag| tag == T::TAG,
        |record| {
            if record.tag == T::TAG {
                records.push((record.version, record.data().unwrap().into_owned()));
            }
        },
    );
    for (version, data) in &records {
        let theirs = game().load_form(T::TAG, *version, data);
        action(&read::<T>(*version, data, None).data, &theirs);
    }
    records.len()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn people_have_the_same_level_beside_the_player() {
    const LEVEL: usize = 0x1_4014_97f0;
    const ACTOR_DATA: usize = 0x68;

    make_labels();
    let mut random = Random::new(1);
    let compare = |ours: &Person, theirs: &GameForm| {
        with_player(&mut game(), |game, set_level| {
            for player_level in LEVELS {
                set_level(player_level);
                // SAFETY: the signature is that of the original.
                let level = unsafe { game.function::<unsafe extern "win64" fn(usize) -> u16>(LEVEL) };
                // SAFETY: the same.
                let theirs = unsafe { level(theirs.address + ACTOR_DATA) };
                assert_eq!(ours.stats.level_beside(player_level), theirs, "{:?} beside {player_level}", ours.stats);
            }
        });
    };
    let people: Vec<_> = records().iter().filter(|record| record.tag == Person::TAG).collect();
    for person in &people {
        let theirs = game().load_form(Person::TAG, 131, &person.data);
        compare(&forms().people.get(FormId(person.id)).unwrap().data, &theirs);
    }
    for _ in 0..500 {
        let level = random.number() as u16;
        let [least, highest] = [(); 2].map(|()| [0, random.below(100) as u16][random.below(2) as usize]);
        let numbers = [0x80, u32::from(level) << 16, u32::from(highest) << 16 | u32::from(least), 0, 0];
        let data = [people_least(), number_field(b"ACBS", &numbers)].concat();
        let theirs = game().load_form(Person::TAG, 131, &data);
        compare(&read::<Person>(131, &data, None).data, &theirs);
    }
    println!("{} people", people.len());
}

/// What every record of a person has.
fn people_least() -> Vec<u8> {
    (people::SPECIAL.least)(Person::TAG)
}

#[test]
#[ignore = "needs the game's executable and files"]
fn areas_have_the_same_level() {
    const CALCULATE: usize = 0x1_4037_2d70;

    make_labels();
    let mut zones = Vec::new();
    let count = each_form(|ours: &EncounterZone, theirs| zones.push((*ours, theirs.address)));
    let mut random = Random::new(1);
    for _ in 0..1000 {
        // The rank for the owner, the least level, the flags and the highest level.
        let numbers = [random.below(256), random.below(100), random.below(4), random.below(256)];
        let last = u32::from_le_bytes(numbers.map(|number| number as u8));
        let data = number_field(b"DATA", &[0, 0, last]);
        let theirs = game().load_form(EncounterZone::TAG, 131, &data);
        zones.push((read::<EncounterZone>(131, &data, None).data, theirs.address));
    }
    with_player(&mut game(), |game, set_level| {
        for seed in 0..20 {
            let settings: LevelSettings = game.settings(seed);
            for player_level in LEVELS {
                set_level(player_level);
                for &(ours, theirs) in &zones {
                    // SAFETY: the signature is that of the original.
                    let theirs = unsafe { game.function::<unsafe extern "win64" fn(usize) -> u16>(CALCULATE)(theirs) };
                    let context = || format!("{ours:?} beside {player_level}, settings {seed}");
                    assert_eq!(ours.level_for(player_level, &settings), theirs, "{}", context());
                }
            }
        }
        game.settings::<LevelSettings>(0);
    });
    println!("{count} areas");
    assert_ne!(count, 0);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn cells_of_worlds_have_the_same_level() {
    const LEVEL_OF_CELL: usize = 0x1_4049_80d0;

    make_labels();
    let mut worlds = Vec::new();
    each_form(|ours: &World, theirs| worlds.push((ours.levels.clone(), theirs.address)));
    let count = worlds.iter().filter(|(levels, _)| levels.is_some()).count();
    let mut random = Random::new(1);
    for _ in 0..30 {
        let [x, y] = [(); 2].map(|()| random.integer_between(-128, 128) as i8);
        let size = [(); 2].map(|()| random.below(9) as u8);
        let levels: Vec<_> = (0..size[0] * size[1]).map(|_| [0, 255, 1][random.below(3) as usize]).collect();
        let levels: Vec<_> = levels.into_iter().map(|level| level.min(random.below(12) as u8)).collect();
        let head = field(Tag(*b"WLEV"), &[x as u8, y as u8, size[0], size[1]]);
        let data = [head, field(Tag(*b"WLEV"), &levels)].concat();
        let theirs = game().load_form(World::TAG, 131, &data);
        worlds.push((read::<World>(131, &data, None).data.levels, theirs.address));
    }
    let mut compared = 0;
    with_player(&mut game(), |game, set_level| {
        for seed in 0..5 {
            let settings: LevelSettings = game.settings(seed);
            for (levels, theirs) in &worlds {
                let Some(levels) = levels else { continue };
                let [west, north] = levels.first.map(i32::from);
                let [width, height] = levels.size.map(i32::from);
                for (x, y) in (0..width + 3).flat_map(|x| (0..height + 3).map(move |y| (west + x, north - y))) {
                    let player_level = LEVELS[random.below(LEVELS.len() as u32) as usize];
                    set_level(player_level);
                    // SAFETY: the signature is that of the original. What is to the west or the north of the cells would
                    // be read from before its list, so that is not asked.
                    let theirs = unsafe {
                        game.function::<unsafe extern "win64" fn(usize, i32, i32) -> u32>(LEVEL_OF_CELL)(*theirs, x, y)
                    };
                    let ours = levels.level_for([x, y], player_level, &settings);
                    assert_eq!(ours, theirs as u16, "{x}, {y} beside {player_level}, settings {seed}");
                    compared += 1;
                }
            }
        }
        game.settings::<LevelSettings>(0);
    });
    println!("{count} worlds with levels, {compared} cells");
    assert_ne!(compared, 0);
}

#[test]
#[ignore = "needs the game's executable"]
fn areas_change_the_same_way() {
    const FACTORS: [usize; 2] = [0x1_459d_6ca8, 0x1_459d_6ce0];
    /// Where globals have their value, and locations whether their enemies are gone.
    const VALUE: usize = 0x30;
    const IS_CLEARED: usize = 0x134;
    const LOCATION: usize = 0x28;
    const HOURS: usize = 0x1_40d1_db40;
    const CELL_LEFT_AT: usize = 0x1_403b_32c0;

    thread_local! {
        static NOW: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }
    /// Stands in for the calendar, and for the hour when the player left a cell.
    extern "win64" fn now() -> u32 {
        NOW.get()
    }

    make_labels();
    let mut game = game();
    let zone = game.load_form(EncounterZone::TAG, 131, &[]);
    cut_off_saves(&mut game, &zone);
    let location = game.load_form(WorldLocation::TAG, 131, &[]);
    let globals = [(); 2].map(|()| game.load_form(Tag(*b"GLOB"), 131, &[]));
    let mut random = Random::new(1);
    let mut counts = [0; 2];
    for seed in 0..300 {
        let flags = random.below(4);
        let data = number_field(b"DATA", &[0, 0, 20 << 8 | flags << 16]);
        let zone = game.load_form(EncounterZone::TAG, 131, &data);
        let ours = read::<EncounterZone>(131, &data, None).data;
        let is_cleared = match random.below(3) {
            0 => None,
            other => Some(other == 1),
        };
        write(&zone, LOCATION, is_cleared.map_or(0, |_| location.address));
        write(&location, IS_CLEARED, is_cleared == Some(true));
        let is_cleared = is_cleared == Some(true);
        let factors = [(); 2].map(|()| [0.5, 1.0, 2.0, -1.0, f32::NAN][random.below(5) as usize]);
        let factors = (random.below(2) == 0).then_some(factors);
        for (place, global) in globals.iter().enumerate() {
            write(global, VALUE, factors.map_or(0.0, |factors| factors[place]));
            // SAFETY: the game has a pointer there.
            unsafe { *game.global::<usize>(FACTORS[place]) = factors.map_or(0, |_| global.address) };
        }
        let factors = factors.map(|[usual, if_cleared]| RespawnFactors { usual, if_cleared });
        let settings: RespawnSettings = game.settings(seed);
        let mut state = ZoneState::default();
        let mut hour = random.below(3);
        for _ in 0..40 {
            hour += random.below(120);
            NOW.set(hour);
            let player_level = random.below(60) as u16;
            let step = random.below(4);
            type Set = unsafe extern "win64" fn(usize, u32);
            // SAFETY: the signatures are those of the originals.
            unsafe {
                match step {
                    0 => {
                        state.left_at = hour;
                        game.function::<Set>(0x1_4037_2c90)(zone.address, hour);
                    }
                    1 => {
                        state.enter(hour, is_cleared, &settings, factors);
                        game.function::<Set>(0x1_4037_2cb0)(zone.address, hour);
                    }
                    2 => {
                        state.choose_level(&ours, player_level, &LevelSettings::default());
                        with_player(&mut game, |game, set_level| {
                            set_level(player_level);
                            game.function::<unsafe extern "win64" fn(usize)>(0x1_4037_2df0)(zone.address);
                        });
                    }
                    _ => {
                        state.reset();
                        let reset = game.function::<unsafe extern "win64" fn(usize, u32, usize)>(0x1_413a_66a0);
                        reset(0, 0, zone.address);
                    }
                }
                let theirs: ([u32; 3], u16) = zone.get(ZONE_STATE);
                let expected = ([state.left_at, state.entered_at, state.reset_at], state.level);
                assert_eq!(expected, theirs, "step {step}, settings {seed}");
                let is_over = game.with_replaced(HOURS, now as *const c_void, |game| {
                    game.function::<unsafe extern "win64" fn(usize) -> bool>(0x1_4037_2e30)(zone.address)
                });
                assert_eq!(state.is_over(&ours, hour, is_cleared, &settings, factors), is_over, "{state:?} {seed}");
                let cell_left_at = [0, hour, state.reset_at][random.below(3) as usize];
                NOW.set(cell_left_at);
                let is_newer = game.with_replaced(CELL_LEFT_AT, now as *const c_void, |game| {
                    game.function::<unsafe extern "win64" fn(usize, usize) -> bool>(0x1_4037_2d10)(zone.address, 0)
                });
                assert_eq!(state.is_newer_than(cell_left_at), is_newer, "{state:?} {cell_left_at}");
                counts[usize::from(is_over)] += 1;
            }
        }
    }
    game.settings::<RespawnSettings>(0);
    for place in FACTORS {
        // SAFETY: as above.
        unsafe { *game.global::<usize>(place) = 0 };
    }
    assert!(counts.iter().all(|count| *count > 100), "{counts:?}");
}

/// How many forms of each type are made up for the next test, and their first numbers.
const WORLDS: std::ops::Range<u32> = 0x1000..0x100c;
const LOCATIONS: std::ops::Range<u32> = 0x2000..0x2030;
const ZONES: std::ops::Range<u32> = 0x3000..0x3018;
const CELLS: std::ops::Range<u32> = 0x4000..0x4060;

/// Worlds, locations, areas and cells that often say where they belong, and often do not.
fn made_up_places(random: &mut Random) -> Vec<Numbered> {
    let any = |random: &mut Random, ids: std::ops::Range<u32>| ids.start + random.below(ids.end - ids.start);
    let maybe = |random: &mut Random, tag: &[u8; 4], ids: std::ops::Range<u32>, odds: u32| {
        let id = any(random, ids);
        if random.below(odds) == 0 { number_field(tag, &[id]) } else { Vec::new() }
    };
    let zone = |random: &mut Random| {
        let zone = maybe(random, b"XEZN", ZONES, 3);
        if random.below(8) == 0 { number_field(b"XEZN", &[NO_ZONE.0]) } else { zone }
    };
    let mut records = Vec::new();
    for id in WORLDS {
        let mut data = [zone(random), maybe(random, b"XLCN", LOCATIONS, 2)].concat();
        if random.below(2) == 0 {
            let levels: Vec<_> = (0..16).map(|_| random.below(10) as u8).collect();
            // Four by four cells from -2 to the east and from 1 to the south.
            data.extend([field(Tag(*b"WLEV"), &[0xfe, 1, 4, 4]), field(Tag(*b"WLEV"), &levels)].concat());
        }
        records.push(Numbered::new(World::TAG, id, data));
    }
    for id in LOCATIONS {
        let mut data = Vec::new();
        if id > LOCATIONS.start {
            // Only earlier ones, so that none is a part of itself.
            data.extend(maybe(random, b"PNAM", LOCATIONS.start..id, 2));
        }
        for _ in 0..random.below(3) {
            let tag = [b"LCEC", b"LCEC", b"RCEC"][random.below(3) as usize];
            let cells = [(); 3].map(|()| {
                let [x, y] = [(); 2].map(|()| random.integer_between(-2, 2) as u32);
                x << 16 | y & 0xffff
            });
            data.extend(number_field(tag, &[&[any(random, WORLDS)][..], &cells].concat()));
        }
        records.push(Numbered::new(WorldLocation::TAG, id, data));
    }
    for id in ZONES {
        let location = if random.below(4) == 0 { 0 } else { any(random, LOCATIONS) };
        let last = random.below(60) << 8 | random.below(4) << 16 | random.below(100) << 24;
        records.push(Numbered::new(EncounterZone::TAG, id, number_field(b"DATA", &[0, location, last])));
    }
    for id in CELLS {
        let is_room = random.below(2) as u8;
        let data = [
            field(Tag(*b"DATA"), &[is_room, 0]),
            number_field(b"XCLC", &[0, 0, 0]),
            zone(random),
            maybe(random, b"XLCN", LOCATIONS, 2),
        ];
        records.push(Numbered::new(Cell::TAG, id, data.concat()));
    }
    records
}

/// A plugin with these records, which has most of the cells in worlds.
fn with_cells_in_worlds(records: &[Numbered], random: &mut Random) -> Vec<u8> {
    /// The kind of a group with what is in a world.
    const IN_WORLD: u32 = 1;

    let in_group = |record: &Numbered, random: &mut Random| {
        let bytes = record.bytes();
        if record.tag != Cell::TAG || random.below(4) == 0 {
            return bytes;
        }
        let world = WORLDS.start + random.below(WORLDS.end - WORLDS.start);
        let head = [bytes.len() as u32 + 24, world, IN_WORLD, 0, 0].map(u32::to_le_bytes);
        [b"GRUP", head.as_flattened(), &bytes].concat()
    };
    records.iter().flat_map(|record| in_group(record, random)).collect()
}

/// The kinds of extra data for areas and locations.
const KINDS: [u8; 2] = [0x70, 0x89];

/// Links extra data of these [kinds](KINDS) to forms, where something has such data.
///
/// # Safety
///
/// There must be an `ExtraDataList` at the address.
unsafe fn link_extra_data(game: &Game, list: usize, links: [Option<usize>; 2]) {
    /// Where both kinds have the link.
    const LINK: usize = 0x18;
    for (link, kind) in links.into_iter().zip(KINDS) {
        let Some(link) = link else { continue };
        // SAFETY: the signature is that of the original, and the caller vouches for the list.
        let extra = unsafe { game.function::<unsafe extern "win64" fn(usize, u8) -> usize>(0x1_4004_36a0)(list, kind) };
        write(&GameForm { address: extra }, LINK, link);
    }
}

/// Lets the game read the records of [`made_up_places`], and links them as it does when it has read all plugins.
fn read_places(game: &mut Game, records: &[Numbered], forms: &Forms) -> GameForms {
    const NO_ZONE_PLACE: usize = 0x1_459d_6470;
    const FINISH_ZONE: usize = 0x1_4037_2bd0;

    // Locations look for the worlds of their cells while the game reads them.
    let worlds = GameForms::load_records(game, &records[..WORLDS.len()], |_| true);
    let mut game_forms =
        worlds.with_numbers(game, |game| GameForms::load_records(game, &records[WORLDS.len()..], |_| true));
    WORLDS.for_each(|id| game_forms.replace(id, &worlds.get(id).unwrap()));
    let no_zone = game.load_form(EncounterZone::TAG, 131, &[]);
    game_forms.replace(NO_ZONE.0, &no_zone);
    // SAFETY: the game has a pointer there.
    unsafe { *game.global::<usize>(NO_ZONE_PLACE) = no_zone.address };

    let address = |id: Option<FormId>| id.map(|id| game_forms.get(id.0).unwrap().address);
    let finish = |form: &GameForm| {
        // SAFETY: all forms have their flags there.
        write(form, FLAGS, unsafe { form.get::<u32>(FLAGS) } | IS_FINISHED);
    };
    for world in &forms.worlds {
        let theirs = game_forms.get(world.id.0).unwrap();
        let links = [world.data.encounter_zone.map(|zone| zone.id), world.data.location.map(|place| place.id)];
        write(&theirs, 0x228, links.map(|link| address(link).unwrap_or(0)));
        finish(&theirs);
    }
    for location in &forms.locations {
        let parent = address(location.data.parent.map(|parent| parent.id));
        write(&game_forms.get(location.id.0).unwrap(), 0x50, parent.unwrap_or(0));
    }
    game_forms.with_numbers(game, |game| {
        for id in ZONES {
            let zone = game_forms.get(id).unwrap();
            // SAFETY: the signature is that of the original.
            unsafe { game.function::<unsafe extern "win64" fn(usize)>(FINISH_ZONE)(zone.address) };
        }
    });
    for cell in &forms.cells {
        let theirs = game_forms.get(cell.id.0).unwrap();
        let links = [cell.data.encounter_zone.map(|zone| zone.id), cell.data.location.map(|place| place.id)];
        // SAFETY: cells have their extra data there.
        unsafe { link_extra_data(game, theirs.get(0x48), links.map(address)) };
        write(&theirs, 0xc8, address(cell.data.world.map(|world| world.id)).unwrap_or(0));
        finish(&theirs);
    }
    game_forms
}

thread_local! {
    /// The cell in which the game saved something that is in none.
    static SAVED_IN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The area and the level that the game finds for somebody.
fn area_and_level(game: &mut Game, person: &GameForm, is_varied: bool) -> (usize, u16) {
    const ZONE_OF_REFERENCE: usize = 0x1_4047_f420;
    const LEVEL_OF_REFERENCE: usize = 0x1_4047_f570;
    /// Where the table of a reference has the function for the cell in which it was saved.
    const SAVED_IN_FUNCTION: usize = 0x5f0;
    extern "win64" fn saved_in(_: usize) -> usize {
        SAVED_IN.get()
    }

    // SAFETY: the signatures are those of the originals.
    unsafe {
        let function: usize = GameForm { address: person.get(0) }.get(SAVED_IN_FUNCTION);
        game.with_replaced(function, saved_in as *const c_void, |game| {
            let zone = game.function::<unsafe extern "win64" fn(usize) -> usize>(ZONE_OF_REFERENCE);
            let level = game.function::<unsafe extern "win64" fn(usize, bool) -> u16>(LEVEL_OF_REFERENCE);
            (zone(person.address), level(person.address, is_varied))
        })
    }
}

/// Puts somebody near a cell, in the game and in the port. `has` says whether they have an area and a location.
fn put_near(
    game: &Game,
    game_forms: &GameForms,
    cell: &Form<Cell>,
    (has, person): &([bool; 2], GameForm),
    random: &mut Random,
) -> Surroundings {
    let zone = has[0].then(|| [NO_ZONE.0, ZONES.start + random.below(5)][random.below(2) as usize]);
    let location = has[1].then(|| LOCATIONS.start + random.below(LOCATIONS.len() as u32));
    let links = [zone, location].map(|link| link.map(|id| game_forms.get(id).unwrap().address));
    // SAFETY: references have their extra data there.
    unsafe { link_extra_data(game, person.get(0x100), links) };
    // Nothing to the west or the north of the cells with levels, as above. Some are at the edge of a cell.
    let position = match random.below(3) {
        0 => [-0.5, -4096.5],
        1 => [4096.0, -0.25],
        _ => [random.between(-8192.0, 12000.0), random.between(-12000.0, 8191.0)],
    };
    write(person, 0xd0, position);
    let (has_cell, is_room) = (random.below(3) != 0, cell.data.flags & Cell::IS_ROOM != 0);
    let their_cell = game_forms.get(cell.id.0).unwrap().address;
    // The world of things without a cell is that of the one in which the game saved them.
    SAVED_IN.set(if is_room { 0 } else { their_cell });
    write(person, 0xb8, if has_cell { their_cell } else { 0 });
    Surroundings {
        zone: zone.map(|id| Link::new(FormId(id))),
        location: location.map(|id| Link::new(FormId(id))),
        cell: has_cell.then(|| Link::new(cell.id)),
        world: cell.data.world.filter(|_| !is_room),
        position,
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn places_are_in_the_same_areas() {
    const VARIATION: usize = 0x1_459d_9630;
    const ZONE_OF_CELL: usize = 0x1_403b_3420;
    const SEEDS: u32 = 20;

    prepare_for_placed();
    let id_of = |zone: Option<Link<EncounterZone>>| zone.map_or(FormId(0), |zone| zone.id);
    let mut counts = [0; 3];
    for seed in 1..=SEEDS {
        let mut random = Random::new(seed);
        let records = made_up_places(&mut random);
        let forms = forms_of(&with_cells_in_worlds(&records, &mut random));
        let territories = Territories::new(&forms);
        let mut game = game();
        let game_forms = read_places(&mut game, &records, &forms);
        // Somebody with an area and a location of their own, or with only one of them, or none.
        let people = [[false; 2], [true, false], [false, true], [true; 2]].map(|has: [bool; 2]| {
            let fields = [b"XEZN", b"XLCN"].into_iter().zip(has).filter(|(_, has)| *has);
            let fields = fields.flat_map(|(tag, _)| number_field(tag, &[7]));
            let data: Vec<_> = number_field(b"NAME", &[7]).into_iter().chain(fields).collect();
            (has, game.load_form(PlacedPerson::TAG, 131, &data))
        });
        let mut variation = LevelVariation::default();
        // SAFETY: the game has a number there.
        unsafe { *game.global::<u16>(VARIATION) = 0 };
        with_player(&mut game, |game, set_level| {
            let settings: LevelSettings = game.settings(seed - 1);
            for cell in &forms.cells {
                for person in &people {
                    let at = put_near(game, &game_forms, cell, person, &mut random);
                    let player_level = random.below(80) as u16;
                    set_level(player_level);
                    let state = ZoneState {
                        level: [0, random.below(50) as u16][random.below(2) as usize],
                        ..ZoneState::default()
                    };
                    ZONES.for_each(|id| write(&game_forms.get(id).unwrap(), ZONE_LEVEL, state.level));
                    let is_varied = random.below(2) == 0;
                    let (their_zone, their_level) = area_and_level(game, &person.1, is_varied);
                    let their_zone = game_forms.id(their_zone);
                    assert_eq!(id_of(territories.zone(at)), their_zone, "{at:?} seed {seed}");
                    let place = territories.place(at, |_| state);
                    let level = if is_varied {
                        variation.next_level(place, player_level, &settings)
                    } else {
                        place.level(player_level, &settings)
                    };
                    assert_eq!(level, their_level, "{at:?} {place:?} beside {player_level} seed {seed}");
                    counts[match their_zone {
                        FormId(0) => 0,
                        NO_ZONE => 1,
                        _ => 2,
                    }] += 1;
                }
                let theirs = game_forms.get(cell.id.0).unwrap();
                // SAFETY: the signature is that of the original.
                let theirs =
                    unsafe { game.function::<unsafe extern "win64" fn(usize) -> usize>(ZONE_OF_CELL)(theirs.address) };
                let ours = territories.zone_of_cell(Link::new(cell.id));
                assert_eq!(id_of(ours), game_forms.id(theirs), "{cell:?} seed {seed}");
            }
            game.settings::<LevelSettings>(0);
        });
    }
    println!("{counts:?} without an area, in none on purpose, and in one");
    assert!(counts.iter().all(|count| *count > 100), "{counts:?}");
}
