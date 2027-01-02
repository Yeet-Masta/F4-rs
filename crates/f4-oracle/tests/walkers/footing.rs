//! What the game itself adds: the same made-up touches are given to its controller and to ours.

use std::{cell::RefCell, ffi::c_void, ptr};

use f4_core::random::Random;
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_physics::{
    BodyKey, Change, Engine, METER, Motion, Physics, Pose,
    engine::{
        contact::PieceKey,
        walker::{
            Firmness, Footfall, Friction, Kept, Manners, Question, Shove, Surface, Touch, Wish,
            footing::{Encounter, Footing, Others, Steps, Temper},
        },
    },
};
use glam::{Vec3, Vec4};

use crate::{
    both::{Both, Kind, Sample, any_vector, number, samples},
    original::bits,
    original_walker::{self, Contact},
    surfaces::{Input, Plane},
    worlds,
};

/// What the game told others while it arranged some surfaces.
#[derive(Clone, Debug, Default, PartialEq)]
struct Told {
    people: usize,
    obstacles: usize,
    helps: usize,
}

thread_local! {
    static TOLD: RefCell<Told> = RefCell::default();
    /// The controller of everybody else.
    static OTHER: RefCell<usize> = const { RefCell::new(0) };
}

/// Whether something counts as a step here. It only has to be the same in both.
fn is_step(normal: Vec3) -> bool {
    (normal.x * 1000.0).rem_euclid(2.0) < 0.5
}

/// `bhkCharacterController::IsStep`
unsafe extern "win64" fn game_is_step(_: *mut c_void, contact: *const Contact) -> bool {
    // SAFETY: the game calls it with a contact.
    is_step(unsafe { (*contact).normal.truncate() })
}

/// `bhkCharacterController::GetCharController`
extern "win64" fn other_controller(_: usize, _: usize) -> usize {
    OTHER.with_borrow(|other| *other)
}

/// `bhkCharacterController::HandleBumpedCharacter`
extern "win64" fn bump(_: usize, _: usize, _: usize) {
    TOLD.with_borrow_mut(|told| told.people += 1);
}

/// `BSTEventSource<bhkNonSupportContactEvent>::Notify`
extern "win64" fn notify(_: usize, _: usize) {
    TOLD.with_borrow_mut(|told| told.obstacles += 1);
}

/// `bhkICharOrientationController::OnSupportContact`
extern "win64" fn help(_: usize, _: usize) {
    TOLD.with_borrow_mut(|told| told.helps += 1);
}

/// Stands for what a controller does with the object of a body, and for `IsRBController`.
extern "win64" fn nothing(_: usize, _: usize, _: usize) -> usize {
    0
}

extern "win64" fn world_of(controller: *const Memory) -> usize {
    const WORLD: usize = 0xf00;
    // SAFETY: this is only among the functions of a controller that is made below.
    unsafe { (*controller).get(WORLD) }
}

/// Everybody is the same, and steps are as above.
struct People(Temper);

impl Others for People {
    fn temper(&self, _: BodyKey) -> Option<Temper> {
        Some(self.0)
    }

    fn is_step(&mut self, _: &Engine, touch: &Touch) -> bool {
        is_step(touch.normal)
    }

    fn shove(&mut self, _: &Engine, _: &mut Shove) {}
}

/// Somebody, and how they walk now.
#[derive(Clone, Copy, Debug)]
struct Case {
    own: Temper,
    other: Temper,
    last_velocity: Vec3,
    question: Question,
    climbs: bool,
    drags: bool,
    slips: bool,
    sees_steps: bool,
    bumper: Option<u32>,
}

/// Where a `bhkCharacterController` has its fields. In a `bhkCharProxyController`, it begins 16 bytes later.
mod at {
    pub const LAST_VELOCITY: usize = 0x170;
    pub const NORMAL: usize = 0x1e0;
    pub const ORIENTATION: usize = 0x268;
    pub const FLAGS: usize = 0x300;
    pub const PRIORITY: usize = 0x384;
    pub const SUPPORTS: usize = 0x388;
    pub const STEEPEST: usize = 0x418;
    pub const IS_STOPPED: usize = 0x43c;
}

