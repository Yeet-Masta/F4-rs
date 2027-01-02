//! What settlements give and need.

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, FormType, Link,
    activator::{Activator, Furniture},
    effect::Spline,
    furnishing::{Door, MovableStatic, Static},
    item::MiscItem,
    light::Light,
};
use f4_gameplay::settlement::{
    power::Thing,
    resources::{Member, PowerRating, Producer, Source, Supply, add_up, happiness_trend},
};
use f4_oracle::{game::Game, numbers::number};
use proptest::prelude::*;

use crate::{
    original::{
        Object, Value, actor_value, alone, call, extra, id_of, known, known_form, make_thing, read, value,
        with_broken_things, world, write,
    },
    power::{Settlement, WORKSHOP, settlements},
};

/// Where the type of a form is.
const TYPE: usize = 0x1a;
const ACTOR: u8 = 0x41;
const FLAGS: usize = 0x10;
const IS_DISABLED: u32 = 1 << 11;
const IS_DELETED: u32 = 1 << 5;

const BASES: [Tag; 8] = [
    Door::TAG,
    Light::TAG,
    Static::TAG,
    MovableStatic::TAG,
    Spline::TAG,
    Furniture::TAG,
    Activator::TAG,
    MiscItem::TAG,
];

/// Lets the game use its own actor values for those that it knows by name.
fn name_values(game: &Game) {
    let values = game.actor_values();
    let find = |number: u32| values.iter().find(|value| id_of(value.address).0 == 700 + number).unwrap().address;
    // These two are resources, as they are in the plugins: `Happiness` and `Artillery`.
    write(known::POPULATION, 0, find(121));
    write(known::ROBOTS, 0, find(122));
    // And these are not.
    let others = [
        known::MISSING_FOOD,
        known::MISSING_WATER,
        known::MISSING_SAFETY,
        known::IS_RESOURCE,
        known::HAPPINESS,
        known::HAPPINESS_TARGET,
        known::PROVISIONER,
    ];
    for (number, place) in (164..).zip(others) {
        write(place, 0, find(number));
    }
}

/// The workbench, which the game never forgets.
fn workbench() -> Object {
    const USERS: usize = 0x28;
    let mut world = world();
    let workbench = world.forms[&WORKSHOP.0];
    write(workbench, USERS, read::<u32>(workbench, USERS) + 100);
    world.workbench = workbench;
    workbench
}

/// The actor values that are resources, as the game finds them.
fn resources(game: &Game) -> Vec<Object> {
    const RESOURCE: u32 = 9;
    let values = game.actor_values().into_iter().map(|value| value.address);
    values.filter(|&value| read::<u32>(value, 0x170) == RESOURCE).collect()
}

fn small_number(random: &mut Random) -> f32 {
    if random.below(3) == 0 { 0.0 } else { random.between(0.0, 4.0) }
}

