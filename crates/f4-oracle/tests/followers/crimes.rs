//! Crimes in saves: the owner's come back with the same bytes, and made-up ones are the same for the game.

use std::{
    collections::{BTreeMap, HashMap},
    ffi::c_void,
    sync::Mutex,
};

use f4_core::random::Random;
use f4_formats::save::Save;
use f4_forms::FormId;
use f4_gameplay::crime::{
    Crimes, Date, Now,
    saved::{Names, SavedCrime, SavedCrimes, packed},
};
use f4_save::{Part, Reader};
use f4_world::{ActorKey, ReferenceKey};
use slotmap::Key;

use super::{
    stage::{
        COUNT, NOW, Object, PEOPLE, World, apply, call, chance, id, key, loaded, lock, one_of, read, read_back, room,
        saved, seeds, stage, things, write, written,
    },
    stubs::with_stubs,
    teammates::{form_numbers, saves},
};

/// The day on which all of this happens, counted from the start of the game.
const TODAY: u32 = 77;

#[test]
#[ignore = "needs saves of the game"]
fn crimes_of_saves_come_back_with_the_same_bytes() {
    let mut count = 0;
    for (name, data) in saves() {
        let save = Save::read(&data).unwrap();
        let numbers = form_numbers(&save);
        let part = save.first.iter().chain(&save.second).chain(&save.third);
        let part = part.into_iter().find(|part| Part::from_number(part.number) == Some(Part::Processes)).unwrap();
        let mut reader = Reader::new(part.contents, &numbers, save.layout);
        let crimes = SavedCrimes::read(&mut reader, TODAY).unwrap();
        // Effects that end by themselves and other things of the processes may follow.
        let rest = reader.left();
        let mut numbers = form_numbers(&save);
        let mut writer = f4_save::Writer::new(&mut numbers);
        crimes.write(&mut writer);
        let bytes = writer.finish();
        assert!(bytes == part.contents[..part.contents.len() - rest], "{name}: other bytes");
        let kinds = crimes.lists.each_ref().map(Vec::len);
        println!("{name}: {kinds:?} crimes, next {}, {rest} bytes left", crimes.next_number);
        for crime in crimes.lists.iter().flatten() {
            assert!(crime.users as usize >= crime.witnesses.len(), "{crime:?}");
            assert!(crime.number < crimes.next_number, "{crime:?}");
            count += 1;
        }
        assert!(crimes.lists[6].is_empty());
        assert_eq!(rest, 0, "{name}");
    }
    println!("{count} crimes");
}

/// Everybody here, by number.
struct Everybody(HashMap<FormId, ReferenceKey>);

impl Names for Everybody {
    fn id(&self, reference: ReferenceKey) -> Option<FormId> {
        self.0.iter().find(|(_, known)| **known == reference).map(|(id, _)| *id)
    }
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        self.0.get(&id).copied()
    }
    fn actor(&self, id: FormId) -> Option<ActorKey> {
        let is_person = (0..PEOPLE).any(|place| super::stage::id(place) == id);
        is_person.then(|| self.0[&id].data().into())
    }
    fn date(&self, day: u32) -> Date {
        Date { year: 2288, month: day / 28, day: day % 28 + 1 }
    }
}

/// Where a crime of the game has what it saves.
mod place {
    pub const USERS: usize = 0;
    pub const KIND: usize = 4;
    pub const TARGET: usize = 8;
    pub const CRIMINAL: usize = 0xc;
    pub const IS_REPORTED: usize = 0x10;
    pub const LOOT: usize = 0x18;
    pub const LOOT_COUNT: usize = 0x20;
    pub const WITNESSES: usize = 0x28;
    pub const OWNER: usize = 0x40;
    pub const NUMBER: usize = 0x48;
    pub const GUARDS_RESPOND: usize = 0x4c;
    pub const DATE: usize = 0x50;
    pub const TIME: usize = 0x54;
    pub const FINE: usize = 0x58;
    pub const FACTION: usize = 0x60;
    pub const IS_KNOWN_FOR_GOOD: usize = 0x68;
    pub const COMMENTS: usize = 0x6a;
    pub const VALUE: usize = 0x6c;
    pub const WEIGHT: usize = 0x70;
    pub const IS_SETTLED: usize = 0x74;
    pub const DAY: usize = 0x78;
}

