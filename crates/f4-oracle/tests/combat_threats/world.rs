//! People and projectiles that both programs see the same of.

use std::{f32::consts::TAU, ffi::c_void, sync::Mutex, sync::PoisonError};

use f4_ai::{
    combat::{
        controller::{Class, Loaded, Saved, Thing, Things},
        shapes::Body,
        state::ThreatId,
        threat::{Cause, Sources},
    },
    packages::places::Space,
};
use f4_core::random::Random;
use f4_formats::Result;
use f4_forms::FormId;
use f4_oracle::game::Game;
use f4_save::{Reader, Writer};
use f4_world::{ActorKey, ReferenceKey, time::Clock};
use glam::{Vec2, Vec3};
use proptest::prelude::*;
use slotmap::{Key, KeyData};

use super::stage::{Actor, Object};

pub fn cases(count: u32) -> ProptestConfig {
    let cases = std::env::var("PROPTEST_CASES").ok().and_then(|cases| cases.parse().ok()).unwrap_or(count);
    ProptestConfig { failure_persistence: None, cases, ..ProptestConfig::default() }
}

/// Where stand-ins find what they answer, in the memory of whom they are asked about.
pub mod answer {
    pub const VELOCITY: usize = 0xd00;
    pub const GRAVITY: usize = 0xd0c;
    pub const IS_PROJECTILE: usize = 0xd10;
    pub const IS_FLAMES: usize = 0xd14;
    pub const HAS_MUZZLE: usize = 0xd18;
    pub const MUZZLE: usize = 0xd1c;
    pub const AIM_HEADING: usize = 0xd28;
    pub const AIM_DOWN: usize = 0xd2c;
    pub const IS_STRIKING: usize = 0xd30;
    pub const EYE_HEADING: usize = 0xd34;
    pub const HEALTH: usize = 0xd38;
    pub const RADIUS: usize = 0xd3c;
    pub const HEIGHT: usize = 0xd40;
    pub const FLOAT_HEIGHT: usize = 0xd44;
    pub const LOOKING: usize = 0xd48;
    pub const HEADING: usize = 0xd4c;
    pub const WAY: usize = 0xd50;
    pub const SPEED: usize = 0xd5c;
    pub const RECORD: usize = 0xd60;
    pub const DAMAGE: usize = 0xd68;
    pub const SPELL_DAMAGE: usize = 0xd6c;
    pub const REACH: usize = 0xd70;
    pub const DEPTH: usize = 0xd74;
    pub const AIM_HELP: usize = 0xd78;
}

/// Reads something from an object of the game.
pub unsafe fn at<T: Copy>(object: usize, offset: usize) -> T {
    // SAFETY: the caller vouches for the object.
    unsafe { ((object + offset) as *const T).read_unaligned() }
}

macro_rules! answers {
    ($($name:ident: $type:ty = $offset:ident;)*) => {$(
        pub unsafe extern "win64" fn $name(object: usize) -> $type {
            // SAFETY: the game gives back an object of the test.
            unsafe { at(object, answer::$offset) }
        }
    )*};
}
answers! {
    gravity: f32 = GRAVITY;
    is_flames: bool = IS_FLAMES;
    aim_heading: f32 = AIM_HEADING;
    aim_down: f32 = AIM_DOWN;
    is_striking: bool = IS_STRIKING;
    eye_heading: f32 = EYE_HEADING;
    health: f32 = HEALTH;
    radius: f32 = RADIUS;
    height: f32 = HEIGHT;
    float_height: f32 = FLOAT_HEIGHT;
    looking: f32 = LOOKING;
    heading: f32 = HEADING;
    speed: f32 = SPEED;
    record: usize = RECORD;
    damage: f32 = DAMAGE;
    reach: f32 = REACH;
    depth: f32 = DEPTH;
    aim_help: f32 = AIM_HELP;
}

unsafe extern "win64" fn velocity(object: usize, velocity: *mut [f32; 3]) -> *mut [f32; 3] {
    // SAFETY: as above, and the game gives room for the result.
    unsafe { velocity.write(at(object, answer::VELOCITY)) };
    velocity
}

unsafe extern "win64" fn as_projectile(object: usize) -> usize {
    // SAFETY: as above.
    if unsafe { at::<u32>(object, answer::IS_PROJECTILE) } != 0 { object } else { 0 }
}

/// The value of somebody who is asked for it by the part that has all values.
unsafe extern "win64" fn value(values: usize) -> f32 {
    // SAFETY: that part is so far inside of the object.
    unsafe { at(values - VALUES, answer::HEALTH) }
}
const VALUES: usize = 0x58;

