//! What others ask about somebody who follows a path.

use std::{cell::RefCell, ffi::c_void};

use f4_navigation::{
    PathPoint,
    follow::{
        Settings,
        walker::{Follower, Walked, may_start_anywhere},
    },
    walk::{
        Motion, Step,
        choice::{Path as _, TurnInPlace},
        smoothing::Limits,
    },
};
use f4_oracle::assert_same;
use glam::Vec3;
use proptest::prelude::*;

use crate::{
    original::{Aligned, Choices, assert_vectors, call},
    solution::{Address, NODE, get, memory, object, put},
    walker::{Original, place},
    world::{World, act},
};

/// Who is asked, here and in the game.
struct Asked<'a> {
    follower: &'a Follower<u32>,
    settings: &'a Settings,
    original: &'a Original<'a>,
    world: &'a World,
}

/// What the game's follower answers to a question. The answer itself is whether there is one.
macro_rules! answer {
    ($asked:expr, $address:literal, ($($type:ty),*), $($argument:expr),*) => {
        act($asked.world, $asked.original.game, || call!(
            $asked.original.game,
            $address,
            (Address $(, $type)*) -> bool,
            $asked.original.part(place::QUERY) $(, $argument)*
        ))
        .0
    };
}

/// Fails if only one has an answer, or both have another number.
macro_rules! same_number {
    ($ours:expr, $is_there:expr, $theirs:expr) => {
        let (ours, is_there): (Option<f32>, bool) = ($ours, $is_there);
        prop_assert_eq!(ours.is_some(), is_there);
        if let Some(ours) = ours {
            assert_same!(ours, $theirs);
        }
    };
}

/// Fails if others get different answers about a follower here and in the game.
pub fn compare(
    choices: &mut Choices,
    follower: &Follower<u32>,
    settings: &Settings,
    original: &Original<'_>,
    world: &World,
) -> Result<(), TestCaseError> {
    let asked = Asked { follower, settings, original, world };
    compare_states(&asked)?;
    compare_goals(&asked, choices)?;
    compare_later(&asked, choices)?;
    compare_way(&asked, choices)?;
    compare_points(&asked)?;
    compare_needs(&asked)?;
    compare_speeds(&asked, choices)
}

fn compare_states(asked: &Asked<'_>) -> Result<(), TestCaseError> {
    let it = asked.follower;
    prop_assert_eq!(it.has_arrived(), answer!(asked, 0x1_4250_5a30, (),));
    prop_assert_eq!(it.was_interrupted(), answer!(asked, 0x1_4250_5ab0, (),));
    prop_assert_eq!(it.is_busy(), answer!(asked, 0x1_4250_5b10, (),));
    prop_assert_eq!(it.is_walking(), answer!(asked, 0x1_4250_5b70, (),));
    prop_assert_eq!(it.looks_at_goal(), answer!(asked, 0x1_4250_5e40, (),));

    let (original, now) = (asked.original, asked.world.now());
    let (turns, _) = act(
        asked.world,
        original.game,
        || call!(original.game, 0x1_4250_6e80, (Address) -> u32, original.part(place::QUERY)),
    );
    let theirs = match turns {
        0 => None,
        1 => Some(TurnInPlace::BeforePath),
        2 => Some(TurnInPlace::OnPath),
        3 => Some(TurnInPlace::AfterPath),
        _ => Some(TurnInPlace::WithoutPath),
    };
    prop_assert_eq!(it.path(&now, &asked.settings.follow).turn_in_place(), theirs);
    Ok(())
}

/// The goal, where they stop, and how far both are.
fn compare_goals(asked: &Asked<'_>, choices: &mut Choices) -> Result<(), TestCaseError> {
    let it = asked.follower;
    let original = asked.original;
    let mark = call!(original.game, 0x1_4250_5b00, (Address) -> f32, original.part(place::QUERY));
    assert_same!(it.spot().mark, mark);
    let (mut place, mut number) = (Aligned::default(), 0.0_f32);
    let is_there = answer!(asked, 0x1_4250_5cd0, (*mut Aligned, *mut f32), &mut place, &mut number);
    same_number!(it.goal().map(|(_, radius)| radius), is_there, number);
    if let Some((goal, _)) = it.goal() {
        assert_vectors!(goal, place);
    }
    let is_there = answer!(asked, 0x1_4250_6780, (*mut f32), &mut number);
    same_number!(it.goal_distance(), is_there, number);
    let is_there = answer!(asked, 0x1_4250_6830, (*mut f32), &mut number);
    same_number!(it.stop_distance(), is_there, number);
    let is_there = answer!(asked, 0x1_4250_68d0, (*mut Aligned, *mut f32), &mut place, &mut number);
    same_number!(it.stop_place().map(|(_, distance)| distance), is_there, number);
    if let Some((stop, _)) = it.stop_place() {
        assert_vectors!(stop, place);
    }
    let to = choices.between(0.0, 5.0);
    if it.course().is_some_and(|course| to < course.path.points.len() as f32 - 1.0) {
        let is_there = answer!(asked, 0x1_4250_69b0, (f32, *mut f32), to, &mut number);
        same_number!(it.distance_to(to), is_there, number);
    }
    Ok(())
}

