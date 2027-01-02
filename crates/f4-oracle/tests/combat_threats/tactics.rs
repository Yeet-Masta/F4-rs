//! Covering fire, partners, and things to shoot at instead of the target.

use std::{
    f32::consts::TAU,
    ffi::c_void,
    sync::{Mutex, PoisonError},
};

use f4_ai::combat::questions::{
    alternatives::{Alternative, AlternativeSettings, Blast, Reach, Shooter},
    covering::{self, CoverFlags, CoveringFire, CoveringSettings, Maneuver, Request, Requester, Supporter, Suspected},
    partners::{Comrade, Mobility, Mover, Needs, PartnerSettings},
};
use f4_core::{formulas::explosions::Falloff, random::Random};
use f4_navigation::Moves;
use f4_oracle::game::{Game, game};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::{ActorKey, time::Clock};
use glam::Vec3;

use super::{
    saving::{Lists, Loading, NEWEST, NUMBERS, Saving, prepare},
    stage::{Actor, Object, replaced, set_time},
    world::{Numbers, World, actor_key, at, vector},
};

/// Where stand-ins find what they answer about somebody.
mod about {
    pub const AIM: usize = 0xd80;
    pub const USES_COVER: usize = 0xd84;
    pub const RELOADS_IN: usize = 0xd88;
    pub const ATTACKS_FROM_COVER: usize = 0xd8c;
    pub const KNOWS_PLACE: usize = 0xd90;
    pub const PLACE: usize = 0xd94;
    pub const STARTS_ATTACK: usize = 0xda0;
    pub const SHOOTS: usize = 0xda4;
    pub const STRIKES: usize = 0xda8;
    pub const FLEES: usize = 0xdac;
    pub const IS_ON_WAY: usize = 0xdb0;
    pub const IS_MOBILE: usize = 0xdb4;
    pub const MOVES: usize = 0xdb8;
    pub const MAY_GO: usize = 0xdbc;
    pub const IS_LAME: usize = 0xdc0;
    pub const MOVER: usize = 0xdc8;
    pub const SPACE: usize = 0xdd0;
    pub const DAMAGE: usize = 0xdd8;
    pub const TARGET_DAMAGE: usize = 0xddc;
    pub const CAN_AIM: usize = 0xde0;
    pub const GAP: usize = 0xde4;
    pub const HAS_BLASTS: usize = 0xde8;
    pub const KEYWORD: usize = 0xdf0;
    pub const IS_OWNED: usize = 0xdf8;
}

macro_rules! answers {
    ($($name:ident: $type:ty = $offset:ident;)*) => {$(
        unsafe extern "win64" fn $name(object: usize) -> $type {
            // SAFETY: the game gives back an object of the test.
            unsafe { at(object, about::$offset) }
        }
    )*};
}
answers! {
    aim: f32 = AIM;
    uses_cover: bool = USES_COVER;
    reloads_in: f32 = RELOADS_IN;
    starts_attack: bool = STARTS_ATTACK;
    shoots: bool = SHOOTS;
    strikes: bool = STRIKES;
    is_on_way: bool = IS_ON_WAY;
    is_mobile: bool = IS_MOBILE;
    moves: u8 = MOVES;
    is_lame: bool = IS_LAME;
    gap: f32 = GAP;
    is_owned: bool = IS_OWNED;
}

/// Where somebody has a part of them that the game asks instead.
const ACTING: usize = 0x128;
/// Where the controller of a fight has whose it is, in a test.
const OWNER: usize = 0xf0;

unsafe extern "win64" fn attacks_from_cover(acting: usize) -> bool {
    // SAFETY: a part of somebody of the test.
    unsafe { at(acting - ACTING, about::ATTACKS_FROM_COVER) }
}
unsafe extern "win64" fn flees(controller: usize) -> bool {
    // SAFETY: a controller of the test.
    unsafe { at(at(controller, OWNER), about::FLEES) }
}
unsafe extern "win64" fn may_go(controller: usize, _: usize, distance: f32) -> bool {
    assert_eq!(distance, 0.0);
    // SAFETY: as above.
    unsafe { at(at(controller, OWNER), about::MAY_GO) }
}
unsafe extern "win64" fn place_of_target(state: usize, place: *mut [f32; 3]) -> bool {
    // SAFETY: a state is somebody here, and the game gives room for the result.
    unsafe {
        let person: usize = at(state, 0);
        place.write(at(person, about::PLACE));
        at(person, about::KNOWS_PLACE)
    }
}
/// How far somebody has to turn to aim at a place: some angle that depends on both.
fn turn_to(aim: f32, place: Vec3) -> f32 {
    (aim + place.x * 0.01).fract().abs()
}
unsafe extern "win64" fn aim_turn(person: usize, place: *const [f32; 3]) -> f32 {
    // SAFETY: as above.
    unsafe { turn_to(at(person, about::AIM), place.read().into()) }
}
#[repr(C)]
struct GameSpot {
    place: [f32; 3],
    space: usize,
}
unsafe extern "win64" fn spot(thing: usize, spot: *mut GameSpot) -> *mut GameSpot {
    // SAFETY: as above.
    unsafe { spot.write(GameSpot { place: at(thing, 0xd0), space: at(thing, about::SPACE) }) };
    spot
}
/// What moves somebody, whose tree here only has their address.
unsafe extern "win64" fn mover(tree: usize, _: usize, mover: *mut usize) -> bool {
    // SAFETY: as above. The game gives back what holds on to it.
    unsafe {
        let found: usize = at(at(tree, 0), about::MOVER);
        if found != 0 {
            *((found + 8) as *mut u32) += 1;
            mover.write(found);
        }
        found != 0
    }
}

