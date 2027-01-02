//! Which speed somebody takes who would run into others, or over an edge.

use std::{cell::Cell, ffi::c_void};

use f4_navigation::{
    avoid::{
        choice::{ChoiceSettings, Evasion, Goal, Obstacles, Wanted},
        outline::{MovingBall, Outline},
    },
    walk::{Motion, speed::SLOWEST},
};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use super::{
    memory::{OUTLINE, ball_numbers, write_outline},
    original::{Address, Choices, answer, begin, bits, call, get, is_complete, memory, object, part, put, registry},
    people::{self, Person, names},
    shapes::any_outline,
};

thread_local! {
    static GOAL: Cell<Option<Goal>> = const { Cell::new(None) };
}

unsafe extern "win64" fn goal(_: Address, place: Address, radius: *mut f32) -> bool {
    let Some(goal) = GOAL.get() else { return false };
    // SAFETY: the game passes places for a position and a radius.
    unsafe {
        answer(place, goal.position);
        radius.write(goal.radius);
    }
    true
}

/// The game's `MovementPlannerArbiter`, as far as it looks out for others.
pub struct Arbiter {
    arbiter: Address,
}

/// Where it counts the seconds in which somebody is blocked.
const BLOCKED: usize = 0x20;
/// How long a frame takes.
const SECONDS: usize = 0x1_45b5_b6d0;

impl Arbiter {
    pub fn new() -> Self {
        let arbiter = memory(0x80);
        put(arbiter, 0x10, people::state());
        let arbiter = Self { arbiter };
        arbiter.show();
        arbiter
    }

    /// Lets it find the other parts of its controller, as all controllers share one list here.
    pub fn show(&self) {
        put(self.arbiter, 0x60, registry(&[(names::PATH, object(&[(8, goal as *const c_void)]))]));
    }

    /// How somebody goes, and for how long they are blocked already.
    pub fn next(&self, game: &Game, wanted: &Wanted, obstacles: &Obstacles<'_>, seconds: f32) -> (Motion, f32) {
        /// Where a `MovementHandlerUpdateDataSmallDelta` has its parts: outlines, the motion, and how fast one can stop.
        const OUTLINES: usize = 0x40;
        const MOTION: usize = 0x80;
        const DECELERATION: usize = 0xcc;
        let frame = memory(0x140);
        people::arena(frame);
        people::arena(part(frame, OUTLINES));
        for ball in obstacles.balls {
            let place = call!(game, 0x1_4254_6b90, (Address) -> Address, frame);
            put(place, 0, ball_numbers(ball));
        }
        for outline in obstacles.outlines {
            let place = call!(game, 0x1_4254_af30, (Address) -> Address, part(frame, OUTLINES));
            (0..OUTLINE).step_by(8).for_each(|offset| put(place, offset, 0_usize));
            write_outline(place, outline);
        }
        put(frame, MOTION, wanted.motion.direction);
        put(frame, MOTION + 0x10, wanted.motion.speed);
        put(frame, DECELERATION, wanted.deceleration);
        let path = memory(0x20);
        put(path, 8, wanted.path_heading);
        GOAL.set(wanted.goal);
        // SAFETY: a number in the image.
        unsafe { *game.global::<f32>(SECONDS) = seconds };
        call!(game, 0x1_4253_c3a0, (Address, Address, Address), self.arbiter, frame, path);
        let motion = Motion { direction: get(frame, MOTION), speed: get(frame, MOTION + 0x10) };
        (motion, get(self.arbiter, BLOCKED))
    }
}

pub fn motion_bits(motion: Motion) -> ([u32; 3], u32) {
    (bits(motion.direction), motion.speed.to_bits())
}

#[test]
#[ignore = "needs the game's executable"]
fn people_choose_the_same_speed() {
    let game = game();
    let (mut aside, mut slower, mut blocked) = (0, 0, 0);
    for seed in 0..6_000 {
        begin();
        let choices = &mut Choices::new(seed);
        let settings: ChoiceSettings = game.settings(if seed % 4 == 0 { seed } else { 0 });
        let arbiter = Arbiter::new();
        let mut evasion = Evasion::default();
        let person = Person::any(choices);
        person.show();
        for _ in 0..6 {
            let position = person.body.position;
            let near =
                |choices: &mut Choices, distance: f32| position + choices.vector(distance) * Vec3::new(1.0, 1.0, 0.1);
            let count = choices.0.below(5);
            let balls: Vec<_> = (0..count)
                .map(|_| {
                    let center = near(choices, 250.0);
                    let velocity = match choices.0.below(8) {
                        0 | 1 => Vec3::ZERO,
                        // Nearly as fast as what counts as standing still.
                        2 => choices.vector(SLOWEST * 1.5),
                        _ => choices.vector(250.0),
                    };
                    MovingBall { center, radius: choices.between(20.0, 90.0), velocity }
                })
                .collect();
            let outlines: Vec<_> = (0..choices.0.below(3))
                .map(|_| {
                    let outline = any_outline(choices);
                    Outline { points: outline.points.iter().map(|&point| point + position).collect(), ..outline }
                })
                .collect();
            let goal = choices.one_in(3).then(|| match balls.first().filter(|_| choices.one_in(3)) {
                // Somebody who is exactly as large as the goal does not cover it.
                Some(ball) if choices.one_in(3) => Goal { position: ball.center, radius: ball.radius },
                Some(ball) => Goal { position: ball.center, radius: choices.between(0.0, 60.0) },
                None => Goal { position: near(choices, 200.0), radius: choices.between(0.0, 60.0) },
            });
            let wanted = Wanted {
                motion: Motion { direction: choices.vector(3.2), speed: choices.speed() },
                path_heading: choices.between(-3.2, 3.2),
                deceleration: if choices.one_in(6) { 0.0 } else { choices.between(0.0, 900.0) },
                goal,
            };
            let obstacles = Obstacles { balls: &balls, outlines: &outlines };
            let seconds = choices.seconds();
            let (theirs, for_so_long) = arbiter.next(&game, &wanted, &obstacles, seconds);
            let ours = evasion.next(&wanted, &person.mover(seconds), &obstacles, &settings);
            assert_eq!(motion_bits(ours), motion_bits(theirs), "{seed} {wanted:?} {obstacles:?}");
            assert_eq!(evasion.blocked.to_bits(), for_so_long.to_bits(), "{seed}");
            let is_same_speed = ours.speed == wanted.motion.speed;
            aside += u32::from(is_same_speed && ours.direction != wanted.motion.direction);
            slower += u32::from(!is_same_speed && ours.speed > 0.0);
            blocked += u32::from(evasion.blocked > 0.0);
        }
        assert!(is_complete(), "{seed}");
    }
    println!("{aside} aside, {slower} slower, {blocked} blocked");
    assert!(aside > 1000 && slower > 300 && blocked > 1000, "{aside} {slower} {blocked}");
}
