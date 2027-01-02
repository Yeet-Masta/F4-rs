//! What is done, and in which order, when a thing leaves a settlement.

use std::{
    collections::HashSet,
    ffi::c_void,
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{FormId, FormType, item::MiscItem};
use f4_gameplay::settlement::{
    handling::Life,
    removal::{Belonging, Holder, Leaving, Manner, Parting, Step, Tie, Workbench, part, scrap, set_belonging, store},
};
use f4_oracle::game::Game;

use crate::{
    loaded::{nothing, write_array},
    original::{
        Object, Value, actor_value, call, change_functions, extra, known, known_form, make_thing, room, value, world,
        write,
    },
    stage::{
        ACTOR, CURRENT_WORKSHOP, THING, TYPE, WORKSHOP, add_settlement, alone, build_at, link, named, note, noting,
        pick, rarely, take_deeds, with_all, write_handle,
    },
};

/// Where the game has the forms that it knows by these names.
const CONTAINER_LINK: usize = 0x1_458d_ffe8;
const FREE_BUILD: usize = 0x1_458e_0758;
const MANNEQUIN: usize = 0x1_458d_f678;
const STACKED_ON: usize = 0x1_458d_f790;
const ECHOES: usize = 0x1_458d_f6b0;

/// What the stand-ins answer about the thing that goes.
static ANSWERS: Mutex<Answers> = Mutex::new(Answers { contents: 0, role: 0, ashes_of: 0, is_needed: false, model: 0 });

#[derive(Clone, Copy)]
struct Answers {
    /// How many things are in it.
    contents: i32,
    role: Object,
    /// Whom an ash pile was, as the game has that in extra data.
    ashes_of: Object,
    /// Whether a quest needs it.
    is_needed: bool,
    model: Object,
}

fn answers() -> MutexGuard<'static, Answers> {
    ANSWERS.lock().unwrap_or_else(PoisonError::into_inner)
}

extern "win64" fn count_contents(_: Object) -> i32 {
    answers().contents
}

extern "win64" fn role(_: Object) -> Object {
    answers().role
}

extern "win64" fn location(_: Object) -> Object {
    room(0x10)
}

extern "win64" fn actor_of_ashes(_: Object) -> Object {
    answers().ashes_of
}

extern "win64" fn is_needed(_: Object) -> bool {
    answers().is_needed
}

extern "win64" fn model(_: Object) -> Object {
    answers().model
}

extern "win64" fn unlink(_: Object, to: Object, keyword: Object) {
    assert_eq!(to, 0);
    if keyword == known_form(known::ITEM) {
        note(Step::LeaveSettlement);
    } else if keyword == known_form(STACKED_ON) {
        note(Tie::Support);
    } else {
        assert_eq!(keyword, known_form(ECHOES));
    }
}

/// The forms that the game knows by name and that only these tests need.
fn name_forms(game: &Game) {
    for place in [CONTAINER_LINK, FREE_BUILD, MANNEQUIN, STACKED_ON, ECHOES] {
        write(place, 0, game.create_form(Tag(*b"KYWD")).unwrap().address);
    }
}

/// A workbench as these say, where the player builds.
fn make_workbench(game: &Game, wanted: Workbench, random: &mut Random) -> Object {
    let is_container = wanted.has_container && random.below(2) == 0;
    let base = game.create_form(Tag(if is_container { *b"CONT" } else { *b"ACTI" })).unwrap().address;
    let workbench = make_thing(game, WORKSHOP, base);
    add_settlement(game, workbench);
    if wanted.has_container && !is_container {
        let container = make_thing(game, FormId(WORKSHOP.0 + 1), base);
        link(game, workbench, container, known_form(CONTAINER_LINK));
    }
    if wanted.is_free {
        world().keywords.insert((workbench, known_form(FREE_BUILD)));
    }
    build_at(game, workbench);
    workbench
}

