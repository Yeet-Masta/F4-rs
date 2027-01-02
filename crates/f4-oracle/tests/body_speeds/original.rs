//! An actor of the game, and everybody whom its functions ask about it.

use std::{cell::RefCell, ffi::c_void};

use f4_ai::{
    life::{Flight, Gun, KnockedDown, LifeState, Movement, Posture, Stance, Weapon},
    movement::{
        body::{
            Nature,
            angles::Tilt,
            course::{Steered, Takeover},
            fall::Support,
        },
        speed::Seat,
    },
};
use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_navigation::walk::Motion;
use f4_oracle::game::Game;
use glam::Vec3;

/// What both sides see of somebody and the world.
#[derive(Clone, Debug)]
pub struct World {
    pub is_player: bool,
    pub life: LifeState,
    pub posture: Posture,
    pub seat: Seat,
    /// What the game says about furniture: 0 is none, 3 and 4 that they sit.
    pub sits: u32,
    /// What the game's list of races is asked for, by address.
    pub race: usize,
    /// The movement type that an animation asks for, by address.
    pub asked: usize,
    pub is_held: bool,
    pub is_on_moving_thing: bool,
    pub crippled_legs: u8,
    pub wears_power_armor: bool,
    pub is_overloaded: bool,
    /// What perks say to running with too much.
    pub runs_overloaded: bool,
    pub heavy_weight: Option<f32>,
    pub has_controls: bool,
    pub weapon_weight: f32,
    pub weapon_effect: f32,
    pub scale: f32,
    /// Actor values, by where the game's list has them.
    pub values: [(usize, f32); 7],
    pub is_in_combat: bool,
    /// What animations say, by the game's number of the variable.
    pub graph: [Option<bool>; 0x23],
    pub animation_speed: f32,
    pub support: Support,
    /// Whether somebody has a body in the world of physics, with this tilt and radius.
    pub tilt: Option<Tilt>,
    pub radius: f32,
    pub is_quadruped: bool,
    pub angles: Vec3,
    pub feet: Vec3,
    pub lowest: Vec3,
    pub highest: Vec3,
    pub look: Option<Vec3>,
    /// Whether the game follows the animation.
    pub is_graph_driven: bool,
    pub is_animation_driven: bool,
    /// Whether whoever steers somebody says that the game moves them. Nothing without anybody who steers.
    pub game_moves: Option<bool>,
    pub is_ridden: bool,
    pub surface: f32,
    /// What perks add to numbers about which nothing else here says anything.
    pub perk_factor: f32,
    /// Whether somebody has animations, and whether these move them so far.
    pub has_animations: bool,
    pub follows_animation: bool,
    /// Whether whoever steers them can correct animations.
    pub can_correct: bool,
    /// How far something throws them.
    pub thrown: Option<Vec3>,
    /// How they are steered.
    pub steered: Steered,
    /// How much others change speeds and ways.
    pub other_factor: f32,
    /// What the game did.
    pub did: Vec<Did>,
}

/// Something that the game asked others to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Did {
    /// Steer, for so many seconds, somebody who is that fast.
    Steer(f32, f32),
    /// Change a speed on the way to furniture.
    FitToFurniture(f32),
    /// Let animations be so fast.
    Animate(f32),
    /// Change how far somebody is moved and turned.
    Influence(Vec3, Vec3),
    /// Move the body.
    Go(Vec3, Vec3),
    /// Tell animations who moves it.
    Takeover(Takeover),
    /// Work the highest speeds out again.
    Speeds,
}

thread_local! {
    static WORLD: RefCell<Option<World>> = const { RefCell::new(None) };
}

pub fn set_world(world: World) {
    WORLD.set(Some(world));
}

pub fn world<R>(action: impl FnOnce(&mut World) -> R) -> R {
    WORLD.with_borrow_mut(|world| action(world.as_mut().expect("there is a world")))
}

