//! What graphs are told in each frame, for people who start, stop, turn, look around and grow.
//!
//! The game makes all its channels for an actor that is made up: what channels ask about them comes from [`Moving`], and what
//! they ask the graph comes from our graph.

use std::{cell::RefCell, collections::BTreeSet, f32::consts::PI, ffi::c_void};

use f4_animation::{
    graph::{Graph, Project},
    speeds::{Change, SpeedLimits, Speeds},
};
use f4_core::{name::Name, random::Random};
use f4_gameplay::graphs::channels::{ChannelSettings, Channels, Footing, Frame, Looking, Moment, Moving, Told};
use f4_oracle::{
    game::{Game, game},
    havok::Behaviors,
    numbers::same,
    shading::Memory,
};

use super::{
    Replaced,
    original::{Address, Scrap, Text, field, functions, with_reader},
    world::graph_files,
};

/// Variables that the game knows by number, as far as channels ask for them.
const BY_NUMBER: [(u32, &str); 5] = [
    (2, "bFreezeDirectionUpdate"),
    (3, "bFreezeRotationUpdate"),
    (4, "bFreezeSpeedUpdate"),
    (13, "iSyncForwardState"),
    (15, "pipboyUp"),
];

const MOMENTS: [(i32, Moment); 9] = [
    (0x5e, Moment::Start),
    (0x5f, Moment::Stop),
    (0x60, Moment::TurnRight),
    (0x61, Moment::TurnLeft),
    (0x62, Moment::TurnStop),
    (0x63, Moment::Forward),
    (0x64, Moment::Backward),
    (0x65, Moment::Left),
    (0x66, Moment::Right),
];

/// An `AnimationStateAdjustment`: the address of a name, a number, whether that has a fraction, and whether it is for a
/// variable.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
struct Adjustment {
    name: Address,
    number: u32,
    is_real: bool,
    is_variable: bool,
}

/// How fast legs go, in both.
struct Legs {
    ours: Speeds,
    /// An `AnimationSpeedInformation`.
    theirs: Box<Memory>,
}

impl Legs {
    fn read(game: &Game, data: &[u8], limits: &SpeedLimits) -> Self {
        let theirs = Memory::new();
        // SAFETY: the signatures of the constructor and of `LoadBinary`. The object is smaller than its place.
        unsafe {
            game.function::<unsafe extern "win64" fn(*const Memory)>(0x1_416e_bab0)(&raw const *theirs);
            with_reader(game, data, |reader| {
                let read: unsafe extern "win64" fn(*const Memory, Address) -> bool = game.function(0x1_416e_bb00);
                read(&raw const *theirs, reader);
            });
        }
        Self { ours: Speeds::read(data, limits).unwrap(), theirs }
    }

    /// The address of an `AnimationSpeedContour`, which has to be given back. The game counts who uses it, and the test
    /// keeps them all.
    fn contour(&self, game: &Game, machine: Name) -> Address {
        type Find = unsafe extern "win64" fn(*const Memory, *const Text, *mut Address) -> bool;
        let mut contour = 0;
        // SAFETY: the signature of `GetContourForStateMachine`.
        unsafe {
            let find: Find = game.function(0x1_416e_bd40);
            find(&raw const *self.theirs, &Text::new(game, &machine), &raw mut contour);
        }
        contour
    }
}

/// What the game's functions see, and what they say.
struct Scene {
    moving: Moving,
    /// What our graph has for the variables in [`BY_NUMBER`].
    by_number: [Option<i32>; BY_NUMBER.len()],
    /// The variables that channels begin with.
    speed: Option<f32>,
    direction: Option<f32>,
    turn: Option<f32>,
    /// A `bhkCharacterController`, or 0.
    controller: Address,
    /// An `AnimationSpeedContour`, or 0.
    contour: Address,
    moments: Vec<Moment>,
    changes: Vec<Adjustment>,
}

thread_local! {
    static SCENE: RefCell<Option<Scene>> = const { RefCell::new(None) };
}

fn scene<R>(action: impl FnOnce(&mut Scene) -> R) -> R {
    SCENE.with_borrow_mut(|scene| action(scene.as_mut().expect("there is a scene")))
}

fn moving<R>(question: impl FnOnce(&Moving) -> R) -> R {
    scene(|scene| question(&scene.moving))
}

