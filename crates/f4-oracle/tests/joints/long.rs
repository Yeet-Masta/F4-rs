//! Joints over many steps: what breaks, and where things are after a while without putting ours back.

use std::{cell::RefCell, ffi::c_void};

use f4_core::random::Random;
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_physics::engine::joint::Held;
use glam::Quat;

use crate::{
    samples::{self, Sample},
    steps::{any_turn, any_vector},
    twins::Twins,
};

thread_local! {
    /// The joints that had to hold too much in the last step, by their numbers.
    static BROKEN: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

/// Takes the place of `hknpEventMergeAndDispatcher::exec`, and remembers which joints break.
unsafe extern "win64" fn listen(_: *mut c_void, event: *const [u32; 4]) {
    /// Events of physics, and among them `hknpConstraintForceExceededEvent`.
    const BREAKS: (u32, u32) = (3, 0x16);

    // SAFETY: an event is at least this long, and begins with its size and kind. This one has its joint behind them.
    let [size, kind, joint, _] = unsafe { *event };
    if (size >> 24, kind & 0xffff) == BREAKS {
        BROKEN.with_borrow_mut(|all| all.push(joint));
    }
}

/// Lets a joint of the game hold nothing any more, as `bhkWorld` does when it hears of one that breaks.
fn let_go(twins: &mut Twins, joint: u32) {
    // SAFETY: the signature of `hknpWorld::disableConstraint`.
    unsafe {
        let disable: unsafe extern "win64" fn(*mut Memory, u32) = twins.theirs.game.function(0x1_414c_0640);
        disable(&raw mut *twins.theirs.memory, joint);
    }
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn joints_break_as_in_the_game() {
    const STEPS: usize = 30;

    let mut game = game();
    // SAFETY: the signature of the function. No test in this program needs what it did.
    unsafe { game.replace(0x1_4177_45f0, listen as *const c_void) };
    let mut random = Random::new(13);
    let (mut same, mut other) = (0, 0);
    for strength in [0.2, 1.0, 5.0, 25.0] {
        let mut samples = samples::with(samples::BREAKABLE, 6);
        samples.iter_mut().for_each(|sample| sample.set_number(samples::BREAKABLE, &["threshold"], strength));
        for sample in &samples {
            let mut twins = Twins::new(&game, sample, any_turn(&mut random));
            push(&mut twins, &mut random);
            for _ in 0..STEPS {
                let held = |held: &Held| held.is_on;
                let before: Vec<_> = joints(&twins).iter().map(held).collect();
                twins.step();
                let after: Vec<_> = joints(&twins).iter().map(held).collect();
                let broken = BROKEN.take();
                for joint in 0..before.len() {
                    let ours = before[joint] && !after[joint];
                    let theirs = broken.contains(&(joint as u32));
                    same += usize::from(ours && theirs);
                    other += usize::from(ours != theirs);
                }
                let count = before.iter().zip(&after).filter(|(before, after)| before != after).count();
                assert_eq!(twins.ours.broken().len(), count);
                if broken.len() != count {
                    break;
                }
                broken.into_iter().for_each(|joint| let_go(&mut twins, joint));
                twins.follow();
            }
        }
    }
    println!("{same} broke in both worlds, and {other} in one");
    assert!(same > 20 && other * 20 <= same, "{same} {other}");
}

fn joints<'a>(twins: &'a Twins) -> &'a [Held] {
    &twins.ours.group(twins.system).unwrap().joints
}

fn push(twins: &mut Twins, random: &mut Random) {
    for body in twins.moving() {
        twins.set_speed(body, any_vector(random), any_vector(random) * 2.0);
    }
}

/// How far bodies are apart in the two worlds at most after a step and after a hundred, in meters.
fn run(game: &Game, sample: &Sample, random: &mut Random) -> [f32; 2] {
    let mut twins = Twins::new(game, sample, Quat::IDENTITY);
    push(&mut twins, random);
    let apart = |twins: &Twins| {
        let distances = twins.moving().into_iter().map(|body| {
            let [ours, theirs] = twins.states(body);
            ours.center.distance(theirs.center)
        });
        distances.fold(0.0, f32::max)
    };
    twins.step();
    let first = apart(&twins);
    (1..100).for_each(|_| twins.step());
    [first, apart(&twins)]
}

/// Of all joints there are, a few end elsewhere, but none of those that are taken without `F4_ALL_JOINTS`:
///
/// - Two hinges of a robot's legs begin bent by a quarter turn to the side. How far they are turned is then the angle
///   between two numbers that should be 0, so rounding decides whether they are beyond their limit, in the game too.
/// - Long chains that whirl at their top speed never come to rest, and what rounding adds grows by a quarter in each
///   step. [`super::steps`] shows that each of their steps alone is the same.
#[test]
#[ignore = "needs the game's executable and its archives"]
fn a_hundred_steps_end_where_the_game_does() {
    let game = game();
    let mut random = Random::new(21);
    let mut all = Vec::new();
    for kind in [samples::BALL, samples::HINGE, samples::LIMITED_HINGE, samples::LIMB, samples::SLIDER, samples::ROD] {
        all.extend(samples::with(kind, 3).iter().map(|sample| run(&game, sample, &mut random)));
    }
    for (at, near, strays) in [(0, 1e-5, 0.02), (1, 1e-3, 0.06)] {
        let far = all.iter().filter(|apart| apart[at] >= near).count();
        let worst = all.iter().map(|apart| apart[at]).fold(0.0, f32::max);
        println!("{far} of {} are {near} meters apart or more, and the worst {worst}", all.len());
        assert!(all.len() > 12 && far <= (all.len() as f32 * strays) as usize, "{all:?}");
    }
}