pub const ACTION_POINTS: usize = 0x8;
pub const ANIMATION_SPEED: usize = 0x30;
pub const ENDURANCE: usize = 0xc0;
pub const BATTERY: usize = 0x190;
pub const TURNING: usize = 0x210;
pub const SPEED: usize = 0x238;
pub const OTHER: usize = 0x400;

pub fn pick<T: Copy>(random: &mut Random, from: &[T]) -> T {
    from[random.below(from.len() as u32) as usize]
}

pub fn chance(random: &mut Random, one_in: u32) -> bool {
    random.below(one_in) == 0
}

/// A number that is often one of those at which something changes.
pub fn amount(random: &mut Random, most: f32) -> f32 {
    match random.below(8) {
        0 => 0.0,
        1 => most,
        2 => -random.between(0.0, most),
        _ => random.between(0.0, most),
    }
}

pub fn vector(random: &mut Random, most: f32) -> Vec3 {
    Vec3::from([(); 3].map(|()| amount(random, most)))
}

impl World {
    /// Somebody made up.
    pub fn new(random: &mut Random) -> Self {
        let mut movement = Movement::from_bits_truncate(random.number() as u16);
        // Half of them do just one thing, so that each counts.
        if chance(random, 2) {
            let one = [Movement::WALKS, Movement::RUNS, Movement::JOGS, Movement::WALKS_FAST, Movement::SWIMS];
            movement = pick(random, &one);
        }
        let flight = if chance(random, 2) { 0 } else { random.below(7) as u8 };
        let knocked = if chance(random, 2) { 0 } else { random.below(9) as u8 };
        let posture = Posture {
            movement,
            flight: Flight::from_number(flight),
            knocked: KnockedDown::from_number(knocked),
            weapon: Weapon::from_number(random.below(6) as u8),
            gun: Gun::from_number(random.below(9) as u8),
            stance: Stance::from_number(random.below(6) as u8),
            is_forced_to_run: chance(random, 4),
            ..Posture::default()
        };
        let life = if chance(random, 2) { LifeState::Alive } else { pick(random, &LifeState::ALL) };
        let seat = pick(random, &[Seat::None, Seat::None, Seat::None, Seat::Furniture, Seat::Mount, Seat::FlyingMount]);
        let values = [ACTION_POINTS, ANIMATION_SPEED, ENDURANCE, BATTERY, TURNING, SPEED, OTHER];
        let mut rarely = |one_in| chance(random, one_in);
        let [is_player, is_held, is_on_moving_thing, wears_power_armor, is_overloaded, runs_overloaded] =
            [3, 8, 4, 4, 4, 2].map(&mut rarely);
        let [has_controls, is_in_combat, is_quadruped, is_graph_driven, is_animation_driven, is_ridden] =
            [5, 3, 3, 3, 3, 4].map(&mut rarely);
        Self {
            is_player,
            life,
            posture,
            seat,
            sits: if seat == Seat::None { 0 } else { 1 + random.below(7) },
            race: 0,
            asked: 0,
            is_held,
            is_on_moving_thing,
            crippled_legs: pick(random, &[0, 0, 0, 1, 2]),
            wears_power_armor,
            is_overloaded,
            runs_overloaded,
            heavy_weight: chance(random, 3).then(|| amount(random, 150.0)),
            has_controls: !has_controls,
            weapon_weight: amount(random, 200.0),
            weapon_effect: amount(random, 200.0),
            scale: random.between(0.1, 3.0),
            values: values.map(|place| (place, amount(random, 200.0))),
            is_in_combat,
            graph: std::array::from_fn(|_| pick(random, &[None, Some(false), Some(true)])),
            animation_speed: amount(random, 500.0),
            support: pick(random, &SUPPORTS),
            tilt: (!chance(random, 4)).then(|| Tilt { pitch: amount(random, 1.0), roll: amount(random, 1.0) }),
            radius: amount(random, 2.0),
            is_quadruped,
            angles: vector(random, 7.0),
            feet: vector(random, 5000.0),
            lowest: vector(random, 100.0),
            highest: vector(random, 200.0),
            look: (!chance(random, 4)).then(|| vector(random, 5000.0)),
            is_graph_driven,
            is_animation_driven,
            game_moves: pick(random, &[None, Some(false), Some(true)]),
            is_ridden,
            surface: if chance(random, 4) { -f32::MAX } else { amount(random, 5000.0) },
            perk_factor: pick(random, &[0.0, 0.5, 1.0, 1.0, 2.0]),
            has_animations: !chance(random, 4),
            follows_animation: chance(random, 2),
            can_correct: chance(random, 2),
            thrown: chance(random, 4).then(|| vector(random, 10.0)),
            steered: Steered {
                motion: Motion { direction: vector(random, 3.0), speed: amount(random, 20.0) },
                turn: if chance(random, 8) { Vec3::MAX } else { vector(random, 3.0) },
                correction: vector(random, 50.0),
                turn_correction: vector(random, 1.0),
            },
            other_factor: pick(random, &[0.0, 0.5, 1.0, 1.5]),
            did: Vec::new(),
        }
    }