extern "win64" fn speed(_: Address) -> f32 {
    moving(|moving| moving.speed)
}
extern "win64" fn direction(_: Address) -> f32 {
    moving(|moving| moving.direction)
}
extern "win64" fn pitch(_: Address) -> f32 {
    moving(|moving| moving.pitch)
}
extern "win64" fn roll(_: Address) -> f32 {
    moving(|moving| moving.roll)
}
extern "win64" fn pitch_turn(_: Address) -> f32 {
    moving(|moving| moving.pitch_turn)
}
extern "win64" fn scale(_: Address) -> f32 {
    moving(|moving| moving.scale)
}
extern "win64" fn time_factor(_: Address, _: Address) -> f32 {
    moving(|moving| moving.time_factor)
}
extern "win64" fn keeps_moving(_: Address) -> bool {
    moving(|moving| moving.keeps_moving)
}
extern "win64" fn stops_quietly(_: Address) -> bool {
    moving(|moving| moving.stops_quietly)
}
extern "win64" fn weapon_speed(_: Address, _: Address, hand: *const u32) -> f32 {
    // SAFETY: the game gives the number of a hand by its address or as it is, and there are only two hands.
    let hand = if hand.addr() < 2 { hand.addr() } else { unsafe { *hand as usize } };
    moving(|moving| moving.weapon_speeds[hand])
}
extern "win64" fn no_weapon(_: Address, weapon: *mut [Address; 2], _: Address) -> *mut [Address; 2] {
    // SAFETY: the game gives the place for a `BGSObjectInstance`.
    unsafe { *weapon = [0; 2] };
    weapon
}
extern "win64" fn controller(_: Address) -> Address {
    scene(|scene| scene.controller)
}
extern "win64" fn is_graph_driven(_: Address) -> bool {
    true
}
extern "win64" fn contour(_: Address, contour: *mut Address) -> bool {
    scene(|scene| {
        if scene.contour != 0 {
            // SAFETY: the game gives a place for a counted pointer, and the count is behind the table of functions.
            unsafe {
                *(scene.contour as *mut u32).byte_add(8) += 1;
                *contour = scene.contour;
            }
        }
        scene.contour != 0
    })
}
extern "win64" fn last_changes(_: Address, _: Address) {}
extern "win64" fn queue_changes(_: Address, changes: Address) {
    /// Where the list has its first page and its length. There are never so many that a second page is needed.
    const PAGE: usize = 0x8;
    const LENGTH: usize = 0x38;
    // SAFETY: the game gives a list of `AnimationStateAdjustment`.
    let numbers = unsafe {
        let page: Address = field(changes, PAGE);
        let length = field::<u32>(changes, LENGTH) as usize;
        (0..length).map(|index| field::<Adjustment>(page, index * size_of::<Adjustment>())).collect::<Vec<_>>()
    };
    scene(|scene| scene.changes.extend(numbers));
}
extern "win64" fn queue_moment(_: Address, action: *const i32) {
    // SAFETY: the game gives the number of an action.
    let number = unsafe { *action };
    let moment = MOMENTS.iter().find(|(other, _)| *other == number).expect("an action of a channel").1;
    scene(|scene| scene.moments.push(moment));
}

fn by_number(number: u32) -> Option<i32> {
    let place = BY_NUMBER.iter().position(|(other, _)| *other == number).expect("a variable that channels ask for");
    scene(|scene| scene.by_number[place])
}
extern "win64" fn graph_says(_: Address, number: u32, answer: *mut bool) -> bool {
    by_number(number).is_some_and(|value| {
        // SAFETY: the game gives a place for the answer.
        unsafe { *answer = value != 0 };
        true
    })
}
extern "win64" fn graph_number(_: Address, number: u32, answer: *mut i32) -> bool {
    by_number(number).is_some_and(|value| {
        // SAFETY: as above.
        unsafe { *answer = value };
        true
    })
}
/// The game asks for three variables by name when channels begin.
extern "win64" fn graph_real(_: Address, name: *const Address, answer: *mut f32) -> bool {
    const DIRECTION: Address = 0x1_458d_51f8;
    const SPEED: Address = 0x1_458d_51d0;
    let value = scene(|scene| match name.expose_provenance() {
        DIRECTION => scene.direction,
        SPEED => scene.speed,
        _ => scene.turn,
    });
    value.is_some_and(|value| {
        // SAFETY: as above.
        unsafe { *answer = value };
        true
    })
}
extern "win64" fn turn(_: Address, speed: *mut [f32; 3]) {
    // SAFETY: the game gives a place for a `NiPoint3`.
    unsafe { *speed = moving(|moving| [moving.pitch_turn, 0.0, moving.turn]) };
}

