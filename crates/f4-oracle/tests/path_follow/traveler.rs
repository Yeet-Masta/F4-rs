//! Travels over places that are not loaded.

use f4_core::random::Random;
use f4_forms::{Link, form::FormId, navmesh::Place};
use f4_navigation::{
    Destination, Stop,
    follow::{
        Course, Event, Warp,
        traveler::{TravelStage, Traveler},
    },
};
use f4_oracle::game::{Game, game};
use glam::Vec3;
use proptest::prelude::*;

use crate::{
    cases,
    original::{Choices, assert_vectors, call},
    saves::{self, Tape},
    solution::{Address, MANY_USERS, any_points, forget_memory, get, memory, put},
    walker::any_task,
    world::{Cells, Parts, World, act, cell_at, place_of},
};

/// The places of a `MovementAgentPathFollowerVirtual`.
mod place {
    pub const PLANNER: usize = 0x18;
    pub const PATH_MANAGER: usize = 0x20;
    pub const QUERY: usize = 0x28;
    pub const SET: usize = 0x30;
    pub const STAGE: usize = 0x40;
    pub const REGISTRY: usize = 0x58;
}

/// The stops of a way through two worlds and a cell inside, with doors between them.
fn any_stops(choices: &mut Choices) -> Vec<Stop> {
    let link = |number| Link::new(FormId(number));
    let mut space = Place::World { world: link(1), x: 0, y: 0 };
    let mut stops: Vec<Stop> = Vec::new();
    for point in any_points(choices, 7) {
        let mut door = choices.one_in(6).then(|| Link::new(FormId(choices.0.below(4))));
        let mut add = |space: Place, door| {
            let place = cell_at(point.position.with_x(point.position.x.max(-900.0)), space).unwrap();
            stops.push(Stop { position: point.position, place, mesh: None, triangle: None, is_exact: true, door });
        };
        add(space, door.take());
        if stops.last().is_some_and(|stop| stop.door.is_some()) && !choices.one_in(6) {
            space = match space {
                Place::World { .. } => Place::Cell(Some(link(choices.0.below(2) + 5))),
                Place::Cell(_) => Place::World { world: link(choices.0.below(2) + 1), x: 0, y: 0 },
            };
        }
    }
    if let [stop] = stops.as_slice() {
        stops.push(Stop { position: stop.position + choices.vector(100.0), door: None, ..*stop });
    }
    stops
}

/// A `MovementAgentPathFollowerVirtual`.
struct Original<'a> {
    game: &'a Game,
    agent: Address,
}

impl<'a> Original<'a> {
    fn new(game: &'a Game, parts: &Parts) -> Self {
        let agent = memory(0x60);
        call!(game, 0x1_4254_26b0, (Address) -> Address, agent);
        put(agent, 8, MANY_USERS);
        put(agent, 0x10, parts.state);
        put(agent, place::REGISTRY, parts.registry);
        Self { game, agent }
    }

    /// Saves both, and reads what they have written.
    fn reload(&self, ours: &mut Traveler, parts: &Parts) -> Result<(Traveler, Self), TestCaseError> {
        let theirs = saves::save(self.game, 0x1_4254_3040, self.agent);
        let mut tape = Tape::default();
        ours.visit(&mut tape);
        prop_assert_eq!(&tape.values, &theirs.values);
        let loaded = Self::new(self.game, parts);
        saves::load(self.game, 0x1_4254_3090, loaded.agent, &theirs);
        let (mut traveler, mut rewound) = (Traveler::default(), tape.rewound());
        traveler.visit(&mut rewound);
        prop_assert!(rewound.is_over());
        Ok((traveler, loaded))
    }

    fn part(&self, offset: usize) -> Address {
        // SAFETY: a part of the agent.
        unsafe { self.agent.byte_add(offset) }
    }