    pub fn value(&self, place: usize) -> f32 {
        self.values.iter().find(|(other, _)| *other == place).map_or(0.0, |(_, value)| *value)
    }

    fn says(&self, variable: usize) -> Option<bool> {
        self.graph[variable]
    }
}

pub const SUPPORTS: [Support; 7] = [
    Support::Ground,
    Support::Jump,
    Support::Air,
    Support::Climbing,
    Support::Flight,
    Support::Water,
    Support::Floating,
];

// Stand-ins for functions of the game, in the order of `replaced`.

/// The list of actor values. Each is only its place in the list.
extern "win64" fn actor_values() -> *const usize {
    static VALUES: std::sync::LazyLock<Vec<usize>> =
        std::sync::LazyLock::new(|| (0..0x100).map(|place| place * size_of::<usize>()).collect());
    VALUES.as_ptr()
}

extern "win64" fn ask_perks(place: u32, _: usize, number: &mut f32) -> bool {
    const WEAPON_EFFECT: u32 = 0x61;
    const RUNS_OVERLOADED: u32 = 0x83;
    world(|world| match place {
        WEAPON_EFFECT => *number = world.weapon_effect,
        RUNS_OVERLOADED => *number = f32::from(u8::from(world.runs_overloaded)),
        _ => *number *= world.perk_factor,
    });
    true
}

extern "win64" fn weapon_weight(_: usize) -> f32 {
    world(|world| world.weapon_weight)
}

extern "win64" fn scale(_: usize) -> f32 {
    world(|world| world.scale)
}

extern "win64" fn crippled_legs(_: usize) -> u8 {
    world(|world| world.crippled_legs)
}

extern "win64" fn is_overloaded(_: usize) -> bool {
    world(|world| world.is_overloaded)
}

extern "win64" fn wears_power_armor(_: usize) -> bool {
    world(|world| world.wears_power_armor)
}

/// Whether there is a part of extra data. Only that for power armor is asked for.
extern "win64" fn has_extra(_: usize, _: u8) -> bool {
    world(|world| world.wears_power_armor)
}

extern "win64" fn has_controls(_: usize, _: u32) -> bool {
    world(|world| world.has_controls)
}

extern "win64" fn is_on_mount(_: usize) -> bool {
    world(|world| matches!(world.seat, Seat::Mount | Seat::FlyingMount))
}

extern "win64" fn is_on_flying_mount(_: usize) -> bool {
    world(|world| world.seat == Seat::FlyingMount)
}

extern "win64" fn is_on_moving_thing(_: usize, _: bool) -> bool {
    world(|world| world.is_on_moving_thing)
}

extern "win64" fn nothing() -> usize {
    0
}

extern "win64" fn type_of_name(_: usize) -> usize {
    world(|world| world.asked)
}

