//! To guard, and to keep an eye on somebody.

use std::sync::OnceLock;

use f4_ai::packages::{
    places::{Finder, Nearness},
    tree::{
        Outcome,
        guard::{
            Given,
            suspicion::{Attention, Search, Suspicion},
            watch::{Guard, KeepAnEyeOn, Sentry, Vigilance},
        },
    },
};
use f4_core::random::Random;
use f4_formats::plugin::Header;
use f4_forms::{
    Any, FormId, Forms, Link,
    load_order::{Plugin, Slot},
    package::{PackageTarget, TargetChoice},
};
use f4_oracle::game::Game;

use super::stage::call;
use super::{
    fleeing::CLOSENESS,
    original::{self, Input, Theirs, bytes_of_area, our_inputs},
    stage::{
        CELLS, COUNT, Event, FACTION, KEYWORD, LIST, LIST_OF_LISTS, ME, Model, OBJECTS, OTHER_PEOPLE, Object, Ours,
        PEOPLE, QUEST, THING, apply, area_bytes, chance, now, one_of, read, room, seeds, set_list, stage, things,
        write,
    },
};

/// The forms of the stage, as a plugin has them.
fn forms() -> &'static Forms {
    static FORMS: OnceLock<Forms> = OnceLock::new();
    FORMS.get_or_init(|| {
        const VERSION: u16 = 131;
        let field = |tag: &[u8; 4], data: &[u8]| [&tag[..], &(data.len() as u16).to_le_bytes(), data].concat();
        let record = |tag: &[u8; 4], id: u32, data: &[u8]| {
            let head = [data.len() as u32, 0, id, 0].map(u32::to_le_bytes).concat();
            [&tag[..], &head, &VERSION.to_le_bytes(), &[0; 2], data].concat()
        };
        let group = |tag: &[u8; 4], records: Vec<u8>| {
            [&b"GRUP"[..], &(records.len() as u32 + 24).to_le_bytes(), tag, &[0; 12], &records].concat()
        };
        let link = |id: FormId| field(b"LNAM", &id.0.to_le_bytes());
        let lists = [
            record(b"FLST", LIST.0, &link(KEYWORD)),
            record(b"FLST", LIST_OF_LISTS.0, &[link(LIST), link(FACTION)].concat()),
        ];
        let people = [PEOPLE, OTHER_PEOPLE].map(|id| record(b"NPC_", id.0, &[]));
        let data = [
            record(b"TES4", 0, &field(b"HEDR", &[0; 12])),
            group(b"KYWD", record(b"KYWD", KEYWORD.0, &[])),
            group(b"FACT", record(b"FACT", FACTION.0, &[])),
            group(b"NPC_", people.concat()),
            group(b"FLST", lists.concat()),
        ]
        .concat();
        let plugin = Plugin {
            name: "Test.esm".to_owned(),
            header: Header::default(),
            slot: Slot::Normal(0),
            masters: Vec::new(),
        };
        let mut forms = Forms::default();
        forms.load(&plugin, &data, None).unwrap();
        assert!(forms.type_of(LIST_OF_LISTS).is_some() && forms.type_of(OTHER_PEOPLE).is_some());
        forms
    })
}

fn any_target(random: &mut Random) -> PackageTarget {
    let form = |random: &mut Random, one_in| {
        let forms = [KEYWORD, FACTION, LIST, LIST_OF_LISTS, PEOPLE, OTHER_PEOPLE, OBJECTS];
        (!chance(random, one_in)).then(|| Link::<Any>::new(one_of(random, &forms)))
    };
    let who = match random.below(12) {
        0 => TargetChoice::Nobody,
        1 => {
            let place = random.below(COUNT as u32) as usize;
            let id = FormId(read(things().objects[place], 0x14));
            TargetChoice::Reference((!chance(random, 4)).then(|| Link::new(id)))
        }
        2..5 => TargetChoice::Object(form(random, 5)),
        5 => TargetChoice::Kind(random.below(2)),
        6 => TargetChoice::Linked(None),
        7 => TargetChoice::Alias(0),
        8 => TargetChoice::Interrupt(2),
        9 => TargetChoice::Myself,
        10 => TargetChoice::Aliases(0),
        // The game crashes without a keyword.
        _ => TargetChoice::Keyword(form(random, u32::MAX)),
    };
    PackageTarget { who, value: 0 }
}

