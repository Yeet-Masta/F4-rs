//! Bodies in the world of a cell: who woke and who rests, what is done to them later, and where the middle of the world is.

use std::{cell::RefCell, ffi::c_void};

use f4_core::{maths::Transform, random::Random};
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_physics::{BodyKey, Change, METER, Motion, Physics, Pose, Shape, Velocity, engine::Waking};
use f4_world::physics::{CellPhysics, Command, Commands, Pace, Stir};
use glam::{Mat3, Vec3};

use crate::{
    both::{Kind, Sample, any_turn, any_vector, samples},
    floors,
    frames::layers,
    original::{Columns, Number, rotation, vector},
    stage::{Stage, prepare},
};

/// A world of the game and one of ours, with the same bodies.
pub struct Worlds<'a> {
    pub stage: Stage<'a>,
    pub ours: CellPhysics,
    pub bodies: Vec<(BodyKey, Number)>,
}

impl<'a> Worlds<'a> {
    pub fn new(game: &'a Game, is_room: bool, center: Vec3) -> Self {
        let make = if is_room { CellPhysics::of_room } else { CellPhysics::outside };
        let stage = Stage::new(game, is_room, center);
        stage.forget_time();
        Self { stage, ours: make(layers(), center), bodies: Vec::new() }
    }

    pub fn add(&mut self, sample: &Sample, pose: Pose) {
        let place = Transform { rotation: Mat3::from_quat(pose.rotation), translation: pose.position, scale: 1.0 };
        let system = self.ours.engine.add(&sample.ours, &place);
        let ours = self.ours.engine.bodies(system)[0];
        let group = self.ours.engine.world().filter(ours).unwrap().group;
        self.bodies.push((ours, self.stage.physics.add(sample.theirs, pose, group, false).bodies()[0]));
    }
}

thread_local! {
    static STIRS: RefCell<Vec<(Number, Stir)>> = const { RefCell::new(Vec::new()) };
}