/// Functions of the game that ask others about an actor.
const REPLACED: [(Address, *const c_void); 17] = [
    (0x1_40db_8820, speed as *const c_void),
    (0x1_40db_8860, direction as *const c_void),
    (0x1_40db_8880, pitch as *const c_void),
    (0x1_40db_88a0, roll as *const c_void),
    (0x1_40db_88c0, pitch_turn as *const c_void),
    (0x1_403f_8540, scale as *const c_void),
    (0x1_40fe_3da0, time_factor as *const c_void),
    (0x1_40db_79c0, keeps_moving as *const c_void),
    (0x1_40db_7a10, stops_quietly as *const c_void),
    (0x1_4065_fa90, weapon_speed as *const c_void),
    (0x1_40df_fd00, no_weapon as *const c_void),
    (0x1_40d7_3a00, controller as *const c_void),
    (0x1_40d7_d7d0, is_graph_driven as *const c_void),
    (0x1_4080_2140, contour as *const c_void),
    (0x1_40e3_9350, last_changes as *const c_void),
    (0x1_40e3_9320, queue_changes as *const c_void),
    (0x1_40e3_9300, queue_moment as *const c_void),
];

/// An `Actor` as far as channels look at it themselves.
struct Actor {
    memory: Box<Memory>,
    controls: Box<Memory>,
    controller: Box<Memory>,
}

/// Where an `Actor` has what its graph is asked through.
const HOLDER: usize = 0x48;
const FLAGS: usize = 0x134;
const PROCESS: usize = 0x300;

impl Actor {
    fn new(game: &Game) -> Self {
        /// `PlayerControls::pInstance`.
        const CONTROLS: Address = 0x1_459d_a218;
        const MOVEMENT: usize = 0x128;
        let (mut memory, controls, controller) = (Memory::new(), Memory::new(), Memory::new());
        let holder = [
            (0x88, graph_says as *const c_void),
            (0x90, graph_number as *const c_void),
            (0x98, graph_real as *const c_void),
        ];
        memory.set(HOLDER, functions(&holder).as_ptr());
        memory.set(MOVEMENT, functions(&[(0x40, turn as *const c_void)]).as_ptr());
        memory.set(PROCESS, 1_usize);
        // SAFETY: nobody else has controls in this process.
        unsafe { *game.global(CONTROLS) = controls.address() };
        Self { memory, controls, controller }
    }

    fn take(&mut self, moving: &Moving) {
        const IS_SIGHTED: u32 = 6;
        const BLOCKS: u32 = 1 << 4;
        let gun = if moving.looking.is_aiming { IS_SIGHTED } else { 3 };
        self.memory.set(FLAGS, gun << 14 | if moving.wants_to_block { BLOCKS } else { 0 });
        self.controls.set(0x4c, moving.looking.input);
        self.controls.set(0x54, moving.looking.scaled_input);
        if let Some(footing) = moving.footing {
            self.controller.set(0x280, [0.0, 0.0, footing.level, 0.0]);
            self.controller.set(0x300, u32::from(footing.is_supported) << 8 | u32::from(footing.is_on_stairs) << 24);
        }
    }

    /// The channels that the game makes, by their addresses.
    fn channels(&self, game: &Game, is_player: bool) -> Vec<Address> {
        let create = if is_player { 0x1_40eb_f810 } else { 0x1_40db_b9d0 };
        let mut list = Scrap::<Address>::empty();
        // SAFETY: the signature of `CreateAnimationChannels`, which the game calls for the part with the graph.
        unsafe {
            let create: unsafe extern "win64" fn(Address, *mut Scrap<Address>) -> bool = game.function(create);
            assert!(create(self.memory.address() + HOLDER, &raw mut list));
        }
        list.items().to_vec()
    }
}

