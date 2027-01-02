//! People of a small made-up plugin come into the world, change and go.

use std::sync::Arc;

use f4_ai::{
    life::LifeState,
    values::{Known, Layer},
};
use f4_formats::plugin::Header;
use f4_forms::{
    Any, FormId, Forms, Link,
    load_order::{Plugin, Slot},
    person::PersonStats,
};
use f4_save::actor::Attention;
use f4_world::{
    Reference, ReferenceKey,
    cells::{Change, Place},
};

use super::{PERSON_OF_PLAYER, PLAYER};
use crate::{Engine, progress::News};

const SETTLER: FormId = FormId(0x801);
const RAIDER: FormId = FormId(0x802);
const ANY_RAIDER: FormId = FormId(0x803);
const RAIDERS: FormId = FormId(0x804);
const MUTANT: FormId = FormId(0x805);
const JUNK: FormId = FormId(0x806);
const LOOT: FormId = FormId(0x807);
const CHEST: FormId = FormId(0x808);
const SPELL: FormId = FormId(0x809);
/// Somebody with the level of the player, whose health follows from it, with their race and class.
const FOLLOWER: FormId = FormId(0x80a);
const RACE: FormId = FormId(0x80b);
const CLASS: FormId = FormId(0x80c);
/// The first number of references.
const FIRST: u32 = 0x1000;

fn field(tag: &[u8; 4], numbers: &[u32]) -> Vec<u8> {
    let data: Vec<u8> = numbers.iter().flat_map(|number| number.to_le_bytes()).collect();
    [&tag[..], &(data.len() as u16).to_le_bytes(), &data].concat()
}

fn record(tag: &[u8; 4], id: FormId, fields: &[Vec<u8>]) -> Vec<u8> {
    let data = fields.concat();
    let head = [data.len() as u32, 0, id.0, 0, 131].map(u32::to_le_bytes);
    [tag, head.as_flattened(), &data].concat()
}

/// The numbers of a person: flags, level, and what comes from templates.
fn numbers(flags: u32, level: u32, from_templates: u32) -> Vec<u8> {
    field(b"ACBS", &[flags, level << 16, 0, from_templates << 16, 0])
}

fn forms() -> Forms {
    let value = |known: Known, number: f32| field(b"PRPS", &[known.link().id.0, number.to_bits()]);
    let has = |what: FormId, count: u32| field(b"CNTO", &[what.0, count]);
    let all_parts = 0x1fff;
    let records = [
        record(b"TES4", FormId(0), &[]),
        record(b"MISC", JUNK, &[]),
        record(b"SPEL", SPELL, &[]),
        record(b"LVLI", LOOT, &[field(b"LVLO", &[1, JUNK.0, 3])]),
        record(b"NPC_", PERSON_OF_PLAYER, &[numbers(0, 1, 0), value(Known::Endurance, 5.0)]),
        record(b"NPC_", SETTLER, &[numbers(PersonStats::IS_ESSENTIAL, 4, 0), has(JUNK, 2), value(Known::Health, 40.0)]),
        record(b"NPC_", RAIDER, &[numbers(0, 7, 0), has(LOOT, 1), value(Known::Health, 70.0)]),
        record(b"NPC_", MUTANT, &[numbers(0, 9, 0), value(Known::Health, 90.0)]),
        record(b"LVLN", RAIDERS, &[field(b"LVLO", &[1, RAIDER.0, 1]), field(b"LVLO", &[1, MUTANT.0, 1])]),
        record(b"NPC_", ANY_RAIDER, &[numbers(0, 1, all_parts), field(b"TPLT", &[RAIDERS.0])]),
        record(b"RACE", RACE, &[]),
        record(b"CLAS", CLASS, &[]),
        record(
            b"NPC_",
            FOLLOWER,
            &[
                // A thousandth of what the level of the player is multiplied by stands for the level.
                numbers(PersonStats::HAS_AUTOMATIC_STATS | PersonStats::DEPENDS_ON_PLAYER, 1000, 0),
                field(b"RNAM", &[RACE.0]),
                field(b"CNAM", &[CLASS.0]),
                value(Known::Health, 30.0),
            ],
        ),
        record(b"CONT", CHEST, &[has(LOOT, 2)]),
    ];
    let plugin = Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &records.concat(), None).unwrap();
    forms
}

/// A game in which only the player is there.
fn engine() -> Engine {
    let mut engine = Engine { forms: Arc::new(forms()), ..Engine::default() };
    engine.begin_with_people(7);
    engine
}

/// Puts something into the world, as a cell does when it is read.
fn add(engine: &mut Engine, id: u32, base: FormId) -> ReferenceKey {
    let id = FormId(id);
    let mut reference = if base == CHEST { Reference::object(id) } else { Reference::actor(id) };
    reference.base = Some(Link::new(base));
    engine.references.add(reference).unwrap()
}

/// A cell, whichever it is.
fn cell() -> Place {
    Place::Room(Link::new(FormId(0x900)))
}

fn come(engine: &mut Engine, came: Vec<ReferenceKey>) {
    engine.let_people_follow(&[Change::Loaded { place: cell(), came, reset: None }]);
}