/// What the game did, in the order in which it did that.
#[derive(Clone, Debug, PartialEq)]
enum Done {
    /// Somebody said something to somebody.
    Said(usize, usize, u32),
    /// A board knows of covering fire now, or has forgotten it.
    Kept(usize),
    Forgotten,
    /// Somebody was asked to begin.
    Asked(usize),
}
static DONE: Mutex<Vec<Done>> = Mutex::new(Vec::new());
fn note(done: Done) {
    DONE.lock().unwrap_or_else(PoisonError::into_inner).push(done);
}
fn all_done() -> Vec<Done> {
    std::mem::take(&mut *DONE.lock().unwrap_or_else(PoisonError::into_inner))
}
/// What those who say something and who begin answer: bits from the lowest up, and the next number at random.
static ANSWERS: Mutex<(u32, f32)> = Mutex::new((0, 0.0));
fn answer(number: u32) -> bool {
    ANSWERS.lock().unwrap_or_else(PoisonError::into_inner).0 >> number & 1 != 0
}

extern "win64" fn say(_: usize, speaker: usize, listener: usize, _: u32, line: u32, _: bool, _: f32) -> bool {
    note(Done::Said(speaker, listener, line));
    answer(line % 8)
}
extern "win64" fn chance() -> f32 {
    ANSWERS.lock().unwrap_or_else(PoisonError::into_inner).1
}
unsafe extern "win64" fn keep(_board: usize, _: usize, fire: *const usize) {
    // SAFETY: the game gives a place with the address.
    note(Done::Kept(unsafe { fire.read() }));
}
extern "win64" fn forget(_board: usize, _: usize) {
    note(Done::Forgotten);
}
/// A board has its covering fire at the start here.
unsafe extern "win64" fn recall(board: usize, _: usize, fire: *mut usize) -> bool {
    // SAFETY: a board of the test, and room for the result.
    unsafe {
        let found: usize = at(board, 0);
        fire.write(found);
        found != 0
    }
}

/// The offers that a request gets here, each with a score and the controller of somebody.
static OFFERS: Mutex<Vec<(f32, usize)>> = Mutex::new(Vec::new());
unsafe extern "win64" fn collect_offers(_: usize, request: usize, _: usize) {
    let offers: Box<[(f32, usize)]> = OFFERS.lock().unwrap_or_else(PoisonError::into_inner).clone().into();
    // SAFETY: a request begins with the address of a list, its room and how many are there. The test frees the list.
    unsafe {
        let count = offers.len() as u32;
        (request as *mut usize).write(if count == 0 { 0 } else { Box::leak(offers).as_ptr().expose_provenance() });
        ((request + 0x10) as *mut u32).write(count);
    }
}
/// Where a request has the covering fire that it got.
const GOT: usize = 0x40;
unsafe extern "win64" fn begin(controller: usize, request: usize) -> bool {
    // SAFETY: a controller and the request of the test.
    unsafe {
        let person: usize = at(controller, OWNER);
        note(Done::Asked(person));
        if answer(at::<u32>(person, 0x14) % 8) {
            ((request + GOT) as *mut usize).write(*FIRE.lock().unwrap_or_else(PoisonError::into_inner));
        }
    }
    true
}
/// The covering fire that whoever begins gives here.
static FIRE: Mutex<usize> = Mutex::new(0);
extern "win64" fn nothing() {}

const FUNCTIONS: [(usize, *const c_void); 29] = [
    (0x1_40db_6ec0, aim as *const c_void),
    (0x1_4101_10f0, uses_cover as *const c_void),
    (0x1_4124_0640, reloads_in as *const c_void),
    (0x1_409b_2a20, attacks_from_cover as *const c_void),
    (0x1_4108_d640, place_of_target as *const c_void),
    (0x1_40da_b8b0, aim_turn as *const c_void),
    (0x1_40e0_0b50, starts_attack as *const c_void),
    (0x1_410b_2080, shoots as *const c_void),
    (0x1_410b_1e70, strikes as *const c_void),
    (0x1_4089_e260, flees as *const c_void),
    (0x1_40da_f800, is_on_way as *const c_void),
    (0x1_40d8_9ba0, is_mobile as *const c_void),
    (0x1_40d7_1b70, moves as *const c_void),
    (0x1_408a_1120, may_go as *const c_void),
    (0x1_40df_76c0, is_lame as *const c_void),
    (0x1_410c_00d0, mover as *const c_void),
    (0x1_4040_bcb0, spot as *const c_void),
    (0x1_4102_2e80, say as *const c_void),
    (0x1_41b1_2ec0, chance as *const c_void),
    (0x1_409b_82e0, keep as *const c_void),
    (0x1_409b_8160, forget as *const c_void),
    (0x1_409b_7820, recall as *const c_void),
    (0x1_409b_7bb0, collect_offers as *const c_void),
    (0x1_409b_7e30, begin as *const c_void),
    (0x1_409b_75d0, each_comrade as *const c_void),
    (0x1_410b_7100, gap as *const c_void),
    (0x1_4047_f770, is_owned as *const c_void),
    (0x1_41b1_0930, nothing as *const c_void),
    (0x1_41b1_0bf0, nothing as *const c_void),
];

/// Calls the game's function for each of a group, as `CombatGroup::ForEachActiveMember` does.
unsafe extern "win64" fn each_comrade(group: usize, functor: usize, ignored: usize) -> u32 {
    const VISIT: usize = 0x1_409b_6a50;
    // SAFETY: a group of the test has the addresses of its people, and the function belongs to the functor.
    unsafe {
        let visit = std::ptr::with_exposed_provenance::<c_void>(VISIT);
        let visit: unsafe extern "win64" fn(usize, usize) -> u32 = std::mem::transmute(visit);
        for person in at::<[usize; 2]>(group, 0x40) {
            assert_ne!(person, ignored);
            visit(functor, person);
        }
    }
    1
}

