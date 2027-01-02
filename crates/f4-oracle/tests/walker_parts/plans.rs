//! One plan out of what several parts want, in both programs.

use std::{cell::RefCell, ffi::c_void};

use f4_navigation::{
    avoid::{
        choice::{ChoiceSettings, Goal, Obstacles},
        outline::MovingBall,
    },
    controller::planning::{Planner, Proposal, Scene, Vigor, Weighted},
    follow::{Going, Look},
    walk::{Ahead, Motion, Plan, angles::direction_from_body},
};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use super::{
    original::{
        Address, Choices, answer, begin, bits, call, get, is_complete, memory, object, part, put, registry, state_with,
    },
    people::{self, Person, StandIns, names},
    theirs,
};

/// What the game's stand-ins answer.
#[derive(Clone, Debug, Default)]
struct Wanted {
    proposals: Vec<Proposal>,
    vigor: Vigor,
    evades: bool,
    path: Option<Vec3>,
    goal: Option<Goal>,
}

thread_local! {
    static WANTED: RefCell<Wanted> = RefCell::default();
}

fn wanted<R>(ask: impl FnOnce(&Wanted) -> R) -> R {
    WANTED.with_borrow(ask)
}

/// `IMovementParameters`, which keeps its numbers itself.
fn vigor(vigor: &Vigor) -> Address {
    const NUMBERS: usize = 0x10;
    unsafe extern "win64" fn number<const PLACE: usize>(vigor: Address) -> f32 {
        get(vigor, NUMBERS + PLACE * 4)
    }
    unsafe extern "win64" fn turn(vigor: Address, place: Address) {
        put(place, 0, get::<[f32; 3]>(vigor, NUMBERS + 12));
    }
    let it = object(&[
        (2, number::<0> as *const c_void),
        (3, number::<1> as *const c_void),
        (4, number::<2> as *const c_void),
        (5, turn as *const c_void),
    ]);
    put(it, NUMBERS, [vigor.acceleration, vigor.deceleration, vigor.turn_acceleration]);
    put(it, NUMBERS + 12, vigor.turn);
    it
}

mod answers {
    use super::*;

    /// Writes what a part wants: `MovementPlannerAgentReturnDataSmallDelta`.
    pub unsafe extern "win64" fn propose(part: Address, _: Address, place: Address) {
        let proposal = wanted(|wanted| wanted.proposals[get::<u32>(part, 0x20) as usize]);
        if let Some(Weighted { weight, value: Going { direction, pace } }) = proposal.going {
            put(place, 0, weight);
            put(place, 0x10, direction);
            put(place, 0x20, pace);
        }
        if let Some(Weighted { weight, value }) = proposal.look {
            put(place, 0x30, weight);
            let angles = match value {
                Look::Ahead => Vec3::MAX,
                Look::At(angles) => angles,
            };
            put(place, 0x34, angles);
        }
        if let Some(Weighted { weight, value }) = proposal.vigor {
            put(place, 0x40, weight);
            put(place, 0x48, super::vigor(&value));
        }
        if let Some(Ahead { distance, speed, is_soft }) = proposal.goal {
            put(place, 0x60, [distance, speed]);
            put(place, 0x70, [true, is_soft]);
        }
        if let Some(Ahead { distance, speed, .. }) = proposal.action {
            put(place, 0x68, [distance, speed]);
            put(place, 0x72, true);
        }
    }

    pub unsafe extern "win64" fn usual_vigor(_: Address) -> Address {
        vigor(&wanted(|wanted| wanted.vigor))
    }

    pub unsafe extern "win64" fn evades(_: Address) -> bool {
        wanted(|wanted| wanted.evades)
    }

    pub unsafe extern "win64" fn number(_: Address) -> u32 {
        people::ME
    }

    pub unsafe extern "win64" fn path(_: Address, place: Address) -> bool {
        let Some(path) = wanted(|wanted| wanted.path) else { return false };
        // SAFETY: the game passes a place for a vector.
        unsafe { answer(place, path) };
        true
    }

    pub unsafe extern "win64" fn goal(_: Address, place: Address, radius: *mut f32) -> bool {
        let Some(goal) = wanted(|wanted| wanted.goal) else { return false };
        // SAFETY: the game passes places for a position and a radius.
        unsafe {
            answer(place, goal.position);
            radius.write(goal.radius);
        }
        true
    }
}