mod flag {
    pub const ON_STEP: u32 = 1 << 2;
    pub const SLIPS: u32 = 1 << 3;
    pub const SUPPORTED: u32 = 1 << 9;
    pub const CLIMBS: u32 = 1 << 11;
    pub const DRAGS: u32 = 1 << 12;
    pub const IMMOVABLE: u32 = 1 << 14;
    pub const LOOKS_FOR_GROUND: u32 = 1 << 16;
    pub const IGNORES_PEOPLE: u32 = 1 << 27;
    pub const MOVING_PART: u32 = 1 << 29;
}

fn flags_of(temper: &Temper) -> u32 {
    let set = |is_set: bool, flag: u32| if is_set { flag } else { 0 };
    set(temper.ignores_people, flag::IGNORES_PEOPLE) | set(temper.is_immovable, flag::IMMOVABLE)
}

/// What came out.
#[derive(Clone, Debug)]
struct Outcome {
    surfaces: Vec<Surface>,
    normal: Vec3,
    supports: u32,
    is_stopped: bool,
    is_on_step: bool,
    touches_moving_part: bool,
    told: Told,
}

/// `bhkCharProxyController::processConstraintsCallback` for somebody who is made up here.
fn original(both: &mut Both, case: &Case, touches: &[Touch], wish: &Wish, surfaces: &[Surface]) -> Outcome {
    const WORLD: usize = 0xf00;
    const BUMPER: usize = 0x8b0;
    const MISSES_STEPS: usize = 0x8b4;
    const NO_KEY: u32 = u32::MAX;
    /// How much room there is for walls.
    const ROOM: usize = 8;
    const OFFSET: usize = 0x10;

    let game = both.theirs.game;
    let mut functions = [nothing as *const c_void as usize; 0x60];
    functions[0x200 / 8] = world_of as *const c_void as usize;
    let mut help_functions = [nothing as *const c_void as usize; 16];
    help_functions[0x18 / 8] = help as *const c_void as usize;
    let orientation = [help_functions.as_ptr()];
    let mut world = Memory::new();
    world.set(0x60, &raw mut *both.theirs.memory);
    let make = |temper: &Temper| {
        let mut controller = Memory::new();
        controller.set(0, functions.as_ptr());
        controller.set(WORLD, world.address());
        controller.set(at::FLAGS, flags_of(temper));
        controller.set(at::PRIORITY, temper.priority);
        controller
    };
    let other = make(&case.other);
    OTHER.set(other.address());

    // The controller begins inside of the object, whose first 16 bytes are those of a listener.
    let mut object = Memory::new();
    let set = |is_set: bool, flag: u32| if is_set { flag } else { 0 };
    let flags = flags_of(&case.own)
        | set(case.climbs, flag::CLIMBS)
        | set(case.drags, flag::DRAGS)
        | set(case.slips, flag::SLIPS)
        | set(case.question == Question::Ground, flag::LOOKS_FOR_GROUND);
    object.set(OFFSET, functions.as_ptr());
    object.set(OFFSET + WORLD, world.address());
    object.set(OFFSET + at::FLAGS, flags);
    object.set(OFFSET + at::PRIORITY, case.own.priority);
    object.set(OFFSET + at::STEEPEST, case.own.steepest);
    object.set(OFFSET + at::LAST_VELOCITY, case.last_velocity.extend(0.0));
    object.set(OFFSET + at::ORIENTATION, orientation.as_ptr());
    object.set(BUMPER, case.bumper.unwrap_or(NO_KEY));
    object.set(MISSES_STEPS, !case.sees_steps);

    let contacts: Vec<_> = touches
        .iter()
        .map(|touch| Contact {
            point: touch.point.extend(0.0),
            normal: touch.normal.extend(0.0),
            distance: touch.distance,
            fraction: 0.0,
            body: number(touch.body),
            piece: 0,
            own_piece: touch.own_part.unwrap_or(0),
            filter: 0,
        })
        .collect();
    let list = (contacts.as_ptr(), contacts.len() as u32, 1_u32 << 31);
    let mut planes: Vec<_> = surfaces.iter().map(Plane::from).collect();
    planes.resize(surfaces.len() + ROOM, Plane::NONE);
    let mut input = Input::new(wish, &planes);
    input.count = surfaces.len() as i32;
    TOLD.take();
    // SAFETY: its signature, with a list as Havok has them. The object has all fields that the function reads, and what it
    // calls is replaced as far as it needs more.
    unsafe {
        type Process = unsafe extern "win64" fn(*mut Memory, *const c_void, *const c_void, *mut Input);
        let process: Process = game.function(0x1_41dc_2eb0);
        process(&raw mut *object, ptr::null(), (&raw const list).cast(), &raw mut input);
    }
    let flags: u32 = object.get(OFFSET + at::FLAGS);
    let supports = object.get::<u32>(OFFSET + at::SUPPORTS);
    assert_eq!(flags & flag::SUPPORTED != 0, supports > 0);
    Outcome {
        surfaces: planes[..input.count as usize].iter().map(Surface::from).collect(),
        normal: object.get::<Vec4>(OFFSET + at::NORMAL).truncate(),
        supports,
        is_stopped: object.get::<u8>(OFFSET + at::IS_STOPPED) != 0,
        is_on_step: flags & flag::ON_STEP != 0,
        touches_moving_part: flags & flag::MOVING_PART != 0,
        told: TOLD.take(),
    }
}