/// A random answer to each question about somebody.
fn vary(person: &mut Actor, random: &mut Random) {
    let object = &mut person.actor;
    for flag in [
        about::USES_COVER,
        about::ATTACKS_FROM_COVER,
        about::KNOWS_PLACE,
        about::STARTS_ATTACK,
        about::FLEES,
        about::IS_ON_WAY,
        about::IS_LAME,
    ] {
        object.set(flag, u32::from(random.below(3) == 0));
    }
    for flag in [about::SHOOTS, about::STRIKES, about::IS_MOBILE, about::MAY_GO] {
        object.set(flag, u32::from(random.below(5) > 0));
    }
    object.set(about::MOVES, 1 + random.below(2));
    object.set(about::AIM, random.between(0.0, TAU));
    object.set(about::RELOADS_IN, random.between(0.0, 2.5));
    object.set(about::PLACE, vector(random, 600.0).to_array());
    object.set(about::SPACE, usize::from(random.below(8) == 0) * 8);
}

fn is(person: &Actor, flag: usize) -> bool {
    person.actor.get::<u32>(flag) != 0
}

fn place(person: &Actor) -> Vec3 {
    Vec3::from_array(person.actor.get(0xd0))
}

/// All that somebody can do under covering fire.
const MANEUVERS: [Maneuver; 5] =
    [Maneuver::Any, Maneuver::Advance, Maneuver::Flank, Maneuver::FallBack, Maneuver::TakeCover];

/// Memory for the controllers of the fights of people, with a board, a state and a group.
struct Controllers {
    parts: Vec<Object>,
    boards: Vec<Object>,
}

impl Controllers {
    /// The third person is the target of the first one.
    fn new(game: &Game, world: &mut World, random: &mut Random) -> Self {
        /// Which kind of event a request for covering fire is, and the flag of those who refuse requests.
        const EVENT: usize = 0x1_45a5_c970;
        const REFUSES: usize = 0x1_45a5_c828;
        // SAFETY: numbers in the image, which its initializers have set.
        let [event, refuses] = unsafe { [EVENT, REFUSES].map(|place| *game.global::<u32>(place)) };
        assert!(refuses != 0);
        let (mut parts, mut boards) = (Vec::new(), Vec::new());
        let people = [1, 2, 3].map(|index| world.thing(index).address());
        for index in 1..=3 {
            let (mut controller, mut state, mut group) = (Object::new(0x200), Object::new(0x80), Object::new(0x60));
            let (mut board, mut tree, mut mover) = (Object::new(0x80), Object::new(0x10), Object::new(0x80));
            let owner = people[index as usize - 1];
            state.set(0, owner);
            // Whether nothing is between them and their target.
            state.set(0x27, random.below(2) as u8);
            group.set(0x30, 1 + random.below(5));
            group.set(0x40, [people[1], people[2]]);
            board.set(0x48, [0, refuses][random.below(4) as usize / 3]);
            tree.set(0, owner);
            let ranks: Box<[[u32; 4]]> = (0..random.below(3)).map(|_| [random.below(4), 0, 0, 0]).collect();
            mover.set(8, 100_u32);
            mover.set(0x40, ranks.as_ptr());
            mover.set(0x50, ranks.len() as u32);
            // It stays until the process ends, as so little does not matter.
            Box::leak(ranks);
            controller.set(OWNER, owner);
            controller.set(0x38, random.below(2) << event);
            controller.set(0x40, group.address());
            controller.set(0x48, state.address());
            controller.set(0x58, board.address());
            controller.set(0x60, tree.address());
            let person = world.thing_mut(index);
            person.actor.set(about::MOVER, if random.below(4) > 0 { mover.address() } else { 0 });
            person.actor.set(0x328, controller.address());
            parts.extend([controller, state, group, tree, mover]);
            boards.push(board);
        }
        Self { parts, boards }
    }

    /// One part of somebody's: their controller, state, group, tree or mover.
    fn part(&mut self, person: u32, part: usize) -> &mut Object {
        &mut self.parts[(person as usize - 1) * 5 + part]
    }
}

const CONTROLLER: usize = 0;
const STATE: usize = 1;
const GROUP: usize = 2;
const MOVER: usize = 4;

/// Where covering fire has its parts.
mod fire {
    pub const HOLDERS: usize = 8;
    pub const THREAT: usize = 0x10;
    pub const PEOPLE: usize = 0x1c;
    pub const WAIT: usize = 0x24;
    pub const MANEUVER: usize = 0x2c;
    pub const FLAGS: usize = 0x30;
}

/// Three people in a fight, of whom the third is the target of the first.
struct Scene {
    world: World,
    controllers: Controllers,
    settings: CoveringSettings,
    seconds: f32,
    clock: Clock,
}

impl Scene {
    fn new(game: &Game, random: &mut Random, round: u32) -> Self {
        /// Where the controller of a fight has the target itself, and not only its handle.
        const CACHED_TARGET: usize = 0x180;
        const AS_FAR: [f32; 3] = [200.0, 700.0, 2500.0];

        let mut world = World::new(game, random);
        for index in 1..=3 {
            vary(world.thing_mut(index), random);
            let size = AS_FAR[random.below(3) as usize];
            world.thing_mut(index).place(vector(random, size));
        }
        let mut controllers = Controllers::new(game, &mut world, random);
        controllers.part(1, CONTROLLER).set(CACHED_TARGET, world.thing(3).address());
        // Somebody at exactly the right angle has the highest score only if this setting is more than 0.
        let has_best = |settings: &CoveringSettings| settings.angle > 0.0 && settings.distance > 0.0;
        let first = if round.is_multiple_of(3) { round } else { 0 };
        let settings = (first..).map(|seed| game.settings(seed)).find(has_best).unwrap();
        let seconds = random.between(5.0, 20.0);
        let clock = set_time(game, seconds);
        Self { world, controllers, settings, seconds, clock }
    }