/// The game's `MovementPlannerArbiter`.
struct Original<'g> {
    game: &'g Game,
    stage: Address,
}

impl<'g> Original<'g> {
    fn new(game: &'g Game) -> Self {
        let stage = memory(0x80);
        call!(game, 0x1_4253_afe0, (Address) -> Address, stage);
        let state = state_with(&[
            (1, answers::number as *const c_void),
            (19, answers::usual_vigor as *const c_void),
            (22, answers::evades as *const c_void),
        ]);
        put(stage, 0x10, object(&state));
        call!(game, 0x1_4253_b240, (Address), stage);
        let path = object(&[(8, answers::goal as *const c_void), (26, answers::path as *const c_void)]);
        put(stage, 0x60, registry(&[(names::PATH, path)]));
        Self { game, stage }
    }

    /// The plan for what [`WANTED`] has.
    fn next(&self, balls: &[MovingBall], seconds: f32) -> Plan {
        /// Where a stage has its parts.
        const PARTS: usize = 0x30;
        const SECONDS: usize = 0x1_45b5_b6d0;
        let count = wanted(|wanted| wanted.proposals.len());
        let list = memory(8 * count.max(1));
        for number in 0..count {
            let part = object(&[(2, answers::propose as *const c_void)]);
            put(part, 0x20, number as u32);
            put(list, 8 * number, part);
        }
        put(self.stage, PARTS, list);
        put(self.stage, PARTS + 0x10, count as u32);
        // SAFETY: a number in the image.
        unsafe { *self.game.global::<f32>(SECONDS) = seconds };

        let (asked, plan) = (memory(0x10), memory(0x140));
        put(asked, 0, seconds);
        people::arena(plan);
        people::arena(part(plan, 0x40));
        for ball in balls {
            let place = call!(self.game, 0x1_4254_6b90, (Address) -> Address, plan);
            let (center, velocity) = (ball.center, ball.velocity);
            put(place, 0, [center.x, center.y, center.z, ball.radius, velocity.x, velocity.y, velocity.z]);
        }
        call!(self.game, 0x1_4253_b9f0, (Address, Address, Address), self.stage, asked, plan);
        let ahead = |has: usize, at: usize, is_soft: bool| {
            let [distance, speed] = get(plan, at);
            get::<bool>(plan, has).then_some(Ahead { distance, speed, is_soft })
        };
        let [acceleration, deceleration] = get(plan, 0xc8);
        Plan {
            motion: Motion { direction: get(plan, 0x80), speed: get(plan, 0x90) },
            facing: get(plan, 0xa0),
            goal: ahead(0xac, 0xb0, get(plan, 0xb8)),
            action: ahead(0xb9, 0xbc, false),
            limits: f4_navigation::walk::smoothing::Limits {
                acceleration,
                deceleration,
                turn: get(plan, 0xd0),
                turn_acceleration: get(plan, 0xdc),
            },
            seconds: get(plan, 0xc4),
        }
    }
}

/// All numbers of a plan.
fn plan_bits(plan: &Plan) -> Vec<[u32; 3]> {
    let limits = plan.limits;
    let ahead = |ahead: Option<Ahead>| {
        let ahead = ahead
            .map_or((Vec3::MAX, 0.0), |it| (Vec3::new(it.distance, it.speed, 0.0), f32::from(u8::from(it.is_soft))));
        [ahead.0, Vec3::splat(ahead.1)].map(bits)
    };
    let vectors = [
        plan.motion.direction,
        plan.facing,
        limits.turn,
        Vec3::new(limits.acceleration, limits.deceleration, limits.turn_acceleration),
        Vec3::new(plan.motion.speed, plan.seconds, 0.0),
    ];
    vectors.map(bits).into_iter().chain(ahead(plan.goal)).chain(ahead(plan.action)).collect()
}