pub unsafe extern "win64" fn muzzle(shooter: usize, _slot: u32, place: *mut [f32; 3]) -> bool {
    // SAFETY: as above.
    unsafe {
        let has_muzzle = at::<u32>(shooter, answer::HAS_MUZZLE) != 0;
        if has_muzzle {
            place.write(at(shooter, answer::MUZZLE));
        }
        has_muzzle
    }
}

/// The hand that somebody shoots with.
pub unsafe extern "win64" fn slot(_shooter: usize, slot: *mut u32) -> *mut u32 {
    // SAFETY: the game gives room for the result.
    unsafe { slot.write(0) };
    slot
}

/// Where somebody will be.
pub unsafe extern "win64" fn place_later(object: usize, _seconds: f32, place: *mut [f32; 3]) {
    // SAFETY: as above.
    unsafe {
        let [now, way] = [at::<[f32; 3]>(object, 0xd0), at(object, answer::WAY)];
        place.write((Vec3::from_array(now) + Vec3::from_array(way)).to_array());
    }
}

/// The list of the values that there are.
pub extern "win64" fn all_values() -> usize {
    static VALUES: Mutex<usize> = Mutex::new(0);
    let mut values = VALUES.lock().unwrap_or_else(PoisonError::into_inner);
    if *values == 0 {
        *values = vec![0_usize; 0x100].leak().as_ptr().expose_provenance();
    }
    *values
}

/// Functions of people and projectiles that would need all of them.
pub const STAND_INS: [(usize, *const c_void); 19] = [
    (0x1_40d8_64d0, radius as *const c_void),
    (0x1_40d8_6a10, height as *const c_void),
    (0x1_40d8_66a0, height as *const c_void),
    (0x1_40d8_6820, float_height as *const c_void),
    (0x1_40d9_8240, looking as *const c_void),
    (0x1_40d8_6660, depth as *const c_void),
    (0x1_40df_cc00, reach as *const c_void),
    (0x1_40db_6ec0, aim_heading as *const c_void),
    (0x1_40db_7010, aim_down as *const c_void),
    (0x1_40e0_0c30, is_striking as *const c_void),
    (0x1_40e0_44d0, muzzle as *const c_void),
    (0x1_40df_ff60, slot as *const c_void),
    (0x1_4047_e560, health as *const c_void),
    (0x1_4006_b1f0, all_values as *const c_void),
    (0x1_410b_2710, place_later as *const c_void),
    (0x1_40fc_e280, record as *const c_void),
    (0x1_40fc_e7d0, speed as *const c_void),
    (0x1_40fc_e5e0, damage as *const c_void),
    (0x1_40ef_f6c0, aim_help as *const c_void),
];

/// What a form is for the game.
pub const IS_ACTOR: u8 = 0x41;
pub const IS_CONE: u8 = 0x47;
const IS_MISSILE: u8 = 0x42;

/// How many people there are, and how many projectiles after them.
pub const PEOPLE: u32 = 3;
pub const THINGS: u32 = 7;

/// The projectile that is always flames.
pub const FLAMES: u32 = 5;

/// People with the numbers from 1, and then projectiles.
pub struct World {
    pub things: Vec<Actor>,
    cells: [Object; 2],
    /// Which of them can still be found.
    present: Vec<bool>,
    _values: Box<[*const c_void; 4]>,
}

pub fn key(index: u32) -> ReferenceKey {
    KeyData::from_ffi(1 << 32 | u64::from(index)).into()
}

pub fn actor_key(index: u32) -> ActorKey {
    KeyData::from_ffi(1 << 32 | u64::from(index)).into()
}

fn index(reference: ReferenceKey) -> usize {
    (index_of(reference) - 1) as usize
}

/// Which thing of the world it is, counted from 1.
pub fn index_of(reference: ReferenceKey) -> u32 {
    reference.data().as_ffi() as u32
}

/// What a thing is called when it is the source of something.
pub fn cause(index: u32) -> Cause {
    Cause { reference: key(index), id: ThreatId(0x100 + index) }
}

pub fn vector(random: &mut Random, size: f32) -> Vec3 {
    Vec3::from_array([(); 3].map(|()| random.between(-size, size)))
}

/// Where a cell says that it is loaded.
const CELL_STATE: usize = 0x44;
const LOADED: u8 = 8;
const CELL_FLAGS: usize = 0x40;
const CELL: usize = 0xb8;

