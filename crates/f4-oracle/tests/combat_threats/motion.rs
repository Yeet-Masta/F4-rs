//! Where people go, and where they will be.

use std::ffi::c_void;

use f4_ai::combat::questions::{
    distances::{HeightSettings, Standing},
    motion::{AimLimits, Along, Anticipation, Movers, Moving, Stand},
};
use f4_core::random::Random;
use f4_oracle::game::game;
use f4_world::ReferenceKey;
use glam::{Vec2, Vec3};
use proptest::prelude::*;

use super::{
    stage::{Object, Shared, replaced},
    world::{PEOPLE, World, answer, at, cases, index_of, key, vector},
};

/// Where stand-ins find what they answer about somebody who moves.
mod moving {
    pub const TURNING: usize = 0xd80;
    /// Whom they ride, or 0.
    pub const MOUNT: usize = 0xdf8;
    pub const IS_MOBILE: usize = 0xd88;
    pub const HAS_PATH: usize = 0xd8c;
    pub const PATH_PLACE: usize = 0xd90;
    pub const PATH_DIRECTION: usize = 0xd9c;
    pub const HAS_GOAL: usize = 0xda8;
    pub const GOAL: usize = 0xdac;
    pub const CAN_TURN: usize = 0xdb8;
    pub const TURNING_SPEED: usize = 0xdbc;
    pub const AIM: usize = 0xdc0;
    pub const EYES: usize = 0xdc8;
    pub const LIMITS: usize = 0xdcc;
    pub const HAS_LIMITS: usize = 0xddc;
    pub const IS_WALKING: usize = 0xde0;
    /// The part of a way that they can go, or less than 0 if it is none.
    pub const FREE_PART: usize = 0xde4;
    /// What the game asks for the way that they follow, and where it finds that.
    pub const CONTROLLER: usize = 0xde8;
    pub const LEANS: usize = 0xdf0;
}

/// Where somebody has who else they are: the process, the race and the eyes.
const PROCESS: usize = 0x300;
const RACE: usize = 0x418;
const STATE: usize = 0x128;

unsafe fn flag(object: usize, offset: usize) -> bool {
    // SAFETY: the caller vouches for the object.
    unsafe { at::<u32>(object, offset) != 0 }
}

