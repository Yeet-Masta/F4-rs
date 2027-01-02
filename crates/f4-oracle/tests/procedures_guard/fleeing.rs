//! To flee, and to stay away.

use f4_ai::packages::{
    choose::Closeness,
    places::{Finder, Nearness},
    tree::{
        Outcome, Turn,
        guard::{
            Avoided, Deed, Given, Goal, Route, Stage,
            flee::{Flee, Panic, Runner},
            stay_away::{Margin, StayAway},
        },
    },
};
use f4_core::random::Random;
use f4_forms::Link;
use f4_oracle::game::Game;
use f4_world::ReferenceKey;

use super::stage::call;
use super::{
    original::{self, Input, Theirs, bytes_of_area, our_inputs, way_number},
    stage::{
        Event, ME, Model, Object, Ours, QUEST, apply, area_bytes, chance, one_of, read, room, seeds, stage, things,
    },
};

pub const CLOSENESS: [Closeness; 4] = [Closeness::High, Closeness::MiddleHigh, Closeness::MiddleLow, Closeness::Low];

/// What the person goes now, as ours asks for it.
pub fn current(model: &Model, is_grab: bool) -> Option<(u32, Stage, bool)> {
    let number = original::current_way();
    (number != 0).then_some((number, model.stage, is_grab))
}

/// The keys of a list of references of the game.
fn references(list: Object, model: &Model) -> Vec<Option<ReferenceKey>> {
    let (first, count) = (read::<Object>(list, 0), read::<u32>(list, 0x10));
    (0..count as usize).map(|place| there(things().key_of_handle(read(first, place * 4)), model)).collect()
}

/// A reference, if it is there. It does not matter how each side remembers one that is gone.
fn there(reference: ReferenceKey, model: &Model) -> Option<ReferenceKey> {
    model.thing(reference).map(|_| reference)
}

fn avoided(avoided: &Avoided, model: &Model) -> Vec<Option<ReferenceKey>> {
    avoided.references().iter().map(|&reference| there(reference, model)).collect()
}

/// What is remembered of fleeing, as numbers that both sides have.
#[derive(Debug, PartialEq)]
struct Remembered {
    goal: Vec<u8>,
    travels: bool,
    way: u32,
    numbers: [f32; 5],
    avoided: Vec<Option<ReferenceKey>>,
    door: Option<ReferenceKey>,
    refuge: Option<ReferenceKey>,
    flags: [bool; 2],
}

fn ours(flee: &Flee<Vec<u8>>, model: &Model) -> Remembered {
    let there = |reference: Option<ReferenceKey>| there(reference?, model);
    Remembered {
        goal: area_bytes(flee.goal.as_ref(), model),
        travels: flee.travel.is_some(),
        way: flee.way.map_or(0, |way| way.0),
        numbers: [flee.distance, flee.goal_radius, flee.avoided_radius, flee.silence, flee.longest_distance],
        avoided: avoided(&flee.avoided, model),
        door: there(flee.door),
        refuge: there(flee.refuge),
        flags: [flee.has_escaped, flee.finds_own_goal],
    }
}

fn theirs(state: Object, model: &Model) -> Remembered {
    let there = |offset| there(things().key_of_handle(read(state, offset)), model);
    Remembered {
        goal: bytes_of_area(read(state, 8)),
        travels: read::<Object>(state, 0x10) != 0,
        way: way_number(read(state, 0x18)),
        numbers: read(state, 0x2c),
        avoided: references(state + 0x40, model),
        door: there(0x58),
        refuge: there(0x5c),
        flags: read(state, 0x60),
    }
}

fn flee_inputs(model: &Model, nearness: &Nearness, random: &mut Random) -> Vec<Input> {
    let goal = if chance(random, 2) { Input::Missing } else { Input::Area(model.any_area(random, nearness)) };
    vec![
        Input::people(random, 1..9),
        goal,
        Input::bool(random),
        Input::float(random, &[0.0, 90.0, 300.0]),
        Input::float(random, &[0.0, 5.0, 50.0, 300.0]),
        Input::float(random, &[0.0, 100.0, 101.0, 500.0, 2500.0]),
        Input::bool(random),
        Input::bool(random),
        Input::bool(random),
        Input::bool(random),
        Input::bool(random),
    ]
}

