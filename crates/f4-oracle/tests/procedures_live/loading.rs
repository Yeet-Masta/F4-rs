//! People who are loaded in the middle of such a procedure: where they are put, and who sits or sleeps at once.

use f4_ai::packages::{
    places::Kind,
    tree::{
        Outcome,
        live::{
            Target,
            loading::{Loaded, Whereabouts, whereabouts_at_rest},
            meal::Food,
            rest::Rest,
        },
    },
};
use f4_forms::{FormId, Link};
use f4_oracle::game::Game;
use f4_world::ReferenceKey;

use super::{
    original::{self, Object, by_handle, get, put, room},
    resting,
    sandbox::{AREA, FORMS, Frame, INPUT, Pair, habits, outcome, prepared, their_rest},
    tries,
    world::{Chance, ME, PLACES, World},
};

impl Loaded for World {
    fn is_drawn(&self) -> bool {
        self.is_drawn
    }
    fn is_set_up(&self, object: ReferenceKey) -> bool {
        let thing = &self.things[self.number(object)];
        let is_cell_loaded = || thing.presence.cell.is_some_and(|cell| self.loaded_cells[World::cell_number(cell)]);
        thing.has_model || is_cell_loaded()
    }
    fn places_to_be_in(&self, furniture: ReferenceKey) -> Vec<u32> {
        self.things[self.number(furniture)].exits.clone()
    }
    fn use_free(&mut self, furniture: ReferenceKey) -> Option<u32> {
        self.use_first_free(self.number(furniture))
    }
    fn fights(&self) -> bool {
        self.fights
    }
    fn is_for_fights(&self, furniture: ReferenceKey) -> bool {
        self.things[self.number(furniture)].is_for_fights
    }
    fn is_stopped(&self) -> bool {
        self.is_stopped
    }
}

/// Makes up what only matters for loading, on both sides.
fn prepare(world: &mut World, chance: &mut Chance) {
    world.is_drawn = chance.one_in(2);
    world.fights = chance.one_in(3);
    world.is_stopped = chance.one_in(2);
    world.loaded_cells = std::array::from_fn(|_| chance.one_in(3));
    for thing in &mut world.things {
        thing.has_model = chance.one_in(3);
        thing.is_for_fights = chance.one_in(2);
        thing.exits = (0..chance.below(4)).map(|_| chance.below(PLACES as u32)).collect();
    }
    let (me, number) = (world.things[ME].presence, 3 + chance.below(world.things.len() as u32 - 3) as usize);
    if chance.one_in(2) {
        // They had something before.
        world.furniture = Some(number);
        world.place = Some(chance.below(PLACES as u32));
        world.things[number].users[0] = Some(ME);
        if chance.one_in(2) {
            world.occupied = Some(number);
        }
    }
    for thing in world.things.iter_mut().skip(2) {
        if chance.one_in(2) {
            (thing.presence.cell, thing.presence.space) = (me.cell, me.space);
        }
    }
    let world = world.clone();
    original::with_world(|theirs| *theirs = world);
    original::update();
}

/// Where the game puts somebody.
fn their_whereabouts(game: &Game, address: Object, frame: &Frame) -> (Option<Whereabouts>, Outcome) {
    let visitor = room(0x40);
    put(frame.context, 0x10, [false, false, false]);
    // SAFETY: all `InitActorLocation` have this signature.
    unsafe {
        game.function::<unsafe extern "win64" fn(Object, Object, Object)>(address)(
            frame.procedure,
            frame.context,
            visitor,
        );
    }
    let [area, target]: [Object; 2] = get(visitor, 8);
    let marker = by_handle(get(visitor, 0x18));
    let [is_random, _, only_preferred]: [bool; 3] = get(visitor, 0x1c);
    let is_found: bool = get(visitor, 0x21);
    let found = match (original::area_of(area), marker) {
        (Some(area), None) => {
            assert!(is_random);
            Some(Whereabouts::Within { area, only_preferred })
        }
        (None, Some(marker)) => Some(Whereabouts::At(original::with_world(|world| world.things[marker].key))),
        (None, None) if target != 0 => Some(Whereabouts::AtTarget(original::target_of(target))),
        (None, None) => None,
        (Some(_), Some(_)) => panic!("one place, and not two"),
    };
    assert_eq!(is_found, found.is_some());
    (found, outcome(frame.context))
}

/// Lets the game put somebody into furniture.
fn settle(game: &Game, address: Object, frame: &Frame) -> Outcome {
    /// Where the game says that people are loaded into furniture.
    const INTO_FURNITURE: usize = 0x34;
    put(frame.context, 0x10, [false, false, false]);
    put(frame.shared, INTO_FURNITURE, true);
    // SAFETY: all `InitActorAnimPose` have this signature.
    unsafe { game.function::<unsafe extern "win64" fn(Object, Object)>(address)(frame.procedure, frame.context) };
    outcome(frame.context)
}