/// Calls a function of a channel by its place.
///
/// # Safety
///
/// There must be a channel at the address.
unsafe fn call(game: &Game, channel: Address, function: usize, tells: bool) {
    // SAFETY: the caller vouches for it, and both functions that are called have this signature.
    unsafe {
        let function: Address = field(field(channel, 0), function);
        game.function::<unsafe extern "win64" fn(Address, bool)>(function)(channel, tells);
    }
}

fn pick<T: Copy>(random: &mut Random, from: &[T]) -> T {
    from[random.below(from.len() as u32) as usize]
}

/// Changes some of what somebody does, so that other things stay as they are for a while.
pub fn change(random: &mut Random, moving: &mut Moving) {
    let any_speed = [0.0, 4.99, 5.0, 60.0, 130.0, 370.0];
    match random.below(12) {
        0 | 1 => moving.speed = pick(random, &any_speed) * pick(random, &[1.0, 1.0, 0.7]),
        2 | 3 => moving.direction = random.signed_unit() * pick(random, &[PI, 9.0]),
        4 => moving.direction = pick(random, &[0.0, PI / 2.0, PI, -PI / 2.0, 2.0 * PI, -PI, 1.6, 4.7]),
        5 => moving.turn = pick(random, &[0.0, 0.0, 0.01, 0.000_3, 1.0, -2.0]) * random.unit(),
        6 => (moving.pitch, moving.roll) = (random.signed_unit() * 2.0, random.signed_unit()),
        7 => moving.pitch_turn = pick(random, &[0.0, 1.0, -3.0]) * random.unit(),
        8 => {
            let mut stick = || pick(random, &[0.0, 0.003, 0.3, -0.5, 1.0, -1.0]);
            moving.looking = Looking {
                input: [stick(), stick()],
                scaled_input: [stick(), stick()],
                is_aiming: random.below(3) == 0,
            };
        }
        9 => {
            moving.footing = (random.below(4) > 0).then(|| Footing {
                is_supported: random.below(2) == 0,
                is_on_stairs: random.below(2) == 0,
                level: random.unit(),
            });
            moving.wants_to_block = random.below(2) == 0;
            moving.weapon_speeds = [random.unit() * 2.0, random.unit() * 2.0];
        }
        10 => moving.time_factor = pick(random, &[1.0, 1.0, 0.1, 0.0]),
        _ => {
            moving.keeps_moving = random.below(6) == 0;
            moving.stops_quietly = random.below(3) == 0;
        }
    }
}

pub fn somebody(random: &mut Random) -> Moving {
    let mut moving = Moving {
        speed: 0.0,
        direction: 0.0,
        pitch: 0.0,
        roll: 0.0,
        turn: 0.0,
        pitch_turn: 0.0,
        weapon_speeds: [1.0; 2],
        wants_to_block: false,
        time_factor: 1.0,
        footing: None,
        keeps_moving: false,
        stops_quietly: false,
        scale: pick(random, &[1.0, 0.5, 1.3, 0.0]),
        looking: Looking::default(),
    };
    (0..6).for_each(|_| change(random, &mut moving));
    moving
}

/// Settings for a run: those of the game for one in four, and others for the rest. What gets slower by getting faster makes
/// no sense, and the code for following, which has tests of its own, does not do that as the game does.
fn settings(game: &Game, seed: u32) -> ChannelSettings {
    if seed.is_multiple_of(4) {
        return game.settings(0);
    }
    let mut all = (seed * 1000..).map(|seed| game.settings::<ChannelSettings>(seed));
    let is_sound = |settings: &ChannelSettings| {
        let paces = [settings.fastest, settings.acceleration, settings.own_fastest, settings.own_acceleration];
        paces.into_iter().chain([settings.direction_fastest, settings.direction_acceleration]).all(|pace| pace > 0.0)
    };
    all.find(is_sound).unwrap()
}

