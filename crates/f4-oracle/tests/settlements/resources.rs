//! What settlements give and need.

use std::{collections::BTreeMap, ffi::c_void};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, FormType, Link,
    activator::{Activator, Furniture},
    actor_value::ActorValue,
    effect::Spline,
    furnishing::{Door, MovableStatic, Static},
    item::MiscItem,
    light::Light,
};
use f4_gameplay::settlement::{
    power::Thing,
    resources::{
        Amount, Delay, Job, Member, PowerRating, Producer, Source, Supply, Waiting, Workplace, add_up, happiness_trend,
        resource_damage,
    },
};
use f4_oracle::{assert_same, game::Game, numbers::number};
use proptest::prelude::*;

use crate::{
    original::{
        Object, Value, actor_value, alone, call, extra, id_of, known, known_form, make_thing, read, value,
        with_broken_things, with_stand_in, world, write,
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

/// Something in a settlement, or somebody.
struct Made {
    member: Member,
    is_gone: bool,
    /// What it takes to give resources, without what the power decides.
    producer: Producer,
    is_person: bool,
    /// The base values of all resources.
    values: Vec<(Link<ActorValue>, f32)>,
}

/// Makes the next thing of a settlement in both.
fn add_member(game: &Game, settlement: &mut Settlement, place: usize, random: &mut Random) -> Made {
    let is_bool = |random: &mut Random| random.below(2) == 0;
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
    for resource in resources(game) {
        let key = (theirs, resource);
        let mut value = world().values.get(&key).copied().unwrap_or_default();
        if value == Value::default() {
            value.base = small_number(random);
            value.damage = if random.below(3) == 0 { -1.0 } else { 0.0 };
            world().values.insert(key, value);
        }
        is_worse_bed |= is_bed && resource == bed && value.now() < value.base;
        values.push((Link::new(id_of(resource)), value.base));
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
    let producer =
        Producer { needs_worker, has_worker: has_worker && !is_worker_dead, is_worse_bed, ..Producer::default() };
    Made { member, is_gone, producer, is_person, values }
}

/// Compares what people need and have with what the game has written down for the workbench.
fn compare_supply(game: &Game, workbench: Object, sums: &BTreeMap<FormId, Amount>, stored: [u32; 2]) {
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
}

/// Adds up a made-up settlement in both.
fn compare_sums(game: &Game, seed: u32, count: usize) {
    name_values(game);
    let random = &mut Random::new(seed);
    let mut settlement = Settlement::new(game, 0);
    let workbench = workbench();
    let resources = resources(game);
    let population = known_form(known::POPULATION);
    let all: Vec<_> = (0..count).map(|place| add_member(game, &mut settlement, place, random)).collect();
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
    for (place, Made { member, is_gone, producer, is_person, values }) in all.iter().enumerate() {
        let &Producer { needs_worker, has_worker, is_worse_bed, .. } = producer;
        let power = Producer::new(Settlement::id(place), &settlement.ours, &settlement).unwrap();
        let producer = Producer { needs_worker, has_worker, is_worse_bed, ..power };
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
    compare_supply(game, workbench, &sums, stored);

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

    #[test]
    #[ignore = "needs the game's executable"]
    fn people_have_the_same_jobs(seed: u32, count in 0_usize..6) {
        /// The jobs in the order of the original, whose first one is none at all.
        const JOBS: [Option<Job>; 12] = [
            None,
            Some(Job::Farmer),
            Some(Job::Guard),
            Some(Job::Provisioner),
            Some(Job::Scavenger),
            Some(Job::GeneralTrader),
            Some(Job::Doctor),
            Some(Job::ClothingTrader),
            Some(Job::ArmorTrader),
            Some(Job::WeaponTrader),
            Some(Job::Bartender),
            Some(Job::Other),
        ];
        let game = alone();
        name_values(&game);
        let random = &mut Random::new(seed);
        let mut settlement = Settlement::new(&game, 0);
        let values = game.actor_values();
        for (number, place) in (174..).zip(known::JOBS) {
            write(place, 0, values.iter().find(|value| id_of(value.address).0 == 700 + number).unwrap().address);
        }
        let of_job = [actor_value(&game, value::FOOD), actor_value(&game, value::SAFETY), known_form(known::PROVISIONER)];
        let of_job: Vec<_> = of_job.into_iter().chain(known::JOBS.map(known_form)).collect();
        let [somebody, other] = [1, 2].map(|id| make_thing(&game, FormId(0x0200_0000 + id), 0));
        call!(game, 0x1_4048_1020, fn(Object, Object, Object), somebody, workbench(), known_form(known::ITEM));
        let is_provisioner = random.below(8) == 0;
        let value = Value { base: f32::from(u8::from(is_provisioner)), ..Value::default() };
        world().values.insert((somebody, known_form(known::PROVISIONER)), value);

        let mut places = Vec::new();
        for place in 0..count {
            settlement.add(Thing::default(), random);
            let theirs = settlement.theirs[place];
            let is_own = random.below(3) > 0;
            world().owners.insert(extra(theirs), if is_own { somebody } else { other });
            let is_bed = random.below(3) == 0;
            let mut value_of = |value, chance| {
                let base = if random.below(chance) == 0 { random.between(-1.0, 3.0) } else { 0.0 };
                world().values.insert((theirs, value), Value { base, ..Value::default() });
                base
            };
            let jobs: Vec<_> = of_job.iter().zip(&JOBS[1..]).map(|(&value, job)| (job.unwrap(), value_of(value, 8))).collect();
            let bed = Value { base: f32::from(u8::from(is_bed)), ..Value::default() };
            world().values.insert((theirs, actor_value(&game, value::BED)), bed);
            if is_own {
                places.push((is_bed, jobs));
            }
        }
        let places = places.iter().map(|(is_bed, values)| Workplace { is_bed: *is_bed, values });
        let theirs = call!(game, 0x1_401e_e5a0, fn(Object) -> u8, somebody);
        assert_eq!(Job::of(is_provisioner, places), JOBS[usize::from(theirs)]);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn damage_counts_the_same(now in prop_oneof![Just(0.0), number()], damages in prop::collection::vec(number(), 0..5)) {
        let game = alone();
        let mut settlement = Settlement::new(&game, 0);
        let (workbench, resource) = (workbench(), actor_value(&game, value::FOOD));
        world().values.insert((workbench, resource), Value { base: now, ..Value::default() });
        for (place, &damage) in damages.iter().enumerate() {
            settlement.add(Thing::default(), &mut Random::new(1));
            world().values.insert((settlement.theirs[place], resource), Value { damage, ..Value::default() });
        }
        let theirs = call!(game, 0x1_401f_6490, fn(Object, Object) -> f32, workbench, resource);
        assert_same!(resource_damage(now, damages), theirs);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn settlements_wait_for_the_same_time(
        steps in prop::collection::vec((prop::option::of(0_u32..3), 0.0_f32..0.3), 1..20),
        seed: u32,
    ) {
        /// How many seconds the last frame took.
        const FRAME: usize = 0x1_45b5_b6d0;
        let mut game = alone();
        let delay: Delay = game.settings(seed);
        let workbenches = [0, 1, 2].map(|place| make_thing(&game, FormId(0x0100_0100 + place), 0));
        let mut ours = Waiting::default();
        // What other tests left.
        write(known::WAITING, 0x10, 0_u32);
        with_stand_in(&mut game, 0x1_401f_5d40, recalculate as *const c_void, |game| {
                for (workbench, seconds) in steps {
                    if let Some(place) = workbench {
                        ours.add(FormId(0x0100_0100 + place), &delay);
                        call!(game, 0x1_4020_e320, fn(Object), workbenches[place as usize]);
                    }
                    for (place, &theirs) in workbenches.iter().enumerate() {
                        let id = FormId(0x0100_0100 + place as u32);
                        assert_eq!(ours.contains(id), call!(game, 0x1_401f_5c70, fn(Object) -> bool, theirs));
                    }
                    write(FRAME, 0, seconds);
                    call!(game, 0x1_4020_e390, fn());
                    let theirs = std::mem::take(&mut world().told);
                    assert_eq!(ours.pass(seconds), theirs.into_iter().map(|(thing, _)| id_of(thing)).collect::<Vec<_>>());
                }
            });
    }
}

/// Stands in for what adds up the resources.
extern "win64" fn recalculate(workbench: Object) {
    world().told.push((workbench, true));
}