fn ours(both: &Both, case: &Case, touches: &[Touch], wish: &Wish, surfaces: &[Surface]) -> Outcome {
    let mut people = People(case.other);
    let mut footing = Footing::new(case.own, case.last_velocity, &mut people);
    (footing.climbs_slopes, footing.drags_on_steps) = (case.climbs, case.drags);
    (footing.slips, footing.bumper) = (case.slips, case.bumper);
    let mut surfaces = surfaces.to_vec();
    footing.arrange(&both.ours, case.question, touches, wish, &mut surfaces);
    let mut told = Told::default();
    for encounter in &footing.encounters {
        *match encounter {
            Encounter::Person(_) => &mut told.people,
            Encounter::Obstacle(_) => &mut told.obstacles,
            Encounter::Ground(_) => &mut told.helps,
        } += 1;
    }
    Outcome {
        surfaces,
        normal: footing.found.normal,
        supports: footing.found.supports,
        is_stopped: footing.found.is_stopped,
        is_on_step: footing.found.is_on_step,
        touches_moving_part: footing.found.touches_moving_part,
        told,
    }
}

/// How much two outcomes differ, or nothing if they are not of the same kind.
fn difference(one: &Outcome, other: &Outcome) -> Option<f32> {
    let kind = |of: &Outcome| {
        let firmness: Vec<_> = of.surfaces.iter().map(|surface| surface.firmness).collect();
        (of.supports, of.is_stopped, of.is_on_step, of.touches_moving_part, of.told.clone(), firmness)
    };
    let numbers = |surface: &Surface| {
        let Friction { sticking, up, down, sliding } = surface.friction;
        (surface.normal.extend(surface.room), surface.velocity.extend(0.0), Vec4::new(sticking, up, down, sliding))
    };
    (kind(one) == kind(other)).then(|| {
        one.surfaces
            .iter()
            .zip(&other.surfaces)
            .map(|(one, other)| {
                let (one, other) = (numbers(one), numbers(other));
                one.0.distance(other.0).max(one.1.distance(other.1)).max(one.2.distance(other.2))
            })
            .fold(one.normal.distance(other.normal), f32::max)
    })
}

