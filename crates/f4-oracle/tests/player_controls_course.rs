//! Where the player goes, from sticks and keys: `f4_gameplay::player::controls::{course, curves, sprinting}` against
//! the game.
//!
//! The functions of the game get a made-up player, camera and controls, of which each has only the fields that they
//! read. What the program is asked for is the same as what the game's fields say.

use std::{
    cell::{Cell, RefCell},
    ffi::{CString, c_void},
};

use f4_core::random::Random;
use f4_forms::movement::Speeds;
use f4_gameplay::player::controls::{
    ControlSettings, Play,
    course::{Course, CourseSettings, Hands, Limits, Motion, SoftnessSettings, Walker},
    curves::{Curve, CurveSettings, Curves},
    sprinting::{SprintSettings, Sprinter, Sprinting},
};
use f4_oracle::{
    game::{Game, game},
    numbers::same,
    shading::{Memory, nothing},
};
use glam::{Vec2, Vec3};

/// What the made-up player says when the game asks.
#[derive(Clone, Copy, Debug, Default)]
struct Body {
    walker: Walker,
    limits: Limits,
    motion: Motion,
    sprinter: Sprinter,
    has_gamepad: bool,
    has_power_armor: bool,
    /// How fast the race runs, and how fast the person can.
    running: [Option<f32>; 2],
    speed: f32,
}

thread_local! {
    static BODY: Cell<Body> = Cell::default();
    static BITS: Cell<u16> = const { Cell::new(0) };
    static ACTIONS: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    static PLAYER: Cell<usize> = const { Cell::new(0) };
}

/// Answers that the game gets from here.
mod answers {
    use super::*;

    macro_rules! answers {
        ($($name:ident -> $type:ty: $answer:expr;)*) => {$(
            pub extern "win64" fn $name() -> $type {
                let answer: fn(Body) -> $type = $answer;
                answer(BODY.get())
            }
        )*};
    }

    answers! {
        player -> usize: |_| PLAYER.get();
        can_strafe -> bool: |body| body.walker.can_strafe;
        is_seen -> bool: |body| body.walker.is_seen;
        moves_by_screen -> bool: |body| body.walker.moves_by_screen;
        follows -> bool: |body| body.walker.follows_camera || body.limits.follows_camera.is_some();
        crippled_legs -> u8: |body| body.walker.crippled_legs;
        has_gamepad -> bool: |body| body.has_gamepad;
        may_turn -> bool: |body| body.limits.may_turn;
        only_camera_pitches -> bool: |body| body.limits.only_camera_pitches;
        flies_freely -> bool: |_| false;
        is_riding -> bool: |body| body.limits.is_riding;
        direction -> f32: |body| body.motion.direction;
        wanted_speed -> f32: |body| body.motion.speed;
        sprints -> bool: |body| body.motion.is_sprinting;
        swims -> bool: |body| body.motion.is_swimming;
        always -> bool: |_| true;
        speed -> f32: |body| body.speed;
        has_power_armor -> bool: |body| body.has_power_armor;
        race -> usize: |body| if body.running[0].is_some() { PLAYER.get() } else { 0 };
        can_run -> bool: |body| body.sprinter.can_run;
        is_sprinting -> bool: |body| body.sprinter.is_sprinting;
        points -> f32: |body| if body.sprinter.has_points { 1.0 } else { 0.0 };
        is_overloaded -> bool: |body| body.sprinter.is_overloaded;
        is_attacking -> bool: |body| body.sprinter.is_attacking;
        is_falling -> bool: |body| body.sprinter.is_falling;
    }

    pub extern "win64" fn angles(_: usize, angles: *mut Vec3) {
        // SAFETY: the game passes a place for an aligned point.
        unsafe { angles.write(BODY.get().walker.facing) };
    }

    pub extern "win64" fn turning(_: usize, turning: *mut Vec3) {
        // SAFETY: as above.
        unsafe { turning.write(Vec3::new(0.0, 0.0, BODY.get().motion.turning)) };
    }