/// Visits the animations that play. `visitor` has a place for a name, which stays empty, and whether there is one.
extern "win64" fn visit_animations(_: usize, visitor: *mut bool) {
    const IS_FOUND: usize = 8;
    // SAFETY: the game gives its visitor.
    unsafe { *visitor.byte_add(IS_FOUND) = world(|world| world.asked != 0) };
}

extern "win64" fn controller(_: usize) -> usize {
    world(|world| world.tilt.map_or(0, |_| made_controller()))
}

extern "win64" fn support(_: usize) -> u32 {
    world(|world| world.support as u32)
}

extern "win64" fn radius(_: usize) -> f32 {
    world(|world| world.radius)
}

extern "win64" fn surface(_: usize) -> f32 {
    world(|world| world.surface)
}

extern "win64" fn is_graph_driven(_: usize) -> bool {
    world(|world| world.is_graph_driven)
}

extern "win64" fn is_animation_driven(_: usize) -> bool {
    world(|world| world.is_animation_driven)
}

extern "win64" fn is_ridden(_: usize) -> bool {
    world(|world| world.is_ridden)
}

/// The functions that are always replaced.
fn replaced() -> Vec<(usize, *const c_void)> {
    vec![
        (0x1_4006_b1f0, actor_values as *const c_void),
        (0x1_4056_0d00, ask_perks as *const c_void),
        (0x1_40ca_6740, weapon_weight as *const c_void),
        (0x1_403f_8540, scale as *const c_void),
        (0x1_40df_76c0, crippled_legs as *const c_void),
        (0x1_40d8_7240, is_overloaded as *const c_void),
        (0x1_409c_c980, wears_power_armor as *const c_void),
        (0x1_4008_0710, has_extra as *const c_void),
        (0x1_41b2_0d70, has_controls as *const c_void),
        (0x1_4002_4370, is_on_mount as *const c_void),
        (0x1_40db_4f80, is_on_flying_mount as *const c_void),
        (0x1_40d7_2ae0, is_on_moving_thing as *const c_void),
        // Speeds at which animations look best belong to another slice.
        (0x1_40da_ff70, nothing as *const c_void),
        (0x1_40f9_29f0, nothing as *const c_void),
        (0x1_4056_cf30, type_of_name as *const c_void),
        (0x1_40dd_fbd0, visit_animations as *const c_void),
        (0x1_40e7_2d50, controller as *const c_void),
        (0x1_416a_60d0, support as *const c_void),
        (0x1_41d9_9010, radius as *const c_void),
        (0x1_4041_0b80, surface as *const c_void),
        (0x1_40d7_d7d0, is_graph_driven as *const c_void),
        (0x1_40d8_9e60, is_animation_driven as *const c_void),
        (0x1_404d_e3d0, is_ridden as *const c_void),
        // What somebody fights, in a part of the actor that is not here.
        (0x1_40d7_2c90, nothing as *const c_void),
    ]
}

// Virtual functions.

extern "win64" fn value(_: usize, place: usize) -> f32 {
    world(|world| world.value(place))
}

extern "win64" fn sits(_: usize) -> u32 {
    world(|world| world.sits)
}

extern "win64" fn is_in_combat(_: usize) -> bool {
    world(|world| world.is_in_combat)
}

extern "win64" fn shown_race(_: usize) -> usize {
    world(|world| world.race)
}

extern "win64" fn lowest(_: usize, to: &mut Vec3) -> *const Vec3 {
    *to = world(|world| world.lowest);
    to
}

extern "win64" fn highest(_: usize, to: &mut Vec3) -> *const Vec3 {
    *to = world(|world| world.highest);
    to
}

extern "win64" fn look(_: usize, to: &mut Vec3) -> *const Vec3 {
    *to = world(|world| world.look).expect("the game looks at the model first");
    to
}

/// The model. The game reads where it is, and moves it.
pub fn made_model() -> usize {
    thread_local!(static MODEL: usize = zeros(0x200));
    MODEL.with(|model| *model)
}