/// The process knows whose it is.
unsafe extern "win64" fn turning(process: usize) -> f32 {
    // SAFETY: the test puts somebody's address there.
    unsafe { at(at(process, 0x80), moving::TURNING) }
}
unsafe extern "win64" fn mount(person: usize, mount: *mut usize) -> bool {
    // SAFETY: somebody of the test, whose mount is so many people farther. The game gives back what holds on to it.
    unsafe {
        let address: usize = at(person, moving::MOUNT);
        if address != 0 {
            *((address + 0x28) as *mut u32) += 1;
            mount.write(address);
        }
        address != 0
    }
}
unsafe extern "win64" fn is_mobile(person: usize) -> bool {
    // SAFETY: as above.
    unsafe { flag(person, moving::IS_MOBILE) }
}
unsafe extern "win64" fn looks_at(person: usize, goal: *mut [f32; 3]) -> bool {
    // SAFETY: as above, and the game gives room for the result.
    unsafe {
        if flag(person, moving::HAS_GOAL) {
            goal.write(at(person, moving::GOAL));
        }
        flag(person, moving::HAS_GOAL)
    }
}
unsafe extern "win64" fn can_turn(person: usize) -> bool {
    // SAFETY: as above.
    unsafe { flag(person, moving::CAN_TURN) }
}
unsafe extern "win64" fn turning_speed(person: usize) -> f32 {
    // SAFETY: as above.
    unsafe { at(person, moving::TURNING_SPEED) }
}
unsafe extern "win64" fn rotation(person: usize, rotation: *mut [f32; 3]) -> *mut [f32; 3] {
    // SAFETY: as above.
    unsafe { rotation.write(at(person, 0xc0)) };
    rotation
}
unsafe extern "win64" fn aim(person: usize, heading: *mut f32, down: *mut f32) -> bool {
    // SAFETY: as above.
    unsafe {
        let [x, y]: [f32; 2] = at(person, moving::AIM);
        heading.write(x);
        down.write(y);
    }
    true
}
unsafe extern "win64" fn limits(person: usize, left: *mut f32, right: *mut f32, up: *mut f32, down: *mut f32) -> bool {
    // SAFETY: as above.
    unsafe {
        let has_limits = flag(person, moving::HAS_LIMITS);
        let limits: [f32; 4] = if has_limits { at(person, moving::LIMITS) } else { [0.0; 4] };
        [left, right, up, down].into_iter().zip(limits).for_each(|(place, limit)| place.write(limit));
        has_limits
    }
}
unsafe extern "win64" fn is_walking(person: usize) -> bool {
    // SAFETY: as above.
    unsafe { flag(person, moving::IS_WALKING) }
}
/// The state is a part of somebody.
unsafe extern "win64" fn eyes(state: usize) -> f32 {
    // SAFETY: as above.
    unsafe { at(state - STATE, moving::EYES) }
}
unsafe extern "win64" fn heading(person: usize) -> f32 {
    // SAFETY: as above.
    unsafe { at::<[f32; 3]>(person, 0xc0)[2] }
}
unsafe extern "win64" fn walk_straight(person: usize, start: *const [f32; 3], end: *mut [f32; 3], least: f32) -> bool {
    assert_eq!(least, 0.0);
    // SAFETY: as above, and both places of the game.
    unsafe {
        let part: f32 = at(person, moving::FREE_PART);
        let start = Vec3::from_array(*start);
        let free = start + (Vec3::from_array(*end) - start) * part;
        end.write(free.to_array());
        part >= 0.0
    }
}
/// Where somebody has the controller of their movement: a place in them.
extern "win64" fn controller(person: usize) -> usize {
    person + moving::CONTROLLER
}
/// A controller is also what knows the way, and has its owner behind its functions.
extern "win64" fn path(controller: usize) -> usize {
    controller
}
unsafe extern "win64" fn place_on_path(path: usize, _seconds: f32, place: *mut [f32; 3]) -> bool {
    // SAFETY: the test puts somebody's address there.
    unsafe {
        let person = at(path, 8);
        if flag(person, moving::HAS_PATH) {
            place.write(at(person, moving::PATH_PLACE));
        }
        flag(person, moving::HAS_PATH)
    }
}
unsafe extern "win64" fn along_path(path: usize, seconds: f32, place: *mut [f32; 3], direction: *mut [f32; 3]) -> bool {
    // SAFETY: as above.
    unsafe {
        let has_path = place_on_path(path, seconds, place);
        if has_path {
            direction.write(at(at(path, 8), moving::PATH_DIRECTION));
        }
        has_path
    }
}

/// The distance for a blow is compared elsewhere. Here it is as for places without a height.
unsafe extern "win64" fn blow_distance(_: usize, one: *const [f32; 3], _: usize, other: *const [f32; 3]) -> f32 {
    // SAFETY: two places of the game.
    let [one, other] = unsafe { [one.read(), other.read()] }.map(|place| Standing::at(place.into()));
    HeightSettings::default().melee_distance_squared(&one, &other)
}