/// What the game calls while something goes, where each only notes its step.
fn functions() -> [(usize, *const c_void); 25] {
    [
        // `ExtraData::AddDeletedItem`, `FinishDestroyItem`, `RemoveAllItems` and `AddReferenceItem`.
        (0x1_401f_7d20, noting!(Step::Store)),
        (0x1_4020_7eb0, noting!(Step::Part)),
        (0x1_403f_e6d0, noting!(Step::MoveContents)),
        (0x1_403f_9380, noting!(Step::Keep)),
        (0x1_401f_5900, noting!(Step::RefillShared)),
        // `AddInventoryItem`, `FindAndRemoveHolotapeFromTerminal`, `SetLinkedRef` and `AddNewSpecialRef`.
        (0x1_403f_bb00, noting!(Step::GiveScrap)),
        (0x1_4021_2fb0, noting!(Step::GiveHolotape)),
        (0x1_4048_1020, unlink as _),
        (0x1_4038_0450, noting!(Step::LoseRole)),
        // `RecalculateResources`, `Budget::RemoveObject`, both events, and `DeleteWorkshopItem`.
        (0x1_401f_5d40, noting!(Step::AddUpResources)),
        (0x1_4020_5250, noting!(Step::Shrink)),
        (0x1_4024_69c0, noting!(Step::TellScrapped)),
        (0x1_4024_5ac0, noting!(Step::TellDestroyed)),
        (0x1_4020_7a30, noting!(Step::Delete)),
        // `GetInventoryCount`, `GetBaseLocationRefType`, `GetCurrentLocation` and `GetAshpileActor`.
        (0x1_403f_b4e0, count_contents as _),
        (0x1_4048_0c40, role as _),
        (0x1_4040_eff0, location as _),
        (0x1_401f_b0f0, actor_of_ashes as _),
        // `ExtraDataList::HasAlias` and `HasAliasedObject`.
        (0x1_4009_8a70, is_needed as _),
        (0x1_403f_5de0, nothing as _),
        // What only the player sees and hears, `CalculatePowerRating`, and the list of what was dropped.
        (0x1_412b_e320, nothing as _),
        (0x1_40ae_1e90, nothing as _),
        (0x1_401e_82a0, nothing as _),
        (0x1_401f_6170, nothing as _),
        (0x1_4008_cc40, nothing as _),
    ]
}

/// Something of any kind that goes, here and in the game.
fn make_leaving(game: &Game, workbench: Option<Object>, random: &mut Random) -> (Object, Leaving) {
    let is_actor = rarely(random, 3);
    let base = if is_actor { *b"NPC_" } else { pick(random, &[*b"CONT", *b"MISC", *b"TERM", *b"BNDS"]) };
    let (can_be_carried, is_wire) = (Tag(base) == MiscItem::TAG, base == *b"BNDS");
    let thing = make_thing(game, THING, game.create_form(Tag(base)).unwrap().address);
    let is_dead = is_actor && rarely(random, 2);
    let is_ash_pile = !is_actor && rarely(random, 5);
    let is_needed = rarely(random, 4);
    let is_machine = is_actor && rarely(random, 2);
    let is_mannequin = is_machine && rarely(random, 2);
    let life = match is_dead {
        _ if is_machine && !is_mannequin => Life::Turret { has_health: true, is_dead },
        true => Life::Dead,
        false => Life::Alive,
    };
    let holder = match &base {
        _ if is_actor => Holder::of_actor(life, is_mannequin, is_needed),
        _ if is_ash_pile => Holder::AshPile,
        b"CONT" => Holder::Container,
        _ => Holder::Thing,
    };
    let has_power = rarely(random, 3);
    let (has_link, has_role) = (random.below(3) != 0, random.below(2) == 0);
    let has_contents = random.below(2) == 0;
    if has_link {
        // Without a workbench where the player builds, it belongs to another one.
        let workbench = workbench.unwrap_or_else(|| {
            let other = make_thing(game, WORKSHOP, 0);
            add_settlement(game, other);
            other
        });
        link(game, thing, workbench, known_form(known::ITEM));
    }
    let is_in_settlement = has_link && !is_dead;
    let leaving = Leaving { holder, has_contents, can_be_carried, is_wire, has_power, is_in_settlement, has_role };

    *answers() = Answers {
        contents: i32::from(has_contents) * 3,
        role: if has_role { room(8) } else { 0 },
        ashes_of: if is_ash_pile { make_thing(game, FormId(THING.0 + 1), 0) } else { 0 },
        is_needed,
        model: 0,
    };
    if is_actor {
        write(thing, TYPE, ACTOR);
    }
    let power = pick(random, &[value::GENERATED, value::RADIUS, value::REQUIRED]);
    let power = actor_value(game, power);
    let mut known_world = world();
    known_world.values.insert((thing, power), Value { base: f32::from(u8::from(has_power)), ..Value::default() });
    if is_mannequin {
        known_world.keywords.insert((thing, known_form(MANNEQUIN)));
    }
    if is_machine {
        known_world.machines.insert(thing);
    }
    if is_dead {
        known_world.dead.insert(thing);
    }
    drop(known_world);
    const DISABLE: usize = 0x580 / 8;
    change_functions(thing, 0, &[(DISABLE, noting!(Step::Disable))]);
    (thing, leaving)
}