/// Counts what has to be seen in a test.
#[derive(Debug, Default)]
struct Seen {
    near: usize,
    away: usize,
    places: usize,
    behind_doors: usize,
    travels: usize,
    ends: usize,
    interruptions: usize,
}

impl Seen {
    fn add(&mut self, events: &[Event], outcome: Outcome) {
        for event in events {
            match event {
                Event::SetOut(Route::Walk(walk)) => match walk.goal {
                    Goal::Near(_) => self.near += 1,
                    Goal::Away(_) => self.away += 1,
                    Goal::Place { .. } => self.places += 1,
                    Goal::Behind(_) => self.behind_doors += 1,
                },
                Event::Travelled(_) => self.travels += 1,
                Event::Did(Deed::EndInterruption) => self.interruptions += 1,
                _ => {}
            }
        }
        self.ends += usize::from(outcome == Outcome::Succeeded);
    }
}

fn flees_the_same(game: &Game, seed: u32, seen: &mut Seen) {
    const PROCESS: usize = 0x1_406d_3d30;
    const CLASS: usize = 0x1_42cf_3fa8 - 0x60;
    const NEW: usize = 0x1_406d_4580;
    const STOP: usize = 0x1_406d_4f10;
    let mut random = Random::new(seed);
    let (nearness, panic) =
        (game.settings::<Nearness>(0), game.settings::<Panic>(if seed % 4 == 0 { seed } else { 0 }));
    let mut model = Model::new(&mut random);
    apply(&model);
    original::forget_ways(random.between(-1.0, 3.0));
    let state = room(0x10);
    call!(game, NEW, fn(Object) -> Object, state);
    let mut their = Theirs::new(CLASS, state);
    let mut flee = Flee::default();
    assert_eq!(ours(&flee, &model), theirs(state, &model));
    let mut ways = 0;
    let mut inputs = flee_inputs(&model, &nearness, &mut random);
    for frame in 0..25 {
        if frame > 0 {
            model.change(&mut random);
        }
        model.level = if chance(&mut random, 6) { random.below(4) } else { 0 };
        // A package that the game made ends soon.
        model.flees_for_game = seed % 3 == 0;
        // In the original, who has a goal and has lost it crashes.
        apply(&model);
        if chance(&mut random, 8) {
            inputs = flee_inputs(&model, &nearness, &mut random);
        }
        their.set_inputs(&inputs, &model);
        let (procedure, mut our) = our_inputs(&inputs);
        let quest = Some(Link::new(QUEST));
        let finder = Finder { person: things().keys[ME], quest, inputs: &|_| None, world: &model, nearness: &nearness };
        let given = Given { procedure: &procedure, inputs: &mut our, finder: &finder };
        let runner = Runner {
            closeness: CLOSENESS[model.level as usize],
            seconds: model.seconds,
            interacting: model.interacting,
            is_mounted: model.is_mounted,
            is_overburdened: model.is_overburdened,
            flees_for_game: model.flees_for_game,
            is_persistent: model.is_persistent,
            cannot_open_doors: model.cannot_open_doors,
            body_radius: model.body_radius,
        };
        let way = current(&model, false);
        let before = (ours(&flee, &model), way, original::door_timer());
        let mut doer = Ours::new(&model, way, ways, original::door_timer());
        let our_outcome = flee.go_on(&given, &runner, &panic, &mut doer, &mut Turn::default());
        // Without anybody to flee from, the game crashes, and ours asks for no way. A frame can ask twice.
        let count = |is_it: fn(&Event) -> bool| doer.events.iter().filter(|event| is_it(event)).count();
        if count(|event| *event == Event::Did(Deed::StopIdle)) > count(|event| matches!(event, Event::SetOut(_))) {
            return;
        }
        let (outcome, events) = their.run(game, &model, PROCESS);
        let what = format!("seed {seed}, frame {frame}, {before:?}, {inputs:?}\n{model:?}");
        assert_eq!(doer.events, events, "{what}");
        assert_eq!(our_outcome, outcome, "{what}");
        assert_eq!(ours(&flee, &model), theirs(state, &model), "{what}");
        assert_eq!(doer.door_timer, original::door_timer(), "{what}");
        ways = doer.ways;
        seen.add(&events, outcome);
    }
    let mut doer = Ours::new(&model, None, ways, 0.0);
    flee.stop(&mut doer);
    assert_eq!(doer.events, their.stop(game, &model, STOP));
}