/// Stands for `FOIslandActivationListener::onBodyActivationEvent`, and writes down what it hears.
unsafe extern "win64" fn hear(_: *const c_void, event: *const u8) {
    const BODY: usize = 8;
    const IS_ACTIVE: usize = 12;
    // SAFETY: a `hknpBodyActivationEvent` has both.
    let (body, is_active) = unsafe { (event.add(BODY).cast::<Number>().read(), event.add(IS_ACTIVE).read() != 0) };
    STIRS.with_borrow_mut(|stirs| stirs.push((body, if is_active { Stir::Woke } else { Stir::Rested })));
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn the_same_is_told_of_what_wakes_and_rests() {
    const LISTENER: usize = 0x1_4063_1f80;
    let mut game = game();
    prepare(&mut game);
    let [floors, movers] = [Kind::Mesh, Kind::Solid].map(|kind| samples(&game, 61, kind));
    let blocks: Vec<_> =
        movers.iter().filter(|mover| matches!(*mover.ours.bodies[0].shape, Shape::Convex { .. })).collect();
    let (floor, middle) = floors::floor(&floors);
    let (mut random, mut told) = (Random::new(8), [0, 0]);
    // SAFETY: the signature of a listener to events.
    unsafe {
        game.with_replaced(LISTENER, hear as *const c_void, |game| {
            for _ in 0..12 {
                let mut worlds = Worlds::new(game, true, Vec3::ZERO);
                worlds.add(floor, Pose { position: -middle * METER, ..Pose::default() });
                for place in 0..3 {
                    let apart = Vec3::new(place as f32 * 1.5 - 1.5, 0.0, 0.8);
                    let mover = blocks[random.below(blocks.len() as u32) as usize];
                    worlds.add(mover, Pose { position: apart * METER, rotation: any_turn(&mut random) });
                }
                follow_stirs(&mut worlds, &mut random, &mut told);
            }
        });
    }
    println!("woke and came to rest: {told:?}");
    assert!(told[0] > 10 && told[1] > 20, "{told:?}");
}

/// Lets both worlds go on, and wakes something now and then.
fn follow_stirs(worlds: &mut Worlds, random: &mut Random, told: &mut [usize; 2]) {
    const FRAMES: usize = 900;
    /// Both may come to rest some steps apart, as where they lie differs by a hair.
    const LATER: usize = 120;
    let Worlds { stage, ours, bodies } = worlds;
    let mut pace = Pace::default();
    STIRS.take();
    let mut all: [Vec<(usize, Number, Stir)>; 2] = [const { Vec::new() }; 2];
    for frame in 0..FRAMES {
        if frame % 300 == 299 {
            let (key, number) = bodies[1 + random.below(3) as usize];
            let velocity = Vec3::Z * 1.5;
            ours.engine.change(key, Change::Velocity(Velocity { linear: velocity * METER, angular: Vec3::ZERO }));
            stage.physics.set_speed(number, velocity, Vec3::ZERO);
        }
        let seconds = random.between(0.01, 0.03);
        stage.set_time(seconds, 1.0);
        let steps = pace.begin_frame(seconds, 1.0);
        stage.update();
        ours.update(&mut pace, &steps, &mut [], &mut Vec::new());
        let number = |key: BodyKey| bodies.iter().find(|(own, _)| *own == key).unwrap().1;
        all[0].extend(ours.stirs().iter().map(|&(body, stir)| (frame, number(body), stir)));
        all[1].extend(STIRS.take().into_iter().map(|(body, stir)| (frame, body, stir)));
    }
    let [ours, theirs] = &mut all;
    for stirs in [&mut *ours, &mut *theirs] {
        stirs.sort_by_key(|&(frame, body, _)| (body, frame));
    }
    // What somebody has just put down begins awake, which nobody is told.
    let what = |stirs: &[(usize, Number, Stir)]| stirs.iter().map(|&(_, body, stir)| (body, stir)).collect::<Vec<_>>();
    assert_eq!(what(ours), what(theirs), "{ours:?}\n{theirs:?}");
    for (one, other) in ours.iter().zip(theirs.iter()) {
        assert!(one.0.abs_diff(other.0) < LATER, "{one:?} and {other:?}");
        // Waking is at once.
        assert!(one.2 == Stir::Rested || one.0 == other.0, "{one:?} and {other:?}");
        told[usize::from(one.2 == Stir::Rested)] += 1;
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_middle_follows_as_in_the_game() {
    let (mut game, mut random) = (game(), Random::new(9));
    prepare(&mut game);
    let (mut moves, mut others, mut farthest) = (0, 0, 0.0_f32);
    for _ in 0..20 {
        let start = any_vector(&mut random) * 200_000.0;
        let (stage, mut ours) = (Stage::new(&game, false, start), CellPhysics::outside(layers(), start));
        assert!(stage.middle().abs_diff_eq(ours.engine.center() / METER, 1e-3));
        let mut somebody = start;
        for _ in 0..200 {
            let before = ours.engine.center();
            // Most ways are short, and some lead to another end of the world, or out of it.
            let reach = if random.below(10) == 0 { 400_000.0 } else { 40_000.0 };
            somebody =
                (somebody + any_vector(&mut random) * reach).clamp(Vec3::splat(-400_000.0), Vec3::splat(400_000.0));
            ours.follow(somebody);
            // SAFETY: `TESObjectCELL`'s own way to call `bhkWorldM::CheckForMove`, and its signature.
            unsafe {
                let check: unsafe extern "win64" fn(usize, *const [f32; 3]) = game.function(0x1_403d_8970);
                check(stage.address, &somebody.to_array());
            }
            let (own, other) = (ours.engine.center() / METER, stage.middle());
            // The middle goes by whole cells, each 6 centimeters long. At the border of one, rounding decides.
            assert!(own.abs_diff_eq(other, 0.07), "{own} and {other} for {somebody}");
            others += usize::from(!own.abs_diff_eq(other, 0.01));
            moves += usize::from(before != ours.engine.center());
            farthest = farthest.max(own.abs().max_element() * METER);
        }
        // A room stays where it is.
        let mut room = CellPhysics::of_room(layers(), start);
        let middle = room.engine.center();
        room.follow(-start);
        assert_eq!(room.engine.center(), middle);
    }
    println!("{moves} moves, {others} times another cell, up to {farthest} from the middle");
    assert!(moves > 1000 && others * 50 < moves && farthest > 188_000.0);
}

/// Something that `hknpBSWorld` does later if it is asked to.
fn ask(stage: &mut Stage, body: Number, command: Command) {
    let at = |waking: Waking| match waking {
        Waking::Nobody => 0,
        Waking::All => 1,
        Waking::Changed => 2,
    };
    let world: *mut Memory = &raw mut *stage.physics.memory;
    // SAFETY: the signatures of `setBodyTransform`, `setBodyVelocity`, `setBodyKeyframed` and `setBodyPosition`.
    unsafe {
        match command {
            Command::Put(pose, waking) => {
                type Put = unsafe extern "win64" fn(*mut Memory, Number, *const Columns<4>, i32);
                stage.game.function::<Put>(0x1_41d6_ced0)(world, body, &Columns::place(pose), at(waking));
            }
            Command::Move(velocity) => {
                type Move = unsafe extern "win64" fn(*mut Memory, Number, *const Columns<1>, *const Columns<1>);
                let (linear, angular) = (vector(velocity.linear / METER), vector(velocity.angular));
                stage.game.function::<Move>(0x1_41d6_cfd0)(world, body, &raw const linear, &raw const angular);
            }
            Command::Weigh(_) => {
                type Hold = unsafe extern "win64" fn(*mut Memory, Number, i32);
                stage.game.function::<Hold>(0x1_41d6_d590)(world, body, 1);
            }
            Command::Shift(position, waking) => {
                type Shift = unsafe extern "win64" fn(*mut Memory, Number, *const Columns<1>, i32);
                let position = vector(position / METER);
                stage.game.function::<Shift>(0x1_41d6_cf60)(world, body, &raw const position, at(waking));
            }
            Command::Resize(_) => unreachable!("no test asks for it"),
        }
    }
}

/// `hknpBSWorld::applyHardKeyFrame`
fn lead(stage: &mut Stage, body: Number, pose: Pose, seconds: f32) {
    let (place, turn) = (vector(pose.position / METER), rotation(pose.rotation));
    // SAFETY: its signature.
    unsafe {
        type Lead = unsafe extern "win64" fn(*mut Memory, Number, *const Columns<1>, *const Columns<1>, f32);
        let lead: Lead = stage.game.function(0x1_41d6_d210);
        lead(&raw mut *stage.physics.memory, body, &raw const place, &raw const turn, seconds);
    }
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn commands_are_done_later_in_the_same_order() {
    /// What each thread of the game has of its own: whether commands wait, and which number it has.
    const WAITS: usize = 0x1538;
    const NUMBER: usize = 0x153c;
    const THREADS: usize = 3;
    let (mut game, mut random) = (game(), Random::new(10));
    prepare(&mut game);
    let samples = samples(&game, 61, Kind::Solid);
    for _ in 0..THREADS {
        // SAFETY: the signature of `RegisterDeferredCommandThread`, which gives this thread another number each time.
        unsafe { game.function::<unsafe extern "win64" fn()>(0x1_41d6_c790)() };
    }
    // SAFETY: what it has written.
    let first = unsafe { *game.thread_local::<u32>(NUMBER) } + 1 - THREADS as u32;
    let mut held = 0;
    for _ in 0..40 {
        let mut worlds = Worlds::new(&game, true, Vec3::ZERO);
        for place in 0..4 {
            let sample = &samples[random.below(samples.len() as u32) as usize];
            worlds.add(sample, Pose { position: Vec3::X * place as f32 * 500.0, rotation: any_turn(&mut random) });
        }
        let Worlds { stage, ours, bodies } = &mut worlds;
        for _ in 0..10 {
            let mut all: [Commands; THREADS] = Default::default();
            // SAFETY: both are numbers of this thread.
            unsafe { game.thread_local::<bool>(WAITS).write(true) };
            for _ in 0..random.below(20) {
                let (key, number) = bodies[random.below(4) as usize];
                let thread = random.below(THREADS as u32);
                // SAFETY: as above.
                unsafe { game.thread_local::<u32>(NUMBER).write(first + thread) };
                let position = any_vector(&mut random) * 1000.0;
                let pose = Pose { position, rotation: any_turn(&mut random) };
                let velocity = Velocity { linear: any_vector(&mut random) * 300.0, angular: any_vector(&mut random) };
                let command = match random.below(20) {
                    0..5 => Command::Put(pose, Waking::All),
                    5..10 => Command::Move(velocity),
                    10 => Command::Weigh(0.0),
                    11..15 => Command::Shift(position, Waking::Nobody),
                    _ => {
                        all[thread as usize].lead(&ours.engine, key, pose, 0.5);
                        lead(stage, number, pose, 0.5);
                        continue;
                    }
                };
                all[thread as usize].give(key, command);
                ask(stage, number, command);
            }
            // SAFETY: as above, and the signature of `ProcessDeferredCommands`.
            unsafe {
                game.thread_local::<bool>(WAITS).write(false);
                game.function::<unsafe extern "win64" fn()>(0x1_41d6_c840)();
            }
            Commands::run(&mut all, &mut ours.engine);
            for &(key, number) in bodies.iter() {
                let (own, theirs) = (ours.engine.motion(key).unwrap(), stage.physics.body(number).motion);
                let theirs = stage.physics.motion(theirs);
                assert!(own.center.abs_diff_eq(theirs.center.vector(), 1e-4), "{own:?} and {theirs:?}");
                assert!(own.velocity.abs_diff_eq(theirs.velocity.vector(), 1e-3), "{own:?} and {theirs:?}");
                assert!(1.0 - own.axes.dot(theirs.axes.rotation()).abs() < 1e-5, "{own:?} and {theirs:?}");
                let spin = theirs.axes.rotation() * theirs.spin.vector();
                assert!((own.axes * own.spin).abs_diff_eq(spin, 1e-2), "{own:?} and {theirs:?}");
            }
        }
        held += bodies.iter().filter(|(key, _)| ours.engine.body(*key).unwrap().motion == Motion::Keyframed).count();
    }
    assert!(held > 50, "only {held} bodies were taken over by the game");
}