/// Where they will be after some time.
fn compare_later(asked: &Asked<'_>, choices: &mut Choices) -> Result<(), TestCaseError> {
    let [mut place, mut way] = [Aligned::default(); 2];
    let seconds = choices.between(0.0, 3.0);
    let is_there = answer!(asked, 0x1_4250_5f20, (f32, *mut Aligned), seconds, &mut place);
    let after = asked.follower.after_seconds(seconds, &asked.world.now());
    prop_assert_eq!(after.is_some(), is_there);
    let Some((position, direction)) = after else { return Ok(()) };
    assert_vectors!(position, place);
    let is_there = answer!(asked, 0x1_4250_5ff0, (f32, *mut Aligned, *mut Aligned), seconds, &mut place, &mut way);
    prop_assert_eq!(direction.is_some(), is_there);
    if let Some(direction) = direction {
        assert_vectors!(direction, way);
    }
    Ok(())
}

/// The path as those see it who steer.
fn compare_way(asked: &Asked<'_>, choices: &mut Choices) -> Result<(), TestCaseError> {
    let ([mut place, mut way], mut mark, mut number) = ([Aligned::default(); 2], 0.0_f32, 0.0_f32);
    let now = asked.world.now();
    let path = asked.follower.path(&now, &asked.settings.follow);
    let is_there = answer!(asked, 0x1_4250_6c60, (*mut Aligned), &mut way);
    prop_assert_eq!(path.direction().is_some(), is_there);
    if let Some(direction) = path.direction() {
        assert_vectors!(direction, way);
    }
    let distance = choices.between(0.0, 400.0);
    let is_there = answer!(
        asked,
        0x1_4250_6540,
        (f32, *mut Aligned, *mut Aligned, *mut f32),
        distance,
        &mut place,
        &mut way,
        &mut mark
    );
    prop_assert_eq!(path.after(distance).is_some(), is_there);
    if let Some(after) = path.after(distance) {
        assert_vectors!(after.position, place);
        assert_vectors!(after.direction, way);
        prop_assert!(answer!(asked, 0x1_4250_6460, (f32, *mut Aligned, *mut f32), distance, &mut place, &mut mark));
        assert_vectors!(after.position, place);
    }
    let position = now.body.position + choices.vector(150.0);
    let is_there = answer!(
        asked,
        0x1_4250_6640,
        (&Aligned, *mut f32, *mut Aligned, *mut Aligned),
        &position.into(),
        &mut mark,
        &mut place,
        &mut way
    );
    prop_assert_eq!(path.closest(position).is_some(), is_there);
    if let Some((closest, distance)) = path.closest(position) {
        assert_vectors!(closest.position, place);
        assert_vectors!(closest.direction, way);
        prop_assert!(answer!(asked, 0x1_4250_69b0, (f32, *mut f32), mark, &mut number));
        assert_same!(distance, number);
    }
    compare_way_after(asked, distance, path)
}

/// Fails if somebody would go elsewhere once they are at a place after a distance.
///
/// The game does this in the middle of choosing an animation, so this does the same as it does there.
fn compare_way_after(
    &Asked { original, world, .. }: &Asked<'_>,
    distance: f32,
    path: Walked<'_, u32>,
) -> Result<(), TestCaseError> {
    let (game, query) = (original.game, original.part(place::QUERY));
    let [mut place, mut way] = [Aligned::default(); 2];
    let (mut mark, mut number) = (0.0_f32, 0.0_f32);
    let (is_there, _) = act(world, game, || {
        let is_close = call!(
            game, 0x1_4250_6640, (Address, &Aligned, *mut f32, *mut Aligned, *mut Aligned) -> bool,
            query, &world.body.position.into(), &mut mark, &mut place, &mut way
        );
        is_close
            && call!(
                game, 0x1_4249_df60, (Address, f32, f32, bool, *mut f32, *mut Aligned, f32) -> bool,
                get::<Address>(original.agent, place::COURSE), mark, distance, true, &mut number, &mut place, 1.0
            )
    });
    // Who steers asks for the closest place first as well.
    let ours = path.closest(world.body.position).and_then(|_| path.direction_after(distance));
    prop_assert_eq!(ours.is_some(), is_there);
    if let Some(ours) = ours {
        let data = memory(0x60);
        let parts = [place::TASK, place::COURSE].map(|offset| original.part(offset));
        let mut way = Aligned::default();
        let (is_there, _) = act(world, game, || {
            call!(
                game, 0x1_4256_7850, (Address, Address, Address, Address, Address, &Aligned, f32, f32, f32) -> Address,
                data, parts[0], parts[1], original.parts.state, original.parts.registry, &place, number, 0.0, 0.0
            );
            call!(game, 0x1_4256_8cd0, (Address, *mut Aligned) -> bool, data, &mut way)
        });
        // Where the original does not know it, it has nothing but zeros.
        prop_assert!(is_there || ours == Vec3::ZERO);
        assert_vectors!(ours, way);
    }
    Ok(())
}

thread_local! {
    static VISITED: RefCell<Vec<(Address, f32)>> = const { RefCell::new(Vec::new()) };
}