/// The areas that both sides remember, as they are in a save.
fn our_areas(guard: &Guard, model: &Model) -> [Vec<u8>; 4] {
    let areas = [&guard.guarded_area, &guard.warning_place, &guard.warned_area, &guard.attacked_area];
    areas.map(|area| area_bytes(area.as_ref(), model))
}

fn their_areas(state: Object) -> [Vec<u8>; 4] {
    let [warned, guarded, attacked, from]: [Object; 4] = read(state, 8);
    // The game has the same area twice if there is no other place to warn from.
    [guarded, if from == guarded { 0 } else { from }, warned, attacked].map(bytes_of_area)
}

#[derive(Debug, Default)]
struct Seen {
    warnings: usize,
    suspicions: usize,
    listed: usize,
}

/// Whether the game can look up the areas without a crash, after ours did, unless they stay as they are.
///
/// To guard around somebody who is gone crashes it, as it makes copies of the area. Ours has an area where nobody is,
/// and looks for another one in the next frame. If both places are the same area, the game gives it back twice when
/// that is gone, so this takes one of them away.
fn can_game_look_up(guard: &Guard, guards_areas: bool, stays: bool, state: Object, model: &Model) -> bool {
    let guarded = guard.guarded_area.and_then(|area| area.reference());
    if !guards_areas && guarded.is_some_and(|guarded| model.thing(guarded).is_none()) {
        return false;
    }
    if !stays && read::<Object>(state, 0x20) == read::<Object>(state, 0x10) {
        write(state, 0x20, 0_usize);
    }
    true
}

fn guard_inputs(guards_areas: bool, model: &Model, nearness: &Nearness, random: &mut Random) -> Vec<Input> {
    let mut area = |one_in: u32| {
        if chance(random, one_in) { Input::Missing } else { Input::Area(model.any_area(random, nearness)) }
    };
    let mut inputs = if guards_areas {
        vec![area(12), Input::Missing, area(4), area(4), area(3)]
    } else {
        let (guarded, from) = (area(20), area(3));
        let mut radius = || Input::float(random, &[0.0, 100.0, 400.0, 900.0]);
        vec![guarded, Input::Missing, radius(), radius(), from]
    };
    if !chance(random, 4) {
        inputs[1] = Input::Target(any_target(random));
    }
    inputs
}