const FUNCTIONS: [(usize, *const c_void); 14] = [
    (0x1_410b_6b90, blow_distance as *const c_void),
    (0x1_40e7_3ad0, turning as *const c_void),
    (0x1_40e0_f2c0, mount as *const c_void),
    (0x1_40d8_9ba0, is_mobile as *const c_void),
    (0x1_40da_fc50, looks_at as *const c_void),
    (0x1_40da_fbe0, can_turn as *const c_void),
    (0x1_40d8_6fd0, turning_speed as *const c_void),
    (0x1_40d7_0650, rotation as *const c_void),
    (0x1_40db_6de0, aim as *const c_void),
    (0x1_40db_7880, limits as *const c_void),
    (0x1_40da_f800, is_walking as *const c_void),
    (0x1_410b_5890, walk_straight as *const c_void),
    (0x1_40da_dbf0, controller as *const c_void),
    // So that nobody uses the stand-in of another test.
    (0x1_40db_6ec0, super::world::aim_heading as *const c_void),
];

/// People who move, and what they need beside themselves.
struct People {
    world: World,
    _parts: Vec<Object>,
    _functions: [Box<[*const c_void; 0x20]>; 2],
}

impl People {
    fn new(mut world: World, random: &mut Random) -> Self {
        let mut on_path = Box::new([std::ptr::null::<c_void>(); 0x20]);
        on_path[0x18 / 8] = path as *const c_void;
        on_path[0x58 / 8] = place_on_path as *const c_void;
        on_path[0x60 / 8] = along_path as *const c_void;
        let mut of_state = Box::new([std::ptr::null::<c_void>(); 0x20]);
        of_state[0x80 / 8] = eyes as *const c_void;
        let mut parts = Vec::new();
        for index in 1..=PEOPLE {
            // The last of them rides somebody else, and nobody rides who is ridden.
            let ridden = if index == PEOPLE && random.below(2) == 0 { world.thing(1).address() } else { 0 };
            let person = world.thing_mut(index);
            person.functions[0x638 / 8] = heading as *const c_void;
            let address = person.address();
            let object = &mut person.actor;
            let (mut process, mut controller, mut race) = (Object::new(0x100), Object::new(0x10), Object::new(0x1b0));
            process.set(0x80, address);
            controller.set(0, on_path.as_ptr());
            controller.set(8, address);
            let leans = random.below(2);
            race.set(0x1a0, leans << 3);
            object.set(PROCESS, process.address());
            object.set(moving::CONTROLLER, controller.address());
            object.set(moving::LEANS, leans);
            object.set(RACE, race.address());
            object.set(STATE, of_state.as_ptr());
            object.set(moving::MOUNT, ridden);
            parts.extend([process, controller, race]);

            for flag in [moving::HAS_PATH, moving::HAS_GOAL, moving::CAN_TURN, moving::HAS_LIMITS, moving::IS_WALKING] {
                object.set(flag, random.below(2));
            }
            object.set(moving::IS_MOBILE, u32::from(random.below(4) > 0));
            let slow = random.below(4);
            object.set(moving::TURNING, [0.0, 0.01, 0.5, -3.0][slow as usize]);
            object.set(moving::TURNING_SPEED, random.between(0.0, 4.0));
            object.set(moving::PATH_PLACE, vector(random, 300.0).to_array());
            let direction = if random.below(5) == 0 { Vec3::ZERO } else { vector(random, 1.0) };
            object.set(moving::PATH_DIRECTION, direction.to_array());
            object.set(moving::GOAL, vector(random, 300.0).to_array());
            object.set(moving::AIM, [random.between(-1.0, 1.0), random.between(-1.0, 1.0)]);
            object.set(moving::EYES, random.between(10.0, 120.0));
            object.set(moving::LIMITS, [(); 4].map(|()| random.between(0.0, 1.5)));
            object.set(moving::FREE_PART, random.between(-0.3, 1.0));
        }
        Self { world, _parts: parts, _functions: [on_path, of_state] }
    }

    fn get<T: Copy>(&self, who: ReferenceKey, offset: usize) -> T {
        self.world.get(index_of(who), offset)
    }

    fn is_so(&self, who: ReferenceKey, offset: usize) -> bool {
        self.get::<u32>(who, offset) != 0
    }

    fn vector(&self, who: ReferenceKey, offset: usize) -> Vec3 {
        Vec3::from_array(self.get(who, offset))
    }
}

