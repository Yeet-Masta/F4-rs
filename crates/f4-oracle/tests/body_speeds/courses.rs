//! How people move from frame to frame.

use f4_ai::movement::{
    body::{
        angles::{LookLimits, Looker, Poise, Steering},
        course::{
            Body, Course, Drive, Frame, Influence, Passed, Place, Steered, Takeover, Traveler, Turning, Way, Wishes,
            advance,
        },
        place::of_model,
    },
    speed::{Seat, pace::Paces},
};
use f4_core::random::Random;
use f4_navigation::walk::Motion;
use f4_oracle::game::{Game, game};
use glam::{Mat3, Vec3};

use crate::{
    original::{self, ANIMATION_SPEED, Did, Made, World, amount, chance, nature, pick, place, race, vector, world},
    paces::with_all,
};

/// Where the part for those who are close has how they move.
const SPEED: usize = 0x428;
const DIRECTION: usize = 0xb8;
/// Where the part for those close by has what animations get.
const OUTPUT: usize = 0x120;

fn read<T: Copy>(address: usize) -> T {
    // SAFETY: the callers give places in the memory of the actor.
    unsafe { (address as *const T).read_unaligned() }
}

fn write<T>(address: usize, value: T) {
    // SAFETY: as above.
    unsafe { (address as *mut T).write_unaligned(value) };
}

fn did(what: Did) {
    world(|world| world.did.push(what));
}

fn course_of(made: &Made) -> Course {
    let [direction, turn]: [Vec3; 2] = read(made.middle_high + DIRECTION);
    Course { speed: read(made.middle_high + SPEED), direction, turn }
}

fn set_course(made: &Made, course: &Course) {
    write(made.middle_high + SPEED, course.speed);
    write(made.middle_high + DIRECTION, [course.direction, course.turn]);
}

fn traveler(world: &World, floats: bool) -> Traveler {
    Traveler { flight: world.posture.flight, is_ridden: world.is_ridden, floats }
}

/// What the original gives to animations.
fn output_of(made: &Made) -> Steered {
    let at = |offset: usize| made.high + OUTPUT + offset;
    let [correction, turn_correction] = read(at(0x30));
    Steered {
        motion: Motion { direction: read(at(0)), speed: read(at(0x20)) },
        turn: read(at(0x10)),
        correction,
        turn_correction,
    }
}

// What others do in a frame.

extern "win64" fn follows_animation(_: usize) -> bool {
    world(|world| world.follows_animation)
}

extern "win64" fn thrown(_: usize, to: &mut Vec3) -> bool {
    let thrown = world(|world| world.thrown);
    *to = thrown.unwrap_or(*to);
    thrown.is_some()
}

extern "win64" fn steer(_: usize, seconds: f32, to: usize, correction: &mut [Vec3; 2]) {
    did(Did::Steer(seconds));
    let steered = world(|world| world.steered);
    write(to, steered.motion.direction);
    write(to + 0x10, steered.turn);
    write(to + 0x20, steered.motion.speed);
    *correction = [steered.correction, steered.turn_correction];
}

extern "win64" fn fit(_: usize, speed: &mut f32) {
    did(Did::FitToFurniture(*speed));
    *speed *= world(|world| world.other_factor);
}

extern "win64" fn animate(_: usize, speed: f32) {
    did(Did::Animate(speed));
}

extern "win64" fn influence(_: usize, _: f32, moved: &mut Vec3, turned: &mut Vec3) {
    did(Did::Influence(*moved, *turned));
    let factor = world(|world| world.other_factor);
    *moved *= factor;
    *turned *= factor;
}

extern "win64" fn go(_: usize, _: f32, moved: &Vec3, turned: &Vec3) {
    did(Did::Go(*moved, *turned));
}

/// The same for the port.
struct Ours {
    steered: Steered,
    factor: f32,
    did: Vec<Did>,
}

impl Body for Ours {
    fn steer(&mut self, _: &Course, seconds: f32) -> Steered {
        self.did.push(Did::Steer(seconds));
        self.steered
    }

    fn fit_speed_to_furniture(&mut self, speed: f32) -> f32 {
        self.did.push(Did::FitToFurniture(speed));
        speed * self.factor
    }

    fn animate_at(&mut self, speed: f32) {
        self.did.push(Did::Animate(speed));
    }