/// Lets somebody live for some frames with both, and gives the variables and moments that there were.
fn compare(
    game: &Game,
    graph: &Graph,
    is_player: bool,
    seed: u32,
    legs: &Legs,
) -> (BTreeSet<String>, Vec<Moment>, usize) {
    const FRAMES: usize = 600;
    const CHANNEL_NAME: usize = 0x10;
    const CHANNEL_VALUE: usize = 0x18;
    const POLL: usize = 0x8;
    const RESET: usize = 0x10;
    /// How long the present frame is.
    const SECONDS: Address = 0x1_45b5_b6d0;

    let random = &mut Random::new(seed);
    let settings = settings(game, seed);
    let limits: SpeedLimits = game.settings(0);
    let mut graph = graph.clone();
    let mut actor = Actor::new(game);
    let mut now = somebody(random);
    let mut machines: Vec<Name> = legs.ours.machines().collect();
    machines.sort_by_key(|name| name.to_string());
    let (mut seen, mut all_moments, mut all_changes) = (BTreeSet::new(), Vec::new(), 0);

    let set_scene = |now: &Moving, graph: &Graph, actor: &Actor, contour: Address| {
        SCENE.set(Some(Scene {
            moving: *now,
            by_number: BY_NUMBER.map(|(_, name)| graph.integer(name)),
            speed: graph.real("Speed"),
            direction: graph.real("Direction"),
            turn: graph.real("TurnDelta"),
            controller: now.footing.map_or(0, |_| actor.controller.address()),
            contour,
            moments: Vec::new(),
            changes: Vec::new(),
        }));
    };
    actor.take(&now);
    set_scene(&now, &graph, &actor, 0);
    let mut ours = Channels::new(&now, std::slice::from_ref(&graph), is_player);
    // SAFETY: the game made these channels, each of which has a name.
    let name_of = |channel: Address| unsafe { field::<Text>(channel, CHANNEL_NAME).read(game) };
    let theirs: Vec<_> =
        actor.channels(game, is_player).into_iter().map(|channel| (name_of(channel), channel)).collect();
    // The game drops those that the graph has no variable for, and then resets the others.
    let theirs: Vec<_> = theirs.into_iter().filter(|(name, _)| graph.integer(name).is_some()).collect();
    let same_names = ours.variables().zip(&theirs).all(|(ours, (theirs, _))| ours.eq_ignore_ascii_case(theirs));
    assert!(same_names && ours.variables().count() == theirs.len(), "{theirs:?}");
    // SAFETY: as above.
    theirs.iter().for_each(|(_, channel)| unsafe { call(game, *channel, RESET, false) });

    for frame in 0..FRAMES {
        if random.below(8) == 0 {
            change(random, &mut now);
        }
        if random.below(200) == 0 {
            now.scale = pick(random, &[1.0, 0.8, 2.0]);
        }
        for (_, variable) in BY_NUMBER {
            if random.below(40) == 0 {
                graph.set_integer(variable, random.below(2).cast_signed());
            }
        }
        let seconds = pick(random, &[1.0 / 60.0, 1.0 / 60.0, 1.0 / 30.0, 0.1, 0.0]);
        // SAFETY: a number that only this test uses.
        unsafe { *game.global(SECONDS) = seconds };
        let machine = (random.below(3) > 0).then(|| pick(random, &machines));
        let contour = machine.map_or(0, |machine| legs.contour(game, machine));
        actor.take(&now);
        set_scene(&now, &graph, &actor, contour);
        if random.below(150) == 0 {
            ours.restart(&now, &graph);
            // SAFETY: as above.
            theirs.iter().for_each(|(_, channel)| unsafe { call(game, *channel, RESET, false) });
        }
        let expected: Vec<u32> = theirs
            .iter()
            .map(|&(ref name, channel)| {
                // SAFETY: as above. What says yes or no has one byte.
                unsafe {
                    call(game, channel, POLL, true);
                    if name.starts_with('b') {
                        field::<u8>(channel, CHANNEL_VALUE).into()
                    } else {
                        field(channel, CHANNEL_VALUE)
                    }
                }
            })
            .collect();
        let contour = machine.and_then(|machine| legs.ours.contour(machine));
        let given = Frame { seconds, contour, last_changes: &[], limits: &limits, settings: &settings };
        let Told { moments, changes } = ours.tell(&now, &mut graph, &given);
        let about = format!("seed {seed}, frame {frame}, {now:?}, {settings:?}");
        for ((name, _), expected) in theirs.iter().zip(expected) {
            let value = graph.integer(name).unwrap().cast_unsigned();
            let [one, other] = [value, expected].map(f32::from_bits);
            assert!(value == expected || same(one, other), "{name} is {one} and not {other}: {about}");
        }
        let (their_moments, their_changes) =
            scene(|scene| (std::mem::take(&mut scene.moments), std::mem::take(&mut scene.changes)));
        assert_eq!(moments, their_moments, "{about}");
        let numbers = changes.iter().map(|change| match *change {
            Change::Event(_) => (0, false, false),
            Change::State(_, state) => (state.cast_unsigned(), false, true),
            Change::Playback(_, rate) => (rate.to_bits(), true, true),
        });
        let their_numbers = their_changes.iter().map(|change| (change.number, change.is_real, change.is_variable));
        assert!(numbers.eq(their_numbers), "{changes:?} and not {their_changes:x?}: {about}");
        all_changes += changes.len();
        all_moments.extend(moments);
        seen.extend(theirs.iter().map(|(name, _)| name.to_ascii_lowercase()));
    }
    (seen, all_moments, all_changes)
}