impl Movers for People {
    fn moving(&self, who: ReferenceKey) -> Moving {
        Moving { place: self.vector(who, 0xd0), velocity: self.vector(who, answer::VELOCITY) }
    }
    fn turning(&self, who: ReferenceKey) -> f32 {
        -self.get::<f32>(who, moving::TURNING)
    }
    fn walk_straight(&self, who: ReferenceKey, [start, end]: [Vec3; 2]) -> Option<Vec3> {
        let part: f32 = self.get(who, moving::FREE_PART);
        (part >= 0.0).then(|| start + (end - start) * part)
    }
    fn mount(&self, who: ReferenceKey) -> Option<ReferenceKey> {
        (self.get::<usize>(who, moving::MOUNT) != 0).then(|| key(1))
    }
    fn is_mobile(&self, who: ReferenceKey) -> bool {
        self.is_so(who, moving::IS_MOBILE)
    }
    fn along_path(&self, who: ReferenceKey, _: f32) -> Option<Along> {
        self.is_so(who, moving::HAS_PATH).then(|| Along {
            place: self.vector(who, moving::PATH_PLACE),
            direction: self.vector(who, moving::PATH_DIRECTION),
        })
    }
    fn looks_at(&self, who: ReferenceKey) -> Option<Vec3> {
        self.is_so(who, moving::HAS_GOAL).then(|| self.vector(who, moving::GOAL))
    }
    fn can_turn_to_look(&self, who: ReferenceKey) -> bool {
        self.is_so(who, moving::CAN_TURN)
    }
    fn turning_speed(&self, who: ReferenceKey) -> f32 {
        self.get(who, moving::TURNING_SPEED)
    }
    fn stand(&self, who: ReferenceKey) -> Stand {
        let aim = Vec2::from_array(self.get(who, moving::AIM));
        Stand { place: self.vector(who, 0xd0), body: self.vector(who, 0xc0), aim }
    }
    fn leans(&self, who: ReferenceKey) -> bool {
        self.is_so(who, moving::LEANS)
    }
    fn eye_level(&self, who: ReferenceKey) -> f32 {
        self.get(who, moving::EYES)
    }
    fn aim_limits(&self, who: ReferenceKey) -> Option<AimLimits> {
        let [left, right, up, down] = self.get(who, moving::LIMITS);
        self.is_so(who, moving::HAS_LIMITS).then_some(AimLimits { sides: [left, right], heights: [up, down] })
    }
    fn is_walking(&self, who: ReferenceKey) -> bool {
        self.is_so(who, moving::IS_WALKING)
    }
}

/// Places on a circle with a radius of thousands of units are not the same to the last bit: the game has sines of its own.
const CIRCLE: f32 = 0.05;
/// That matters more for directions to something that is near.
const DIRECTION: f32 = 2e-3;