extern "win64" fn model(_: usize, _: bool) -> usize {
    const PLACE: usize = 0xa0;
    const USERS: usize = 0x8;
    let model = made_model();
    // SAFETY: the memory is large enough. So many use it that it is never freed.
    unsafe { ((model + USERS) as *mut u32).write(0x1000) };
    world(|world| {
        // SAFETY: the memory is large enough.
        unsafe { ((model + PLACE) as *mut Vec3).write_unaligned(world.feet) };
        world.look.map_or(0, |_| model)
    })
}

extern "win64" fn graph_variable(_: usize, variable: u32, to: &mut bool) -> bool {
    match world(|world| world.says(variable as usize)) {
        Some(value) => {
            *to = value;
            true
        }
        None => false,
    }
}

/// Gives the animations. They are only a count of who uses them, which never gets to 0.
extern "win64" fn animations(_: usize, to: &mut usize) -> bool {
    thread_local!(static ANIMATIONS: usize = zeros(0x200));
    let animations = ANIMATIONS.with(|animations| *animations);
    // SAFETY: the memory is large enough.
    unsafe { ((animations + 0x8) as *mut u32).write(0x1000) };
    *to = animations;
    let has_animations = world(|world| world.has_animations);
    if !has_animations {
        *to = 0;
    }
    has_animations
}

extern "win64" fn animation_speed(_: usize, _: usize, to: &mut f32) -> bool {
    *to = world(|world| world.animation_speed);
    true
}

/// Gives the parts of who steers somebody: for everything that the game asks for, the same object.
extern "win64" fn part(steering: usize, name: usize) -> usize {
    const CORRECTION: usize = 0x1_4659_47a0;
    let is_there = world(|world| world.game_moves.is_some() && (name != CORRECTION || world.can_correct));
    if is_there { steering } else { 0 }
}

extern "win64" fn game_moves() -> bool {
    world(|world| world.game_moves) == Some(true)
}

/// Memory with zeros that is never freed.
pub fn zeros(size: usize) -> usize {
    vec![0_u128; size.div_ceil(16)].leak().as_mut_ptr().expose_provenance()
}

pub fn made_controller() -> usize {
    thread_local!(static CONTROLLER: usize = zeros(0x500));
    CONTROLLER.with(|controller| *controller)
}

/// A copy of a table of virtual functions with some others in it. Without an original, all others are missing.
fn table(original: Option<usize>, functions: &[(usize, *const c_void)]) -> usize {
    const COUNT: usize = 0x150;
    let mut table = match original {
        // SAFETY: the tables here have at least as many functions, or others follow.
        Some(original) => unsafe { *(original as *const [usize; COUNT]) },
        None => [0; COUNT],
    };
    for (place, function) in functions {
        table[place / 8] = *function as usize;
    }
    Box::leak(Box::new(table)).as_ptr().expose_provenance()
}

/// Places in an `Actor`, and in the parts of its `AIProcess`.
pub mod place {
    pub const VALUES: usize = 0x58;
    pub const GRAPH: usize = 0x48;
    pub const ANGLES: usize = 0xc0;
    pub const FEET: usize = 0xd0;
    pub const STATE: usize = 0x128;
    pub const LIFE: usize = 0x130;
    pub const STANCE: usize = 0x134;
    pub const FLAGS: usize = 0x2d0;
    pub const PROCESS: usize = 0x300;
    pub const STEERING: usize = 0x318;
    pub const RACE: usize = 0x418;
    /// In `AIProcess`.
    pub const LEVEL: usize = 0xdf;
}

/// The player, as references and as `PlayerCharacter`.
const PLAYER: [usize; 2] = [0x1_459d_6fd0, 0x1_45aa_4388];

/// How many bytes the game's functions lose at most when they are replaced.
const START: usize = 16;

/// The starts of functions that are replaced, and pointers that are. They are put back once a test is over, as others
/// need them to load forms.
struct Starts {
    functions: Vec<(usize, [u8; START])>,
    pointers: Vec<(usize, usize)>,
}