    /// Fails if it is not the same as ours after both did this.
    fn compare(&self, ours: &Traveler, events: &[Event], after: &World) -> Result<(), TestCaseError> {
        let (game, query) = (self.game, self.part(place::QUERY));
        prop_assert_eq!(ours.stage() as u32, get::<u32>(self.agent, place::STAGE));
        let warps: Vec<_> = warps(events).collect();
        prop_assert_eq!(warps.len(), after.warps.len());
        for (ours, (position, cell, angles)) in warps.iter().zip(&after.warps) {
            assert_vectors!(ours.position, position.to_array());
            assert_vectors!(ours.angles, angles.to_array());
            prop_assert_eq!(ours.place, place_of(*cell));
        }
        let acts = events.iter().filter(|event| matches!(event, Event::Acts(_))).count();
        prop_assert_eq!(acts * 2, after.sent.len());

        prop_assert_eq!(ours.was_interrupted(), call!(game, 0x1_4254_2da0, (Address) -> bool, query));
        prop_assert_eq!(ours.is_busy(), call!(game, 0x1_4254_2e00, (Address) -> bool, query));
        prop_assert_eq!(ours.has_arrived(), call!(game, 0x1_4254_2d50, (Address) -> bool, query));
        let (manager, mut answer) = (self.part(place::PATH_MANAGER), [0u32; 2]);
        call!(game, 0x1_4254_2c00, (Address, Address, *mut u32), manager, self.agent, &mut answer[0]);
        prop_assert_eq!(ours.needs_path(), answer[0] != 0);
        Ok(())
    }
}

fn warps(events: &[Event]) -> impl Iterator<Item = Warp> {
    events.iter().filter_map(|event| match event {
        Event::Warps(warp) => Some(*warp),
        Event::Approaches(_) | Event::Acts(_) => None,
    })
}

fn travel(seed: u32) -> Result<(), TestCaseError> {
    forget_memory();
    let mut game = game();
    let parts = Parts::new(&mut game);
    let cells = Cells::new(&game);
    let mut choices = Choices(Random::new(seed));
    let (mut task, course) = any_task(&mut choices, any_points(&mut Choices(Random::new(seed)), 3));
    let mut path = course.path;
    path.stops = any_stops(&mut choices);
    let (first, last) = (path.stops[0], path.stops[path.stops.len() - 1]);
    let beside = if choices.one_in(3) { choices.vector(200.0) } else { Vec3::ZERO };
    task.goal = Destination { position: last.position + beside, place: last.place, ..task.goal };
    let course = Course::from(path);
    let near = first.position + choices.vector(40.0);
    let mut world = World::new(&mut choices, seed, near);
    world.place = first.place;
    world.body.angles = choices.angles();

    let (mut ours, mut original) = (Traveler::default(), Original::new(&game, &parts));
    let (request, solution) = (parts.task(&task), parts.course(&game, &course));
    let manager = original.part(place::PATH_MANAGER);
    call!(game, 0x1_4254_2ae0, (Address, &Address, &Address), manager, &request, &solution);
    ours.set_path(task, course.clone());

    for step in 0..60 {
        let seconds = if choices.one_in(10) { 0.0 } else { choices.between(0.0, 3.0) };
        let ((), after) = act(&world, &game, || {
            let planner = original.part(place::PLANNER);
            call!(game, 0x1_4254_2a90, (Address, &[f32; 4]), planner, &[seconds, 0.0, 0.0, 0.0]);
        });
        let events = ours.next(&world.body, world.place, seconds, &cells);
        original.compare(&ours, &events, &after).map_err(|error| {
            TestCaseError::fail(format!("step {step}: {error}\n{events:?}\n{course:?}\n{task:?}\n{world:?}"))
        })?;
        if ours.stage() != TravelStage::Travels && choices.one_in(3) {
            break;
        }

        if let Some(warp) = warps(&events).last() {
            (world.body.position, world.place) = (warp.position, warp.place);
            world.body.position.z -= task.float_height.unwrap_or(0.0);
        }
        if choices.one_in(12) {
            world.body.position += choices.vector(100.0);
        }
        if choices.one_in(60) {
            world.place = last.place;
        }
        world.change(&mut choices);
        if choices.one_in(100) {
            call!(game, 0x1_4254_2c70, (Address), original.part(place::PATH_MANAGER));
            ours.clear_path();
        }
        if choices.one_in(60) {
            let now_or_never = choices.one_in(2);
            let preference = u32::from(!now_or_never);
            let stopped = call!(game, 0x1_4254_2f70, (Address, u32) -> u32, original.part(place::SET), preference);
            if now_or_never {
                ours.stop();
            }
            prop_assert_eq!(stopped, if now_or_never { 2 } else { 0 });
        }
        if choices.one_in(20) {
            (ours, original) = original.reload(&mut ours, &parts)?;
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(cases(3_000, 100_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn travels_are_the_same(seed: u32) {
        travel(seed)?;
    }
}