    fn influence(&mut self, moved: &mut Vec3, turned: &mut Vec3, _: f32) {
        self.did.push(Did::Influence(*moved, *turned));
        *moved *= self.factor;
        *turned *= self.factor;
    }
}

/// Puts functions into the tables of this actor.
fn put(made: &Made, functions: &[(usize, usize, *const ())]) {
    for (part, place, function) in functions {
        let table: usize = read(made.actor + part);
        write(table + place, *function);
    }
}

/// Lets steering be done by [`steer`].
fn put_steering(made: &Made) {
    let steering: usize = read(made.actor + place::STEERING);
    let table: usize = read(steering);
    write(table + 0x38, steer as *const ());
}

#[test]
#[ignore = "needs the game's executable"]
fn frames_pass_in_the_same_way() {
    const ADVANCE: usize = 0x1_40d7_ceb0;
    let replaced: [(usize, *const ()); 4] = [
        (0x1_40d7_d8a0, follows_animation as *const ()),
        (0x1_40db_07b0, thrown as *const ()),
        (0x1_40dc_25b0, fit as *const ()),
        (0x1_40e7_39d0, animate as *const ()),
    ];
    let mut game = game();
    let made = original::prepare(&mut game);
    put(&made, &[(0, 0x928, influence as *const ()), (0, 0x568, go as *const ())]);
    put_steering(&made);
    let mut random = Random::new(61);
    with_all(&mut game, &replaced, &mut |game| {
        let mut moved = 0;
        for round in 0..20_000 {
            let (mut world, nature) = (World::new(&mut random), nature(&mut random));
            world.race = race(nature);
            if round % 50 == 0 {
                world.steered.motion.direction.x = f32::NAN;
            }
            if chance(&mut random, 4) {
                world.steered.motion.speed = pick(&mut random, &[5.0, 5.0_f32.next_down(), 0.0]);
            }
            let seconds = if chance(&mut random, 20) { 0.0 } else { random.between(0.001, 0.1) };
            made.set(game, &world, 0);
            let before = Course {
                speed: amount(&mut random, 100.0),
                direction: vector(&mut random, 3.0),
                turn: vector(&mut random, 3.0),
            };
            set_course(&made, &before);
            let old_output = Steered { motion: Motion { speed: -7.0, ..Motion::default() }, ..Steered::default() };
            write(made.high + OUTPUT, [0.0_f32; 20]);
            write(made.high + OUTPUT + 0x20, old_output.motion.speed);

            let frame = Frame {
                seconds,
                thrown: world.thrown,
                sits_on_mount: matches!(world.seat, Seat::Mount | Seat::FlyingMount) && world.sits == 3,
                has_animations: world.has_animations,
                animation_speed: (world.graph[9] == Some(true)).then_some(world.animation_speed),
                scale: world.scale,
                follows_animation: world.follows_animation,
                traveler: traveler(&world, nature.floats),
            };
            let mut ours = Ours { steered: world.steered, factor: world.other_factor, did: Vec::new() };
            let mut course = before;
            let passed = advance(&mut course, &frame, &mut ours);
            // SAFETY: the signature is that of the original.
            unsafe { game.function::<unsafe extern "win64" fn(usize, f32)>(ADVANCE)(made.actor, seconds) };

            let output = match passed {
                Passed::Goes { moved, turned } => {
                    ours.did.push(Did::Go(moved, turned));
                    old_output
                }
                Passed::Thrown(moved) => {
                    ours.did.push(Did::Go(moved, Vec3::ZERO));
                    Steered::default()
                }
                Passed::Animated(output) => output.unwrap_or(old_output),
            };
            moved += usize::from(matches!(passed, Passed::Goes { moved, .. } if moved != Vec3::ZERO));
            let theirs = original::world(|world| std::mem::take(&mut world.did));
            assert!(are_close(&theirs, &ours.did), "{theirs:?} {:?} {frame:?}", ours.did);
            assert_eq!(output_of(&made), output, "{frame:?}");
            let same = [
                course.speed - course_of(&made).speed,
                (course.direction - course_of(&made).direction).length(),
                (course.turn - course_of(&made).turn).length(),
            ];
            assert!(same.iter().all(|off| *off < 1e-3), "{course:?} {:?}", course_of(&made));
        }
        println!("{moved} moved");
        assert!(moved > 2000);
    });
}