impl Drop for Starts {
    fn drop(&mut self) {
        // SAFETY: the image is writable, and whoever has an actor also has the game to themselves.
        unsafe {
            for (address, start) in &self.functions {
                (*address as *mut [u8; START]).write_unaligned(*start);
            }
            for (address, pointer) in &self.pointers {
                *(*address as *mut usize) = *pointer;
            }
        }
    }
}

/// An actor of the game. Everybody whom its functions ask is replaced for as long as it is there, so it has to go before
/// the game does.
pub struct Made {
    _starts: Starts,
    pub actor: usize,
    pub process: usize,
    pub middle_high: usize,
    pub high: usize,
    pub cached: usize,
    /// The player, whose own fields the game reads, and whoever it is that the test is about.
    pub player: usize,
}

/// Cuts off everybody whom the functions ask, and makes an actor.
pub fn prepare(game: &mut Game) -> Made {
    const AI_PROCESS: usize = 0x1_40e2_8120;
    const USERS: usize = 0x28;
    const CACHED_VALUES: usize = 0x1_40e9_1da0;
    /// What says whether a save is being loaded, the lists of who is near, and the camera of the player.
    const OTHERS: [usize; 3] = [0x1_45a7_3360, 0x1_458c_ee98, 0x1_458c_eb28];
    static NOTHING: [u64; 0x200] = [0; 0x200];

    let actor = game.create_form(Tag(*b"ACHR")).expect("an actor").address;
    // SAFETY: there is code.
    let start = |(address, _): &(usize, _)| (*address, unsafe { (*address as *const [u8; START]).read_unaligned() });
    let functions = replaced().iter().map(start).collect();
    // SAFETY: the game has pointers there.
    let pointer = |address: usize| (address, unsafe { *game.global::<usize>(address) });
    let pointers = OTHERS.into_iter().chain(PLAYER).map(pointer).collect();
    let starts = Starts { functions, pointers };
    for place in OTHERS {
        // SAFETY: the game has pointers there.
        unsafe { *game.global::<*const u64>(place) = NOTHING.as_ptr() };
    }
    for (address, function) in replaced() {
        // SAFETY: the stand-ins take the arguments of the originals that they look at.
        unsafe { game.replace(address, function) };
    }
    let made = Made {
        _starts: starts,
        actor,
        process: zeros(0xe8),
        middle_high: zeros(0x4c0),
        high: zeros(0x5a0),
        cached: zeros(0x60),
        player: zeros(0x1000),
    };
    // SAFETY: the objects have at least these sizes, the constructors these signatures, and the places are those of the
    // original's fields.
    unsafe {
        // So many use the actor that it is never freed.
        *((actor + USERS) as *mut u32) |= 0x200;
        let read = |address: usize| *(address as *const usize);
        let write = |address: usize, number: usize| *(address as *mut usize) = number;
        for (address, object) in [(AI_PROCESS, made.process), (CACHED_VALUES, made.cached)] {
            game.function::<unsafe extern "win64" fn(usize) -> usize>(address)(object);
        }
        write(made.process + 0x8, made.middle_high);
        write(made.process + 0x10, made.high);
        write(made.process + 0x58, made.cached);
        write(actor + place::PROCESS, made.process);
        let of_actor = [
            (0x3d8, look as *const c_void),
            (0x458, model as *const c_void),
            (0x460, model as *const c_void),
            (0x488, shown_race as *const c_void),
            (0x498, lowest as *const c_void),
            (0x4a0, highest as *const c_void),
            (0x7f0, is_in_combat as *const c_void),
        ];
        write(actor, table(Some(read(actor)), &of_actor));
        write(actor + place::STATE, table(Some(read(actor + place::STATE)), &[(0x120, sits as *const c_void)]));
        write(actor + place::VALUES, table(None, &[(0x8, value as *const c_void)]));
        let of_graph = [
            (0x20, animations as *const c_void),
            (0x88, graph_variable as *const c_void),
            (0x98, animation_speed as *const c_void),
        ];
        write(actor + place::GRAPH, table(None, &of_graph));
        let steering = zeros(0x100);
        write(steering, table(None, &[(0x18, part as *const c_void), (0x20, game_moves as *const c_void)]));
        write(actor + place::STEERING, steering);
    }
    made
}