fn any_proposal(choices: &mut Choices) -> Proposal {
    let weight = |choices: &mut Choices| choices.one_of(&[0.0, 0.1, 0.5, 0.5, 1.0]);
    let ahead = |choices: &mut Choices, is_soft| Ahead {
        distance: choices.between(0.0, 900.0),
        speed: choices.speed(),
        is_soft,
    };
    let going = (!choices.one_in(3)).then(|| Weighted {
        weight: weight(choices),
        value: Going {
            direction: choices.vector(3.2),
            pace: if choices.one_in(5) { 0.0 } else { choices.between(0.0, 2.2) },
        },
    });
    // Nobody looks where they go who does not go anywhere: the original has no angles for that.
    let looks_ahead = going.is_some_and(|going| going.weight == 1.0) && choices.one_in(2);
    let look = (!choices.one_in(4)).then(|| Weighted {
        weight: weight(choices),
        value: if looks_ahead { Look::Ahead } else { Look::At(choices.vector(3.2)) },
    });
    let vigor = choices.one_in(2).then(|| Weighted { weight: weight(choices), value: any_vigor(choices) });
    let goal = choices.one_in(2).then(|| {
        let is_soft = choices.one_in(2);
        ahead(choices, is_soft)
    });
    let action = choices.one_in(3).then(|| ahead(choices, false));
    Proposal { going, look, vigor, goal, action }
}

fn any_vigor(choices: &mut Choices) -> Vigor {
    Vigor {
        acceleration: choices.between(0.0, 3.0),
        deceleration: if choices.one_in(6) { 0.0 } else { choices.between(0.0, 3.0) },
        turn: choices.vector(1.0).abs(),
        turn_acceleration: choices.between(0.0, 20.0),
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn plans_are_made_in_the_same_way() {
    let mut game = game();
    let _stand_ins = StandIns::new(&mut game, &[&[(0x1_424c_b200, people::direction as *const c_void)]]);
    theirs::make_sets(&game);
    let (mut turned, mut blocked, mut paused) = (0, 0, 0);
    for seed in 0..4_000 {
        begin();
        let choices = &mut Choices::new(seed);
        let settings: ChoiceSettings = game.settings(if seed % 4 == 0 { seed } else { 0 });
        let (mut ours, original) = (Planner::default(), Original::new(&game));
        let mut person = Person::any(choices);
        for step in 0..12 {
            person.body = choices.body();
            person.direction = direction_from_body(person.body.angles, person.body.motion.direction, true);
            person.show();
            let count = if choices.one_in(12) { 0 } else { choices.0.below(5) };
            let scene = Wanted {
                proposals: (0..count).map(|_| any_proposal(choices)).collect(),
                vigor: any_vigor(choices),
                evades: choices.one_in(2),
                path: choices.one_in(2).then(|| choices.vector(1.0)),
                goal: choices.one_in(4).then(|| Goal {
                    position: person.body.position + choices.vector(200.0),
                    radius: choices.between(0.0, 60.0),
                }),
            };
            WANTED.replace(scene.clone());
            let balls: Vec<_> = (0..choices.0.below(4))
                .map(|_| MovingBall {
                    center: person.body.position + choices.vector(200.0),
                    radius: choices.between(20.0, 90.0),
                    velocity: choices.vector(200.0),
                })
                .collect();
            if choices.one_in(8) {
                ours.pauses = true;
                call!(game, 0x1_4253_b6c0, (Address), part(original.stage, 0x18));
            }
            paused += u32::from(ours.pauses);
            let seconds = choices.seconds();
            let theirs = original.next(&balls, seconds);
            let Wanted { proposals, vigor, evades, path, goal } = scene.clone();
            let obstacles = Obstacles { balls: &balls, outlines: &[] };
            let scene_here = Scene { vigor, evades, path, goal, obstacles };
            let plan = ours.next(&proposals, &person.mover(seconds), &scene_here, &settings);
            let when = format!("{seed} {step} {scene:#?}\n{plan:#?}\n{theirs:#?}");
            assert_eq!(plan_bits(&plan), plan_bits(&theirs), "{when}");
            let (blocked_for, goes_on) = (get::<f32>(original.stage, 0x20), get::<bool>(original.stage, 0x24));
            assert_eq!((ours.evasion.blocked.to_bits(), !ours.pauses), (blocked_for.to_bits(), goes_on), "{when}");
            turned += u32::from(!balls.is_empty() && evades);
            blocked += u32::from(blocked_for > 0.0);
        }
        assert!(is_complete(), "{seed}");
    }
    println!("{turned} among others, {blocked} blocked, {paused} paused");
    assert!(turned > 10_000 && blocked > 2_000 && paused > 3_000);
}