fn guards_the_same(game: &Game, seed: u32, seen: &mut Seen) {
    const NEW: usize = 0x1_406e_2420;
    const STOP: usize = 0x1_406e_2850;
    /// The table of functions, the function for a frame, and whether what they guard is in a list: to guard a thing,
    /// and to guard areas.
    const KINDS: [[usize; 3]; 2] =
        [[0x1_42cf_57b8 - 0x60, 0x1_406e_1da0, 0x1_406e_1e30], [0x1_42cf_5a18 - 0x60, 0x1_406e_2190, 0x1_406e_2220]];
    let mut random = Random::new(seed);
    let guards_areas = seed % 2 == 0;
    let [class, process, is_listed] = KINDS[usize::from(guards_areas)];
    let nearness = game.settings::<Nearness>(0);
    let vigilance = game.settings::<Vigilance>(if seed % 4 == 0 { seed } else { 0 });
    let mut model = Model::new(&mut random);
    apply(&model);
    original::forget_ways(0.0);
    let state = room(8);
    call!(game, NEW, fn(Object) -> Object, state);
    let mut their = Theirs::new(class, state);
    let mut guard = Guard::default();
    assert_eq!(our_areas(&guard, &model), their_areas(state));
    let mut inputs = Vec::new();
    for frame in 0..15 {
        if frame > 0 {
            model.change(&mut random);
        }
        model.level = if chance(&mut random, 6) { random.below(4) } else { 0 };
        apply(&model);
        if frame == 0 || chance(&mut random, 6) {
            inputs = guard_inputs(guards_areas, &model, &nearness, &mut random);
        }
        their.set_inputs(&inputs, &model);
        let (procedure, mut our) = our_inputs(&inputs);
        let quest = Some(Link::new(QUEST));
        let finder = Finder { person: things().keys[ME], quest, inputs: &|_| None, world: &model, nearness: &nearness };
        let given = Given { procedure: &procedure, inputs: &mut our, finder: &finder };
        let sentry =
            Sentry { closeness: CLOSENESS[model.level as usize], is_scene_busy: model.is_scene_busy, clock: now() };
        // Whether what they guard is in a list of any forms, which can be asked before the first frame.
        let place = one_of(&mut random, &[2, THING, 7]);
        let listed = [
            things().objects[place],
            things().form(one_of(&mut random, &[PEOPLE, OTHER_PEOPLE, OBJECTS])),
            things().form(one_of(&mut random, &CELLS)),
        ];
        let listed = &listed[random.below(3) as usize..];
        let list = room(0x10);
        set_list(list, listed);
        let links: Vec<_> = listed.iter().map(|&form| Link::new(FormId(read(form, 0x14)))).collect();
        let what = format!("seed {seed}, frame {frame}, {links:?}, {inputs:?}\n{model:?}");
        let asks = |guard: &mut Guard, seen: &mut Seen| {
            let is_valid = guard.guarded_area.is_some_and(|area| area.is_valid(&model));
            let ours =
                if guards_areas { guard.guards_any_in_areas(&given, &links) } else { guard.guards_any(&given, &links) };
            if !can_game_look_up(guard, guards_areas, is_valid, state, &model) {
                return false;
            }
            let (procedure, context) = (their.procedure(), their.context());
            let theirs = call!(game, is_listed, fn(Object, Object, Object) -> bool, procedure, context, list);
            assert_eq!(ours, theirs, "{what}");
            assert_eq!(our_areas(guard, &model), their_areas(state), "{what}");
            seen.listed += usize::from(theirs);
            true
        };
        let asks_first = chance(&mut random, 4);
        if asks_first && !asks(&mut guard, seen) {
            return;
        }
        // In a busy scene, the game does not look the areas up, so they have to stay as they are.
        let stays = model.is_scene_busy || guard.guarded_area.is_some_and(|area| area.is_valid(&model));
        let mut watcher = Ours::new(&model, None, 0, 0.0);
        let our_outcome = if guards_areas {
            guard.go_on_in_areas(&given, &sentry, &vigilance, forms(), &mut watcher)
        } else {
            guard.go_on(&given, &sentry, &vigilance, forms(), &mut watcher)
        };
        if !can_game_look_up(&guard, guards_areas, stays, state, &model) {
            return;
        }
        let (outcome, events) = their.run(game, &model, process);
        assert_eq!(watcher.events, events, "{what}");
        assert_eq!(our_outcome, outcome, "{what}");
        assert_eq!(our_areas(&guard, &model), their_areas(state), "{what}");
        seen.warnings += events.iter().filter(|event| matches!(event, Event::Warned(..))).count();
        seen.suspicions += usize::from(matches!(inputs[1], Input::Target(_)) && events.len() > 2);
        if !asks_first && !asks(&mut guard, seen) {
            return;
        }
    }
    let mut doer = Ours::new(&model, None, 0, 0.0);
    guard.stop(&mut doer);
    assert_eq!(doer.events, their.stop(game, &model, STOP));
}

#[test]
#[ignore = "needs private/kit and private/pdb"]
fn guards_watch_the_same() {
    let game = stage();
    let mut seen = Seen::default();
    for seed in seeds(4000) {
        guards_the_same(&game, seed, &mut seen);
    }
    let Seen { warnings, suspicions, listed } = seen;
    assert!([warnings, suspicions, listed].into_iter().all(|count| count > 300), "{seen:?}");
}

#[test]
#[ignore = "needs private/kit and private/pdb"]
fn people_keep_an_eye_on_the_same() {
    const PROCESS: usize = 0x1_406e_6f90;
    const CLASS: usize = 0x1_42cf_6838 - 0x60;
    let game = stage();
    let (mut watched, mut failed) = (0, 0);
    for seed in seeds(3000) {
        let mut random = Random::new(seed);
        let nearness = game.settings::<Nearness>(0);
        let mut model = Model::new(&mut random);
        apply(&model);
        let state = room(4);
        let mut their = Theirs::new(CLASS, state);
        let mut eye = KeepAnEyeOn::default();
        let mut area = |one_in: u32| {
            if chance(&mut random, one_in) {
                Input::Missing
            } else {
                Input::Area(model.any_area(&mut random, &nearness))
            }
        };
        let (observed, last) = (area(1000), area(2));
        let inputs = [Input::people(&mut random, 0..9), observed, last];
        their.set_inputs(&inputs, &model);
        if let Input::Objects(_) = inputs[0] {
            their.start_list_early(0);
        }
        for frame in 0..12 {
            if frame > 0 {
                model.change(&mut random);
            }
            model.level = if chance(&mut random, 6) { random.below(4) } else { 0 };
            apply(&model);
            let (procedure, mut our) = our_inputs(&inputs);
            let finder = Finder {
                person: things().keys[ME],
                quest: None,
                inputs: &|_| None,
                world: &model,
                nearness: &nearness,
            };
            let given = Given { procedure: &procedure, inputs: &mut our, finder: &finder };
            let mut watcher = Ours::new(&model, None, 0, 0.0);
            let our_outcome = eye.go_on(&given, CLOSENESS[model.level as usize], &mut watcher);
            let (outcome, events) = their.run(&game, &model, PROCESS);
            let what = format!("seed {seed}, frame {frame}, {inputs:?}\n{model:?}");
            assert_eq!(watcher.events, events, "{what}");
            assert_eq!(our_outcome, outcome, "{what}");
            let ours = [&eye.observed_area, &eye.final_area].map(|area| area_bytes(area.as_ref(), &model));
            assert_eq!(ours, read::<[Object; 2]>(state, 8).map(bytes_of_area), "{what}");
            watched += events.iter().filter(|event| matches!(event, Event::Watched(..))).count();
            failed += usize::from(outcome == Outcome::Failed);
        }
    }
    assert!(watched > 300 && failed > 300, "{watched} {failed}");
}