    pub extern "win64" fn speeds(_: usize, speeds: *mut Speeds) -> bool {
        let Some(running) = BODY.get().running[1] else { return false };
        // SAFETY: the game passes a place for all of them.
        unsafe { (*speeds)[2][2] = running };
        true
    }

    pub extern "win64" fn movement_type() -> usize {
        MOVEMENT_TYPE.with_borrow_mut(|movement| {
            movement.set(0x50, BODY.get().running[0].unwrap_or(0.0));
            movement.address()
        })
    }

    thread_local! {
        static MOVEMENT_TYPE: RefCell<Box<Memory>> = RefCell::new(Memory::new());
    }

    pub extern "win64" fn set_bits(_: usize, bits: u16) {
        BITS.set(bits);
    }

    pub extern "win64" fn controlling(player: usize, place: *mut usize) -> bool {
        // SAFETY: the game passes the player and a place for a pointer. It lets go of them once afterwards.
        unsafe {
            *((player + 0x28) as *mut u32) = 0x200;
            place.write(player);
        }
        true
    }

    pub extern "win64" fn do_action(_: usize, action: u32, priority: u32) -> bool {
        assert_eq!(priority, 2);
        ACTIONS.with_borrow_mut(|actions| actions.push(action));
        true
    }

    /// Looks at the cells around the player, of which one can be missing.
    pub extern "win64" fn cells(_: usize, visitor: *const usize) {
        if BODY.get().sprinter.is_cell_missing {
            // SAFETY: the visitor has the player, whose bit for sprinting goes away then.
            unsafe { *((*visitor + 0xe00) as *mut u8) &= !8 };
        }
    }
}

/// The game's objects.
struct Original<'a> {
    game: &'a Game,
    player: Box<Memory>,
    controls: Box<Memory>,
    camera: Box<Memory>,
    view: Box<Memory>,
}

/// How the game keeps a course, with room for a fourth number behind each point.
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default)]
struct Movement {
    direction: [f32; 4],
    turn: [f32; 4],
    speed: [f32; 4],
    target: [f32; 4],
}

impl Movement {
    fn new(course: &Course) -> Self {
        let Course { direction, turn, speed, target } = *course;
        Self {
            direction: direction.extend(0.0).into(),
            turn: turn.extend(0.0).into(),
            speed: [speed, 0.0, 0.0, 0.0],
            target: target.extend(0.0).into(),
        }
    }

    fn course(&self) -> Course {
        let point = |[x, y, z, _]: [f32; 4]| Vec3::new(x, y, z);
        Course {
            direction: point(self.direction),
            turn: point(self.turn),
            speed: self.speed[0],
            target: point(self.target),
        }
    }
}

impl<'a> Original<'a> {
    /// Where the player has the part that changes what the controls say.
    const FILTER: usize = 0x4c0;

