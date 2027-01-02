//! Lists that forms have: what is in a container, what a faction thinks of others, packages, animations and spells.

use std::{
    collections::BTreeMap,
    ffi::c_void,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use f4_ai::combat::state::ConfidenceLevels;
use f4_core::random::Random;
use f4_formats::plugin::{Header, Tag};
use f4_forms::{
    Any, FormId, FormType, Forms, Link,
    faction::Reaction,
    furnishing::{Container, IdleAnimations, IdleMarker},
    item::{Contents, MiscItem},
    leveled::LeveledSpell,
    list::{FormList, reactions},
    load_order::{Plugin, Slot},
    package::Package,
    person::{Person, SpecialPackages},
    quest::Quest,
};
use f4_oracle::game::Game;

use super::{
    FLAGS, ID, Object, alone, call, memory, read,
    samples::{SAMPLES, can_be_alone},
    write,
};

pub const STAND_INS: [(usize, *const c_void); 2] =
    [(0x1_40d7_1320, has_idle as *const c_void), (0x1_405a_9450, fits_idle as *const c_void)];

/// A bit for each animation by its number: whether somebody has it, and whether its conditions are met.
static HAS_IDLE: AtomicU32 = AtomicU32::new(0);
static FITS_IDLE: AtomicU32 = AtomicU32::new(0);

extern "win64" fn has_idle(_: Object, idle: Object) -> bool {
    HAS_IDLE.load(Relaxed) >> read::<u32>(idle, ID) & 1 != 0
}

extern "win64" fn fits_idle(idle: Object, _: Object, _: Object, _: bool) -> bool {
    FITS_IDLE.load(Relaxed) >> read::<u32>(idle, ID) & 1 != 0
}

/// A field of a record with numbers.
fn numbers(tag: &[u8; 4], numbers: &[u32]) -> Vec<u8> {
    let bytes: Vec<u8> = numbers.iter().flat_map(|number| number.to_le_bytes()).collect();
    [tag, &(bytes.len() as u16).to_le_bytes()[..], &bytes].concat()
}

/// Forms of a plugin that is made here, whose numbers stay as they are.
fn forms(records: &[(Tag, u32, u32, Vec<u8>)]) -> Forms {
    let plugin = Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let mut contents = [&b"TES4"[..], &[0; 20]].concat();
    for (tag, id, flags, data) in records {
        let head = [data.len() as u32, *flags, *id, 0, 131].map(u32::to_le_bytes);
        contents.extend([&tag.0, head.as_flattened(), data].concat());
    }
    let mut forms = Forms::default();
    forms.load(&plugin, &contents, None).unwrap();
    forms
}

/// A form of the game that is ready for use.
fn make(game: &Game, tag: Tag, id: u32) -> Object {
    const IS_LINKED: u32 = 1 << 3;
    let form = game.create_form(tag).unwrap().address;
    write(form, ID, id);
    write(form, FLAGS, read::<u32>(form, FLAGS) | IS_LINKED);
    form
}

/// A list of addresses for the game.
fn addresses(list: &[Object]) -> Object {
    let place = memory(list.len() * 8 + 8);
    list.iter().enumerate().for_each(|(at, &item)| write(place, at * 8, item));
    place
}

#[test]
#[ignore = "needs the game's executable and files"]
fn containers_hold_the_same() {
    const HAS: usize = 0x1_4014_eff0;
    const COUNT: usize = 0x1_4014_f110;
    const WEIGHT: usize = 0x1_4014_f090;
    const IS_CAP: usize = 0x1_4014_f320;
    const CREATE: usize = 0x1_4014_e520;
    const DELETED: u32 = 0x20;
    const ITEMS: u32 = 8;

    let game = alone();
    let mut random = Random::new(10);
    let weights: Vec<f32> = (0..ITEMS).map(|_| random.between(0.0, 50.0)).collect();
    let data = |id: u32| numbers(b"DATA", &[0, weights[id as usize - 1].to_bits()]);
    let flags = |id: u32| if id.is_multiple_of(4) { DELETED } else { 0 };
    // The second plugin deletes some.
    let mut records: Vec<_> = (1..=ITEMS).map(|id| (MiscItem::TAG, id, 0, data(id))).collect();
    records.extend((1..=ITEMS).filter(|&id| flags(id) != 0).map(|id| (MiscItem::TAG, id, flags(id), Vec::new())));
    let ours = forms(&records);
    let theirs: Vec<Object> = (1..=ITEMS)
        .map(|id| {
            let form = game.load_form(MiscItem::TAG, 131, &data(id)).address;
            write(form, ID, id);
            write(form, FLAGS, read::<u32>(form, FLAGS) | flags(id));
            form
        })
        .collect();

    for _ in 0..3_000 {
        let held: Vec<(u32, i32)> =
            (0..random.below(6)).map(|_| (random.below(ITEMS) + 1, random.integer_between(-3, 20))).collect();
        let fields = held.iter().flat_map(|&(id, count)| numbers(b"CNTO", &[id, count.cast_unsigned()]));
        let container = forms(&[(Container::TAG, 0x900, 0, fields.collect())]);
        let contents: &Contents = &container.containers.get(FormId(0x900)).unwrap().data.contents;

        let list = memory(0x20);
        call!(game, CREATE, fn(Object) -> Object, list);
        let items: Vec<Object> = held
            .iter()
            .map(|&(id, count)| {
                let item = memory(0x18);
                write(item, 0, count);
                write(item, 8, theirs[id as usize - 1]);
                item
            })
            .collect();
        write(list, 8, addresses(&items));
        write(list, 0x10, items.len() as u32);

        for (place, &form) in theirs.iter().enumerate() {
            let item = Link::<Any>::new(FormId(place as u32 + 1));
            assert_eq!(contents.has(item), call!(game, HAS, fn(Object, Object) -> bool, list, form));
            assert_eq!(contents.count_of(item), call!(game, COUNT, fn(Object, Object) -> i32, list, form));
        }
        let weight = contents.weight(&ours, |id| ours.misc_items.get(id).unwrap().data.item.worth.weight);
        assert_eq!(weight.to_bits(), call!(game, WEIGHT, fn(Object) -> f32, list).to_bits(), "{held:?}");
    }
    for id in 0..0x20 {
        write(theirs[0], ID, id);
        assert_eq!(FormId(id) == FormId::CAP, call!(game, IS_CAP, fn(Object) -> bool, theirs[0]));
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_can_be_carried() {
    const CAN_HOLD: usize = 0x1_4014_f2a0;

    let samples = &*SAMPLES;
    let game = alone();
    let mut counts: BTreeMap<(Tag, bool), usize> = BTreeMap::new();
    for raw in samples.of(can_be_alone) {
        let theirs = call!(game, CAN_HOLD, fn(Object) -> bool, raw.load(&game));
        assert_eq!(samples.forms.can_be_carried(raw.id), theirs, "{} {}", raw.tag, raw.id);
        *counts.entry((raw.tag, theirs)).or_default() += 1;
    }
    let of = |tag: &[u8; 4], can: bool| counts.get(&(Tag(*tag), can)).copied().unwrap_or(0);
    println!(
        "lamps {:?}, what flies {:?}",
        [of(b"LIGH", true), of(b"LIGH", false)],
        [of(b"PROJ", true), of(b"PROJ", false)]
    );
    assert!(of(b"LIGH", false) > 0 && of(b"PROJ", false) > 0 && of(b"WEAP", true) > 0 && of(b"STAT", false) > 0);
}

#[test]
#[ignore = "needs the game's executable"]
fn lamps_and_shots_say_whether_they_can_be_carried() {
    const CAN_HOLD: usize = 0x1_4014_f2a0;
    /// A type, where its forms have their flags in the game, and the field with them, its size and their place.
    type Place = (Tag, usize, Tag, usize, usize);
    const PLACES: [Place; 2] =
        [(Tag(*b"LIGH"), 0x154, Tag(*b"DATA"), 48, 12), (Tag(*b"PROJ"), 0xC0, Tag(*b"DNAM"), 93, 0)];

    let game = alone();
    let mut random = Random::new(11);
    for (tag, offset, field, size, at) in PLACES {
        let form = game.create_form(tag).unwrap().address;
        for _ in 0..200 {
            let flags = random.number();
            write(form, offset, flags);
            let mut data = vec![0; size];
            data[at..at + 4].copy_from_slice(&flags.to_le_bytes());
            let data = [&field.0, &(size as u16).to_le_bytes()[..], &data].concat();
            let ours = forms(&[(tag, 0x900, 0, data)]);
            let theirs = call!(game, CAN_HOLD, fn(Object) -> bool, form);
            assert_eq!(ours.can_be_carried(FormId(0x900)), theirs, "{tag} {flags:#x}");
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn factions_think_the_same_of_others() {
    const CREATE: usize = 0x1_4016_5250;
    const LIKING: usize = 0x1_4016_59e0;
    const IN_FIGHT: usize = 0x1_4016_5ba0;
    const SET_LIKING: usize = 0x1_4016_5850;
    const CHANGE_LIKING: usize = 0x1_4016_5a20;
    const SET_IN_FIGHT: usize = 0x1_4016_5be0;
    const LIST: usize = 8;
    type Change = fn(&mut Vec<Reaction>, Link<Any>, i32);

    let game = alone();
    let others: Vec<Object> = (1..=5).map(|id| make(&game, Tag(*b"FACT"), id)).collect();
    let mut random = Random::new(12);
    for _ in 0..1_000 {
        let theirs = memory(0x28);
        call!(game, CREATE, fn(Object) -> Object, theirs);
        let mut ours: Vec<Reaction> = Vec::new();
        for _ in 0..20 {
            let place = random.below(others.len() as u32) as usize;
            let (to, form) = (Link::<Any>::new(FormId(place as u32 + 1)), others[place]);
            let value = random.integer_between(-2, 2);
            let (change, address): (Change, _) = match random.below(3) {
                0 => (reactions::set_liking, SET_LIKING),
                1 => (reactions::change_liking, CHANGE_LIKING),
                _ => (reactions::set_in_fight, SET_IN_FIGHT),
            };
            change(&mut ours, to, value);
            call!(game, address, fn(Object, Object, i32), theirs, form, value);

            let mut list = Vec::new();
            let mut node = theirs + LIST;
            while node != 0 {
                let item: Object = read(node, 0);
                if item != 0 {
                    list.push((read::<u32>(read(item, 0), ID), read::<i32>(item, 8), read::<i32>(item, 12)));
                }
                node = read(node, 8);
            }
            let all = ours.iter().map(|reaction| (reaction.to.unwrap().id.0, reaction.reaction, reaction.in_fight));
            assert_eq!(all.collect::<Vec<_>>(), list);
            assert_eq!(reactions::liking(&ours, to), call!(game, LIKING, fn(Object, Object) -> i32, theirs, form));
            assert_eq!(reactions::in_fight(&ours, to), call!(game, IN_FIGHT, fn(Object, Object) -> i32, theirs, form));
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn quests_use_the_same_packages() {
    const HAS_ONLY: usize = 0x1_404b_0960;
    const FITS: usize = 0x1_4014_5fb0;
    const KEEP: usize = 0x1_4014_6090;
    /// Where a list has its forms, and how many there are. Where a package has its quest.
    const LIST: usize = 0x20;
    const COUNT: usize = 0x30;
    const OWNER: usize = 0x70;
    const PACKAGE_NUMBER: u32 = 0x52;
    const QUESTS: [u32; 2] = [1, 2];
    const LISTS: u32 = 6;

    let game = alone();
    let quests = QUESTS.map(|id| make(&game, Quest::TAG, id));
    let mut random = Random::new(13);
    let (mut fitting, mut others) = (0, 0);
    for _ in 0..1_000 {
        let mut records: Vec<_> = QUESTS.iter().map(|&id| (Quest::TAG, id, 0, Vec::new())).collect();
        let mut made = BTreeMap::new();
        for id in 10..16 {
            let owner = random.below(4) as usize;
            let (tag, data) = match owner {
                3 => (MiscItem::TAG, Vec::new()),
                2 => (Package::TAG, Vec::new()),
                _ => (Package::TAG, numbers(b"QNAM", &[QUESTS[owner]])),
            };
            let form = make(&game, tag, id);
            if let (Package::TAG, Some(&quest)) = (tag, quests.get(owner)) {
                write(form, OWNER, quest);
            }
            records.push((tag, id, 0, data));
            made.insert(id, form);
        }
        let mut lists = Vec::new();
        for id in 20..20 + LISTS {
            let items: Vec<u32> = (0..random.below(4)).map(|_| 10 + random.below(6)).collect();
            let list = make(&game, FormList::TAG, id);
            write(list, LIST, addresses(&items.iter().map(|id| made[id]).collect::<Vec<_>>()));
            write(list, COUNT, items.len() as u32);
            records.push((FormList::TAG, id, 0, items.iter().flat_map(|&item| numbers(b"LNAM", &[item])).collect()));
            lists.push(list);
        }
        let ours = forms(&records);
        let link = |id: u32| Link::<FormList>::new(FormId(id));
        for (&quest, &their_quest) in QUESTS.iter().zip(&quests) {
            let quest = Link::<Quest>::new(FormId(quest));
            for (id, &theirs) in (20..).zip(&lists) {
                let list = &ours.get(link(id)).unwrap().data;
                let has_only = call!(game, HAS_ONLY, fn(Object, u32) -> bool, theirs, PACKAGE_NUMBER);
                assert_eq!(list.has_only(Package::TAG, &ours), has_only);
                let fits = call!(game, FITS, fn(Object, Object) -> bool, theirs, their_quest);
                assert_eq!(list.fits_quest(quest, &ours), fits);
                *(if fits { &mut fitting } else { &mut others }) += 1;
            }
            // One of them is no list, and one is missing.
            let mut theirs: Vec<Object> = lists.clone();
            (theirs[4], theirs[5]) = (made[&10], 0);
            let some = |id| Some(link(id));
            let mut packages = SpecialPackages {
                default: None,
                spectator: some(20),
                sees_body: some(21),
                guard_warns: some(22),
                enters_combat: some(23),
                follower_order: some(10),
                elevator: None,
            };
            packages.keep_for_quest(quest, &ours);
            let part = memory(0x40);
            theirs.iter().enumerate().for_each(|(place, &list)| write(part, 8 + place * 8, list));
            call!(game, KEEP, fn(Object, Object), part, their_quest);
            let kept = (0..6).map(|place| read::<Object>(part, 8 + place * 8)).map(|list| list != 0);
            let SpecialPackages { spectator, sees_body, guard_warns, enters_combat, follower_order, elevator, .. } =
                packages;
            let all = [spectator, sees_body, guard_warns, enters_combat, follower_order, elevator];
            assert_eq!(all.map(|list| list.is_some()).to_vec(), kept.collect::<Vec<_>>());
        }
    }
    println!("{fitting} fit, {others} do not");
    assert!(fitting > 1_000 && others > 1_000);
}

#[test]
#[ignore = "needs the game's executable"]
fn people_can_play_the_same_animations() {
    const IS_IN_ORDER: usize = 0x1_4014_0520;
    const IS_USABLE: usize = 0x1_4014_08a0;
    const PLAYABLE: usize = 0x1_4014_0990;
    /// Where a list has its flags, how many animations there are, and these.
    const PLACES: [usize; 3] = [8, 9, 0x10];

    let game = alone();
    let idles: Vec<Object> = (0..8)
        .map(|id| {
            let idle = memory(0x40);
            write(idle, ID, id);
            idle
        })
        .collect();
    let somebody = memory(0x100);
    let mut random = Random::new(14);
    for _ in 0..5_000 {
        let list: Vec<Option<u32>> =
            (0..random.below(6)).map(|_| (random.below(5) != 0).then(|| random.below(8))).collect();
        let flags = random.number() as u8;
        let ours = IdleAnimations {
            flags,
            list: list.iter().map(|idle| idle.map(|id| Link::new(FormId(id)))).collect(),
            ..IdleMarker::default().animations
        };
        let theirs = memory(0x20);
        write(theirs, PLACES[0], flags);
        write(theirs, PLACES[1], list.len() as u8);
        write(
            theirs,
            PLACES[2],
            addresses(&list.iter().map(|id| id.map_or(0, |id| idles[id as usize])).collect::<Vec<_>>()),
        );
        let [has, fits] = [(); 2].map(|()| random.number());
        HAS_IDLE.store(has, Relaxed);
        FITS_IDLE.store(fits, Relaxed);
        let can_play = |idle: Link<_>| (has & fits) >> idle.id.0 & 1 != 0;

        assert_eq!(flags & IdleAnimations::IS_IN_ORDER != 0, call!(game, IS_IN_ORDER, fn(Object) -> bool, theirs));
        let usable = call!(game, IS_USABLE, fn(Object, Object, Object) -> bool, theirs, somebody, 0);
        assert_eq!(ours.is_usable(can_play), usable, "{list:?}");
        let found = memory(0x20);
        let count = call!(game, PLAYABLE, fn(Object, Object, Object, Object) -> u32, theirs, somebody, 0, found);
        let found = (0..count as usize).map(|place| read::<u32>(read(read(found, 8), place * 8), ID));
        assert_eq!(ours.playable(can_play).map(|idle| idle.id.0).collect::<Vec<_>>(), found.collect::<Vec<_>>());
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_learn_the_same_spells() {
    const LEARN_LIST: usize = 0x1_4016_74b0;
    const LEARN_SHOUT: usize = 0x1_4016_7660;
    /// Where the game has the player, what they are made from, and where that has its spells.
    const PLAYER: usize = 0x1_45aa_4388;
    const BASE: usize = 0xE0;
    const SPELLS: usize = 0xE8;
    /// Where a list has shouts and leveled lists, and how many there are of each.
    const SHOUTS: (usize, usize) = (0x10, 0x20);
    const LISTS: (usize, usize) = (8, 0x1C);

    let game = alone();
    let records: Vec<_> = (1..=4).map(|id| (LeveledSpell::TAG, id, 0, Vec::new())).collect();
    let forms = forms(&records);
    let theirs: Vec<Object> = (1..=4)
        .map(|id| make(&game, LeveledSpell::TAG, id))
        .chain((5..=8).map(|id| make(&game, Tag(*b"SHOU"), id)))
        .collect();
    let player = memory(0x200);
    let base = memory(0x200);
    write(player, BASE, base);
    // SAFETY: the game has a pointer to the player there.
    let old = unsafe { game.global::<Object>(PLAYER).replace(player) };
    let mut random = Random::new(15);
    for round in 0..500 {
        let is_player = round % 3 == 0;
        let mut ours = Person::default();
        let list = if is_player { base + SPELLS } else { memory(0x20) };
        write(list, 8, 0_usize);
        for _ in 0..8 {
            let place = random.below(theirs.len() as u32) as usize;
            let spell = Link::<Any>::new(FormId(place as u32 + 1));
            let learn = if place < 4 { LEARN_LIST } else { LEARN_SHOUT };
            let is_new = call!(game, learn, fn(Object, Object) -> bool, list, theirs[place]);
            assert_eq!(ours.teach(spell, is_player, &forms), is_new, "{spell:?}");
            let data: Object = read(list, 8);
            let all = [(LISTS, true), (SHOUTS, false)].map(|((items, count), is_list)| {
                let count = if data == 0 { 0 } else { read::<u32>(data, count) as usize };
                let theirs =
                    (0..count).map(|place| read::<u32>(read(read(data, items), place * 8), ID)).collect::<Vec<_>>();
                let ours = ours.spells.iter().flatten().map(|spell| spell.id.0).filter(|id| (*id < 5) == is_list);
                (ours.collect::<Vec<_>>(), theirs)
            });
            all.into_iter().for_each(|(ours, theirs)| assert_eq!(ours, theirs));
        }
    }
    // SAFETY: as above.
    unsafe { *game.global::<Object>(PLAYER) = old };
}

#[test]
#[ignore = "needs the game's executable"]
fn people_flee_at_the_same_odds() {
    const LEVEL: usize = 0x1_4014_cb20;
    const BETWEEN: usize = 0x1_4014_cb50;

    let game = alone();
    // The values of the original's settings, as no file has changed them.
    let levels = ConfidenceLevels::default();
    for confidence in 0..=u8::MAX {
        let theirs = call!(game, LEVEL, fn(u8) -> f32, confidence);
        assert_eq!(levels.of(confidence).to_bits(), theirs.to_bits(), "{confidence}");
    }
    let mut random = Random::new(17);
    let whole = (-2..7).map(|confidence| confidence as f32);
    for confidence in whole.chain((0..10_000).map(|_| random.between(-1.0, 5.0))) {
        let theirs = call!(game, BETWEEN, fn(f32) -> f32, confidence);
        assert_eq!(levels.between(confidence).to_bits(), theirs.to_bits(), "{confidence}");
    }
}