/// A guard who warns somebody already only turns to others who are closer.
#[test]
#[ignore = "needs private/kit and private/pdb"]
fn the_same_people_are_warned_next() {
    const NEW: usize = 0x1_406a_2310;
    const FIND: usize = 0x1_406e_3240;
    const FOUND: usize = 0x18;
    let game = stage();
    let mut found_often = [0; 2];
    for seed in seeds(20_000) {
        let mut random = Random::new(seed);
        let nearness = game.settings::<Nearness>(0);
        let vigilance = game.settings::<Vigilance>(0);
        let model = Model::new(&mut random);
        apply(&model);
        let mut area = || (!chance(&mut random, 4)).then(|| model.any_area(&mut random, &nearness));
        let (warned_area, guarded_area) = (area(), area());
        let is_there = |&place: &usize| !model.things[place].is_gone;
        let guarded = (!chance(&mut random, 3)).then(|| random.below(COUNT as u32) as usize).filter(is_there);
        let warned = (!chance(&mut random, 3)).then(|| random.below(THING as u32) as usize).filter(is_there);
        let target = chance(&mut random, 2).then(|| any_target(&mut random));
        // Guards leave this out before, as the game would crash.
        let target = target.filter(|target| target.who != TargetChoice::Object(None));

        let finder = Finder {
            person: things().keys[ME],
            quest: Some(Link::new(QUEST)),
            inputs: &|_| None,
            world: &model,
            nearness: &nearness,
        };
        let search = Search {
            suspicion: &Suspicion { of: target, finder: &finder, forms: forms() },
            guarded: guarded.map(|place| things().keys[place]),
            warned_area,
            guarded_area,
            warned: warned.map(|place| things().keys[place]),
            attention: Attention { seconds: vigilance.memory, clock: now() },
        };
        let mut watcher = Ours::new(&model, None, 0, 0.0);
        let found = search.find(&mut watcher);

        let object = |place: Option<usize>| place.map_or(0, |place| things().objects[place]);
        let [their_warned_area, their_guarded_area] =
            [warned_area, guarded_area].map(|area| original::area_of(area.as_ref(), &model));
        let their_target = target.map_or(0, |target| original::make_target(&target));
        let theirs = room(0xc);
        let events = original::watch(&model, &game, || {
            call!(
                game,
                NEW,
                fn(Object, Object, Object, Object, Object, Object, Object, Object, Object) -> Object,
                theirs,
                object(Some(ME)),
                things().form(QUEST),
                object(guarded),
                their_target,
                object(warned),
                their_warned_area,
                their_guarded_area,
                0
            );
            call!(game, FIND, fn(Object, Object), things().process, theirs);
        });
        let what =
            format!("seed {seed}, {guarded:?} {warned:?} {target:?} {warned_area:?} {guarded_area:?}\n{model:?}");
        assert_eq!(watcher.events, events, "{what}");
        let their_found = read::<Object>(theirs, FOUND);
        assert_eq!(found, (their_found != 0).then(|| things().key_of(their_found)), "{what}");
        found_often[usize::from(warned.is_some())] += usize::from(found.is_some());
    }
    assert!(found_often.into_iter().all(|count| count > 300), "{found_often:?}");
}