    fn new(game: &'a mut Game) -> Self {
        use answers::*;

        let replaced: [(usize, *const c_void); 30] = [
            (0x1_4015_2c90, player as *const c_void),
            (0x1_424c_ba60, can_strafe as *const c_void),
            (0x1_40db_0240, moves_by_screen as *const c_void),
            (0x1_40df_76c0, crippled_legs as *const c_void),
            (0x1_41b2_bf70, has_gamepad as *const c_void),
            (0x1_4124_e410, may_turn as *const c_void),
            (0x1_4124_a7c0, only_camera_pitches as *const c_void),
            (0x1_4124_e7f0, flies_freely as *const c_void),
            (0x1_4002_4370, is_riding as *const c_void),
            (0x1_40db_8860, direction as *const c_void),
            (0x1_40db_8820, wanted_speed as *const c_void),
            (0x1_40e2_3070, swims as *const c_void),
            (0x1_40e2_3040, nothing as *const c_void),
            (0x1_40e2_2fe0, set_bits as *const c_void),
            (0x1_40db_86e0, always as *const c_void),
            (0x1_409c_c980, has_power_armor as *const c_void),
            (0x1_4060_2ac0, movement_type as *const c_void),
            (0x1_40e0_f810, controlling as *const c_void),
            (0x1_40d7_2380, can_run as *const c_void),
            (0x1_40db_8460, is_sprinting as *const c_void),
            (0x1_40df_7770, nothing as *const c_void),
            (0x1_40d8_7240, is_overloaded as *const c_void),
            (0x1_40e0_0a20, is_attacking as *const c_void),
            (0x1_40d7_29f0, is_falling as *const c_void),
            (0x1_40ed_0a20, cells as *const c_void),
            (0x1_40f4_2fe0, do_action as *const c_void),
            // Sounds of power armor.
            (0x1_401e_2b70, nothing as *const c_void),
            (0x1_401e_2b90, nothing as *const c_void),
            (0x1_401e_2bb0, nothing as *const c_void),
            (0x1_409c_df90, nothing as *const c_void),
        ];
        for (address, function) in replaced {
            // SAFETY: the signatures are those of the original, or leave out arguments that are not needed.
            unsafe { game.replace(address, function) };
        }
        let [mut player, mut controls, mut camera, mut view] = [(); 4].map(|()| Memory::new());
        player.set(
            0,
            functions(&[
                (0x470, is_seen as *const c_void),
                (0x488, race as *const c_void),
                (0x8a8, follows as *const c_void),
            ]),
        );
        player.set(0x58, functions(&[(8, points as *const c_void)]));
        player.set(
            0x128,
            functions(&[
                (0x20, angles as *const c_void),
                (0x28, speed as *const c_void),
                (0x40, turning as *const c_void),
                (0x50, speeds as *const c_void),
                (0xf8, sprints as *const c_void),
            ]),
        );
        player.set(0x1a, 0x41_u8);
        // The camera holds its view, and nobody lets go of it.
        view.set(0x10, 100);
        camera.set(0x28, view.address());
        PLAYER.set(player.address());
        let tes = Box::leak(Memory::new());
        let topics = Box::leak(Memory::new());
        controls.set(0, 0usize);
        let singletons = [
            (0x1_45aa_4388, player.address()),
            (0x1_459d_6fd0, player.address()),
            (0x1_459d_a218, controls.address()),
            (0x1_458c_eb28, camera.address()),
            (0x1_458c_eb30, topics.address()),
            (0x1_45aa_4288, tes.address()),
        ];
        for (place, address) in singletons {
            // SAFETY: the game keeps the address of each there.
            unsafe { *game.global::<usize>(place) = address };
        }
        Self { game, player, controls, camera, view }
    }

    fn set_view(&mut self, is_from_behind: bool) {
        self.view.set(0x20, if is_from_behind { 8u32 } else { 0 });
    }

    /// Calls a function that changes a course.
    fn change(&self, course: &mut Movement, call: impl FnOnce(&Game, *mut Movement)) {
        call(self.game, course);
    }

    /// The point `index` of a curve, by its number, and how many there are before the last one.
    fn curve(&self, curve: usize) -> Vec<[f32; 2]> {
        let count: u32 = self.controls.get(0xc0 + curve * 4);
        (0..=count as usize).map(|index| self.controls.get(0xcc + curve * 0x50 + index * 8)).collect()
    }
}

/// A table of virtual functions. The others do nothing.
fn functions(own: &[(usize, *const c_void)]) -> usize {
    let mut functions = [nothing as *const c_void; 0x140];
    for &(offset, function) in own {
        functions[offset / 8] = function;
    }
    Box::leak(Box::new(functions)).as_ptr().addr()
}

fn chance(random: &mut Random, part: f32) -> bool {
    random.between(0.0, 1.0) < part
}

fn angles(random: &mut Random) -> Vec3 {
    Vec3::new(random.between(-1.5, 1.5), random.between(-0.5, 0.5), random.between(-7.0, 7.0))
}

/// A stick, which is often in the middle or at the edge.
fn stick(random: &mut Random) -> Vec2 {
    let mut part = || if chance(random, 0.3) { random.below(3) as f32 - 1.0 } else { random.between(-1.0, 1.0) };
    let stick = Vec2::new(part(), part());
    if chance(random, 0.1) { stick * 0.01 } else { stick }
}