/// Takes all of them out of the world, as a cell does that is too far away.
fn leave(engine: &mut Engine, gone: Vec<ReferenceKey>) {
    for &key in &gone {
        engine.references.remove(key).unwrap();
    }
    engine.let_people_follow(&[Change::Unloaded { place: cell(), gone }]);
}

const HEALTH: Known = Known::Health;

#[test]
fn the_player_is_hurt_recovers_and_rises() {
    let mut engine = engine();
    let player = engine.player().unwrap();
    let health = HEALTH.link();
    // 80 + 5 for each point of endurance, and half of that for each level after the first, as the settings say it.
    let full = engine.value(player, health).unwrap();
    assert_eq!((engine.level(player), full), (Some(1), 50.0));
    engine.change_value(player, Layer::Damage, health, -20.0, None).unwrap();
    assert_eq!(engine.value(player, health), Some(30.0));
    assert!(!engine.is_dead(player));

    // The first level takes 1000 points.
    engine.change_value(player, Layer::Permanent, Known::Experience.link(), 999.0, None).unwrap();
    assert_eq!((engine.level(player), engine.people.perk_points), (Some(1), 0));
    engine.change_value(player, Layer::Permanent, Known::Experience.link(), 1.0, None).unwrap();
    assert_eq!((engine.level(player), engine.people.perk_points), (Some(2), 1));
    assert!(engine.people.news.contains(&News::Level(2)));
    // With the new level, they have more health, and all of it.
    let now = engine.value(player, health).unwrap();
    assert!(now > full);
    assert_eq!(engine.part_left(player, health), Some(1.0));

    engine.change_value(player, Layer::Damage, health, -1000.0, None).unwrap();
    assert!(engine.is_dead(player));
    engine.forget_news_of_people();
    assert!(engine.people.news.is_empty() && engine.people.deeds.is_empty());
}

#[test]
fn who_nobody_can_kill_falls_down_and_others_die() {
    let mut engine = engine();
    let keys = [add(&mut engine, FIRST, SETTLER), add(&mut engine, FIRST + 1, MUTANT)];
    come(&mut engine, keys.to_vec());
    let [settler, mutant] = keys.map(|key| engine.references.actor(key).unwrap());
    let health = HEALTH.link();
    assert_eq!([settler, mutant].map(|who| engine.value(who, health)), [Some(40.0), Some(90.0)]);
    engine.change_value(settler, Layer::Damage, health, -100.0, None).unwrap();
    engine.change_value(mutant, Layer::Damage, health, -89.0, None).unwrap();
    assert!(!engine.is_dead(mutant));
    // Nothing at all is left, but it is not less than that either.
    engine.change_value(mutant, Layer::Damage, health, -1.0, None).unwrap();
    assert_eq!(engine.life(settler), LifeState::EssentialDown);
    assert!(engine.life(mutant).is_dead_for_good());
    assert!(engine.people.levels.mind(mutant).is_some(), "bodies are thought about until they are gone");

    // A new life begins with the things that one had at first.
    engine.give_items(mutant.into(), JUNK, 4);
    engine.resurrect(mutant);
    assert_eq!(engine.count_items(mutant.into(), JUNK), Some(0));
    assert_eq!((engine.life(mutant), engine.value(mutant, health)), (LifeState::Alive, Some(90.0)));
}

#[test]
fn chance_decides_once_who_somebody_is_and_what_they_have() {
    let mut engine = engine();
    let all: Vec<_> = (0..50).map(|place| add(&mut engine, FIRST + place, ANY_RAIDER)).collect();
    come(&mut engine, all.clone());
    let health = |engine: &Engine, key| {
        let who = engine.references.actor(key).unwrap();
        engine.value(who, HEALTH.link()).unwrap()
    };
    let before: Vec<_> = all.iter().map(|&key| (health(&engine, key), engine.count_items(key, JUNK))).collect();
    // Only raiders have loot, and both kinds have come.
    for one in [(70.0, Some(3)), (90.0, Some(0))] {
        assert!(before.contains(&one), "{before:?}");
    }
    assert!(before.iter().all(|one| [(70.0, Some(3)), (90.0, Some(0))].contains(one)));

    leave(&mut engine, all);
    let again: Vec<_> = (0..50).map(|place| add(&mut engine, FIRST + place, ANY_RAIDER)).collect();
    come(&mut engine, again.clone());
    let after: Vec<_> = again.iter().map(|&key| (health(&engine, key), engine.count_items(key, JUNK))).collect();
    assert_eq!(after, before);
}