impl World {
    pub fn new(game: &Game, random: &mut Random) -> Self {
        let values: Box<[*const c_void; 4]> = Box::new([value as *const c_void; 4]);
        let mut cells = [Object::new(0x100), Object::new(0x100)];
        for (is_indoors, cell) in (0_u8..).zip(&mut cells) {
            cell.set(CELL_FLAGS, is_indoors);
            cell.set(CELL_STATE, LOADED);
        }
        let things: Vec<_> = (1..=THINGS)
            .map(|index| {
                let mut thing = Actor::new(game, index);
                thing.functions = Box::new([std::ptr::null(); 0x140]);
                let functions = &mut thing.functions;
                functions[0x560 / 8] = velocity as *const c_void;
                functions[0x5b0 / 8] = as_projectile as *const c_void;
                functions[0x638 / 8] = heading as *const c_void;
                functions[0x640 / 8] = is_flames as *const c_void;
                functions[0x6c8 / 8] = gravity as *const c_void;
                functions[0x728 / 8] = eye_heading as *const c_void;
                let functions = functions.as_ptr();
                thing.actor.set(0, functions);
                let is_projectile = index > PEOPLE;
                thing.actor.set(0x1a, if is_projectile { IS_MISSILE } else { IS_ACTOR });
                if !is_projectile {
                    thing.actor.set(VALUES, values.as_ptr());
                }
                thing.actor.set(answer::IS_PROJECTILE, u32::from(is_projectile));
                thing.actor.set(answer::IS_FLAMES, index == FLAMES);
                thing.actor.set(CELL, cells[random.below(2) as usize].address());
                thing
            })
            .collect();
        let mut world = Self { present: vec![true; things.len()], things, cells, _values: values };
        for index in 1..=THINGS {
            world.shuffle(index, random);
        }
        world
    }

    /// Gives a thing another place, and everything else that can change.
    pub fn shuffle(&mut self, index: u32, random: &mut Random) {
        let mut coin = || random.below(2);
        let [has_muzzle, is_striking] = [coin(), u32::from(coin() + coin() > 0)];
        let thing = self.thing_mut(index);
        thing.place(vector(random, 300.0));
        let object = &mut thing.actor;
        let upright = random.below(2) as f32;
        let angles = (vector(random, 3.0) * upright).with_z(random.between(0.0, TAU));
        object.set(0xc0, angles.to_array());
        let speed = [0.0, 0.009, 100.0, 900.0][random.below(4) as usize];
        object.set(answer::VELOCITY, vector(random, speed).to_array());
        object.set(answer::HAS_MUZZLE, has_muzzle);
        object.set(answer::IS_STRIKING, is_striking);
        object.set(answer::MUZZLE, vector(random, 300.0).to_array());
        object.set(answer::WAY, vector(random, 200.0).to_array());
        for (offset, [from, to]) in [
            (answer::GRAVITY, [0.0, 2.0]),
            (answer::AIM_HEADING, [0.0, TAU]),
            (answer::AIM_DOWN, [-1.5, 1.5]),
            (answer::EYE_HEADING, [0.0, TAU]),
            (answer::HEALTH, [1.0, 300.0]),
            (answer::RADIUS, [5.0, 60.0]),
            (answer::HEIGHT, [40.0, 200.0]),
            (answer::FLOAT_HEIGHT, [-10.0, 10.0]),
            (answer::LOOKING, [-1.5, 1.5]),
            (answer::HEADING, [0.0, TAU]),
            (answer::DAMAGE, [0.0, 90.0]),
            (answer::SPELL_DAMAGE, [0.0, 50.0]),
            (answer::REACH, [30.0, 200.0]),
            (answer::DEPTH, [10.0, 60.0]),
            (answer::AIM_HELP, [100.0, 3000.0]),
        ] {
            object.set(offset, random.between(from, to));
        }
    }

    /// Takes a thing out of the world, or only out of its cell.
    pub fn remove(&mut self, index: u32, game: &Game, random: &mut Random) {
        let is_gone = random.below(2) == 0;
        self.present[index as usize - 1] &= !is_gone;
        let thing = self.thing_mut(index);
        if is_gone {
            thing.vanish(game);
        }
        thing.actor.set(CELL, 0_usize);
    }

    /// Puts a thing back into a cell, if it can still be found.
    pub fn restore(&mut self, index: u32) -> bool {
        let cell = self.cells[index as usize % 2].address();
        let is_present = self.present[index as usize - 1];
        let thing = self.thing_mut(index);
        if is_present && thing.actor.get::<usize>(CELL) == 0 {
            thing.actor.set(CELL, cell);
        }
        is_present
    }

    pub fn thing(&self, index: u32) -> &Actor {
        &self.things[index as usize - 1]
    }

    pub fn thing_mut(&mut self, index: u32) -> &mut Actor {
        &mut self.things[index as usize - 1]
    }

    pub fn is_indoors(&self, index: u32) -> bool {
        self.thing(index).actor.get::<usize>(CELL) == self.cells[1].address()
    }

    pub fn place_of(&self, index: u32) -> Vec3 {
        Vec3::from_array(self.thing(index).actor.get(0xd0))
    }