impl Made {
    /// Lets the actor be as the world says, and both sides see that world. `attention` is the number of the original.
    pub fn set(&self, game: &Game, world: &World, attention: u8) {
        let Posture { movement, flight, knocked, weapon, gun, stance, is_forced_to_run, .. } = world.posture;
        let life = u32::from(movement.bits())
            | (flight as u32) << 14
            | u32::from(world.life.number()) << 17
            | (knocked as u32) << 21
            | u32::from(is_forced_to_run) << 29;
        let state = (weapon as u32) << 1 | (stance as u32) << 11 | (gun as u32) << 14;
        // SAFETY: the places are those of the original's fields, and the game does not run meanwhile.
        unsafe {
            let write = |address: usize, number: u32| *(address as *mut u32) = number;
            write(self.actor + place::LIFE, life);
            write(self.actor + place::STANCE, state);
            write(self.actor + place::FLAGS, u32::from(world.is_held) << 31);
            *((self.actor + place::RACE) as *mut usize) = world.race;
            *((self.process + place::LEVEL) as *mut u8) = attention;
            *((self.actor + place::ANGLES) as *mut Vec3) = world.angles;
            *((self.actor + place::FEET) as *mut Vec3) = world.feet;
            let tilt = world.tilt.unwrap_or_default();
            let controller = made_controller();
            write(controller + 0x334, tilt.pitch.to_bits());
            write(controller + 0x338, tilt.roll.to_bits());
            write(controller + 0x300, u32::from(world.is_quadruped));
            // What the player holds in front of them.
            write(self.player + 0xb48, u32::from(world.heavy_weight.is_some()));
            write(self.player + 0xb60, world.heavy_weight.unwrap_or(0.0).to_bits());
            *game.global::<usize>(PLAYER[0]) = if world.is_player { self.actor } else { self.player };
            *game.global::<usize>(PLAYER[1]) = self.player;
        }
        set_world(world.clone());
    }

    /// Calls a function that takes the actor, or a part of it at `offset`, and gives a number.
    pub fn ask(&self, game: &Game, address: usize, offset: usize) -> f32 {
        // SAFETY: the callers give functions with this signature.
        unsafe { game.function::<unsafe extern "win64" fn(usize) -> f32>(address)(self.actor + offset) }
    }

    /// The same for questions.
    pub fn is(&self, game: &Game, address: usize, offset: usize) -> bool {
        // SAFETY: as above.
        unsafe { game.function::<unsafe extern "win64" fn(usize) -> bool>(address)(self.actor + offset) }
    }
}

/// A race that is nothing but these traits.
pub fn race(nature: Nature) -> usize {
    thread_local!(static RACE: usize = zeros(0x800));
    let race = RACE.with(|race| *race);
    let bit = |is_set: bool, place: u32| u32::from(is_set) << place;
    let flags = bit(nature.flies, 7)
        | bit(nature.walks, 8)
        | bit(nature.is_fixed, 9)
        | bit(nature.stays_upright, 4)
        | bit(nature.avoids_roads, 31);
    let more = bit(nature.floats, 2) | bit(nature.moves_regardless, 10) | bit(nature.follows_animations, 17);
    // SAFETY: the memory is as large as a race, which has its flags there.
    unsafe {
        *((race + 0x1a0) as *mut u32) = flags;
        *((race + 0x1d8) as *mut u32) = more;
    }
    race
}

pub fn nature(random: &mut Random) -> Nature {
    let mut flag = || chance(random, 3);
    Nature {
        flies: flag(),
        walks: flag(),
        is_fixed: flag(),
        stays_upright: flag(),
        avoids_roads: flag(),
        floats: flag(),
        moves_regardless: flag(),
        follows_animations: flag(),
    }
}