#[test]
#[ignore = "needs private/kit and private/pdb"]
fn people_flee_the_same() {
    let game = stage();
    let mut seen = Seen::default();
    for seed in seeds(2000) {
        flees_the_same(&game, seed, &mut seen);
    }
    let Seen { near, away, places, behind_doors, travels, ends, interruptions } = seen;
    let counts = [near, away, places, behind_doors, travels, ends, interruptions];
    assert!(counts.into_iter().all(|count| count > 50), "{seen:?}");
}

#[test]
#[ignore = "needs private/kit and private/pdb"]
fn people_stay_away_the_same() {
    const PROCESS: usize = 0x1_4002_76c0;
    const CLASS: usize = 0x1_42c4_b568 - 0x60;
    const NEW: usize = 0x1_4002_7a80;
    const STOP: usize = 0x1_4002_7cf0;
    let game = stage();
    let mut fled = 0;
    for seed in seeds(2000) {
        let mut random = Random::new(seed);
        let nearness = game.settings::<Nearness>(0);
        let margin = game.settings::<Margin>(if seed % 4 == 0 { seed } else { 0 });
        let mut model = Model::new(&mut random);
        apply(&model);
        let state = room(8);
        call!(game, NEW, fn(Object) -> Object, state);
        let mut their = Theirs::new(CLASS, state);
        let mut stay = StayAway::default();
        let numbers = |state, model: &Model| -> ([f32; 3], Vec<_>, [bool; 2]) {
            (read(state, 0x10), references(state + 0x20, model), read(state, 0x38))
        };
        let our_numbers = |stay: &StayAway, model: &Model| {
            let avoided = avoided(&stay.avoided, model);
            ([stay.distance, stay.goal_radius, stay.avoided_radius], avoided, [stay.is_quiet, stay.faces_danger])
        };
        assert_eq!(our_numbers(&stay, &model), numbers(state, &model));
        // Some people are exactly this far away.
        let distance = random.between(0.0, 600.0);
        let distance = one_of(&mut random, &[distance, distance, 64.0, 128.0]);
        let inputs = [
            Input::people(&mut random, 1..9),
            Input::Float(distance),
            Input::Float(random.between(0.0, 300.0)),
            Input::Float(random.between(0.0, 300.0)),
            Input::bool(&mut random),
            Input::bool(&mut random),
        ];
        their.set_inputs(&inputs, &model);
        for frame in 0..15 {
            if frame > 0 {
                model.change(&mut random);
            }
            model.level = if chance(&mut random, 6) { random.below(4) } else { 0 };
            model.flees_for_game = chance(&mut random, 2);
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
            let mut doer = Ours::new(&model, None, 0, 0.0);
            let our_outcome = stay.go_on(&given, CLOSENESS[model.level as usize], &margin, &mut doer);
            let (outcome, events) = their.run(&game, &model, PROCESS);
            let what = format!("seed {seed}, frame {frame}, {inputs:?}\n{model:?}");
            assert_eq!(doer.events, events, "{what}");
            assert_eq!(our_outcome, outcome, "{what}");
            assert_eq!(our_numbers(&stay, &model), numbers(state, &model), "{what}");
            fled += events.len();
        }
        let mut doer = Ours::new(&model, None, 0, 0.0);
        stay.stop(model.flees_for_game, &mut doer);
        assert_eq!(doer.events, their.stop(&game, &model, STOP));
    }
    assert!(fled > 1000, "{fled}");
}