proptest! {
    #![proptest_config(cases(10_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn people_will_be_there(seed: u32) {
        type PlaceOf = unsafe extern "win64" fn(usize, f32, *mut [f32; 3]) -> f32;
        type StandOf = unsafe extern "win64" fn(usize, f32, *mut [f32; 3], *mut [f32; 3], *mut [f32; 2]);
        type Distance = unsafe extern "win64" fn(usize, usize, f32) -> f32;
        type Toward = unsafe extern "win64" fn(usize, *const [f32; 3]) -> bool;
        type Speed = unsafe extern "win64" fn(usize, *const [f32; 3]) -> f32;

        let mut game = game();
        let mut random = Random::new(seed);
        let random = &mut random;
        let mut shared = Shared::default();
        let settings: Anticipation = shared.vary(&game, if seed.is_multiple_of(2) { seed } else { 0 });
        let people = People::new(World::new(&game, random), random);
        let (who, other) = (1 + random.below(PEOPLE), 1 + random.below(PEOPLE));
        let (person, other_person) = (people.world.thing(who).address(), people.world.thing(other).address());
        let seconds = [0.0, 0.01, random.between(0.0, 3.0)][random.below(3) as usize];
        let goal = vector(random, 300.0);

        let (mut place, mut later, mut stood, mut body, mut aim) = ([0.0; 3], [0.0; 3], [0.0; 3], [0.0; 3], [0.0; 2]);
        // SAFETY: the signatures of the originals, and people who have what they look at.
        let (heading, distances, away, toward, speed, angle) = unsafe {
            let place_of: PlaceOf = game.function(0x1_410b_2710);
            let place_and_heading: PlaceOf = game.function(0x1_410b_27a0);
            let stand_of: StandOf = game.function(0x1_410b_29c0);
            let squared: Distance = game.function(0x1_410b_67f0);
            let plain: Distance = game.function(0x1_410b_67d0);
            let blow: Distance = game.function(0x1_410b_6950);
            let away: Toward = game.function(0x1_410b_72c0);
            let toward: Toward = game.function(0x1_410b_73c0);
            let speed: Speed = game.function(0x1_410b_7500);
            let angle: Speed = game.function(0x1_410b_7600);
            replaced(&mut game, &FUNCTIONS, || {
                place_of(person, seconds, &mut place);
                let heading = place_and_heading(person, seconds, &mut later);
                stand_of(person, seconds, &mut stood, &mut body, &mut aim);
                let distances = [squared(person, other_person, seconds), plain(person, other_person, seconds), blow(person, other_person, seconds)];
                let goal = goal.to_array();
                (heading, distances, away(person, &goal), toward(person, &goal), speed(person, &goal), angle(person, &goal))
            })
        };
        let near = |ours: &[f32], theirs: &[f32], tolerance: f32| {
            ours.iter().zip(theirs).all(|(ours, theirs)| (ours - theirs).abs() <= tolerance)
        };
        let ours = settings.place(key(who), seconds, &people);
        prop_assert!(near(&ours.to_array(), &place, CIRCLE), "{ours} {place:?}");
        let (our_place, our_heading) = settings.place_and_heading(key(who), seconds, &people);
        prop_assert!(near(&our_place.to_array(), &later, CIRCLE), "{our_place} {later:?}");
        prop_assert!(near(&[our_heading], &[heading], DIRECTION), "{our_heading} {heading}");
        let stand = settings.stand(key(who), seconds, &people);
        prop_assert!(near(&stand.place.to_array(), &stood, CIRCLE), "{stand:?} {stood:?}");
        prop_assert!(near(&stand.body.to_array(), &body, DIRECTION), "{stand:?} {body:?}");
        prop_assert!(near(&stand.aim.to_array(), &aim, DIRECTION), "{stand:?} {aim:?}");
        let squared = settings.distance_squared([key(who), key(other)], seconds, &people);
        prop_assert!(near(&[squared.sqrt(), squared.sqrt()], &[distances[0].sqrt(), distances[1]], 2.0 * CIRCLE), "{squared} {distances:?}");

        let [attacker, target] = [who, other].map(|who| (key(who), Standing::at(people.moving(key(who)).place)));
        let pair = [(attacker.0, &attacker.1), (target.0, &target.1)];
        let blow = settings.melee_distance_squared(pair, seconds, &people, &HeightSettings::default());
        // Heights count three times as much there.
        prop_assert!((blow.sqrt() - distances[2].sqrt()).abs() <= 6.0 * CIRCLE, "{blow} {distances:?}");

        let moving = people.moving(key(who));
        prop_assert_eq!((moving.goes_away_from(goal), moving.goes_toward(goal)), (away, toward));
        prop_assert!(near(&[moving.speed_toward(goal)], &[speed], 1e-3));
        prop_assert!(near(&[moving.angle_from(goal).unwrap_or(f32::MIN)], &[angle], 1e-5));
    }
}
