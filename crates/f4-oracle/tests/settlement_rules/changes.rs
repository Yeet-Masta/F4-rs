//! What follows when things break, are repaired, and get power or lose it.

use std::{
    ffi::c_void,
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_gameplay::settlement::{
    changes::{
        Damaged, FollowUp, PowerStep, RepairStep, Repaired, ResourceChange, after_damage, after_life, after_power,
        after_switch, first_animation, is_passable, is_switched, machine_resource_after, repair,
    },
    handling::Life,
};
use f4_oracle::game::{Game, text};
use proptest::prelude::*;

use crate::{
    loaded::{nothing, write_array},
    original::{
        Object, Value, actor_value, call, change_functions, known, known_form, make_thing, room, value, world, write,
    },
    stage::{
        ACTOR, IS_DESTROYED, THING, TYPE, UPDATE_POWER, WORKSHOP, add_settlement, alone, link, named, note, noting,
        pick, rarely, set_flag, take_deeds, with_all,
    },
};

/// Where the game has the forms that it knows by these names.
const STARTS_ON: usize = 0x1_458d_fa38;
const STARTS_OFF: usize = 0x1_458d_fa70;
/// The actor value `Health`.
const HEALTH: usize = 0xd8;

fn change(game: &Game, address: usize, closure: Object, before: Value) -> Option<ResourceChange> {
    let thing = make_thing(game, THING, 0);
    let resource = room(0x10);
    world().values.insert((thing, resource), before);
    write(closure, 0, thing);
    call!(game, address, fn(Object, Object), closure, resource);
    let after = world().values[&(thing, resource)];
    assert_eq!((before.base, before.rest), (after.base, after.rest));
    match after.damage - before.damage {
        0.0 => None,
        change if change < 0.0 => Some(ResourceChange::Lose(-change)),
        change => Some(ResourceChange::Regain(change)),
    }
}

/// What is different after this, if there was `damage` before.
fn effect(change: Option<ResourceChange>, damage: f32) -> Option<ResourceChange> {
    match change? {
        ResourceChange::Lose(amount) => Some(ResourceChange::Lose(damage - (damage - amount))),
        ResourceChange::Regain(amount) => {
            let after = (damage + amount).min(0.0);
            (after != damage).then_some(ResourceChange::Regain(after - damage))
        }
    }
}

proptest! {
    #[test]
    #[ignore = "needs the game's executable"]
    fn resources_are_lost_and_regained_the_same(
        base in prop_oneof![Just(0.0), 0.0_f32..100.0],
        damage in prop_oneof![Just(0.0), -100.0_f32..0.0],
        rest in -5.0_f32..5.0,
        is_broken: bool,
        is_mended: bool,
    ) {
        let game = alone();
        let before = Value { base, damage, rest };
        let flag = |is: bool| {
            let flag = room(1);
            write(flag, 0, is);
            flag
        };

        // What `HandleReferenceDestructionEvent` does with each resource.
        let closure = room(0x18);
        write(closure, 8, flag(is_broken));
        write(closure, 0x10, flag(is_mended));
        let damaged = Damaged { is_broken, is_mended };
        let theirs = change(&game, 0x1_4021_0680, closure, before);
        prop_assert_eq!(effect(damaged.resource(base, damage), damage), theirs);

        // What `HandleTurretLifeStateChange` does with each.
        let closure = room(0x10);
        write(closure, 8, flag(is_broken));
        let theirs = change(&game, 0x1_4021_03f0, closure, before);
        prop_assert_eq!(effect(machine_resource_after(!is_broken, base), damage), theirs);
    }
}

/// A thing of the game with this life.
fn give_life(game: &Game, thing: Object, life: Life) {
    if life != Life::Thing {
        write(thing, TYPE, ACTOR);
    }
    let health = actor_value(game, HEALTH);
    let mut known_world = world();
    if let Life::Turret { has_health, .. } = life {
        known_world.machines.insert(thing);
        let value = Value { base: f32::from(u8::from(has_health)), ..Value::default() };
        known_world.values.insert((thing, health), value);
    }
}

fn some_life(random: &mut Random) -> Life {
    match random.below(4) {
        0 => Life::Thing,
        1 => Life::Alive,
        _ => Life::Turret { has_health: random.below(2) == 0, is_dead: false },
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn power_does_the_same_to_things() {
    let functions: [(usize, *const c_void); 6] = [
        // The events for scripts, `UpdateNavmeshTransformsForObject`, `SwitchLight` and `SetUnconscious`.
        (0x1_4024_75c0, noting!(PowerStep::Tell)),
        (0x1_4024_72c0, noting!(PowerStep::Tell)),
        (0x1_424d_75d0, noting!(PowerStep::UpdateWays)),
        (0x1_4032_0970, noting!(PowerStep::SwitchLight)),
        (0x1_40d8_9f50, noting!(PowerStep::SwitchMachine)),
        (0x1_4040_8850, nothing as _),
    ];
    let mut game = alone();
    for seed in 1..=1_000 {
        let mut random = Random::new(seed);
        let (uses_power, is_on, life) = (random.below(3) != 0, random.below(2) == 0, some_life(&mut random));
        let thing = make_thing(&game, THING, 0);
        give_life(&game, thing, life);
        if uses_power {
            world().keywords.insert((thing, known_form(known::USES_POWER)));
        }
        with_all(&mut game, &functions, |game| {
            call!(game, UPDATE_POWER, fn(Object, bool), thing, !is_on);
        });
        assert_eq!(named(after_power(uses_power, life)), take_deeds(), "{seed}: {uses_power} {life:?}");
        let animation = if is_on { "Powered" } else { "Unpowered" };
        let events: Vec<_> = uses_power.then(|| (thing, animation.to_owned())).into_iter().collect();
        assert_eq!(std::mem::take(&mut world().events), events);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn repairs_have_the_same_steps() {
    const REVIVE: usize = 0x800 / 8;
    /// Where a reference has its animations, and their function for events.
    const ANIMATIONS: usize = 0x48;
    const NOTIFY: usize = 1;

    extern "win64" fn animate(_: Object, event: &Object) -> bool {
        /// Where a shared string has its text.
        const TEXT: usize = 0x18;
        // SAFETY: the game passes a shared string.
        let event = unsafe { text((*event + TEXT) as *const u8) };
        note(format!("{:?} {event}", RepairStep::Animate));
        true
    }

    let functions: [(usize, *const c_void); 8] = [
        // `ClearDestruction`, `TESForm::SetDestroyed`, `SetEssentialDown` and `SetUnconscious`.
        (0x1_4013_d230, noting!(RepairStep::Restore)),
        (0x1_4015_4110, nothing as _),
        (0x1_40d9_8c60, nothing as _),
        (0x1_40d8_9f50, noting!(RepairStep::SwitchMachine)),
        // `HandleTurretLifeStateChange`, the event for scripts, and `QueueResourceRecalculation`.
        (0x1_4021_0240, noting!(RepairStep::RegainResources)),
        (0x1_4024_66c0, noting!(RepairStep::Tell)),
        (0x1_4020_e320, noting!(RepairStep::AddUpResources)),
        (0x1_401f_2f60, nothing as _),
    ];
    let mut game = alone();
    for place in [STARTS_ON, STARTS_OFF] {
        write(place, 0, game.create_form(Tag(*b"KYWD")).unwrap().address);
    }
    for seed in 1..=1_000 {
        let mut random = Random::new(seed);
        world().keywords.clear();
        let workbench = make_thing(&game, WORKSHOP, 0);
        add_settlement(&game, workbench);
        let repaired = Repaired {
            life: some_life(&mut random),
            uses_power: random.below(2) == 0,
            is_in_settlement: random.below(3) != 0,
            has_unknown_flag: rarely(&mut random, 4),
        };
        let thing = make_thing(&game, THING, 0);
        give_life(&game, thing, repaired.life);
        set_flag(thing, 1 << 24, repaired.has_unknown_flag);
        change_functions(thing, 0, &[(REVIVE, noting!(RepairStep::Revive))]);
        change_functions(thing, ANIMATIONS, &[(NOTIFY, animate as _)]);
        if repaired.is_in_settlement {
            link(&game, thing, workbench, known_form(known::ITEM));
        }
        let [starts_on, starts_off] = [(); 2].map(|()| random.below(2) == 0);
        let labels = [(repaired.uses_power, known::USES_POWER), (starts_on, STARTS_ON), (starts_off, STARTS_OFF)];
        world().keywords.extend(labels.iter().filter(|(has, _)| *has).map(|(_, label)| (thing, known_form(*label))));

        with_all(&mut game, &functions, |game| call!(game, 0x1_401e_ed60, fn(Object), thing));
        let ours = repair(&repaired);
        // The animations are told of two events, one after the other.
        let animations = ["Reset"].into_iter().chain(first_animation(starts_on, starts_off));
        let animations: Vec<_> = animations.map(|event| format!("{:?} {event}", RepairStep::Animate)).collect();
        let ours: Vec<_> = (ours.into_iter())
            .flat_map(|step| if step == RepairStep::Animate { named(&animations) } else { named([step]) })
            .collect();
        assert_eq!(ours, take_deeds(), "{seed}: {repaired:?}");
    }
}

/// What the original queues for later, if it does.
static QUEUED: Mutex<Option<Damaged>> = Mutex::new(None);

fn queued() -> MutexGuard<'static, Option<Damaged>> {
    QUEUED.lock().unwrap_or_else(PoisonError::into_inner)
}

#[test]
#[ignore = "needs the game's executable"]
fn stages_mean_the_same() {
    extern "win64" fn queue(_: Object, _: Object, _: Object, is_broken: bool, is_mended: bool) {
        *queued() = Some(Damaged { is_broken, is_mended });
    }
    let mut game = alone();
    let workbench = make_thing(&game, WORKSHOP, 0);
    let base = game.create_form(Tag(*b"ACTI")).unwrap().address;
    add_settlement(&game, workbench);
    for seed in 1..=500 {
        let mut random = Random::new(seed);
        let thing = make_thing(&game, THING, base);
        link(&game, thing, workbench, known_form(known::ITEM));
        let (needs_repair, stages) = (rarely(&mut random, 3), [(); 2].map(|()| random.below(3)));
        set_flag(thing, IS_DESTROYED, needs_repair);
        let event = room(0x10);
        write(event, 0, thing);
        write(event, 8, stages[0]);
        write(event, 0xc, stages[1]);
        *queued() = None;
        with_all(&mut game, &[(0x1_40d5_f430, queue as _)], |game| {
            call!(game, 0x1_4024_8020, fn(Object, Object, Object) -> i32, 0, event, 0);
        });
        let ours = Damaged::of_stages(needs_repair, stages[0], stages[1]);
        assert_eq!(ours, *queued(), "{needs_repair} {stages:?}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_things_are_passable() {
    extern "win64" fn is_powered(thing: Object) -> bool {
        world().near.contains_key(&thing)
    }
    let mut game = alone();
    for uses_power in [false, true] {
        for has_power in [false, true] {
            for is_open in [false, true] {
                let thing = make_thing(&game, THING, 0);
                let mut known_world = world();
                if uses_power {
                    known_world.keywords.insert((thing, known_form(known::USES_POWER)));
                }
                if has_power {
                    known_world.near.insert(thing, Vec::new());
                }
                if is_open {
                    known_world.open.insert(thing);
                }
                drop(known_world);
                with_all(&mut game, &[(0x1_401f_2f60, is_powered as _)], |game| {
                    let theirs = call!(game, 0x1_401f_3100, fn(Object) -> bool, thing);
                    assert_eq!(is_passable(uses_power, has_power, is_open), theirs);
                });
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn settlements_follow_the_same() {
    /// `Workshop_HandleReferenceEvent`, `HandleReferenceDestructionEvent` and `HandleTurretLifeStateChange`.
    const SWITCHED: usize = 0x1_401f_44d0;
    const DAMAGED: usize = 0x1_401f_45f0;
    const LIFE_CHANGED: usize = 0x1_4021_0240;
    /// Where the game has the object with all forms.
    const ALL_FORMS: usize = 0x1_458c_f080;
    /// The function of forms that says what of them changed.
    const ADD_CHANGE: usize = 13;
    let functions: [(usize, *const c_void); 6] = [
        // What is done for one grid and for one resource, `AddUnique`, `EstablishTerminalLinks`, `CalculatePowerRating`.
        (0x1_4021_0480, noting!(FollowUp::RefreshPower)),
        (0x1_4021_0680, noting!(FollowUp::ChangeResources)),
        (0x1_4021_03f0, noting!(FollowUp::ChangeResources)),
        (0x1_4021_f080, noting!(FollowUp::AddUpResources)),
        (0x1_4020_4610, noting!(FollowUp::LinkTerminals)),
        (0x1_401f_6170, noting!(FollowUp::RatePower)),
    ];
    let mut game = alone();
    let all_forms = one_resource(&game);
    for seed in 1..=300 {
        let mut random = Random::new(seed);
        let workbench = make_thing(&game, WORKSHOP, 0);
        /// Where the data of a workbench has its grids.
        const GRIDS: usize = 0x20;
        write_array(add_settlement(&game, workbench) + GRIDS, vec![room(0x80)]);
        change_functions(workbench, 0, &[(ADD_CHANGE, noting!(FollowUp::KeepInSaves))]);
        let thing = make_thing(&game, THING, 0);
        let life = some_life(&mut random);
        give_life(&game, thing, life);
        let is_linked = !rarely(&mut random, 4);
        if is_linked {
            link(&game, thing, workbench, known_form(known::ITEM));
        }
        let power = pick(&mut random, &[value::GENERATED, value::REQUIRED, value::RADIUS]);
        let gives_power = power != value::REQUIRED;
        // The game forgets where its forms are once one is made.
        write(ALL_FORMS, 0, all_forms);
        world().values.insert((thing, actor_value(&game, power)), Value { base: 2.0, ..Value::default() });

        with_all(&mut game, &functions, |game| {
            call!(game, SWITCHED, fn(Object, Object, bool), workbench, thing, false);
            assert_eq!(written(after_switch()), take_deeds());
            call!(game, DAMAGED, fn(Object, Object, bool, bool), workbench, thing, true, false);
            assert_eq!(written(after_damage(gives_power)), take_deeds(), "{seed}");
            call!(game, LIFE_CHANGED, fn(Object), thing);
            let ours = if is_linked { after_life(life) } else { Vec::new() };
            assert_eq!(written(ours), take_deeds(), "{seed}: {life:?}");
        });
        write(ALL_FORMS, 0, 0_usize);
    }
}

fn written(steps: Vec<FollowUp>) -> Vec<String> {
    steps.into_iter().map(|step| format!("{step:?}")).collect()
}

/// An object with all forms for the game, which has one resource.
fn one_resource(game: &Game) -> Object {
    /// Where the actor values are among all forms, and what those of resources have.
    const ACTOR_VALUES: usize = 0x998;
    const KIND: usize = 0x170;
    const RESOURCE: u32 = 9;
    let resource = game.create_form(Tag(*b"AVIF")).unwrap().address;
    write(resource, KIND, RESOURCE);
    let all = room(0x1020);
    write_array(all + ACTOR_VALUES, vec![resource]);
    all
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_switches_count() {
    /// What hears that something was opened or closed.
    const OPENED: usize = 0x1_4024_80d0;
    extern "win64" fn yes() -> bool {
        true
    }
    let mut game = alone();
    for case in 0..8 {
        let [is_switch, is_linked, needs_repair] = [1, 2, 4].map(|bit| case & bit != 0);
        let thing = make_thing(&game, THING, 0);
        if is_linked {
            link(&game, thing, make_thing(&game, WORKSHOP, 0), known_form(known::ITEM));
        }
        let answer = |is: bool| if is { yes as *const c_void } else { nothing as _ };
        let functions: [(usize, *const c_void); 3] = [
            // `IsSwitch`, `ItemNeedsRepair` and `QueueProcessWorkshopSwitchEvent`.
            (0x1_4032_8a80, answer(is_switch)),
            (0x1_401f_b730, answer(needs_repair)),
            (0x1_40d5_f310, noting!("switched")),
        ];
        with_all(&mut game, &functions, |game| {
            call!(game, OPENED, fn(Object, &[Object; 2], Object) -> u32, 0, &[thing, 0], 0);
        });
        assert_eq!(is_switched(is_switch, is_linked, needs_repair), !take_deeds().is_empty(), "case {case}");
    }
}