/// Variables that no graph of the game has, though it sets them.
const RARE: [&str; 4] = ["Roll", "leftWeaponSpeedMult", "TimeDelta", "fCCNormDotUp"];

/// The graph of a project, in which variables that are wanted and that this graph lacks take the place of others.
pub fn with_variables(behaviors: Behaviors, project: &str, wanted: &[&str]) -> Graph {
    let read = |path: &str| behaviors.file(&format!(r"Meshes\{path}"));
    let graph = Graph::new(&Project::load(project, &mut |path| Ok(read(path))).unwrap(), 1);
    let missing: Vec<_> = wanted.iter().filter(|name| graph.integer(name).is_none()).collect();
    let is_free = |name: &&str| name.len() > 21 && !wanted.contains(name);
    let others: Vec<_> = graph.variables().map(|(name, _)| name).filter(is_free).take(missing.len()).collect();
    assert_eq!(others.len(), missing.len());
    let mut renamed = |path: &str| {
        let Some(mut data) = read(path) else { return Ok(None) };
        for (other, name) in others.iter().zip(&missing) {
            let old = [&[0], other.as_bytes(), &[0]].concat();
            while let Some(place) = data.windows(old.len()).position(|bytes| bytes == old) {
                let place = &mut data[place + 1..][..other.len()];
                place.fill(0);
                place[..name.len()].copy_from_slice(name.as_bytes());
            }
        }
        Ok(Some(data))
    };
    Graph::new(&Project::load(project, &mut renamed).unwrap(), 1)
}

#[test]
#[ignore = "needs the game"]
fn graphs_are_told_the_same_in_each_frame() {
    const PERSON: &str = r"Actors\Character\RaiderProject.hkx";
    const PLAYER: &str = r"Actors\Character\_1stPerson\Character_FirstPersonBase.hkx";
    let mut game = game();
    game.behaviors();
    // SAFETY: the signatures of the game's functions, as far as they read their arguments.
    let _replaced = unsafe { Replaced::new(&mut game, &REPLACED) };
    let behaviors = game.behaviors();
    let wanted: Vec<_> = RARE.into_iter().chain(BY_NUMBER.map(|(_, name)| name)).collect();
    let graphs = [PERSON, PLAYER].map(|project| with_variables(behaviors, project, &wanted));
    let files = graph_files(behaviors, "AnimationSpeedInfo");
    // The largest files are for people.
    let mut files: Vec<_> = files.values().map(|path| behaviors.file(path).unwrap()).collect();
    files.sort_by_key(|data| std::cmp::Reverse(data.len()));
    let limits = game.settings(0);
    let legs: Vec<_> = files.iter().step_by(40).take(10).map(|data| Legs::read(&game, data, &limits)).collect();
    let (mut seen, mut moments, mut changes) = (BTreeSet::new(), Vec::new(), 0);
    for seed in 0..40 {
        for (is_player, graph) in [(false, &graphs[0]), (true, &graphs[0]), (true, &graphs[1])] {
            let legs = &legs[seed as usize % legs.len()];
            let (names, more, more_changes) = compare(&game, graph, is_player, seed, legs);
            changes += more_changes;
            seen.extend(names);
            moments.extend(more);
        }
    }
    assert_eq!(seen.len(), 25, "{seen:?}");
    for (_, moment) in MOMENTS {
        assert!(moments.iter().filter(|other| **other == moment).count() > 30, "{moment:?}");
    }
    assert!(changes > 1000, "{changes}");
}