#[track_caller]
fn assert_course(ours: &Course, theirs: &Course, what: &dyn std::fmt::Debug) {
    let numbers = |course: &Course| {
        let Course { direction, turn, speed, target } = *course;
        [direction.to_array(), turn.to_array(), target.to_array(), [speed, 0.0, 0.0]]
    };
    let (ours_all, theirs_all) = (numbers(ours), numbers(theirs));
    // A few sums are in another order, and the heading of a stick comes from another `atan2`.
    let is_close =
        |(ours, theirs): (&f32, &f32)| same(*ours, *theirs) || (ours - theirs).abs() <= 2e-6 * theirs.abs().max(1.0);
    let agrees = ours_all.as_flattened().iter().zip(theirs_all.as_flattened()).all(is_close);
    assert!(agrees, "{ours:?} here\n{theirs:?} in the game\n{what:#?}");
}

/// Makes up curves, and gives them to the game.
fn curves(random: &mut Random, original: &mut Original<'_>) -> Curves {
    // SAFETY: the signatures of `ClearLerpGraph` and `AddPoint`. The controls have the curves.
    let (clear, add) = unsafe {
        (
            original.game.function::<extern "win64" fn(usize, u32)>(0x1_40f4_2bc0),
            original.game.function::<extern "win64" fn(usize, u32, f32, f32) -> bool>(0x1_40f4_2c50),
        )
    };
    let controls = original.controls.address();
    let mut made = [(); 2].map(|()| Curve::default());
    for (curve, number) in made.iter_mut().zip(0..) {
        clear(controls, number);
        let mut way = 0.0;
        for _ in 0..random.below(12) {
            way += random.between(0.0, 0.2);
            let point = [way, random.between(0.0, 1.0)];
            assert_eq!(curve.push(point), add(controls, number, point[0], point[1]));
        }
    }
    let [third_person, first_person] = made;
    Curves { third_person, first_person }
}

