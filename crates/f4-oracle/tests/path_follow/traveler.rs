//! Travels over places that are not loaded.

use f4_core::random::Random;
use f4_forms::{Link, form::FormId, navmesh::Place};
use f4_navigation::{
    Destination, Stop,
    follow::{
        Course, Event,
        traveler::{TravelStage, Traveler},
    },
};
use f4_oracle::game::game;
use glam::Vec3;
use proptest::prelude::*;

use crate::{
    original::{Choices, assert_vectors, call, many},
    solution::{Address, MANY_USERS, any_points, forget_memory, get, memory, put},
    walker::any_task,
    world::{Cells, Parts, World, act, cell_at, place_of},
};

/// The places of a `MovementAgentPathFollowerVirtual`.
mod place {
    pub const PLANNER: usize = 0x18;
    pub const PATH_MANAGER: usize = 0x20;
    pub const QUERY: usize = 0x28;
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

    let agent = memory(0x60);
    call!(game, 0x1_4254_26b0, (Address) -> Address, agent);
    put(agent, 8, MANY_USERS);
    put(agent, 0x10, parts.state);
    put(agent, place::REGISTRY, parts.registry);
    // SAFETY: a part of the agent.
    let part = |offset: usize| unsafe { agent.byte_add(offset) };
    let request = (parts.task(&task), parts.course(&game, &course));
    call!(game, 0x1_4254_2ae0, (Address, &Address, &Address), part(place::PATH_MANAGER), &request.0, &request.1);
    let mut ours = Traveler::default();
    ours.set_path(task, course.clone());

    for step in 0..60 {
        let seconds = if choices.one_in(10) { 0.0 } else { choices.between(0.0, 3.0) };
        let ((), after) = act(&world, &game, || {
            call!(game, 0x1_4254_2a90, (Address, &[f32; 4]), part(place::PLANNER), &[seconds, 0.0, 0.0, 0.0])
        });
        let events = ours.next(&world.body, world.place, seconds, &cells);
        let context = || {
            format!(
                "step {step}: {events:?}\nhere, {:?} {:?} in the game\n{course:?}\n{task:?}\n{world:?}",
                after.warps, after.sent
            )
        };
        prop_assert_eq!(ours.stage() as u32, get::<u32>(agent, place::STAGE), "{}", context());
        let warps: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Event::Warps(warp) => Some(*warp),
                _ => None,
            })
            .collect();
        prop_assert_eq!(warps.len(), after.warps.len(), "{}", context());
        for (ours, (position, cell, angles)) in warps.iter().zip(&after.warps) {
            let is_same = ours.position == *position && ours.angles == *angles;
            prop_assert!(is_same, "{ours:?} {position} {angles}\n{}", context());
            prop_assert_eq!(ours.place, place_of(*cell));
        }
        let acts = events.iter().filter(|event| matches!(event, Event::Acts(_))).count();
        prop_assert_eq!(acts * 2, after.sent.len(), "{}", context());

        let query = part(place::QUERY);
        prop_assert_eq!(ours.has_arrived(), call!(game, 0x1_4254_2d50, (Address) -> bool, query));
        let mut answer = [0u32; 2];
        call!(game, 0x1_4254_2c00, (Address, Address, *mut u32), part(place::PATH_MANAGER), agent, &mut answer[0]);
        prop_assert_eq!(ours.needs_path(), answer[0] != 0);
        if ours.stage() != TravelStage::Travels && choices.one_in(3) {
            break;
        }

        if let Some(warp) = warps.last() {
            assert_vectors!(warp.position, after.warps[warps.len() - 1].0.to_array());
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
            call!(game, 0x1_4254_2c70, (Address), part(place::PATH_MANAGER));
            ours.clear_path();
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(many(3_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn travels_are_the_same(seed: u32) {
        travel(seed)?;
    }
}