/// Adds up a made-up settlement in both.
fn compare_sums(game: &Game, seed: u32, count: usize) {
    name_values(game);
    let random = &mut Random::new(seed);
    let mut settlement = Settlement::new(game, 0);
    let workbench = workbench();
    let resources = resources(game);
    let links: Vec<_> = resources.iter().map(|&resource| Link::new(id_of(resource))).collect();
    let population = known_form(known::POPULATION);
    let is_bool = |random: &mut Random| random.below(2) == 0;

    let mut all = Vec::new();
    for place in 0..count {
        let thing = Thing {
            required: random.below(2) as f32,
            uses_power: is_bool(random),
            takes_wires: is_bool(random),
            generated: random.below(2) as f32 * 4.0,
            needs_repair: random.below(4) == 0,
            ..Thing::default()
        };
        settlement.add(thing, random);
        let theirs = settlement.theirs[place];
        let base_type = BASES[random.below(BASES.len() as u32) as usize];
        let base = game.create_form(base_type).unwrap().address;
        write(theirs, 0xe0, base);
        // The game makes no people here, but it looks at nothing else of them.
        let is_actor = base_type == Activator::TAG && is_bool(random);
        let [is_machine, is_dead] = [is_actor && is_bool(random), is_actor && is_bool(random)];
        if is_actor {
            write(theirs, TYPE, ACTOR);
        }
        let is_bed = base_type == Furniture::TAG && is_bool(random);
        let [needs_worker, has_worker, is_worker_dead] = [(); 3].map(|()| is_bool(random));
        let marker = f32::from(u8::from(is_bool(random)));
        let is_gone = random.below(6) == 0;
        {
            let mut world = world();
            if is_machine {
                world.machines.insert(theirs);
            }
            if is_dead {
                world.dead.insert(theirs);
            }
            if is_bed {
                world.beds.insert(base);
            }
            if needs_worker {
                world.keywords.insert((theirs, known_form(known::WORK_OBJECT)));
            }
        }
        if has_worker {
            let worker = make_thing(game, FormId(0x0200_0000 + place as u32), base);
            world().owners.insert(extra(theirs), worker);
            if is_worker_dead {
                world().dead.insert(worker);
            }
        }
        if is_gone {
            let flag = if is_bool(random) { IS_DISABLED } else { IS_DELETED };
            write(theirs, FLAGS, read::<u32>(theirs, FLAGS) | flag);
        }
        // What is broken is so because it is dead too, but the stand-in says that.
        let mut values = Vec::new();
        let bed = actor_value(game, value::BED);
        let mut is_worse_bed = false;
        for (&resource, &link) in resources.iter().zip(&links) {
            let key = (theirs, resource);
            let mut value = world().values.get(&key).copied().unwrap_or_default();
            if value == Value::default() {
                value.base = small_number(random);
                value.damage = if random.below(3) == 0 { -1.0 } else { 0.0 };
                world().values.insert(key, value);
            }
            is_worse_bed |= is_bed && resource == bed && value.now() < value.base;
            values.push((link, value.base));
        }
        let key = (theirs, known_form(known::IS_RESOURCE));
        world().values.insert(key, Value { base: marker, ..Value::default() });
        let member = Member {
            base: base_type,
            is_bed,
            is_turret: is_machine,
            is_alive: is_actor && !is_dead,
            is_resource_object: marker != 0.0,
        };
        let is_person = is_actor && !is_machine;
        all.push((member, is_gone, needs_worker, has_worker && !is_worker_dead, is_worse_bed, is_person, values));
    }
    for _ in 0..count {
        let [a, b] = [(); 2].map(|()| random.below(count as u32) as usize);
        if a != b && !settlement.has_line(a, b) {
            settlement.connect(a, b, None);
        }
    }

    // What was there before does not matter.
    for &resource in &resources {
        world().values.insert((workbench, resource), Value { base: 5.0, damage: -2.0, rest: 0.0 });
    }
    let stored = [(); 2].map(|()| random.below(4));
    world().stored = stored;
    game.with_actor_values(|| call!(game, 0x1_401f_5d40, fn(Object), workbench));

    let mut sources = Vec::new();
    for (place, (member, is_gone, needs_worker, has_worker, is_worse_bed, is_person, values)) in all.iter().enumerate()
    {
        let id = Settlement::id(place);
        let producer = Producer::new(id, &settlement.ours, &settlement).unwrap();
        let producer =
            Producer { needs_worker: *needs_worker, has_worker: *has_worker, is_worse_bed: *is_worse_bed, ..producer };
        let can_produce = producer.can_produce();
        let theirs = settlement.theirs[place];
        assert_eq!(can_produce, call!(game, 0x1_401f_6290, fn(Object) -> bool, theirs), "{producer:?}");
        assert_eq!(member.has_resources(), call!(game, 0x1_401f_3000, fn(Object) -> bool, theirs), "{member:?}");
        if !is_gone && member.has_resources() {
            sources.push(Source { resources: values, can_produce, is_person: *is_person });
        }
    }
    let sums = add_up(sources, Some(Link::new(id_of(population))));
    for &resource in &resources {
        let ours = sums.get(&id_of(resource)).copied().unwrap_or_default();
        let theirs = world().values[&(workbench, resource)];
        assert_eq!([ours.all, -ours.lost], [theirs.base, theirs.damage]);
    }
    let now = |kind: usize| sums.get(&id_of(actor_value(game, kind))).copied().unwrap_or_default().now();
    let all = |place: usize| sums.get(&id_of(known_form(place))).copied().unwrap_or_default().all;
    let supply = Supply {
        population: all(known::POPULATION),
        robots: all(known::ROBOTS),
        food: now(value::FOOD),
        water: now(value::WATER),
        safety: now(value::SAFETY),
        beds: now(value::BED),
        stored_food: stored[0],
        stored_water: stored[1],
    };
    let missing = supply.missing();
    let theirs = [known::MISSING_FOOD, known::MISSING_WATER, known::MISSING_SAFETY]
        .map(|place| world().values[&(workbench, known_form(place))].now());
    assert_eq!([missing.food, missing.water, missing.safety], theirs, "{supply:?}");

    call!(game, 0x1_401f_6170, fn(Object), workbench);
    let ids: Vec<_> = (0..count).map(Settlement::id).collect();
    let rating = PowerRating::new(&settlement.ours, &ids, &settlement);
    let theirs = (read::<i32>(settlement.extra, 0x50), read::<bool>(settlement.extra, 0x54));
    assert_eq!((rating.balance, rating.has_unconnected), theirs);
    assert_eq!(rating.balance, call!(game, 0x1_401e_eab0, fn(Object) -> i32, workbench));
}

proptest! {
    #![proptest_config(settlements())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn everything_adds_up_to_the_same(seed: u32, count in 1_usize..12) {
        let mut game = alone();
        with_broken_things(&mut game, |game| compare_sums(game, seed, count));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn people_feel_the_same(beds in number(), population in number(), robots in number(), now in number(), target in number()) {
        let game = alone();
        name_values(&game);
        let workbench = make_thing(&game, FormId(0x0100_0100), 0);
        let set = |value, base| world().values.insert((workbench, value), Value { base, ..Value::default() });
        set(actor_value(&game, value::BED), beds);
        set(known_form(known::POPULATION), population);
        set(known_form(known::ROBOTS), robots);
        set(known_form(known::HAPPINESS), now);
        set(known_form(known::HAPPINESS_TARGET), target);
        let supply = Supply { beds, population, robots, ..Supply::default() };
        assert_eq!(supply.has_enough_beds(), call!(game, 0x1_4021_01a0, fn(Object) -> bool, workbench));
        assert_eq!(happiness_trend(now, target), call!(game, 0x1_401e_e9d0, fn(Object) -> i32, workbench));
    }
}