/// A world with things of all layers that count, of which some never move, and some are moved by the game.
fn world<'a>(game: &'a Game, samples: &'a [Sample], random: &mut Random) -> Both<'a> {
    const LAYERS: [u8; 16] = [1, 2, 2, 4, 5, 6, 10, 10, 13, 17, 29, 30, 30, 30, 31, 33];
    let mut both = worlds::both(game);
    for (place, layer) in LAYERS.into_iter().cycle().take(LAYERS.len() * 3).enumerate() {
        let sample = &samples[random.below(samples.len() as u32) as usize];
        both.add(sample, Pose { position: any_vector(random) * 9.0 * METER, ..Pose::default() });
        let body = both.body(place);
        match place / LAYERS.len() {
            0 => {
                both.ours.change(body, Change::Motion(Motion::Fixed));
                both.theirs.hold_still(number(body));
            }
            1 => {
                both.ours.change(body, Change::Mass(0.0));
                both.theirs.set_mass(number(body), 0.0);
            }
            _ => {}
        }
        let filter = f4_physics::Filter { layer, ..both.ours.world().filter(body).unwrap() };
        both.ours.change(body, Change::Filter(filter));
        both.theirs.set_filter(number(body), bits(filter));
    }
    both
}

fn any_touch(both: &Both, bodies: u32, random: &mut Random) -> (Touch, Surface) {
    let body = both.body(random.below(bodies) as usize);
    let normal = match random.below(6) {
        0 => Vec3::Z,
        1 => Vec3::new(1.0, -1.0, 0.0).normalize(),
        2 => Vec3::X,
        _ => (any_vector(random) + Vec3::Z * 0.4).normalize_or(Vec3::Z),
    };
    let touch = Touch {
        body,
        point: any_vector(random),
        normal,
        distance: random.unit() * 0.1,
        fraction: 0.0,
        piece: PieceKey { part: None, piece: 0 },
        own_part: Some(random.below(2)),
        surface: 0,
    };
    let firmness = match both.ours.motion(body) {
        None => Firmness::Fixed,
        Some(motion) if motion.is_keyframed() => Firmness::Moved,
        Some(_) => Firmness::Loose,
    };
    let friction = Friction { sticking: random.unit(), sliding: random.unit(), ..Friction::default() };
    (touch, Surface { normal, room: random.unit() * 0.1, velocity: any_vector(random), friction, firmness })
}