/// Gets each point that is ahead.
unsafe extern "win64" fn visit(_: Address, point: Address, _: f32, distance: f32) -> bool {
    VISITED.with_borrow_mut(|visited| visited.push((point, distance)));
    true
}

/// The points around them and ahead.
fn compare_points(asked: &Asked<'_>) -> Result<(), TestCaseError> {
    let (it, original) = (asked.follower, asked.original);
    let query = original.part(place::QUERY);
    let point = |address: Address| (!address.is_null()).then(|| (address as usize - original.nodes as usize) / NODE);
    let points = it.course().map_or(&[][..], |course| &course.path.points);
    let number_of = |point: &PathPoint| points.iter().position(|other| std::ptr::eq(point, other)).unwrap();
    let [before, after] = it.points_around().unwrap_or_default().map(|point| point.map(number_of));
    prop_assert_eq!(before, point(call!(original.game, 0x1_4250_6de0, (Address) -> Address, query)));
    prop_assert_eq!(after, point(call!(original.game, 0x1_4250_6d40, (Address) -> Address, query)));
    let left = call!(original.game, 0x1_4250_6d10, (Address) -> i32, query);
    prop_assert_eq!(it.points_left().map_or(-1, |left| left as i32), left);

    VISITED.take();
    let visitor = object(&[(1, visit as *const c_void)]);
    answer!(asked, 0x1_4250_6b10, (Address), visitor);
    let ahead: Vec<_> = it.ahead().map(|(number, _, distance)| (number, distance)).collect();
    let visited: Vec<_> = VISITED.take().into_iter().map(|(at, distance)| (point(at).unwrap(), distance)).collect();
    prop_assert_eq!(ahead, visited);

    let (mut action, mut at, mut location) = (std::ptr::null_mut(), 0.0_f32, [0u32; 10]);
    let is_there =
        answer!(asked, 0x1_4250_6a20, (&mut Address, *mut f32, *mut [u32; 10]), &mut action, &mut at, &mut location);
    prop_assert_eq!(it.next_action().map(|(number, _)| number as f32), is_there.then_some(at));
    Ok(())
}

/// Whether they need another path, and whether that may begin in any direction.
fn compare_needs(asked: &Asked<'_>) -> Result<(), TestCaseError> {
    let &Asked { follower, settings, original, world } = asked;
    let (now, manager) = (world.now(), original.part(place::PATH_MANAGER));
    let mut answers = [u32::MAX; 4];
    act(world, original.game, || {
        let other = memory(0x10);
        call!(original.game, 0x1_4250_56d0, (Address, Address, *mut [u32; 4]), manager, other, &mut answers);
    });
    prop_assert_eq!(follower.needs_path(&now, settings), answers[0] != 0);
    if let Some(task) = follower.task() {
        /// Where a request says whether the way has to begin in a direction.
        const HEADING: usize = 0x3b;
        let request = original.parts.task(task);
        put(request, HEADING, 1u8);
        act(world, original.game, || {
            call!(original.game, 0x1_4250_5820, (Address, &Address), manager, &request);
        });
        prop_assert_eq!(may_start_anywhere(task, now.body, Some(world.place)), get::<u8>(request, HEADING) == 0);
    }
    Ok(())
}

/// How fast they can go through the curves ahead.
fn compare_speeds(asked: &Asked<'_>, choices: &mut Choices) -> Result<(), TestCaseError> {
    let (it, now) = (asked.follower, asked.world.now());
    let mut number = 0.0_f32;
    let [wanted, deceleration, goal] = [0.0, -20.0, 0.0].map(|least| choices.between(0.0, 500.0) + least);
    let turn = [choices.between(-3.0, 3.0), choices.between(0.0, 20.0), choices.between(-0.1, 6.0)];
    let is_there = answer!(
        asked,
        0x1_4250_60d0,
        (f32, f32, f32, f32, f32, f32, *mut f32),
        wanted,
        turn[0],
        turn[1],
        deceleration,
        turn[2],
        goal,
        &mut number
    );
    same_number!(it.fastest_through_curves(wanted, turn, deceleration, goal, &now), is_there, number);

    // The part of somebody that makes them slow enough, and where its data has what it needs.
    const SPEED: usize = 0x90;
    let input = memory(0xe0);
    put(input, SPEED, wanted);
    put(input, 0xac, true);
    put(input, 0xb0, goal);
    put(input, 0xcc, deceleration);
    put(input, 0xd8, turn[2]);
    put(input, 0xdc, turn[1]);
    let original = asked.original;
    act(asked.world, original.game, || {
        call!(original.game, 0x1_4250_7a40, (Address, &Address), original.part(place::HANDLER), &input);
    });
    let limits = Limits { acceleration: 0.0, deceleration, turn: Vec3::Z * turn[2], turn_acceleration: turn[1] };
    let mut step = Step { motion: Motion { direction: Vec3::ZERO, speed: wanted }, turn: Vec3::ZERO };
    it.slow_for_curves(&mut step, &limits, &now, goal);
    assert_same!(step.motion.speed, get(input, SPEED));
    Ok(())
}