    fn address(&self, who: u32) -> usize {
        self.world.thing(who).address()
    }

    fn address_of(&self, who: Option<ActorKey>) -> usize {
        who.map_or(0, |who| self.address(super::world::index_of(who.into())))
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn covering_fire_is_asked_for_in_the_same_way() {
    type NewRequest = unsafe extern "win64" fn(usize, usize, *const [f32; 3], *const [f32; 3], u32) -> usize;
    type Score = unsafe extern "win64" fn(usize, usize, *const [f32; 3]) -> f32;

    let mut game = game();
    let mut random = Random::new(9);
    let (mut maneuvers, mut helped) = ([0; 5], 0);
    for round in 0..6000 {
        let random = &mut random;
        let mut scene = Scene::new(&game, random, round);
        let is_near = random.below(6) == 0;
        let threat = if is_near { place(scene.world.thing(1)) } else { vector(random, 700.0) };
        let destination = (random.below(5) > 0).then(|| vector(random, 900.0));
        let flags = CoverFlags::from_bits_retain(random.below(2) | u32::from(random.below(8) == 0) << 30);
        let request = Object::new(0x50);
        let person = scene.world.thing(1);
        let enemy_aim = scene.world.thing(3).actor.get::<f32>(about::AIM);
        let enemy_turn = |place: Vec3| turn_to(enemy_aim, place);
        let target_place = Vec3::from_array(person.actor.get(about::PLACE));
        let requester = Requester {
            actor: actor_key(1),
            place: place(person),
            aim: person.actor.get(about::AIM),
            uses_cover: is(person, about::USES_COVER),
            target: is(person, about::KNOWS_PLACE).then_some(Suspected { place: target_place, turn_to: &enemy_turn }),
        };
        let ours = scene.settings.request(&requester, threat, destination, flags);

        // Somebody's score, who can be the one who asks.
        let who = 1 + random.below(2);
        let supporter_target = if random.below(4) > 0 { threat + vector(random, 200.0) } else { vector(random, 500.0) };
        let is_reloading = random.below(4) == 0;
        let acts = if is_reloading { 4_u32 << 14 } else { random.below(4) << 14 };
        scene.world.thing_mut(who).actor.set(0x134, acts);
        let supporter_address = scene.world.thing(who).address();

        // SAFETY: the signatures are those of the originals, for objects that have what they look at.
        let theirs = unsafe {
            let new: NewRequest = game.function(0x1_409b_5550);
            let score: Score = game.function(0x1_409b_5830);
            replaced(&mut game, &FUNCTIONS, || {
                let destination = destination.unwrap_or_default().to_array();
                new(request.address(), scene.address(1), &threat.to_array(), &destination, flags.bits());
                score(request.address(), supporter_address, &supporter_target.to_array())
            })
        };
        let heading: f32 = request.get(0x38);
        assert!((ours.heading - heading).abs() < 1e-3, "{ours:?} {heading}");
        assert_eq!(ours.maneuver as u32, request.get::<u32>(0x48), "{ours:?} {requester:?} {destination:?}");
        assert_eq!(ours.place.to_array(), request.get::<[f32; 3]>(0x20));
        maneuvers[ours.maneuver as usize] += 1;
        let candidate = Supporter {
            actor: actor_key(who),
            place: place(scene.world.thing(who)),
            target: supporter_target,
            seconds_to_reload: if is_reloading { 0.0 } else { scene.world.get(who, about::RELOADS_IN) },
            attacks_from_cover: is(scene.world.thing(who), about::ATTACKS_FROM_COVER),
        };
        let score = scene.settings.score(&ours, &candidate);
        assert!((score - theirs).abs() <= theirs.abs() * 1e-3, "{ours:?} {candidate:?}: {score} {theirs}");
        helped += usize::from(theirs != 0.0);
    }
    assert!(maneuvers.iter().all(|&count| count > 100) && helped > 300, "{maneuvers:?} {helped}");
}

/// The same covering fire in both programs. The first person asks for it.
struct Fires {
    ours: CoveringFire,
    theirs: Object,
    /// Whether each of the first two people cannot speak now.
    is_mute: [bool; 2],
}

impl Fires {
    fn new(game: &mut Game, scene: &mut Scene, random: &mut Random) -> Self {
        const NEW: usize = 0x1_409b_4e20;
        type NewFire = unsafe extern "win64" fn(usize, usize, usize, *const [f32; 3], u32, u32) -> usize;

        let one = scene.address(1);
        let theirs = Object::new(0x40);
        let (supporter, other) = if random.below(4) == 0 { (1, one) } else { (2, scene.address(2)) };
        let maneuver = MANEUVERS[random.below(5) as usize];
        let given = CoverFlags::from_bits_retain(random.below(32));
        let (actor, threat) = (actor_key(1), vector(random, 700.0));
        let asked = Request { actor, place: Vec3::ZERO, threat, heading: 0.0, maneuver, flags: given };
        let ours = CoveringFire::new(actor_key(supporter), &asked, scene.clock);
        all_done();
        // SAFETY: the signature is that of the original, for people who have what it looks at.
        unsafe {
            let new: NewFire = game.function(NEW);
            replaced(game, &FUNCTIONS, || {
                new(theirs.address(), other, one, &threat.to_array(), maneuver as u32, given.bits());
            });
        }
        assert_eq!(all_done(), [Done::Kept(theirs.address())]);

        let is_mute = [1, 2].map(|_| random.below(4) == 0);
        for (index, is_mute) in (1..).zip(is_mute) {
            scene.world.thing_mut(index).actor.set(0x2d0, u32::from(is_mute) << 14);
        }
        let fires = Self { ours, theirs, is_mute };
        fires.assert_same(scene);
        fires
    }

    /// Asks those who offer to help, and lets the first person ask the one who does.
    fn ask(&mut self, game: &mut Game, scene: &Scene, random: &mut Random) {
        const ASK: usize = 0x1_409b_5c40;
        type Ask = unsafe extern "win64" fn(usize) -> usize;

        let count = random.below(6);
        // Equal scores are not rare.
        let offers: Vec<_> = (0..count).map(|_| (random.below(4) as f32, 1 + random.below(3))).collect();
        let controller = |who: u32| scene.world.thing(who).actor.get::<usize>(0x328);
        *OFFERS.lock().unwrap_or_else(PoisonError::into_inner) =
            offers.iter().map(|&(score, who)| (score, controller(who))).collect();
        *FIRE.lock().unwrap_or_else(PoisonError::into_inner) = self.theirs.address();
        let answers = random.below(256);
        *ANSWERS.lock().unwrap_or_else(PoisonError::into_inner) = (answers, random.unit());
        let mut request = Object::new(0x50);
        request.set(0x18, scene.address(1));
        let mut our_done = Vec::new();
        let list = offers.iter().map(|&(score, who)| (score, actor_key(who))).collect();
        let found = covering::find_supporter(list, |who| {
            our_done.push(Done::Asked(scene.address_of(Some(who))));
            answer(super::world::index_of(who.into())).then_some(())
        });
        if found.is_some() {
            self.ours.ask(!self.is_mute[0], |to, line| {
                our_done.push(Done::Said(scene.address(1), scene.address_of(to), line as u32));
                answer(line as u32 % 8)
            });
        }
        // SAFETY: the signature is that of the original, for a request that has what it looks at.
        let got = unsafe {
            let ask: Ask = game.function(ASK);
            replaced(game, &FUNCTIONS, || ask(request.address()))
        };
        assert_eq!(got != 0, found.is_some());
        assert_eq!(all_done(), our_done);
        self.assert_same(scene);
    }

    /// Begins with the first shot.
    fn begin(&mut self, game: &mut Game, scene: &Scene, random: &mut Random) {
        const BEGIN: usize = 0x1_409b_50a0;

        let mut numbers = Random::new(random.number());
        ANSWERS.lock().unwrap_or_else(PoisonError::into_inner).1 = numbers.clone().unit();
        let mut our_done = Vec::new();
        let is_mute = self.is_mute;
        let can_speak = |who: ActorKey| !is_mute[super::world::index_of(who.into()) as usize - 1];
        self.ours.begin(&scene.settings, scene.clock, can_speak, &mut numbers, |who, to, line| {
            our_done.push(Done::Said(scene.address_of(Some(who)), scene.address_of(to), line as u32));
            answer(line as u32 % 8)
        });
        // SAFETY: as above.
        unsafe {
            let begin: unsafe extern "win64" fn(usize) = game.function(BEGIN);
            replaced(game, &FUNCTIONS, || begin(self.theirs.address()));
        }
        assert_eq!(all_done(), our_done);
        self.assert_same(scene);
    }

    /// Whether the first person can go some time later.
    fn is_ready_later(&mut self, game: &mut Game, scene: &mut Scene, random: &mut Random) -> bool {
        type Check = unsafe extern "win64" fn(usize) -> bool;

        let one = scene.address(1);
        let clock = set_time(game, scene.seconds + [0.1, 0.5, 3.0][random.below(3) as usize]);
        let holders = random.below(4);
        let has_fire = random.below(5) > 0;
        let board = &mut scene.controllers.boards[0];
        board.set(0, if has_fire { self.theirs.address() } else { 0 });
        self.theirs.set(fire::HOLDERS, holders);
        // SAFETY: the signatures are those of the originals, for people who have what they look at.
        let (is_ready, is_going_on, can_ask) = unsafe {
            let ready: Check = game.function(0x1_409b_4fc0);
            let going_on: Check = game.function(0x1_409b_5b20);
            let can_ask: Check = game.function(0x1_409b_5b90);
            replaced(game, &FUNCTIONS, || (ready(self.theirs.address()), going_on(one), can_ask(one)))
        };
        let free = |who: ActorKey| !is(scene.world.thing(super::world::index_of(who.into())), about::STARTS_ATTACK);
        assert_eq!(self.ours.is_ready(holders as usize, clock, free), is_ready, "{:?} {holders}", self.ours);
        assert_eq!(has_fire && self.ours.is_going_on(holders as usize), is_going_on);
        let size = scene.controllers.part(1, GROUP).get::<u32>(0x30);
        let listens = scene.controllers.part(1, CONTROLLER).get::<u32>(0x38) != 0;
        assert_eq!(covering::can_ask(size as usize, listens), can_ask);
        is_ready
    }

    /// Ends it, as when the supporter does something else. Here, whoever holds on to it only takes the supporter out.
    fn end(self, game: &mut Game) {
        const CLEAR: usize = 0x1_409b_4f20;

        // SAFETY: as above.
        unsafe {
            let clear: unsafe extern "win64" fn(usize) = game.function(CLEAR);
            replaced(game, &FUNCTIONS, || clear(self.theirs.address()));
        }
        assert_eq!((all_done(), self.theirs.get::<u32>(fire::PEOPLE)), (vec![Done::Forgotten], 0));
    }

    fn assert_same(&self, scene: &Scene) {
        let Self { ours, theirs, .. } = self;
        assert_eq!(ours.threat.to_array(), theirs.get::<[f32; 3]>(fire::THREAT));
        let number = |actor: Option<ActorKey>| actor.map_or(0, |actor| super::world::index_of(actor.into()));
        assert_eq!([number(ours.supporter), number(ours.requester)], theirs.get::<[u32; 2]>(fire::PEOPLE));
        assert_eq!((ours.maneuver as u32, ours.flags.bits()), (theirs.get(fire::MANEUVER), theirs.get(fire::FLAGS)));
        let [start, length] = theirs.get::<[f32; 2]>(fire::WAIT);
        let [since, ours_length] = ours.wait.saved(scene.clock);
        assert_eq!(length, ours_length);
        assert!((start - scene.seconds).abs() < 1e-3 && since.abs() < 1e-3, "{start} {since}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn covering_fire_goes_on_in_the_same_way() {
    let mut game = game();
    let mut random = Random::new(13);
    let mut ready = [0; 2];
    for round in 0..6000 {
        let random = &mut random;
        let mut scene = Scene::new(&game, random, round);
        let mut fires = Fires::new(&mut game, &mut scene, random);
        fires.ask(&mut game, &scene, random);
        fires.begin(&mut game, &scene, random);
        let is_ready = fires.is_ready_later(&mut game, &mut scene, random);
        ready[usize::from(is_ready)] += 1;
        fires.end(&mut game);
    }
    assert!(ready.iter().all(|&count| count > 300), "{ready:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn covering_fire_in_saves() {
    type Save = unsafe extern "win64" fn(usize, *mut Saving);
    type Load = unsafe extern "win64" fn(usize, *mut Loading<'_>);

    let mut game = game();
    let mut random = Random::new(10);
    for _ in 0..300 {
        let random = &mut random;
        let world = World::new(&game, random);
        let clock = set_time(&game, random.between(5.0, 20.0));
        let request = Request {
            actor: actor_key(1),
            place: Vec3::ZERO,
            threat: vector(random, 500.0),
            heading: 0.0,
            maneuver: MANEUVERS[random.below(5) as usize],
            flags: CoverFlags::from_bits_retain(random.below(32)),
        };
        let mut ours = CoveringFire::new(actor_key(1 + random.below(2)), &request, clock);
        if random.below(3) == 0 {
            ours.supporter = None;
        }
        let numbers = Numbers::of(&world);
        let mut forms = FormNumbers::default();
        let mut writer = Writer::new(&mut forms);
        ours.save(&numbers, clock, &mut writer);
        let written = writer.finish();

        let loaded = Object::new(0x40);
        let functions: Vec<_> = world.finders().into_iter().chain(NUMBERS).collect();
        prepare(&game);
        let _lists = Lists::new(&game);
        let (mut buffer, mut saving) = (Loading::new(&written), Saving::new());
        // SAFETY: the signatures are those of the originals, for memory of the size of covering fire.
        unsafe {
            let load: Load = game.function(0x1_409b_5490);
            let save: Save = game.function(0x1_409b_52f0);
            replaced(&mut game, &functions, || {
                load(loaded.address(), &mut buffer);
                save(loaded.address(), &mut saving);
            });
        }
        assert_eq!(buffer.position as usize, written.len());
        assert_eq!(loaded.get::<[f32; 3]>(fire::THREAT), ours.threat.to_array());
        assert_eq!(loaded.get::<[u32; 2]>(fire::PEOPLE)[1], 1);
        assert_eq!(loaded.get::<[u32; 2]>(fire::MANEUVER), [ours.maneuver as u32, ours.flags.bits()]);
        // The numbers of forms are in a list of the save, which the test does not have for the game.
        let without_forms = |data: &[u8]| [&data[..12], &data[18..]].concat();
        assert_eq!(without_forms(saving.written()), without_forms(&written));
        let forms = FormNumbers::default();
        let mut reader = Reader::new(&written, &forms, NEWEST);
        let read = CoveringFire::load(&numbers, clock, &mut reader).unwrap();
        reader.finish().unwrap();
        assert_eq!((read.threat, read.maneuver, read.flags), (ours.threat, ours.maneuver, ours.flags));
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_partners_are_found() {
    type Find = unsafe extern "win64" fn(usize, f32, u32, *mut [usize; 3]) -> bool;

    let mut game = game();
    let mut random = Random::new(11);
    let mut counts = [0; 3];
    for round in 0..8000 {
        let random = &mut random;
        let mut world = World::new(&game, random);
        for index in 1..=3 {
            vary(world.thing_mut(index), random);
            let person = &mut world.thing_mut(index).actor;
            // Most can come along, or there would be few partners.
            if random.below(3) > 0 {
                [about::IS_LAME, about::FLEES].into_iter().for_each(|flag| person.set(flag, 0_u32));
                person.set(about::MOVES, 1_u32);
            }
        }
        if random.below(4) == 0 {
            // Both are as far away.
            let place = place(world.thing(2));
            world.thing_mut(3).place(place);
        }
        let mut controllers = Controllers::new(&game, &mut world, random);
        // Somebody alone looks for nobody.
        controllers.part(1, GROUP).set(0x30, 3_u32);
        let settings: PartnerSettings = game.settings(if round % 3 == 0 { round } else { 0 });
        let needs = Needs::from_bits_retain(random.below(16));
        let distance = random.between(100.0, 900.0);

        let mut found = [0_usize; 3];
        // SAFETY: the signature is that of the original, and the list is empty.
        unsafe {
            let find: Find = game.function(0x1_409b_5e40);
            let address = world.thing(1).address();
            replaced(&mut game, &FUNCTIONS, || find(address, distance, needs.bits(), &mut found));
        }
        // SAFETY: the game has put that many handles there.
        let theirs: Vec<u32> =
            (0..found[2] as u32).map(|index| unsafe { (found[0] as *const u32).add(index as usize).read() }).collect();

        let comrades = [2, 3].map(|index| {
            let person = world.thing(index);
            let is = |flag| is(person, flag);
            let mover = match person.actor.get::<usize>(about::MOVER) {
                0 => Mover::Absent,
                _ => {
                    let mover = &*controllers.part(index, MOVER);
                    let (list, count): (usize, u32) = (mover.get(0x40), mover.get(0x50));
                    // SAFETY: the list of the test.
                    let rank = count.checked_sub(1).map(|last| unsafe { at(list, last as usize * 16) });
                    rank.map_or(Mover::Idle, Mover::Ranked)
                }
            };
            let refuses_requests = controllers.boards[index as usize - 1].get::<u32>(0x48) != 0;
            let is_same_space = world.get::<usize>(1, about::SPACE) == person.actor.get::<usize>(about::SPACE);
            Comrade {
                actor: actor_key(index),
                distance_squared: is_same_space.then(|| place(person).distance_squared(place(world.thing(1)))),
                has_clear_view: controllers.part(index, STATE).get::<u8>(0x27) != 0,
                shoots: is(about::SHOOTS),
                strikes: is(about::STRIKES),
                is_fleeing: is(about::FLEES),
                uses_cover: is(about::USES_COVER),
                is_on_way: is(about::IS_ON_WAY),
                mobility: Mobility {
                    is_mobile: is(about::IS_MOBILE),
                    moves: Moves::from_bits_retain(person.actor.get(about::MOVES)),
                    may_go_there: is(about::MAY_GO),
                    is_lame: is(about::IS_LAME),
                    refuses_requests,
                    mover,
                },
            }
        });
        let moves = Moves::from_bits_retain(world.get(1, about::MOVES));
        let ours = settings.find(&comrades, distance, needs, moves);
        let ours: Vec<_> = ours.into_iter().map(|actor| super::world::index_of(actor.into())).collect();
        assert_eq!(ours, theirs, "{comrades:?} {needs:?} {distance}");
        counts[ours.len()] += 1;
    }
    assert!(counts.iter().all(|&count| count > 300), "{counts:?}");
}

/// The explosions that something makes here, with how long it takes.
static BLASTS: Mutex<Vec<(usize, f32)>> = Mutex::new(Vec::new());
/// A thing with what the test says about it.
struct Barrel<'a> {
    world: &'a World,
    index: u32,
    record: &'a Object,
    blasts: &'a [Blast],
}

/// Armor lets through a part that depends on the damage.
extern "win64" fn part_let_through(_: usize, damage: f32, armor: f32) -> f32 {
    assert_eq!(armor, ARMOR);
    1.0 / (1.0 + damage * 0.01)
}
const ARMOR: f32 = 33.0;
extern "win64" fn armor() -> f32 {
    ARMOR
}
unsafe extern "win64" fn damage(person: usize, target: usize) -> f32 {
    // SAFETY: somebody of the test.
    unsafe { at(person, if target == 0 { about::DAMAGE } else { about::TARGET_DAMAGE }) }
}
unsafe extern "win64" fn can_aim(person: usize, _: usize, angle: f32) -> bool {
    assert!((angle - std::f32::consts::FRAC_PI_4).abs() < 1e-6);
    // SAFETY: as above.
    unsafe { at(person, about::CAN_AIM) }
}
unsafe extern "win64" fn blasts(thing: usize, damage: f32, seconds: f32, list: *mut [usize; 4]) -> bool {
    assert!(damage >= 0.0 && seconds.is_finite());
    let blasts = BLASTS.lock().unwrap_or_else(PoisonError::into_inner);
    // SAFETY: as above, and an empty list: its memory, the address, the room and the count. The test takes them out
    // again before the game frees them.
    unsafe {
        if at::<u32>(thing, about::HAS_BLASTS) == 0 || blasts.is_empty() {
            return false;
        }
        let items: Vec<(usize, f32, u32)> = blasts.iter().map(|&(record, seconds)| (record, seconds, 0)).collect();
        let count = items.len();
        (*list)[1] = items.leak().as_ptr().expose_provenance();
        (*list)[2] = count;
        (&raw mut (*list)[3]).cast::<u32>().write(count as u32);
    }
    true
}
/// The record of how something breaks is the record of the thing here.
extern "win64" fn breaks(record: usize) -> usize {
    record
}
unsafe extern "win64" fn keyword(_: usize, thing: usize) -> usize {
    // SAFETY: as above.
    unsafe { at(thing, about::KEYWORD) }
}
extern "win64" fn rule(keyword: usize) -> usize {
    if keyword == 8 { 0 } else { keyword }
}

const FOR_THINGS: [(usize, *const c_void); 9] = [
    (0x1_4065_fbe0, part_let_through as *const c_void),
    (0x1_40df_f8d0, armor as *const c_void),
    (0x1_40df_e680, damage as *const c_void),
    (0x1_40da_b940, can_aim as *const c_void),
    (0x1_4013_cea0, blasts as *const c_void),
    (0x1_4013_a360, breaks as *const c_void),
    (0x1_403f_72a0, keyword as *const c_void),
    (0x1_4056_8f70, rule as *const c_void),
    (0x1_41b1_14b0, nothing as *const c_void),
];

impl Barrel<'_> {
    fn get<T: Copy>(&self, offset: usize) -> T {
        self.world.get(self.index, offset)
    }
    fn distance_squared_from(&self, person: u32) -> f32 {
        self.world.place_of(self.index).distance_squared(self.world.place_of(person))
    }
}

impl Alternative for Barrel<'_> {
    fn is_actor(&self) -> bool {
        self.get::<u8>(0x1a) == super::world::IS_ACTOR
    }
    fn is_there(&self) -> bool {
        self.get::<u32>(0x10) & (1 << 23 | 1 << 11 | 1 << 5) == 0
    }
    fn distance_squared(&self) -> f32 {
        self.distance_squared_from(1)
    }
    fn distance_squared_to_target(&self) -> f32 {
        self.distance_squared_from(2)
    }
    fn gap_squared_to_target(&self) -> f32 {
        self.get(about::GAP)
    }
    fn is_marked(&self) -> bool {
        self.record.get::<u8>(0x25) & 0x80 != 0
    }
    fn can_be_aimed_at(&self, _: f32) -> bool {
        self.world.get::<u32>(1, about::CAN_AIM) != 0
    }
    fn blasts(&self, _: f32, _: f32) -> Vec<Blast> {
        if self.get::<u32>(about::HAS_BLASTS) != 0 { self.blasts.to_vec() } else { Vec::new() }
    }
    fn part_let_through(&self, damage: f32) -> f32 {
        part_let_through(0, damage, ARMOR)
    }
    fn is_attractive(&self) -> bool {
        self.get::<u8>(0x18) & 1 << 5 != 0
    }
    fn is_provocation(&self) -> bool {
        self.get::<usize>(about::KEYWORD) == RULES[1].as_ptr().addr() && self.get::<u32>(about::IS_OWNED) != 0
    }
}

/// Two rules. Only the second one says that it is for targets.
static RULES: [[u8; 0x30]; 2] = [[0; 0x30], [1; 0x30]];

#[test]
#[ignore = "needs the game's executable"]
fn things_are_shot_at_for_the_same_reasons() {
    type Score = unsafe extern "win64" fn(usize, usize, usize, *const [f32; 2]) -> f32;

    let mut game = game();
    let mut random = Random::new(12);
    let mut counts = [0; 4];
    for round in 0..12000 {
        let random = &mut random;
        let mut world = World::new(&game, random);
        let mut controllers = Controllers::new(&game, &mut world, random);
        for index in 1..=3 {
            let person = &mut world.thing_mut(index).actor;
            person.set(about::DAMAGE, random.between(1.0, 50.0));
            person.set(about::TARGET_DAMAGE, random.between(0.0, 20.0));
            person.set(about::CAN_AIM, u32::from(random.below(6) > 0));
            person.set(about::HAS_BLASTS, u32::from(random.below(6) > 0));
            person.set(about::IS_OWNED, u32::from(random.below(6) > 0));
            person.set(about::GAP, random.between(0.0, 80_000.0));
            person.set(0x18, [0_u8, 0x20, 0x20, 0x20][random.below(4) as usize]);
            let rule = |index: usize| RULES[index].as_ptr().expose_provenance();
            person.set(about::KEYWORD, [0, 8, rule(0), rule(1), rule(1), rule(1)][random.below(6) as usize]);
        }
        let mut record = Object::new(0x40);
        // What it says about breaking is behind a pointer, as is the thing's record.
        record.set(8, record.address() + 0x20);
        record.set(0x25, [0x80_u8, 0xff, 0x7f][random.below(3) as usize]);
        let thing = &mut world.thing_mut(3).actor;
        thing.set(0xe0, record.address());
        thing.set(0x1a, if random.below(10) == 0 { super::world::IS_ACTOR } else { 0x40 });
        thing.set(
            0x10,
            [0, 0, 0, 0, !(1 << 23 | 1 << 11 | 1 << 5), 1 << 23, 1 << 11, 1 << 5_u32][random.below(8) as usize],
        );
        let has_controller = random.below(8) > 0;
        if !has_controller {
            world.thing_mut(1).actor.set(0x328, 0_usize);
        }
        let settings: AlternativeSettings = game.settings(if round % 3 == 0 { round } else { 0 });

        let explosions: Vec<_> = (0..random.below(4))
            .map(|_| {
                let mut explosion = Object::new(0x130);
                let inner = random.between(0.0, 300.0);
                let falloff = Falloff { inner_radius: inner, outer_radius: inner + random.between(1.0, 400.0) };
                let blast = Blast { falloff, damage: random.between(-10.0, 200.0), seconds: random.between(0.1, 3.0) };
                explosion.set(0x120, [blast.damage, falloff.inner_radius, falloff.outer_radius]);
                (explosion, blast)
            })
            .collect();
        *BLASTS.lock().unwrap_or_else(PoisonError::into_inner) =
            explosions.iter().map(|(explosion, blast)| (explosion.address(), blast.seconds)).collect();
        let ours: Vec<_> = explosions.iter().map(|(_, blast)| *blast).collect();
        let range = [random.between(0.0, 200.0), random.between(300.0, 900.0)];

        // SAFETY: the signature is that of the original, for objects that have what it looks at.
        let theirs = unsafe {
            let score: Score = game.function(0x1_409b_6040);
            let functions: Vec<_> = FUNCTIONS.into_iter().chain(FOR_THINGS).collect();
            let [one, other, thing] = [1, 2, 3].map(|index| world.thing(index).address());
            replaced(&mut game, &functions, || score(one, other, thing, &range))
        };
        let shooter = Shooter {
            reach: Reach { nearest: range[0], farthest: range[1] },
            damage: world.get(1, about::DAMAGE),
            damage_to_target: world.get(1, about::TARGET_DAMAGE),
            group_size: has_controller.then(|| controllers.part(1, GROUP).get::<u32>(0x30) as usize),
            is_attractive: world.get::<u8>(1, 0x18) & 1 << 5 != 0,
        };
        let barrel = Barrel { world: &world, index: 3, record: &record, blasts: &ours };
        let score = settings.score(&shooter, &barrel);
        let number = score.unwrap_or(-f32::MAX);
        assert!((number - theirs).abs() <= theirs.abs().max(1.0) * 1e-4, "{shooter:?} {ours:?}: {score:?} {theirs}");
        let kind = score.map_or(0, |score| if score <= 0.0 { 1 } else { 2 + usize::from(score <= 1.0) });
        counts[kind] += 1;
    }
    assert!(counts.iter().all(|&count| count > 50), "{counts:?}");
}