#[test]
#[ignore = "needs the game's executable"]
fn things_go_by_the_same_steps() {
    let mut game = alone();
    name_forms(&game);
    let mut steps_seen = HashSet::new();
    for seed in 1..=3_000 {
        let mut random = Random::new(seed);
        world().keywords.clear();
        let wanted = Workbench { has_container: random.below(4) != 0, is_free: rarely(&mut random, 3) };
        let workbench = (random.below(8) != 0).then(|| make_workbench(&game, wanted, &mut random));
        if workbench.is_none() {
            write(CURRENT_WORKSHOP, 0, 0_u32);
        }

        let (thing, leaving) = make_leaving(&game, workbench, &mut random);
        let manner = match random.below(5) {
            0 => Some(Manner::NeverPlaced),
            1 => Some(Manner::Stored),
            number @ 2..4 => Some(Manner::WithOther { is_its_wire: number == 2 }),
            _ => None,
        };
        let wanted = workbench.map(|_| wanted);
        let ours = manner.map_or_else(|| scrap(&leaving, wanted), |manner| store(&leaving, manner, wanted));
        take_deeds();
        with_all(&mut game, &functions(), |game| {
            let context = room(0x30);
            if let Some(manner) = manner {
                let was_there = manner != Manner::NeverPlaced;
                let is_quiet = matches!(manner, Manner::WithOther { .. });
                let is_its_wire = manner == Manner::WithOther { is_its_wire: true };
                let store = 0x1_4020_7b10;
                call!(
                    game,
                    store,
                    fn(Object, &Object, bool, bool, bool),
                    context,
                    &thing,
                    was_there,
                    is_its_wire,
                    is_quiet
                );
            } else {
                let rewards = room(0x18);
                write_array(rewards, vec![[room(0x10), 2]]);
                call!(game, 0x1_4020_84c0, fn(Object, &Object, Object), context, &thing, rewards);
            }
        });
        assert_eq!(named(&ours), take_deeds(), "{seed}: {leaving:?} {manner:?} at {wanted:?}");
        steps_seen.extend(ours);
    }
    assert_eq!(steps_seen.len(), 15, "{steps_seen:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_ties_are_undone() {
    /// Where the game has the end of the wire that the player lays.
    const WIRE_IN_HAND: usize = 0x1_458d_fdac;
    /// Where a reference has its cell, and what the game loaded for it.
    const CELL: usize = 0xb8;
    const LOADED: usize = 0xf0;
    const MODEL: usize = 0x460 / 8;
    const ADD_LINK: usize = 0x1_4008_e4e0;

    extern "win64" fn world_of_physics(_: Object) -> Object {
        let world = room(0x80);
        write(world, 0x60, room(0x10));
        world
    }

    let functions: [(usize, *const c_void); 16] = [
        // `ExtraData::RemoveItem`, `EnableSparks`, `RemoveConnection` and `DisconnectSpline`.
        (0x1_401f_69c0, noting!(Tie::Power)),
        (0x1_4020_13c0, noting!(Tie::WireInHand)),
        (0x1_401f_7440, noting!(Tie::Connection)),
        (0x1_4020_0f50, noting!(Tie::Ends)),
        // `bhkWorld::RemoveObjects`, `DestroyItem` and `ClearSnappedPowerConnections`.
        (0x1_41d7_0d60, noting!(Tie::Body)),
        (0x1_4020_7b10, noting!(Tie::Wires)),
        (0x1_4021_8320, noting!(Tie::Snapped)),
        (0x1_4048_1020, unlink as _),
        // `ForEachLinkedRefChild` with what stands on it, and `DeferredDeleter::Add`.
        (0x1_4022_6520, noting!(Tie::Load)),
        (0x1_40d2_41c0, noting!(Tie::Echoes)),
        // `hknpWorld::activateBodiesInAabb`, and what it needs of the world of physics.
        (0x1_414c_0960, noting!(Tie::Neighbors)),
        (0x1_403b_49a0, world_of_physics as _),
        (0x1_41d6_d890, nothing as _),
        (0x1_41d6_d8f0, nothing as _),
        (0x1_41d6_d8b0, nothing as _),
        (0x1_4022_b520, nothing as _),
    ];
    let mut game = alone();
    name_forms(&game);
    let mut seen = HashSet::new();
    for seed in 1..=3_000 {
        let mut random = Random::new(seed);
        world().keywords.clear();
        let has_workbench = random.below(4) != 0;
        let workbench = make_workbench(&game, Workbench { has_container: true, is_free: false }, &mut random);
        if !has_workbench {
            write(CURRENT_WORKSHOP, 0, 0_u32);
        }
        let is_wire = random.below(2) == 0;
        let base = game.create_form(Tag(if is_wire { *b"BNDS" } else { *b"ACTI" })).unwrap().address;
        let thing = make_thing(&game, THING, base);
        let parting = Parting {
            is_wire,
            has_model: random.below(3) != 0,
            is_in_settlement: random.below(3) != 0,
            takes_wires: !is_wire && random.below(2) == 0,
            goes_with_other: rarely(&mut random, 3),
            is_laying_wire: random.below(2) == 0,
            has_workbench,
            has_both_ends: is_wire && random.below(3) != 0,
        };
        if parting.is_in_settlement {
            link(&game, thing, workbench, known_form(known::ITEM));
        }
        let echoes = make_thing(&game, FormId(THING.0 + 1), base);
        link(&game, echoes, thing, known_form(ECHOES));
        // What is fixed to it: a wire has two ends, and other things have three wires here.
        let others = if is_wire { 1 + u32::from(parting.has_both_ends) } else { 3 };
        for place in 0..others {
            let other = make_thing(&game, FormId(THING.0 + 2 + place), base);
            call!(game, ADD_LINK, fn(Object, Object, u32), extra(thing), other, 0);
        }
        if parting.takes_wires {
            world().keywords.insert((thing, known_form(known::TAKES_WIRES)));
        }
        write(WIRE_IN_HAND, 0, 0_u32);
        if parting.is_laying_wire {
            write_handle(&game, echoes, WIRE_IN_HAND);
        }
        *answers() = Answers { model: room(0x10), contents: 0, role: 0, ashes_of: 0, is_needed: false };
        if parting.has_model {
            let loaded = room(0x30);
            write(loaded, 0x20, 1_u8);
            write(thing, LOADED, loaded);
            write(thing, CELL, room(0x10));
            change_functions(thing, 0, &[(MODEL, model as _)]);
        }

        take_deeds();
        with_all(&mut game, &functions, |game| {
            call!(game, 0x1_4020_7eb0, fn(Object, &Object, bool), room(0x30), &thing, parting.goes_with_other);
        });
        let ours = part(&parting);
        let mut theirs = take_deeds();
        // One for each wire.
        theirs.dedup();
        assert_eq!(named(&ours), theirs, "{seed}: {parting:?}");
        write(thing, CELL, 0_usize);
        write(thing, LOADED, 0_usize);
        seen.extend(ours);
    }
    assert_eq!(seen.len(), 11, "{seen:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn things_join_by_the_same_steps() {
    /// `SetIsWorkshopItem`.
    const SET: usize = 0x1_401f_5770;
    static ROLE: Mutex<Object> = Mutex::new(0);
    extern "win64" fn link_to(_: Object, workbench: Object, _: Object) {
        note(if workbench == 0 { Belonging::Unlink } else { Belonging::Link });
    }
    extern "win64" fn role(_: Object) -> Object {
        *ROLE.lock().unwrap()
    }
    extern "win64" fn set_role(_: Object, _: Object, role: Object) {
        note(if role == 0 { Belonging::LoseRole } else { Belonging::GiveRole });
    }
    let functions: [(usize, *const c_void); 4] = [
        // `SetLinkedRef`, `GetBaseLocationRefType`, `GetCurrentLocation` and `AddNewSpecialRef`.
        (0x1_4048_1020, link_to as _),
        (0x1_4048_0c40, role as _),
        (0x1_4040_eff0, nothing as _),
        (0x1_4038_0450, set_role as _),
    ];
    let mut game = alone();
    for case in 0..8 {
        let [joins, has_workbench, has_role] = [1, 2, 4].map(|bit| case & bit != 0);
        *ROLE.lock().unwrap() = if has_role { room(8) } else { 0 };
        let thing = make_thing(&game, THING, 0);
        let workbench = if has_workbench { make_thing(&game, WORKSHOP, 0) } else { 0 };
        with_all(&mut game, &functions, |game| call!(game, SET, fn(Object, bool, Object), thing, joins, workbench));
        let ours: Vec<_> =
            set_belonging(joins, has_workbench, has_role).iter().map(|step| format!("{step:?}")).collect();
        assert_eq!(ours, take_deeds(), "case {case}");
    }
}