fn any_case(random: &mut Random) -> Case {
    let mut is = |parts: u32| random.below(parts) == 0;
    let own = Temper { ignores_people: is(8), is_immovable: is(6), priority: u32::from(is(2)), ..Temper::default() };
    let other = Temper { ignores_people: is(8), is_immovable: is(6), priority: u32::from(is(2)), ..own };
    Case {
        own,
        other,
        last_velocity: if is(2) { Vec3::Z * 3.0 } else { Vec3::new(1.0, 0.0, 0.0) },
        question: if is(3) { Question::Ground } else { Question::Way },
        climbs: is(5),
        drags: is(5),
        slips: is(4),
        sees_steps: true,
        bumper: is(3).then_some(1),
    }
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn the_game_treats_what_is_touched_in_the_same_way() {
    const CASES: usize = 20_000;
    let mut game = game();
    let samples = samples(&game, 29, Kind::Solid);
    let replaced: [(usize, *const c_void); 9] = [
        (0x1_41d9_ce30, game_is_step as *const c_void),
        (0x1_41d9_c690, other_controller as *const c_void),
        (0x1_41d9_c080, bump as *const c_void),
        (0x1_41dc_8070, notify as *const c_void),
        (0x1_41d9_a850, nothing as *const c_void),
        (0x1_41d7_f280, nothing as *const c_void),
        (0x1_41d9_cd50, nothing as *const c_void),
        (0x1_41d9_93a0, nothing as *const c_void),
        (0x1_41d9_bc60, nothing as *const c_void),
    ];
    let action = |game: &Game| {
        // SAFETY: `bhkCharacterController::fMoveLimitMass`, which the game sets from its settings.
        unsafe { *game.global::<f32>(0x1_4385_32a8) = Temper::default().heaviest };
        let mut random = Random::new(13);
        let mut both = world(game, &samples, &mut random);
        let (mut largest, mut others, mut supports) = (0.0_f32, 0, [0; 2]);
        for _ in 0..CASES {
            let case = any_case(&mut random);
            let count = random.below(6);
            let (touches, surfaces): (Vec<_>, Vec<_>) = (0..count).map(|_| any_touch(&both, 48, &mut random)).unzip();
            let wish = Wish {
                velocity: any_vector(&mut random) * 4.0,
                up: Vec3::Z,
                top_speed: 10.0,
                seconds: 0.1,
                least_seconds: 0.0,
            };
            let theirs = original(&mut both, &case, &touches, &wish, &surfaces);
            let ours = ours(&both, &case, &touches, &wish, &surfaces);
            supports[usize::from(theirs.supports > 0)] += 1;
            match difference(&ours, &theirs) {
                Some(apart) if apart < 1e-3 => largest = largest.max(apart),
                _ => {
                    others += 1;
                    if others < 4 {
                        let layers: Vec<_> = touches
                            .iter()
                            .map(|touch| {
                                (both.ours.world().filter(touch.body).unwrap().layer, touch.normal, touch.own_part)
                            })
                            .collect();
                        println!("{case:?} {layers:?} {surfaces:?}\n ours {ours:?}\n theirs {theirs:?}");
                    }
                }
            }
        }
        println!("{others} of {CASES} differ, others by {largest}; standing {supports:?}");
        assert_eq!(others, 0);
    };
    with_all_replaced(&mut game, &replaced, action);
}

/// The material of the made-up bumper, which is the piece with the number 1.
const BUMPER: u32 = 7;

/// `bhkUtilFunctions::GetMaterialForShape`
extern "win64" fn material_of(_: usize, piece: u32) -> u32 {
    if piece == 1 { BUMPER } else { 0 }
}

/// `bhkWorld::IsCharacterRegisteredForNextUpdate`
extern "win64" fn is_registered(_: usize, _: usize) -> bool {
    true
}

/// What becomes of a contact: whether the solver gets it, whether it is a loose thing, and whether it is a step.
type Sorted = (bool, bool, bool);

/// `bhkCharRigidBodyController::filterContactPoint` for somebody who is made up here.
fn original_sorting(both: &mut Both, case: &Case, footfall: &Footfall) -> Sorted {
    const WORLD: usize = 0xf00;
    /// Where the listener for contacts begins in the controller.
    const LISTENER: usize = 0x450;
    const BODY_WORLD: usize = 0x20;
    const STEPS: usize = 0x80;
    const LOOSE: usize = 0x90;
    const SIZE: usize = 8;
    /// A list without room that Havok does not free.
    const EMPTY: (usize, u32, u32) = (0, 0, 1 << 31);

    let mut functions = [nothing as *const c_void as usize; 0x60];
    functions[0x200 / 8] = world_of as *const c_void as usize;
    let mut help_functions = [nothing as *const c_void as usize; 16];
    help_functions[0x18 / 8] = help as *const c_void as usize;
    let orientation = [help_functions.as_ptr()];
    let mut world = Memory::new();
    world.set(0x60, &raw mut *both.theirs.memory);
    let [mut own, mut other] = [&case.own, &case.other].map(|temper| {
        let mut controller = Memory::new();
        controller.set(0, functions.as_ptr());
        controller.set(WORLD, world.address());
        controller.set(at::FLAGS, flags_of(temper));
        controller.set(at::STEEPEST, temper.steepest);
        controller
    });
    other.set(at::ORIENTATION, orientation.as_ptr());
    own.set(at::ORIENTATION, orientation.as_ptr());
    OTHER.set(other.address());
    let mut body = Memory::new();
    body.set(BODY_WORLD, &raw mut *both.theirs.memory);
    body.set(STEPS, EMPTY);
    body.set(LOOSE, EMPTY);
    let mut contact = original_walker::Footfall {
        point: footfall.point.extend(0.0),
        normal: footfall.normal.extend(footfall.distance),
        body: number(footfall.body.unwrap()),
        carries: footfall.carries,
        own_piece: footfall.own_piece.piece,
        piece: 0,
        kind: 0,
    };
    TOLD.take();
    // SAFETY: its signature. It is called with the part of the controller that hears of contacts.
    let is_kept = unsafe {
        type Filter = unsafe extern "win64" fn(usize, *mut Memory, *mut original_walker::Footfall) -> u32;
        let filter: Filter = both.theirs.game.function(0x1_41dc_9c30);
        filter((&raw mut *own).cast::<u8>().add(LISTENER).expose_provenance(), &raw mut *body, &raw mut contact)
    };
    let has = |list: usize| body.get::<u32>(list + SIZE) > 0;
    let is_step = has(STEPS);
    assert_eq!(TOLD.take().helps > 0, is_step);
    (is_kept as u8 != 0, has(LOOSE), is_step)
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn the_game_sorts_contacts_in_the_same_way() {
    const CASES: usize = 20_000;
    let mut game = game();
    let samples = samples(&game, 29, Kind::Solid);
    let replaced: [(usize, *const c_void); 5] = [
        (0x1_41d9_ce30, game_is_step as *const c_void),
        (0x1_41d9_c690, other_controller as *const c_void),
        (0x1_41d7_2440, is_registered as *const c_void),
        (0x1_4082_c130, nothing as *const c_void),
        (0x1_41d8_c310, material_of as *const c_void),
    ];
    let action = |game: &Game| {
        // SAFETY: `bhkCharacterController::uiBumperMaterialIDS`, a number.
        unsafe { *game.global::<u32>(0x1_4654_3de8) = BUMPER };
        let mut random = Random::new(17);
        let mut both = world(game, &samples, &mut random);
        let mut kinds = [0; 4];
        for _ in 0..CASES {
            let case = any_case(&mut random);
            let (touch, _) = any_touch(&both, 48, &mut random);
            let footfall = Footfall {
                body: Some(touch.body),
                point: touch.point,
                normal: touch.normal,
                distance: touch.distance,
                carries: 1.0,
                own_piece: PieceKey { part: None, piece: random.below(2) },
                piece: touch.piece,
                is_wall: false,
            };
            let mut people = People(case.other);
            let mut steps = Steps::new(case.own, &mut people);
            steps.bumper = Some(PieceKey { part: None, piece: 1 });
            let is_kept = steps.keep(&both.ours, &footfall) == Kept::Yes;
            let is_step = steps.encounters.iter().any(|encounter| matches!(encounter, Encounter::Ground(_)));
            let ours = (is_kept, steps.loose().len() == 1, is_step);
            let theirs = original_sorting(&mut both, &case, &footfall);
            assert_eq!(ours, theirs, "{case:?} {footfall:?}");
            kinds[if theirs.0 {
                0
            } else if theirs.1 {
                1
            } else if theirs.2 {
                2
            } else {
                3
            }] += 1;
        }
        println!("kept, loose, steps and passed by: {kinds:?}");
        assert!(kinds.iter().all(|&count| count > CASES / 50));
    };
    with_all_replaced(&mut game, &replaced, action);
}

/// Runs something while the game calls other functions in place of some of its own.
fn with_all_replaced(game: &mut Game, replaced: &[(usize, *const c_void)], action: impl FnOnce(&Game)) {
    /// The starts of the game's functions, which a jump takes the place of.
    const START: usize = 16;
    let starts: Vec<[u8; START]> = replaced
        .iter()
        // SAFETY: each is the address of a function.
        .map(|(address, _)| unsafe { game.global::<[u8; START]>(*address).read() })
        .collect();
    for &(address, function) in replaced {
        // SAFETY: each function has the signature of the one that it stands for, as far as that counts.
        unsafe { game.replace(address, function) };
    }
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| action(game)));
    for ((address, _), start) in replaced.iter().zip(starts) {
        // SAFETY: the image is writable, and no other thread runs its code.
        unsafe { game.global::<[u8; START]>(*address).write(start) };
    }
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}