/// What the game's crime has in it.
fn there(crime: Object) -> SavedCrime {
    use place as at;
    let form = |object: Object| if object == 0 { FormId(0) } else { FormId(read(object, 0x14)) };
    let person = |handle: u32| things().key_of_handle(handle).map_or(FormId(0), |it| id(place_of(it)));
    let (first, count): (Object, u32) = (read(crime, at::WITNESSES), read(crime, at::WITNESSES + 0x10));
    SavedCrime {
        users: read(crime, at::USERS),
        kind: read(crime, at::KIND),
        is_reported: read(crime, at::IS_REPORTED),
        loot_count: read(crime, at::LOOT_COUNT),
        number: read(crime, at::NUMBER),
        guards_respond: read(crime, at::GUARDS_RESPOND),
        date: read(crime, at::DATE),
        time: read::<f32>(crime, at::TIME) - NOW,
        target: person(read(crime, at::TARGET)),
        criminal: person(read(crime, at::CRIMINAL)),
        loot: form(read(crime, at::LOOT)),
        owner: form(read(crime, at::OWNER)),
        witnesses: (0..count as usize).map(|place| person(read(first, place * 4))).collect(),
        fine: read(crime, at::FINE),
        faction: form(read(crime, at::FACTION)),
        is_known_for_good: read(crime, at::IS_KNOWN_FOR_GOOD),
        comments: read(crime, at::COMMENTS),
        is_settled: read(crime, at::IS_SETTLED),
        day: read(crime, at::DAY),
    }
}

fn place_of(person: ReferenceKey) -> usize {
    things().keys.iter().position(|&known| known == person).unwrap()
}

/// Gives a crime of the game what ours has.
fn put(crime: Object, saved: &SavedCrime, forms: &BTreeMap<FormId, Object>) {
    use place as at;
    let form = |id: FormId| forms.get(&id).copied().unwrap_or(0);
    let handle = |wanted: FormId| (0..COUNT).find(|&it| id(it) == wanted).map_or(0, |it| things().handles[it]);
    write(crime, at::USERS, saved.users);
    write(crime, at::KIND, saved.kind);
    write(crime, at::IS_REPORTED, saved.is_reported);
    write(crime, at::LOOT_COUNT, saved.loot_count);
    write(crime, at::NUMBER, saved.number);
    write(crime, at::GUARDS_RESPOND, saved.guards_respond);
    write(crime, at::DATE, saved.date);
    write(crime, at::TIME, saved.time + NOW);
    write(crime, at::TARGET, handle(saved.target));
    write(crime, at::CRIMINAL, handle(saved.criminal));
    write(crime, at::LOOT, form(saved.loot));
    write(crime, at::OWNER, form(saved.owner));
    let witnesses = room(saved.witnesses.len() / 2 + 1);
    saved.witnesses.iter().enumerate().for_each(|(place, &who)| write(witnesses, place * 4, handle(who)));
    write(crime, at::WITNESSES, witnesses);
    write(crime, at::WITNESSES + 8, saved.witnesses.len() as u32);
    write(crime, at::WITNESSES + 0x10, saved.witnesses.len() as u32);
    write(crime, at::FINE, saved.fine);
    write(crime, at::FACTION, form(saved.faction));
    write(crime, at::IS_KNOWN_FOR_GOOD, saved.is_known_for_good);
    write(crime, at::COMMENTS, saved.comments);
    write(crime, at::IS_SETTLED, saved.is_settled);
    write(crime, at::DAY, saved.day);
}

/// A number, and now and then one of the two ends of what fits.
fn any_number(random: &mut Random) -> u32 {
    one_of(random, &[0, 1, 2, 250, 70_000, u32::MAX])
}

fn any_crime(random: &mut Random, forms: &[FormId; 3], kind: u32) -> SavedCrime {
    let [loot, owner, faction] = *forms;
    let mut person = |one_in| if chance(random, one_in) { FormId(0) } else { id(random.below(PEOPLE as u32) as usize) };
    let (target, criminal) = (person(4), person(4));
    let day = random.below(500);
    let witnesses: Vec<FormId> = (0..PEOPLE).filter(|_| chance(random, 3)).map(id).collect();
    let loot = if chance(random, 2) { loot } else { FormId(0) };
    SavedCrime {
        users: witnesses.len() as u32 + random.below(3),
        kind,
        is_reported: chance(random, 2),
        loot_count: if loot == FormId(0) { 1 } else { any_number(random) },
        number: any_number(random),
        guards_respond: chance(random, 2),
        date: packed(Date { year: 2288, month: day / 28, day: day % 28 + 1 }),
        time: one_of(random, &[0.0, -0.5, -64.0]),
        target,
        criminal,
        loot,
        owner: one_of(random, &[owner, faction, FormId(0), id(3)]),
        witnesses,
        fine: any_number(random),
        faction: if chance(random, 2) { faction } else { FormId(0) },
        is_known_for_good: chance(random, 2),
        comments: one_of(random, &[0, 1, 300, u16::MAX]),
        is_settled: chance(random, 2),
        day,
    }
}