#[test]
#[ignore = "needs private/kit"]
fn people_who_rest_are_loaded_alike() {
    const CONSTRUCT: Object = 0x1_406f_fda0;
    /// `InitExecState`, `InitActorLocation` and `InitActorAnimPose` of `BGSProcedureSit` and `BGSProcedureSleep`.
    const PROCEDURES: [[Object; 3]; 2] =
        [[0x1_406f_f200, 0x1_406f_f250, 0x1_406f_edf0], [0x1_406f_fb30, 0x1_406f_fb80, 0x1_406f_f710]];

    let game = prepared();
    let (mut settled, mut stayed, mut posed) = (0, 0, 0);
    for seed in 1..=tries(20_000) {
        let (mut world, mut chance) = resting::begin(&game, seed, Kind::Furniture);
        prepare(&mut world, &mut chance);
        let sleeps = seed % 2 == 1;
        let [begin, place, pose] = PROCEDURES[usize::from(sleeps)];
        let state = resting::construct(&game, CONSTRUCT, 0x28);
        let frame = Frame::new(state, begin);
        put(frame.inputs, 0, original::target_input() + 8);

        let (theirs, _) = their_whereabouts(&game, place, &frame);
        let ours = whereabouts_at_rest(0, sleeps, &mut world);
        assert_eq!(ours, theirs, "{seed}");
        stayed += u32::from(ours.is_none());
        assert_eq!(original::comparable(&mut world), original::take_events(), "{seed}");

        let theirs = settle(&game, pose, &frame);
        let rest = Rest::new(INPUT, sleeps);
        let ours = rest.settle(&mut world);
        let events = original::comparable(&mut world);
        assert_eq!(events, original::take_events(), "{seed}");
        assert_eq!(ours, theirs, "{seed}");
        assert_eq!(rest, their_rest(state), "{seed}");
        let did = |name| events.iter().any(|event| format!("{event:?}").contains(name));
        settled += u32::from(did("UseAtOnce"));
        posed += u32::from(did("Pose(Sitting)") || did("Pose(Sleeping)"));
    }
    assert!(settled > 1000 && stayed > 100 && posed > 300, "{settled} {stayed} {posed}");
}

#[test]
#[ignore = "needs private/kit"]
fn people_at_idle_markers_are_loaded_alike() {
    const PLACE: Object = 0x1_4070_95d0;

    let game = prepared();
    resting::begin(&game, 1, Kind::IdleMarker);
    let frame = Frame::new(room(0x48), 0);
    assert_eq!(their_whereabouts(&game, PLACE, &frame).0, None);
    put(frame.inputs, 0, original::target_input() + 8);
    assert_eq!(their_whereabouts(&game, PLACE, &frame).0, Some(Whereabouts::AtTarget(Target::Input(0))));
}

#[test]
#[ignore = "needs private/kit"]
fn people_in_a_sandbox_are_loaded_alike() {
    const PLACE: Object = 0x1_406f_3bb0;
    const POSE: Object = 0x1_406f_3860;

    let game = prepared();
    let habits = habits(&game);
    let (mut settled, mut at_markers, mut within) = (0, 0, 0);
    for seed in 1..=tries(3000) {
        let mut pair = Pair::new(&game, seed);
        let mut chance = Chance::new(u64::from(seed) ^ 0x1234_0000);
        for frame in 0..chance.below(8) {
            pair.go_on(&game, &habits).unwrap_or_else(|problem| panic!("person {seed}, frame {frame}: {problem}"));
        }
        prepare(&mut pair.our_world, &mut chance);
        let found = (!chance.one_in(10)).then_some(pair.area);
        let food = Food { forms: &FORMS, usual: Some(Link::new(FormId(super::eating::FOOD_LIST))) };

        AREA.set(found);
        let theirs = their_whereabouts(&game, PLACE, &pair.stage);
        let their_events = original::take_events();
        original::forget_old_answers(pair.their_answers());
        let options = pair.given.options();
        let ours = pair.ours.whereabouts(options, || found, food, &mut pair.our_world, &habits);
        let ours = ours.map_or((None, Outcome::Failed), |ours| (ours, Outcome::Continues));
        assert_eq!(original::comparable(&mut pair.our_world), their_events, "{seed}");
        assert_eq!(ours, theirs, "{seed}");
        match ours.0 {
            Some(Whereabouts::At(_)) => at_markers += 1,
            Some(Whereabouts::Within { .. }) => within += 1,
            Some(Whereabouts::AtTarget(_)) | None => {}
        }
        if !pair.ours.area.is_some_and(|area| area.is_valid(&pair.our_world)) {
            // The game only reads the inputs once there is an area.
            continue;
        }
        pair.compare(&format!("person {seed}"));

        AREA.set(found);
        settle(&game, POSE, &pair.stage);
        let their_events = original::take_events();
        original::forget_old_answers(pair.their_answers());
        pair.ours.settle(options, || found, food, &mut pair.our_world, &habits);
        let events = original::comparable(&mut pair.our_world);
        assert_eq!(events, their_events, "{seed}");
        pair.compare(&format!("person {seed}, settled"));
        settled += u32::from(events.iter().any(|event| format!("{event:?}").contains("UseAtOnce")));
    }
    assert!(settled > 100 && at_markers > 100 && within > 100, "{settled} {at_markers} {within}");
}