#[test]
#[ignore = "needs the game's executable"]
fn curves_are_the_same() {
    let mut game = game();
    let mut original = Original::new(&mut game);
    let random = &mut Random::new(1);
    for _ in 0..3000 {
        let curves = curves(random, &mut original);
        for (curve, number) in [(&curves.third_person, 0), (&curves.first_person, 1)] {
            for _ in 0..10 {
                let way = if chance(random, 0.1) { 1.0 } else { random.between(-0.1, 1.5) };
                // SAFETY: the signature of `GetLerpGraphValue`.
                let theirs = unsafe {
                    original.game.function::<extern "win64" fn(usize, u32, f32) -> f32>(0x1_40f4_2cd0)(
                        original.controls.address(),
                        number,
                        way,
                    )
                };
                assert!(
                    same(curve.at(way), theirs),
                    "{} here, {theirs} in the game, {curve:?} at {way}",
                    curve.at(way)
                );
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn curves_come_from_the_same_settings() {
    let mut game = game();
    let original = Original::new(&mut game);
    let random = &mut Random::new(2);
    for _ in 0..500 {
        // Settings that the game does not have itself, in the list of those from files.
        let count = random.below(9) as i32;
        let mut settings = vec![("iNumMove1stGraphSettings:Controls".to_owned(), count.cast_unsigned())];
        for index in 1..=count {
            for axis in ['X', 'Y'] {
                if chance(random, 0.9) {
                    let name = format!("fMove1stGraph{axis}{index}:Controls");
                    settings.push((name, random.between(0.0, 1.0).to_bits()));
                }
            }
        }
        if chance(random, 0.1) {
            settings.remove(0);
        }

        let names: Vec<_> = settings.iter().map(|(name, _)| CString::new(name.as_str()).unwrap()).collect();
        let forms: Vec<[usize; 3]> =
            settings.iter().zip(&names).map(|((_, value), name)| [0, *value as usize, name.as_ptr().addr()]).collect();
        let mut nodes: Vec<[usize; 2]> = forms.iter().map(|form| [form.as_ptr().addr(), 0]).collect();
        for index in 1..nodes.len() {
            nodes[index - 1][1] = nodes[index].as_ptr().addr();
        }
        let mut collection = Memory::new();
        if let Some(first) = nodes.first() {
            collection.set(0x118, *first);
        }
        // SAFETY: the game keeps the list of settings there, and `InitLerpGraph` gets its object.
        unsafe {
            let place = original.game.global::<usize>(0x1_45ed_b528);
            let before = place.replace(collection.address());
            let read = original.game.function::<extern "win64" fn(usize, u32)>(0x1_40f4_4040);
            read(original.controls.address(), 1);
            place.write(before);
        }

        let bits = |name: &str| settings.iter().find(|(other, _)| other == name).map(|&(_, bits)| bits);
        let curves = Curves::read(|name| bits(name).map(u32::cast_signed), |name| bits(name).map(f32::from_bits));
        let mut expected = Curve::default();
        let points = original.curve(1);
        for &point in &points[1..points.len() - 1] {
            assert!(expected.push(point));
        }
        assert_eq!(curves, Curves { first_person: expected, ..Curves::default() });
        assert_eq!([points[0], points[points.len() - 1]], [[0.0; 2], [1.0; 2]]);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn hands_lead_to_the_same_course() {
    let mut game = game();
    let mut original = Original::new(&mut game);
    for seed in 0..400 {
        let random = &mut Random::new(seed);
        let mut settings: CourseSettings = original.game.settings(seed);
        // The game divides by this one, and with 0 it turns by nothing that is a number.
        for other in 1000.. {
            if settings.full_turn != 0.0 {
                break;
            }
            settings = original.game.settings(seed + other);
        }
        let which: CurveSettings = original.game.settings(seed);
        let curves = curves(random, &mut original);
        for _ in 0..250 {
            let has_gamepad = chance(random, 0.5);
            let runs = chance(random, 0.5);
            let hands = Hands {
                movement: stick(random),
                look: stick(random) * 2.0,
                runs: has_gamepad || runs,
                is_toggling_view: chance(random, 0.3),
            };
            let is_from_behind = chance(random, 0.7);
            let moves_by_screen = chance(random, 0.5);
            let follows_camera = chance(random, 0.5);
            let walker = Walker {
                facing: angles(random),
                can_strafe: chance(random, 0.8),
                is_seen: chance(random, 0.5),
                moves_by_screen: is_from_behind && moves_by_screen,
                follows_camera: is_from_behind && follows_camera,
                camera: random.between(-7.0, 7.0),
                free_camera: random.between(-7.0, 7.0),
                crippled_legs: random.below(3) as u8,
            };
            let asked = Walker { moves_by_screen, follows_camera, ..walker };
            BODY.set(Body { walker: asked, has_gamepad, ..Body::default() });
            original.set_view(is_from_behind);
            original.view.set(0xf4, walker.free_camera);
            original.camera.set(0x194, walker.camera);
            original.controls.set(0x44, [hands.movement, hands.look]);
            original.controls.set(0x88, [false, runs, hands.is_toggling_view]);

            let mut theirs = Movement::default();
            original.change(&mut theirs, |game, course| {
                // SAFETY: the function gets the part of the controls that gives a course, a number of a form and a place.
                unsafe {
                    game.function::<extern "win64" fn(usize, u32, *mut Movement)>(0x1_40f4_4b50)(
                        original.controls.address() + 0x30,
                        0x14,
                        course,
                    );
                }
            });
            let ours = walker.course(&hands, &curves, &which, &settings);
            assert_course(&ours, &theirs.course(), &(walker, hands, settings));
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn camera_and_mount_limit_the_same_courses() {
    let mut game = game();
    let mut original = Original::new(&mut game);
    for seed in 0..400 {
        let random = &mut Random::new(seed);
        let settings: CourseSettings = original.game.settings(seed);
        let looking: f4_gameplay::controls::Settings = original.game.settings(seed);
        for _ in 0..250 {
            let speed = if chance(random, 0.3) { 0.0 } else { random.between(0.0, 400.0) };
            let mut course =
                |speed| Course { direction: angles(random), turn: angles(random), speed, target: angles(random) };
            let (mut before, mut ours) = (course(speed), course(1.5));
            if chance(random, 0.3) {
                // Straight back, or nearly.
                before.direction.z = std::f32::consts::PI - random.between(0.0, 0.3);
            }
            let camera = random.between(-7.0, 7.0);
            let heading = random.between(0.0, 6.3);
            let limits = Limits {
                may_turn: chance(random, 0.7),
                only_camera_pitches: chance(random, 0.3),
                stands: chance(random, 0.2),
                is_riding: chance(random, 0.5),
                follows_camera: chance(random, 0.5).then_some(camera),
            };
            let seconds = if chance(random, 0.1) { 0.0 } else { random.between(0.001, 0.1) };
            BODY.set(Body { limits, ..Body::default() });
            original.set_view(true);
            original.view.set(0xf4, camera);
            original.player.set(0xc8, heading);
            original.controls.set(0x8a, limits.stands);

            let mut theirs = Movement::new(&ours);
            original.change(&mut theirs, |game, course| {
                // SAFETY: the function gets the part of the player that changes courses, two of them, and a time.
                unsafe {
                    game.function::<extern "win64" fn(usize, *const Movement, *mut Movement, f32)>(0x1_40ec_1700)(
                        original.player.address() + Original::FILTER,
                        &Movement::new(&before),
                        course,
                        seconds,
                    );
                }
            });
            // Without sights, this is the factor that `Looking::turn` has put in already.
            ours.turn.x *= looking.pitch_factor;
            ours.limit(&before, &limits, heading, seconds, &settings);
            assert_course(&ours, &theirs.course(), &(before, limits, heading, seconds));
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn courses_settle_alike() {
    let mut game = game();
    let original = Original::new(&mut game);
    let topics = Box::leak(Memory::new());
    // SAFETY: the game keeps the address of the topics there.
    unsafe { *original.game.global::<usize>(0x1_458c_eb30) = topics.address() };
    for seed in 0..2000 {
        let random = &mut Random::new(seed);
        let settings: CourseSettings = original.game.settings(seed);
        for _ in 0..30 {
            let mut ours = Course { direction: angles(random), turn: angles(random), speed: 1.5, ..Course::default() };
            let limit = [settings.highest, settings.lowest][random.below(2) as usize];
            if chance(random, 0.6) {
                ours.direction.x = limit.to_radians() + random.between(-0.002, 0.002);
            }
            let is_open = [(); 2].map(|()| chance(random, 0.7));
            topics.set(0x4c, is_open[0]);
            topics.set(0x50, is_open[1]);
            let mut theirs = Movement::new(&ours);
            original.change(&mut theirs, |game, course| {
                // SAFETY: as in the test before, without a time.
                unsafe {
                    game.function::<extern "win64" fn(usize, usize, *mut Movement)>(0x1_40ec_1d50)(0, 0, course);
                }
            });
            ours.settle(is_open == [true; 2], &settings);
            assert_course(&ours, &theirs.course(), &settings);
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_player_starts_and_stops_as_softly() {
    let mut game = game();
    let original = Original::new(&mut game);
    for seed in 0..2000 {
        let random = &mut Random::new(seed);
        let settings: SoftnessSettings = original.game.settings(seed);
        for _ in 0..30 {
            let running = [(); 2].map(|()| chance(random, 0.6).then(|| random.between(0.0, 500.0)));
            let speed = random.between(0.0, 500.0);
            let (is_seen, has_power_armor) = (chance(random, 0.5), chance(random, 0.5));
            let walker = Walker { is_seen, ..Walker::default() };
            BODY.set(Body { walker, has_power_armor, running, speed, ..Body::default() });
            let mut theirs = [0.0f32; 2];
            // SAFETY: the function gets the part of the player that changes courses, and two places for numbers.
            let is_soft = unsafe {
                original.game.function::<extern "win64" fn(usize, *mut f32, *mut f32) -> bool>(0x1_40ec_1b40)(
                    original.player.address() + Original::FILTER,
                    &mut theirs[0],
                    &mut theirs[1],
                )
            };
            let ours = settings.softness(is_seen, has_power_armor, running[0].or(running[1]), speed);
            assert_eq!(ours.is_some(), is_soft);
            if let Some(ours) = ours {
                assert!(
                    same(ours.faster, theirs[0]) && same(ours.slower, theirs[1]),
                    "{ours:?} here, {theirs:?} in the game, {running:?}, {speed}, {settings:?}"
                );
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn animations_hear_of_the_same_movement() {
    let mut game = game();
    let mut original = Original::new(&mut game);
    let random = &mut Random::new(3);
    for _ in 0..50_000 {
        let has_gamepad = chance(random, 0.5);
        let runs = chance(random, 0.5);
        let (sprints, can_run) = (chance(random, 0.5), chance(random, 0.5));
        let motion = Motion {
            direction: random.between(-7.0, 7.0),
            speed: if chance(random, 0.2) { 0.0 } else { random.between(-10.0, 300.0) },
            turning: random.between(-1.0, 1.0),
            is_sprinting: sprints && can_run,
            is_swimming: chance(random, 0.2),
            runs: has_gamepad || runs,
        };
        let sprinter = Sprinter { can_run, ..Sprinter::default() };
        BODY.set(Body { motion: Motion { is_sprinting: sprints, ..motion }, sprinter, has_gamepad, ..Body::default() });
        original.controls.set(0x88, [false, runs]);
        // SAFETY: the function gets its object.
        unsafe { original.game.function::<extern "win64" fn(usize)>(0x1_40f4_4870)(original.controls.address()) };
        assert_eq!(motion.bits().bits(), BITS.get(), "{motion:?}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn sprinting_begins_and_ends_alike() {
    /// The numbers of the actions in the game.
    const START: u32 = 0x36;
    const STOP: u32 = 0x37;

    let mut game = game();
    let mut original = Original::new(&mut game);
    for seed in 0..400 {
        let random = &mut Random::new(seed);
        let controls: ControlSettings = original.game.settings(seed);
        let settings: SprintSettings = original.game.settings(seed);
        let mut sprinting = Sprinting::default();
        original.player.set(0xe00, 0u8);
        let mut is_sprinting = false;
        for _ in 0..200 {
            let mut movement = stick(random);
            if chance(random, 0.7) {
                movement.y = movement.y.abs().max(0.8);
            }
            let sprinter = Sprinter {
                can_run: chance(random, 0.95),
                moves_by_screen: chance(random, 0.3),
                has_points: chance(random, 0.95),
                is_overloaded: chance(random, 0.05),
                is_sneaking: chance(random, 0.05),
                is_attacking: chance(random, 0.05),
                is_falling: chance(random, 0.1),
                is_sprinting,
                is_cell_missing: chance(random, 0.05),
            };
            let walker = Walker { is_seen: true, moves_by_screen: sprinter.moves_by_screen, ..Walker::default() };
            let has_power_armor = chance(random, 0.5);
            BODY.set(Body { walker, sprinter, has_power_armor, ..Body::default() });
            original.player.set(0x134, if sprinter.is_sneaking { 0x800u32 } else { 0 });
            original.controls.set(0x44, movement);
            if chance(random, 0.4) {
                sprinting.toggle();
                // SAFETY: the function gets the player.
                unsafe {
                    original.game.function::<extern "win64" fn(usize)>(0x1_40eb_9000)(original.player.address());
                }
            }
            // SAFETY: as above.
            unsafe { original.game.function::<extern "win64" fn(usize)>(0x1_40ec_07c0)(original.player.address()) };

            let play = sprinting.update(&controls, &settings, movement, &sprinter);
            let expected: &[u32] = match play {
                None => &[],
                Some(Play::SprintStart) => &[START],
                Some(Play::SprintStop) => &[STOP],
                Some(other) => panic!("{other:?}"),
            };
            assert_eq!(ACTIONS.take(), expected, "{sprinter:?}, {movement}, {settings:?}, {controls:?}");
            assert_eq!(original.player.get::<u8>(0xe00) & 8 != 0, sprinting.is_wanted);
            match play {
                Some(play) if chance(random, 0.9) => is_sprinting = play == Play::SprintStart,
                _ => {}
            }
        }
    }
}