#[test]
fn people_who_left_are_as_they_were_and_others_as_their_record_says() {
    let mut engine = engine();
    let spell = Link::<Any>::new(SPELL);
    let key = add(&mut engine, FIRST, SETTLER);
    come(&mut engine, vec![key]);
    let who = engine.references.actor(key).unwrap();
    assert!(engine.add_spell(who, spell) && !engine.add_spell(who, spell));
    assert!(engine.give_items(key, JUNK, 5) && engine.remove_items(key, JUNK, 1));
    engine.change_value(who, Layer::Damage, HEALTH.link(), -10.0, None).unwrap();

    leave(&mut engine, vec![key]);
    assert!(engine.value(who, HEALTH.link()).is_none());
    let key = add(&mut engine, FIRST, SETTLER);
    come(&mut engine, vec![key]);
    let who = engine.references.actor(key).unwrap();
    assert_eq!(engine.value(who, HEALTH.link()), Some(30.0));
    assert_eq!(engine.count_items(key, JUNK), Some(6));
    assert!(engine.knows_spell(who, spell));

    // After a reset of the cell, nothing of that counts any more.
    leave(&mut engine, vec![key]);
    let key = add(&mut engine, FIRST, SETTLER);
    let reset = f4_world::cells::Reset { references: vec![key], ..Default::default() };
    engine.let_people_follow(&[Change::Loaded { place: cell(), came: vec![key], reset: Some(reset) }]);
    let who = engine.references.actor(key).unwrap();
    assert_eq!((engine.value(who, HEALTH.link()), engine.count_items(key, JUNK)), (Some(40.0), Some(2)));
    assert!(!engine.knows_spell(who, spell));
}

#[test]
fn nothing_is_left_of_a_hundred_people_who_are_gone() {
    let mut engine = engine();
    for round in 0..3 {
        let bases = [SETTLER, ANY_RAIDER, MUTANT, CHEST];
        let all: Vec<_> =
            (0..100).map(|place| add(&mut engine, FIRST + place, bases[place as usize % bases.len()])).collect();
        come(&mut engine, all.clone());
        for (place, &key) in all.iter().enumerate() {
            engine.give_items(key, JUNK, 1);
            if let Some(who) = engine.references.actor(key) {
                engine.change_value(who, Layer::Damage, HEALTH.link(), -(place as f32), None).unwrap();
                engine.add_spell(who, Link::new(SPELL));
                if place % 3 == 0 {
                    engine.kill(who, engine.player());
                }
            }
        }
        // Some are far away when they are deleted.
        if round == 1 {
            leave(&mut engine, all.clone());
            for (place, _) in all.iter().enumerate() {
                let bases = [SETTLER, ANY_RAIDER, MUTANT, CHEST];
                let key = add(&mut engine, FIRST + place as u32, bases[place % bases.len()]);
                come(&mut engine, vec![key]);
                engine.forget_person(key);
                engine.references.remove(key).unwrap();
            }
        } else {
            for &key in &all {
                engine.forget_person(key);
                engine.references.remove(key).unwrap();
            }
        }
        for (place, &key) in all.iter().enumerate() {
            let id = FormId(FIRST + place as u32);
            assert!(!engine.people.knows(key, id, &engine.references));
            assert!(engine.inventories.get(key).is_none());
        }
        let people = &engine.people;
        assert_eq!((people.present.len(), people.away.len()), (1, 0), "only the player is there");
        assert_eq!([people.values.len(), people.lives.len(), people.perks.len()], [1; 3]);
        assert!(people.levels.lists().members(Attention::Low).is_empty());
        assert_eq!([people.appeared.len(), people.spells.len()], [0; 2]);
    }
    assert!(engine.references.key(PLAYER).is_some());
}

#[test]
fn others_follow_the_level_of_the_player() {
    let mut engine = engine();
    let key = add(&mut engine, FIRST, FOLLOWER);
    come(&mut engine, vec![key]);
    let who = engine.references.actor(key).unwrap();
    assert_eq!((engine.level(who), engine.value(who, HEALTH.link())), (Some(1), Some(30.0)));
    // Something fixes the health that was worked out.
    engine.change_value(who, Layer::Damage, HEALTH.link(), -1.0, None).unwrap();
    engine.set_player_level(3);
    // Each level gives 5 points (`fNPCHealthLevelBonus`), and the damage stays.
    assert_eq!((engine.level(who), engine.value(who, HEALTH.link())), (Some(3), Some(39.0)));
}

#[test]
fn everything_moves_and_has_an_owner_if_it_was_taken() {
    for is_stolen in [false, true] {
        let mut engine = engine();
        let keys = [add(&mut engine, FIRST, SETTLER), add(&mut engine, FIRST + 1, CHEST)];
        come(&mut engine, keys.to_vec());
        let [settler, chest] = keys;
        // Two of the settler, and two times three from the list of the chest.
        assert!(engine.move_all_items(settler, Some(chest), is_stolen));
        assert_eq!(keys.map(|key| engine.count_items(key, JUNK)), [Some(0), Some(8)]);
        let inventory = engine.inventories.get(chest).unwrap();
        let stacks = inventory.get(JUNK).unwrap().stacks();
        let owned = stacks.iter().filter(|stack| stack.particulars.ownership.owner.is_some());
        assert_eq!(owned.map(|stack| stack.count).sum::<u32>(), if is_stolen { 2 } else { 0 });
        assert!(engine.move_all_items(chest, None, false));
        assert_eq!(engine.count_items(chest, JUNK), Some(0));
    }
}