/// Whether the same things were done. The original has other formulas for sines, so ways can be off by a little.
fn are_close(theirs: &[Did], ours: &[Did]) -> bool {
    const TOLERANCE: f32 = 2e-6;
    let is_close = |(theirs, ours): (&Did, &Did)| match (theirs, ours) {
        (Did::Influence(moved, turned), Did::Influence(our_moved, our_turned))
        | (Did::Go(moved, turned), Did::Go(our_moved, our_turned)) => {
            (*moved - *our_moved).length() <= TOLERANCE * (1.0 + moved.length()) && turned == our_turned
        }
        _ => theirs == ours,
    };
    theirs.len() == ours.len() && theirs.iter().zip(ours).all(is_close)
}

#[test]
#[ignore = "needs the game's executable"]
fn courses_follow_from_the_same_ways() {
    const FOLLOW: usize = 0x1_40dc_6c20;
    /// How fast somebody goes, for other actors and for who steers them.
    const OWN_SPEED: [(usize, usize); 2] = [(0x1_40db_8820, 0), (0x1_40dc_3160, place::STATE)];
    type Follow = unsafe extern "win64" fn(usize, f32, &Vec3, &Vec3);
    let mut game = game();
    let made = original::prepare(&mut game);
    let mut random = Random::new(62);
    for _ in 0..20_000 {
        let (mut world, nature) = (World::new(&mut random), nature(&mut random));
        world.race = race(nature);
        made.set(&game, &world, 0);
        let seconds = pick(&mut random, &[0.0, f32::EPSILON, 1e-3, 0.016, 0.1]);
        let mut ways = [vector(&mut random, 10.0), vector(&mut random, 1.0)];
        if chance(&mut random, 8) {
            ways[random.below(2) as usize] = pick(&mut random, &[Vec3::MAX, Vec3::NAN, Vec3::ZERO]);
        }
        if chance(&mut random, 20) {
            ways[0] = Vec3::splat(pick(&mut random, &[1e-7, 1e-6, 1e-5]));
        }
        let mut course = Course {
            speed: amount(&mut random, 100.0),
            direction: vector(&mut random, 3.0),
            turn: vector(&mut random, 3.0),
        };
        set_course(&made, &course);
        course.follow_way(ways[0], ways[1], seconds, &traveler(&world, nature.floats));
        // SAFETY: the signature is that of the original.
        unsafe { game.function::<Follow>(FOLLOW)(made.actor, seconds, &ways[0], &ways[1]) };
        let theirs = course_of(&made);
        assert_eq!((course.speed, course.turn), (theirs.speed, theirs.turn), "{ways:?} {seconds}");
        let own_speed = course.own_speed(matches!(world.seat, Seat::Mount | Seat::FlyingMount));
        assert_eq!(OWN_SPEED.map(|(address, part)| made.ask(&game, address, part)), [own_speed; 2]);
        // Angles come out of functions that are not the same in the last bits.
        assert!((course.direction - theirs.direction).length() < 1e-6, "{course:?} {theirs:?} {ways:?}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn ways_are_changed_the_same() {
    const INFLUENCE: usize = 0x1_40db_cfc0;
    const ALLOWED: usize = 0x1_4379_2a88 + 8;
    const IS_STOPPED: usize = 0x43d;
    const ROUNDS: usize = 0x434;
    let mut game = game();
    let made = original::prepare(&mut game);
    // Whether the player looks at their own face, and whether animations are blended with others.
    extern "win64" fn is_interpolated(_: usize) -> bool {
        IS_INTERPOLATED.get()
    }
    extern "win64" fn no(_: usize) -> bool {
        false
    }
    thread_local!(static IS_INTERPOLATED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    put(&made, &[(0, 0x918, is_interpolated as *const ()), (0, 0x8a8, no as *const ())]);
    let mut random = Random::new(63);
    for _ in 0..20_000 {
        let world = World::new(&mut random);
        IS_INTERPOLATED.set(chance(&mut random, 2));
        made.set(&game, &world, 0);
        let (is_stopped, rounds) = (chance(&mut random, 3), random.below(2));
        let is_allowed = chance(&mut random, 2);
        write(original::made_controller() + IS_STOPPED, is_stopped);
        write(original::made_controller() + ROUNDS, rounds);
        write(ALLOWED, is_allowed);
        let way = vector(&mut random, 10.0);
        let mut theirs = way;
        // SAFETY: the signature is that of the original.
        unsafe {
            let change = game.function::<unsafe extern "win64" fn(usize, f32, &mut Vec3, usize)>(INFLUENCE);
            change(made.actor, 0.1, &mut theirs, 0);
        }
        let by_graph = world.is_graph_driven && !IS_INTERPOLATED.get() && is_allowed;
        let influence = Influence {
            is_stopped: world.tilt.is_some() && is_stopped && rounds > 0,
            is_animated: by_graph || world.is_animation_driven,
            animation_percent: world.value(ANIMATION_SPEED),
        };
        assert_eq!(influence.apply(way), theirs, "{influence:?}");
    }
    write(ALLOWED, true);
}

thread_local! {
    /// What animations were told last: whether they turn with the animation, and whether its speed counts.
    static LAST: std::cell::Cell<[bool; 2]> = const { std::cell::Cell::new([false; 2]) };
}

#[test]
#[ignore = "needs the game's executable"]
fn animations_take_over_at_the_same_time() {
    const UPDATE: usize = 0x1_40d7_cc70;
    extern "win64" fn last(_: usize, may_turn: &mut bool, by_graph: &mut bool) {
        [*may_turn, *by_graph] = LAST.get();
    }
    extern "win64" fn set_last(_: usize, may_turn: bool, by_graph: bool) {
        LAST.set([may_turn, by_graph]);
    }
    extern "win64" fn tell(_: usize, event: usize) {
        let takeovers = [Takeover::Game, Takeover::AnimationWithTurns, Takeover::Animation];
        did(Did::Takeover(takeovers[event]));
    }
    extern "win64" fn event<const NUMBER: usize>() -> usize {
        NUMBER
    }
    extern "win64" fn forget(_: usize) {
        did(Did::Speeds);
    }
    extern "win64" fn no(_: usize) -> bool {
        false
    }
    let replaced: [(usize, *const ()); 7] = [
        (0x1_40e4_7b30, last as *const ()),
        (0x1_40e4_7b70, set_last as *const ()),
        (0x1_40db_d4a0, tell as *const ()),
        (0x1_4080_2ab0, event::<0> as *const ()),
        (0x1_4080_2bb0, event::<1> as *const ()),
        (0x1_4080_2b30, event::<2> as *const ()),
        (0x1_40db_7dd0, forget as *const ()),
    ];
    let mut game = game();
    let made = original::prepare(&mut game);
    put(&made, &[(0, 0x918, no as *const ()), (0, 0x8a8, no as *const ())]);
    let mut random = Random::new(64);
    with_all(&mut game, &replaced, &mut |game| {
        let mut counts = [0; 4];
        for _ in 0..20_000 {
            let world = World::new(&mut random);
            made.set(game, &world, 0);
            let last = [(); 2].map(|()| chance(&mut random, 2));
            LAST.set(last);
            // SAFETY: the signature is that of the original.
            unsafe { game.function::<unsafe extern "win64" fn(usize)>(UPDATE)(made.actor) };
            let theirs = original::world(|world| std::mem::take(&mut world.did));

            let mut drive = Drive { may_turn: last[0], by_graph: last[1] };
            let mut ours = Vec::new();
            if let Some(is_game) = world.game_moves {
                let wishes = Wishes {
                    moves: world.graph[1].filter(|_| world.has_animations),
                    moves_alone: world.graph[7] == Some(true),
                    may_turn: world.graph[0].filter(|_| world.has_animations),
                    is_corrected: world.graph[8] == Some(true),
                };
                if drive.by_graph != world.is_graph_driven {
                    ours.push(Did::Speeds);
                }
                let takeover = drive.update(&wishes, world.is_graph_driven, is_game, world.can_correct);
                ours.extend(takeover.map(Did::Takeover));
                let count = takeover.map_or(3, |takeover| takeover as usize);
                counts[count] += 1;
            }
            assert_eq!(theirs, ours, "{world:?}");
            assert_eq!(LAST.get(), [drive.may_turn, drive.by_graph]);
        }
        println!("{counts:?}");
        assert!(counts.iter().all(|count| *count > 500));
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn bodies_get_to_the_same_places() {
    const GO: usize = 0x1_40db_cb30;
    const MODEL: usize = 0x1_40db_d2f0;
    const TRANSFORM: usize = 0x1_40d7_05e0;
    const CELL: usize = 0xb8;
    const CELL_STATE: usize = 0x44;
    const IS_LOADED: u8 = 8;
    const TILT_IS_NEW: u32 = 1 << 6;
    const HIGHEST: usize = 0x270;

    thread_local! {
        static SLEEPS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        static GOES_THROUGH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        static IS_LED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    extern "win64" fn sleeps(_: usize) -> bool {
        SLEEPS.get()
    }
    extern "win64" fn goes_through(_: usize) -> bool {
        GOES_THROUGH.get()
    }
    extern "win64" fn is_led(_: usize) -> bool {
        IS_LED.get()
    }
    extern "win64" fn walk(_: usize, _: f32, moved: &Vec3, _: bool) {
        did(Did::Go(*moved, Vec3::ZERO));
    }
    extern "win64" fn no(_: usize) -> bool {
        false
    }
    extern "win64" fn set_feet(actor: usize, feet: &Vec3) {
        write(actor + place::FEET, *feet);
    }
    extern "win64" fn rotate(_: usize, angles: &Vec3) {
        did(Did::Go(Vec3::ZERO, *angles));
    }
    extern "win64" fn set_angle<const AXIS: usize>(actor: usize, angle: f32) {
        write(actor + place::ANGLES + AXIS * 4, angle);
    }
    let replaced: [(usize, *const ()); 12] = [
        (0x1_40e9_9520, sleeps as *const ()),
        (0x1_403e_df10, goes_through as *const ()),
        (0x1_40ea_d9f0, is_led as *const ()),
        (0x1_40d8_cd80, walk as *const ()),
        (0x1_4040_c060, set_feet as *const ()),
        (0x1_40da_8ba0, rotate as *const ()),
        (0x1_4040_be70, set_angle::<0> as *const ()),
        (0x1_4040_bf00, set_angle::<1> as *const ()),
        (0x1_4040_bf90, set_angle::<2> as *const ()),
        (0x1_40e0_f3d0, no as *const ()),
        (0x1_4124_a7c0, no as *const ()),
        (0x1_403f_3ae0, no as *const ()),
    ];
    let mut game = game();
    let made = original::prepare(&mut game);
    put(&made, &[(0, 0x650, set_feet as *const ())]);
    // Somebody hears about each way.
    let steering: usize = read(made.actor + place::STEERING);
    write(read::<usize>(steering) + 0x8, no as *const ());
    let cell = original::zeros(0x400);
    write(made.actor + CELL, cell);
    let mut random = Random::new(65);
    with_all(&mut game, &replaced, &mut |game: &Game| {
        let mut ways = [0; 3];
        for round in 0..20_000 {
            let limits: LookLimits = game.settings(round % 50);
            let (mut world, nature) = (World::new(&mut random), nature(&mut random));
            world.race = race(nature);
            // There is a model.
            world.look = Some(Vec3::ONE);
            let highest = [(); 2].map(|()| amount(&mut random, 120.0));
            write(world.race + HIGHEST, highest);
            let is_loaded = !chance(&mut random, 4);
            write(cell + CELL_STATE, if is_loaded { IS_LOADED } else { 3 });
            SLEEPS.set(chance(&mut random, 8));
            GOES_THROUGH.set(chance(&mut random, 2));
            IS_LED.set(chance(&mut random, 2));
            let tilt_is_new = chance(&mut random, 2);
            made.set(game, &world, 0);
            let controller = original::made_controller();
            write(controller + 0x300, if tilt_is_new { TILT_IS_NEW } else { 0 });

            let poise = Poise {
                is_player: world.is_player,
                angles: world.angles,
                tilt: world.tilt,
                flight: world.posture.flight,
                nature,
            };
            let steering = Steering { is_held: false, knocked: world.posture.knocked, game_moves: world.game_moves };
            let turning = Turning {
                can_face: steering.can_face(world.life, world.sits != 0),
                tilt_is_new,
                looker: Looker {
                    is_player: world.is_player,
                    highest_pitch: Some(highest[0]),
                    sits: matches!(world.sits, 3 | 4),
                    ..Looker::default()
                },
                highest_roll: Some(highest[1]),
                limits: &limits,
            };
            let way = if !is_loaded || SLEEPS.get() {
                Way::Unseen
            } else if GOES_THROUGH.get() {
                Way::Through { is_led: world.is_player && IS_LED.get() }
            } else {
                Way::Physics
            };
            ways[match way {
                Way::Physics => 0,
                Way::Through { .. } => 1,
                Way::Unseen => 2,
            }] += 1;
            let [moved, turned] = [vector(&mut random, 10.0), vector(&mut random, 1.0)];
            let mut body = Place { feet: world.feet, poise };
            if way != Way::Unseen {
                body.turn(turned, world.angles.z, &turning);
            }
            let heading = body.poise.angles.z;
            let rotation = body.go(moved, heading, way);
            let mut ours = Vec::new();
            if way == Way::Physics {
                ours.push(Did::Go(moved, Vec3::ZERO));
            }
            ours.extend(rotation.map(|rotation| Did::Go(Vec3::ZERO, rotation)));

            // SAFETY: the signature is that of the original, which reads the way with four numbers at once.
            unsafe {
                let way = moved.extend(0.0);
                let go = game.function::<unsafe extern "win64" fn(usize, f32, &glam::Vec4, &Vec3)>(GO);
                go(made.actor, 0.1, &way, &turned);
            }
            assert_eq!(original::world(|world| std::mem::take(&mut world.did)), ours, "{way:?}");
            assert_eq!(read::<Vec3>(made.actor + place::ANGLES), body.poise.angles, "{world:?} {turned}");
            let feet: Vec3 = read(made.actor + place::FEET);
            assert!((feet - body.feet).length() < 2e-3, "{feet} {} {way:?}", body.feet);
            if let Some(tilt) = body.poise.tilt {
                assert_eq!([tilt.pitch, tilt.roll], read::<[f32; 2]>(controller + 0x334));
            }

            // The model stands where the body does.
            SLEEPS.set(true);
            let ours = of_model(feet, &body.poise, heading, false, world.scale);
            let mut theirs = [0.0_f32; 16];
            // SAFETY: the signatures are those of the originals.
            unsafe {
                game.function::<unsafe extern "win64" fn(usize, &mut [f32; 16])>(TRANSFORM)(made.actor, &mut theirs);
                game.function::<unsafe extern "win64" fn(usize)>(MODEL)(made.actor);
            }
            let model: [f32; 16] = read(original::made_model() + 0x30);
            for original in [&theirs, &model] {
                let rotation = Mat3::from_cols_slice(&[&original[..3], &original[4..7], &original[8..11]].concat());
                assert!(ours.rotation.abs_diff_eq(rotation, 1e-5), "{} {rotation}", ours.rotation);
                assert_eq!(original[12..15], ours.translation.to_array());
            }
            assert_eq!(theirs[15], ours.scale);
        }
        println!("{ways:?}");
        assert!(ways.iter().all(|count| *count > 1000));
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn people_run_from_the_same_speed_on() {
    const IS_RUNNING: usize = 0x1_40d7_2290;
    const TOP_SPEEDS: usize = 0x50;
    extern "win64" fn speed(_: usize) -> f32 {
        world(|world| world.animation_speed)
    }
    extern "win64" fn top(_: usize, to: &mut [[f32; 4]; 7]) -> bool {
        *to = [[0.0; 4]; 7];
        world(|world| [to[2][1], to[2][2]] = [world.lowest.x, world.highest.x]);
        true
    }
    let mut game = game();
    let made = original::prepare(&mut game);
    put(&made, &[(place::STATE, TOP_SPEEDS, top as *const ())]);
    let steering: usize = read(made.actor + place::STEERING);
    write(read::<usize>(steering) + 0x8, speed as *const ());
    let mut random = Random::new(66);
    let mut running = 0;
    for round in 0..20_000 {
        let paces: Paces = game.settings(round % 50);
        let mut world = World::new(&mut random);
        world.animation_speed = pick(&mut random, &[world.lowest.x, world.highest.x, world.animation_speed]);
        made.set(&game, &world, 0);
        let mut speeds = [[0.0; 4]; 7];
        [speeds[2][1], speeds[2][2]] = [world.lowest.x, world.highest.x];
        let ours = world.game_moves.is_some() && paces.is_running(world.animation_speed, &speeds);
        assert_eq!(made.is(&game, IS_RUNNING, 0), ours);
        running += usize::from(ours);
    }
    assert!(running > 1000);
}
