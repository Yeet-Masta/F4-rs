//! To hover, to circle, and to grab somebody in flight.

use f4_ai::packages::{
    inputs::Value,
    places::{Finder, Nearness},
    tree::{
        Outcome,
        guard::{
            Arrival, Given,
            flight::{Flyer, Hover, Orbit, Trip},
            grab::Grab,
        },
    },
};
use f4_core::random::Random;
use f4_forms::Link;
use f4_oracle::game::Game;

use super::stage::call;
use super::{
    fleeing::{CLOSENESS, current},
    original::{self, Input, Theirs, bytes_of_area, our_inputs, way_number},
    stage::{Event, ME, Model, Object, Ours, QUEST, apply, area_bytes, chance, read, room, seeds, stage, things},
};

/// What the three procedures have in common for this test.
trait Flying: Copy + Default + std::fmt::Debug {
    /// The table of functions of the procedure, and where the game makes what it remembers, goes on, puts somebody
    /// somewhere, gets a model, and ends.
    const CLASS: usize;
    const NEW: usize;
    const PROCESS: usize;
    const ARRIVE: usize;
    const TAKE_POSE: usize;
    const STOP: Option<usize>;
    const IS_GRAB: bool;

    fn inputs(model: &Model, nearness: &Nearness, random: &mut Random) -> Vec<Input>;
    fn go_on(&mut self, given: &mut Given<'_, Model>, flyer: &Flyer, doer: &mut Ours<'_>) -> Outcome;
    fn arrive(&mut self, given: &mut Given<'_, Model>, arrival: Arrival, flyer: &Flyer, doer: &mut Ours<'_>) -> bool;
    fn take_pose(&mut self, flyer: &Flyer, doer: &mut Ours<'_>);
    fn stop(self, flyer: &Flyer, doer: &mut Ours<'_>);

    /// Whether the procedure has failed for good. The game still does this one frame, and ours does nothing any more.
    fn is_lost(&self, _: &Model) -> bool {
        false
    }

    /// What both sides remember, in the same form: an area or whom it is about, the way, and two switches.
    fn ours(&self, model: &Model) -> (Vec<u8>, u32, [bool; 2]);
    fn theirs(state: Object, model: &Model) -> (Vec<u8>, u32, [bool; 2]);
}

fn number(trip: Trip) -> u32 {
    match trip {
        Trip::None => 0,
        Trip::Asked(way) => super::stage::way_number(way),
        Trip::FromSave => unreachable!(),
    }
}

impl Flying for Hover {
    const CLASS: usize = 0x1_42cf_6398 - 0x60;
    const NEW: usize = 0x1_406e_5f60;
    const PROCESS: usize = 0x1_406e_5450;
    const ARRIVE: usize = 0x1_406e_5200;
    const TAKE_POSE: usize = 0x1_406e_53c0;
    const STOP: Option<usize> = None;
    const IS_GRAB: bool = false;

    fn inputs(model: &Model, nearness: &Nearness, random: &mut Random) -> Vec<Input> {
        vec![Input::Area(model.any_area(random, nearness)), Input::float(random, &[0.0, 40.0, 300.0])]
    }

    fn go_on(&mut self, given: &mut Given<'_, Model>, flyer: &Flyer, doer: &mut Ours<'_>) -> Outcome {
        self.go_on(given, flyer, doer)
    }

    fn arrive(&mut self, given: &mut Given<'_, Model>, arrival: Arrival, _: &Flyer, doer: &mut Ours<'_>) -> bool {
        self.arrive(given, arrival, doer)
    }

    fn take_pose(&mut self, flyer: &Flyer, doer: &mut Ours<'_>) {
        self.take_pose(flyer, doer);
    }

    fn stop(self, _: &Flyer, _: &mut Ours<'_>) {}

    fn ours(&self, model: &Model) -> (Vec<u8>, u32, [bool; 2]) {
        (area_bytes(self.area.as_ref(), model), number(self.trip), [false; 2])
    }

    fn theirs(state: Object, _: &Model) -> (Vec<u8>, u32, [bool; 2]) {
        (bytes_of_area(read(state, 8)), way_number(read(state, 0x10)), [false; 2])
    }
}

impl Flying for Orbit {
    const CLASS: usize = 0x1_42cf_73b8 - 0x60;
    const NEW: usize = 0x1_406e_af80;
    const PROCESS: usize = 0x1_406e_a500;
    const ARRIVE: usize = 0x1_406e_a300;
    const TAKE_POSE: usize = 0x1_406e_a4c0;
    const STOP: Option<usize> = Some(0x1_406e_b3b0);
    const IS_GRAB: bool = false;

    fn inputs(model: &Model, nearness: &Nearness, random: &mut Random) -> Vec<Input> {
        vec![
            Input::Area(model.any_area(random, nearness)),
            Input::float(random, &[0.0, 500.0, 2000.0, 4000.0]),
            Input::float(random, &[0.0, 500.0, 2500.0, 4000.0]),
            Input::float(random, &[0.0, 700.0]),
            Input::float(random, &[0.0, -1.0, 1.0, 0.5]),
        ]
    }

    fn go_on(&mut self, given: &mut Given<'_, Model>, flyer: &Flyer, doer: &mut Ours<'_>) -> Outcome {
        self.go_on(given, flyer, doer)
    }

    fn arrive(&mut self, given: &mut Given<'_, Model>, arrival: Arrival, flyer: &Flyer, doer: &mut Ours<'_>) -> bool {
        self.arrive(given, arrival, flyer, doer)
    }

    fn take_pose(&mut self, flyer: &Flyer, _: &mut Ours<'_>) {
        self.take_pose(flyer);
    }

    fn stop(self, flyer: &Flyer, doer: &mut Ours<'_>) {
        self.stop(flyer, doer);
    }

    fn ours(&self, model: &Model) -> (Vec<u8>, u32, [bool; 2]) {
        (area_bytes(self.area.as_ref(), model), number(self.trip), [self.begins_in_air, false])
    }

    fn is_lost(&self, model: &Model) -> bool {
        !self.area.is_some_and(|area| area.is_valid(model))
    }

    fn theirs(state: Object, _: &Model) -> (Vec<u8>, u32, [bool; 2]) {
        (bytes_of_area(read(state, 8)), way_number(read(state, 0x10)), [read(state, 0x18), false])
    }
}

impl Flying for Grab {
    const CLASS: usize = 0x1_42cf_44b8 - 0x60;
    const NEW: usize = 0x1_406d_9550;
    const PROCESS: usize = 0x1_406d_8a40;
    const ARRIVE: usize = 0x1_406d_8880;
    const TAKE_POSE: usize = 0x1_406d_8a10;
    const STOP: Option<usize> = Some(0x1_406d_95e0);
    const IS_GRAB: bool = true;

    fn inputs(_: &Model, _: &Nearness, random: &mut Random) -> Vec<Input> {
        vec![Input::people(random, 1..9), Input::bool(random)]
    }

    fn go_on(&mut self, given: &mut Given<'_, Model>, flyer: &Flyer, doer: &mut Ours<'_>) -> Outcome {
        self.go_on(given, flyer, doer)
    }

    fn arrive(&mut self, given: &mut Given<'_, Model>, arrival: Arrival, _: &Flyer, doer: &mut Ours<'_>) -> bool {
        self.arrive(given, arrival, doer)
    }

    fn take_pose(&mut self, flyer: &Flyer, _: &mut Ours<'_>) {
        self.take_pose(flyer);
    }

    fn stop(self, flyer: &Flyer, doer: &mut Ours<'_>) {
        self.stop(flyer, doer);
    }

    fn ours(&self, model: &Model) -> (Vec<u8>, u32, [bool; 2]) {
        let target = self.target.filter(|&target| model.thing(target).is_some());
        let place = target.and_then(|target| things().place(target));
        (
            place.map(|place| place as u8).into_iter().collect(),
            self.way.map_or(0, super::stage::way_number),
            [self.begins_in_air, self.is_grabbing],
        )
    }

    fn theirs(state: Object, model: &Model) -> (Vec<u8>, u32, [bool; 2]) {
        let target = model.thing(things().key_of_handle(read(state, 8)));
        (target.map(|(place, _)| place as u8).into_iter().collect(), way_number(read(state, 0x10)), read(state, 0x18))
    }
}

/// What can be seen of a test, so that it can require that all of it was there.
#[derive(Debug, Default)]
struct Seen {
    ways: usize,
    successes: usize,
    failures: usize,
    arrivals: usize,
}

fn flies_the_same<F: Flying>(game: &Game, seed: u32, seen: &mut Seen) {
    let mut random = Random::new(seed);
    let nearness = game.settings::<Nearness>(0);
    let mut model = Model::new(&mut random);
    apply(&model);
    original::forget_ways(0.0);
    let state = room(8);
    call!(game, F::NEW, fn(Object) -> Object, state);
    let mut their = Theirs::new(F::CLASS, state);
    let mut flying = F::default();
    assert_eq!(flying.ours(&model), F::theirs(state, &model));
    let mut inputs = Vec::new();
    let mut our = Default::default();
    let mut ways = 0;
    // Only ways that were asked for near the player end with a grab.
    let mut grabs: Vec<u32> = Vec::new();
    for frame in 0..25 {
        if frame > 0 {
            model.change(&mut random);
        }
        if frame == 0 || chance(&mut random, 8) {
            inputs = F::inputs(&model, &nearness, &mut random);
            apply(&model);
            their.set_inputs(&inputs, &model);
            our = our_inputs(&inputs);
        }
        model.level = if chance(&mut random, 4) { random.below(4) } else { frame / 9 };
        apply(&model);
        let (procedure, our_values) = (&our.0, &mut our.1);
        let quest = Some(Link::new(QUEST));
        let finder = Finder { person: things().keys[ME], quest, inputs: &|_| None, world: &model, nearness: &nearness };
        let mut given = Given { procedure, inputs: our_values, finder: &finder };
        let flyer = Flyer {
            closeness: CLOSENESS[model.level as usize],
            flight: model.flight,
            has_wings: model.has_wings,
            can_fly: model.can_fly,
            has_model: model.has_model,
            is_busy: model.is_busy,
            has_speed: model.has_speed,
        };
        let is_grab = |way: &(u32, _, bool)| grabs.contains(&way.0);
        let way = current(&model, false).map(|way| (way.0, way.1, F::IS_GRAB && is_grab(&way)));
        let mut doer = Ours::new(&model, way, ways, 0.0);
        let before = (flying, way);
        let what = || format!("seed {seed}, frame {frame}, {before:?}, {inputs:?}\n{model:?}");
        match random.below(12) {
            0 => {
                let is_safe = chance(&mut random, 4);
                let arrival = if is_safe { Arrival::Safe } else { Arrival::Anywhere };
                let could = flying.arrive(&mut given, arrival, &flyer, &mut doer);
                let (their_could, events) = their.arrive(game, &model, F::ARRIVE, is_safe);
                assert_eq!(doer.events, events, "arrives: {}", what());
                assert_eq!(could, their_could, "{}", what());
                seen.arrivals += usize::from(!events.is_empty());
            }
            1 => {
                flying.take_pose(&flyer, &mut doer);
                let (_, events) = their.run(game, &model, F::TAKE_POSE);
                assert_eq!(doer.events, events, "takes a pose: {}", what());
            }
            _ => {
                let our_outcome = flying.go_on(&mut given, &flyer, &mut doer);
                let (outcome, events) = their.run(game, &model, F::PROCESS);
                if flying.is_lost(&model) {
                    // If the way ended in the same moment, the game counts that as a success.
                    assert_eq!(our_outcome, Outcome::Failed, "{}", what());
                    assert_ne!(outcome, Outcome::Continues, "{}", what());
                    return;
                }
                assert_eq!(our_outcome, outcome, "{}", what());
                assert_eq!(doer.events, events, "{}", what());
                seen.ways += events.iter().filter(|event| matches!(event, Event::SetOut(_))).count();
                seen.successes += usize::from(outcome == Outcome::Succeeded);
                seen.failures += usize::from(outcome == Outcome::Failed);
            }
        }
        if doer.ways > ways && model.level < 2 {
            grabs.push(doer.ways);
        }
        ways = doer.ways;
        assert_eq!(flying.ours(&model), F::theirs(state, &model), "{}", what());
        if let (Some(Value::Objects(objects)), Input::Objects(_)) = (given.inputs.get(0), &inputs[0]) {
            assert_eq!(objects.objects().len(), their.objects_left(0), "{}", what());
        }
    }
    if let Some(stop) = F::STOP {
        let flyer = Flyer {
            closeness: CLOSENESS[0],
            flight: model.flight,
            has_wings: model.has_wings,
            can_fly: model.can_fly,
            has_model: model.has_model,
            is_busy: model.is_busy,
            has_speed: model.has_speed,
        };
        let mut doer = Ours::new(&model, None, ways, 0.0);
        flying.stop(&flyer, &mut doer);
        assert_eq!(doer.events, their.stop(game, &model, stop));
    }
}

fn all_fly_the_same<F: Flying>() {
    let game = stage();
    let mut seen = Seen::default();
    for seed in seeds(2000) {
        flies_the_same::<F>(&game, seed, &mut seen);
    }
    let Seen { ways, successes, failures, arrivals } = seen;
    assert!([ways, successes, failures, arrivals].into_iter().all(|count| count > 300), "{seen:?}");
}

#[test]
#[ignore = "needs private/kit and private/pdb"]
fn hovering_is_the_same() {
    all_fly_the_same::<Hover>();
}

#[test]
#[ignore = "needs private/kit and private/pdb"]
fn circling_is_the_same() {
    all_fly_the_same::<Orbit>();
}

#[test]
#[ignore = "needs private/kit and private/pdb"]
fn grabbing_is_the_same() {
    all_fly_the_same::<Grab>();
}