/// All forms that a crime can name.
static ALL: Mutex<BTreeMap<FormId, Object>> = Mutex::new(BTreeMap::new());

mod instead {
    use super::*;

    pub extern "win64" fn today(_: Object) -> u32 {
        TODAY
    }
    pub extern "win64" fn find_form(number: u32) -> Object {
        lock(&ALL).get(&FormId(number)).copied().unwrap_or(0)
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn crimes_have_the_same_bytes_in_saves() {
    const NEW: usize = 0x1_40f4_ff40;
    const SAVE: usize = 0x1_40f5_0a70;
    const LOAD: usize = 0x1_40f5_0dd0;
    const DAYS_PASSED: usize = 0x1_40d1_db00;
    const FIND_FORM: usize = 0x1_4015_2c90;
    const FORMS: [FormId; 3] = [FormId(0x920), FormId(0x921), FormId(0x922)];

    let mut game = stage();
    let forms: BTreeMap<FormId, Object> = {
        let tags =
            [f4_formats::plugin::Tag(*b"MISC"), f4_formats::plugin::Tag(*b"NPC_"), f4_formats::plugin::Tag(*b"FACT")];
        let all = FORMS.into_iter().zip(tags).map(|(id, tag)| {
            let form = game.create_form(tag).unwrap().address;
            write(form, 0x14, id.0);
            (id, form)
        });
        all.chain((0..COUNT).map(|place| (id(place), things().objects[place]))).collect()
    };
    lock(&ALL).clone_from(&forms);
    let stubs = [(DAYS_PASSED, instead::today as *const c_void), (FIND_FORM, instead::find_form as *const c_void)];
    let everybody = Everybody((0..COUNT).map(|place| (id(place), key(place))).collect());
    let now = Now { seconds: NOW, ..Now::default() };
    with_stubs(&mut game, &stubs, |game| {
        for seed in seeds(1500) {
            let mut random = Random::new(seed);
            let mut world = World::new(&mut random);
            world.things.iter_mut().for_each(|thing| thing.is_gone = false);
            apply(&world);
            let kind = random.below(6);
            let crime = any_crime(&mut random, &FORMS, kind);
            let theirs = room(0x11);
            call!(game, NEW, fn(Object) -> Object, theirs);
            put(theirs, &crime, &forms);
            let bytes = written(|buffer| call!(game, SAVE, fn(Object, Object), theirs, buffer));
            assert_eq!(saved(|writer| crime.write(writer)), bytes, "seed {seed}: {crime:?}");
            assert_eq!(loaded(&bytes, |reader| SavedCrime::read(reader, TODAY).unwrap()), crime, "seed {seed}");

            let back = room(0x11);
            call!(game, NEW, fn(Object) -> Object, back);
            read_back(&bytes, |buffer| call!(game, LOAD, fn(Object, Object), back, buffer));
            assert_eq!(there(back), crime, "seed {seed}");

            // As our rules know it, and back. What a save leaves out is as in the game.
            let ours = f4_gameplay::crime::Crime::load(&crime, now, &everybody).unwrap();
            assert_eq!((ours.value, ours.weight), (read(back, place::VALUE), read(back, place::WEIGHT)));
            let alarms = crime.users - crime.witnesses.len() as u32;
            assert_eq!(ours.save(alarms, now, &everybody), crime, "seed {seed}");
        }
    });
}

/// The lists of the game: reading them puts each crime in front of those before it.
#[test]
fn lists_turn_around() {
    let crime = |number| SavedCrime { number, kind: 1, ..SavedCrime::default() };
    let saved = SavedCrimes {
        next_number: 9,
        lists: [vec![], vec![crime(5), crime(3)], vec![], vec![], vec![], vec![], vec![]],
        ..SavedCrimes::default()
    };
    let nobody = Everybody(HashMap::new());
    let crimes = Crimes::load(&saved, Now::default(), &nobody);
    let lists = crimes.save(Now::default(), |_| 0, &nobody);
    assert_eq!(lists[1].iter().map(|crime| crime.number).collect::<Vec<_>>(), [3, 5]);
}