    pub fn get<T: Copy>(&self, index: u32, offset: usize) -> T {
        self.thing(index).actor.get(offset)
    }

    /// The space that somebody takes up.
    pub fn body(&self, index: u32) -> Body {
        let number = |offset| self.get::<f32>(index, offset);
        let (heading, down) = (number(answer::HEADING), number(answer::LOOKING));
        let level = down.cos();
        Body {
            feet: self.place_of(index),
            leaning_head: None,
            facing: Vec3::new(heading.sin() * level, heading.cos() * level, -down.sin()),
            radius: number(answer::RADIUS),
            height: number(answer::HEIGHT),
            is_floating: number(answer::FLOAT_HEIGHT) > 0.0,
        }
    }
}

impl Sources for World {
    fn is_there(&self, source: ReferenceKey) -> bool {
        self.things[index(source)].actor.get::<usize>(CELL) != 0
    }
    fn is_projectile(&self, source: ReferenceKey) -> bool {
        self.things[index(source)].actor.get::<u32>(answer::IS_PROJECTILE) != 0
    }
    fn place(&self, source: ReferenceKey) -> Vec3 {
        Vec3::from_array(self.things[index(source)].actor.get(0xd0))
    }
    fn rotation(&self, source: ReferenceKey) -> Vec3 {
        Vec3::from_array(self.things[index(source)].actor.get(0xc0))
    }
    fn velocity(&self, source: ReferenceKey) -> Vec3 {
        Vec3::from_array(self.things[index(source)].actor.get(answer::VELOCITY))
    }
    fn shooter(&self, projectile: ReferenceKey) -> Option<ReferenceKey> {
        let shooter: u32 = self.things[index(projectile)].actor.get(0x1a8);
        (shooter != 0 && self.present[shooter as usize - 1]).then(|| key(shooter))
    }
    fn muzzle(&self, shooter: ReferenceKey) -> Option<Vec3> {
        let object = &self.things[index(shooter)].actor;
        (object.get::<u32>(answer::HAS_MUZZLE) != 0).then(|| Vec3::from_array(object.get(answer::MUZZLE)))
    }
    fn aim(&self, shooter: ReferenceKey) -> Vec2 {
        let object = &self.things[index(shooter)].actor;
        Vec2::new(object.get(answer::AIM_HEADING), object.get(answer::AIM_DOWN))
    }
    fn is_striking(&self, fighter: ReferenceKey) -> bool {
        self.things[index(fighter)].actor.get::<u32>(answer::IS_STRIKING) != 0
    }
}

/// The numbers of the same things in saves.
pub struct Numbers {
    /// Those that are still in the world.
    present: Vec<bool>,
}

impl Numbers {
    pub fn of(world: &World) -> Self {
        Self { present: world.present.clone() }
    }
}

impl Things for Numbers {
    fn id(&self, reference: ReferenceKey) -> FormId {
        let index = index(reference);
        FormId(if self.present[index] { 0x101 + index as u32 } else { 0 })
    }
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        id.0.checked_sub(0x100).filter(|index| (1..=THINGS).contains(index)).map(key)
    }
    fn actor(&self, id: FormId) -> Option<ActorKey> {
        id.0.checked_sub(0x100).filter(|index| (1..=PEOPLE).contains(index)).map(actor_key)
    }
    fn space(&self, _: FormId) -> Option<Space> {
        unreachable!("threats are in no space")
    }
    fn class(&self, _: Thing) -> Class {
        unreachable!("threats hold on to no other things")
    }
    fn save(&self, _: Thing, _: &mut Saved, _: Clock, _: &mut Writer<'_>) {}
    fn create(&mut self, _: Class) -> Option<Thing> {
        None
    }
    fn load(&mut self, _: Thing, _: &mut Loaded, _: Clock, _: &mut Reader<'_>) -> Result<()> {
        Ok(())
    }
}

/// Lets the game find a thing of the world by its number.
static ADDRESSES: Mutex<Vec<usize>> = Mutex::new(Vec::new());

impl World {
    /// The functions by which the game finds things while it loads.
    pub fn finders(&self) -> [(usize, *const c_void); 2] {
        extern "win64" fn form_by_id(id: u32) -> usize {
            let addresses = ADDRESSES.lock().unwrap_or_else(PoisonError::into_inner);
            id.checked_sub(0x101).and_then(|index| addresses.get(index as usize).copied()).unwrap_or(0)
        }
        extern "win64" fn cast(object: usize) -> usize {
            object
        }
        *ADDRESSES.lock().unwrap_or_else(PoisonError::into_inner) = self.things.iter().map(Actor::address).collect();
        [(0x1_4015_2c90, form_by_id as *const c_void), (0x1_4293_6c62, cast as *const c_void)]
    }
}
