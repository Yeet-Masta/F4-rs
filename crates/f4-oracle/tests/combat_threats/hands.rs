//! What somebody has in their hands: how far they reach with it, and whom they hit.

use std::{
    ffi::c_void,
    ptr,
    sync::{Mutex, PoisonError},
};

use f4_ai::combat::{
    formulas::Range,
    questions::{
        motion::Anticipation,
        reach::{
            Arm, Counting, Hands, Held, Item, Missile, Power, PowerKind, RangeSettings, Ranges, is_in_range,
            uses_bare_hands,
        },
        strikes::{Opponent, StrikeSettings, Striker},
    },
};
use f4_core::{
    formulas::{archery::Bow, combat::Reach},
    random::Random,
};
use f4_forms::{
    equipment::{WeaponKind, WeaponStats},
    explosion::Explosion,
    magic::{Casting, Delivery},
    person::Attack,
    projectile::Projectile,
};
use f4_oracle::game::{Game, game};
use glam::Vec3;
use proptest::prelude::*;

use super::{
    places::WORLD_GRAVITY,
    stage::{Object, Shared, replaced, set_player},
    world::{STAND_INS, World, answer, at, cases, vector},
};

/// Where stand-ins find what they answer, in the memory of a form.
mod about {
    pub const IS_PLAYABLE: usize = 0x300;
    pub const PROJECTILE: usize = 0x308;
    pub const DELIVERY: usize = 0x310;
    pub const CASTING: usize = 0x314;
    pub const CHARGE: usize = 0x318;
    pub const DAMAGE: usize = 0x31c;
    /// Of somebody: their list of things, what they have if they have none, and their size.
    pub const LIST: usize = 0xd80;
    pub const BARE: usize = 0xd88;
    pub const USES_BARE: usize = 0xd98;
    pub const SCALE: usize = 0xd9c;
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
    is_playable: bool = IS_PLAYABLE;
    projectile_of: usize = PROJECTILE;
    delivery: u32 = DELIVERY;
    casting: u32 = CASTING;
    charge: f32 = CHARGE;
    scale: f32 = SCALE;
    uses_bare: bool = USES_BARE;
}

extern "win64" fn nothing() -> usize {
    0
}
/// The strongest effect of magic, which has its projectile where the magic has it here.
extern "win64" fn effect(magic: usize) -> usize {
    magic
}
unsafe extern "win64" fn damage_of(magic: usize, visitor: *mut f32) {
    // SAFETY: magic of the test, and the visitor has the sum at 8.
    unsafe { *visitor.byte_add(8) += at::<f32>(magic, about::DAMAGE) };
}
/// The list of what somebody holds is a part of their process, which is somebody here.
unsafe extern "win64" fn list(process: usize) -> usize {
    // SAFETY: the test puts somebody's address there.
    unsafe { at(at(process, 0x80), about::LIST) }
}
unsafe extern "win64" fn bare(person: usize, item: *mut [usize; 2]) -> *mut [usize; 2] {
    // SAFETY: somebody of the test, and the game gives room for the result.
    unsafe { item.write(at(person, about::BARE)) };
    item
}
/// How far somebody hits with a weapon: a number that depends on that.
unsafe extern "win64" fn accurate_range(_person: usize, _target: usize, item: *const [usize; 2]) -> f32 {
    // SAFETY: a thing of the test.
    unsafe { at((*item)[0], about::CHARGE) }
}
extern "win64" fn weapon_damage() -> f32 {
    WEAPON_DAMAGE
}
const WEAPON_DAMAGE: f32 = 17.0;
const BODIES: f32 = 55.0;
extern "win64" fn bodies() -> f32 {
    BODIES
}

const FUNCTIONS: [(usize, *const c_void); 13] = [
    (0x1_4034_c870, projectile_of as *const c_void),
    (0x1_4007_8040, effect as *const c_void),
    (0x1_4007_93b0, damage_of as *const c_void),
    (0x1_40e7_ace0, effect as *const c_void),
    (0x1_4002_44d0, nothing as *const c_void),
    (0x1_40e7_ad00, list as *const c_void),
    (0x1_40df_fd80, bare as *const c_void),
    (0x1_410b_1da0, uses_bare as *const c_void),
    (0x1_403f_8540, scale as *const c_void),
    (0x1_4124_03e0, accurate_range as *const c_void),
    (0x1_4065_f2f0, weapon_damage as *const c_void),
    (0x1_410a_e940, bodies as *const c_void),
    (0x1_4055_89d0, nothing as *const c_void),
];

const KINDS: [Option<WeaponKind>; 13] = [
    None,
    Some(WeaponKind::HandToHand),
    Some(WeaponKind::OneHandSword),
    Some(WeaponKind::Dagger),
    Some(WeaponKind::OneHandAxe),
    Some(WeaponKind::Mace),
    Some(WeaponKind::TwoHandSword),
    Some(WeaponKind::TwoHandAxe),
    Some(WeaponKind::Bow),
    Some(WeaponKind::Staff),
    Some(WeaponKind::Gun),
    Some(WeaponKind::Grenade),
    Some(WeaponKind::Mine),
];

const DELIVERIES: [Delivery; 5] =
    [Delivery::Caster, Delivery::Touched, Delivery::Aimed, Delivery::TargetActor, Delivery::TargetLocation];
const CASTINGS: [Casting; 3] = [Casting::AsLongAsWorn, Casting::OnceStarted, Casting::WhileHeld];

/// What ours has of a thing.
enum Ours {
    Weapon(Box<WeaponStats>),
    Magic(PowerKind),
    Worn,
    Ammo,
    Other,
}

/// A thing in both programs.
struct Thing {
    ours: Ours,
    record: Projectile,
    explosion: Option<Explosion>,
    has_missile: bool,
    delivery: usize,
    casting: usize,
    hostile_effects: i32,
    has_power: bool,
    form: Object,
    /// The data of a weapon with parts, which then counts in the place of that of its form.
    instance: Option<Object>,
    _parts: Vec<Object>,
}

/// The functions of a form.
fn form_functions() -> Box<[*const c_void; 0x100]> {
    let mut functions = Box::new([ptr::null(); 0x100]);
    functions[0x170 / 8] = is_playable as *const c_void;
    functions[0x198 / 8] = nothing as *const c_void;
    functions[0x348 / 8] = casting as *const c_void;
    functions[0x358 / 8] = delivery as *const c_void;
    functions[0x3c0 / 8] = charge as *const c_void;
    functions
}

/// Some projectile, how it explodes, and both as the game has them.
fn any_projectile(random: &mut Random) -> (Projectile, Option<Explosion>, [Object; 2]) {
    let record = Projectile {
        flags: [
            Projectile::MISSILE,
            Projectile::GRENADE,
            Projectile::BEAM,
            Projectile::FLAMES,
            Projectile::ARROW | Projectile::HITS_AT_ONCE,
        ][random.below(5) as usize],
        gravity: [0.0, random.between(0.1, 2.0)][random.below(2) as usize],
        speed: random.between(100.0, 9000.0),
        range: random.between(100.0, 9000.0),
        ..Projectile::default()
    };
    let inner_radius = random.between(10.0, 200.0);
    let explosion = (random.below(2) == 0).then(|| Explosion {
        inner_radius,
        outer_radius: inner_radius + random.between(0.0, 3000.0),
        ..Explosion::default()
    });
    let mut their_explosion = Object::new(0x180);
    if let Some(explosion) = &explosion {
        their_explosion.set(0x124, [explosion.inner_radius, explosion.outer_radius]);
    }
    let mut their_record = Object::new(0x180);
    their_record.set(0xc0, record.flags);
    their_record.set(0xc4, [record.gravity, record.speed, record.range]);
    their_record.set(0xe8, if explosion.is_some() { their_explosion.address() } else { 0 });
    (record, explosion, [their_record, their_explosion])
}

impl Thing {
    fn new(random: &mut Random, functions: *const *const c_void) -> Self {
        let (record, explosion, [their_record, their_explosion]) = any_projectile(random);
        let has_missile = random.below(4) > 0;
        let missile = if has_missile { their_record.address() } else { 0 };

        let (delivery, casting) = (random.below(5) as usize, random.below(3) as usize);
        let hostile_effects = random.below(3) as i32 - 1;
        let has_power = random.below(4) > 0;
        let kind = random.below(13) as usize;
        let mut form = Object::new(0x320);
        form.set(0, functions);
        form.set(about::IS_PLAYABLE, random.below(2));
        form.set(about::PROJECTILE, missile);
        form.set(about::DELIVERY, delivery as u32);
        form.set(about::CASTING, casting as u32);
        form.set(about::CHARGE, random.between(0.0, 5000.0));
        form.set(about::DAMAGE, random.between(-5.0, 50.0));
        // As magic: how many effects are hostile, and what flies.
        form.set(0xb0, hostile_effects);
        form.set(0xe0, missile);
        let mut parts = vec![their_explosion, their_record];
        let mut instance = None;
        let (number, ours) = match random.below(10) {
            0 => (0x18_u8, Ours::Magic(PowerKind::Enchantment)),
            1 => (0x19, Ours::Magic(PowerKind::Cast)),
            2 => (0x1a, Ours::Magic(PowerKind::Cast)),
            3 => (0x1d, Ours::Worn),
            4 => (0x2c, Ours::Ammo),
            5 => (0x20, Ours::Other),
            _ => {
                let stats = |random: &mut Random| WeaponStats {
                    kind: KINDS[kind],
                    reach: random.between(0.2, 3.0),
                    speed: random.between(0.3, 1.5),
                    range: [random.between(0.0, 100.0), random.between(100.0, 8000.0)],
                    out_of_range_factor: [0.0, 0.5][random.below(2) as usize],
                    flags: random.number(),
                    ..WeaponStats::default()
                };
                let mut counting = stats(random);
                form.set(0x260, [counting.speed, counting.reach]);
                form.set(0x26c, counting.range[1]);
                form.set(0x278, counting.out_of_range_factor);
                form.set(0x2a8, counting.flags);
                form.set(0x2cf, kind as i8 - 1);
                // The staff's magic is a form of its own, like this one, whose place is taken by other things here.
                let mut power = Object::new(0x320);
                for offset in (0..0x320).step_by(8) {
                    power.set(offset, form.get::<u64>(offset));
                }
                power.set(0x1a, 0x18_u8);
                power.set(0xb0, hostile_effects);
                form.set(0xd0, if has_power { power.address() } else { 0 });
                parts.push(power);
                if random.below(2) == 0 {
                    counting = stats(random);
                    let mut data = Object::new(0x140);
                    data.set(8, 1000_u32);
                    data.set(0xc8, [counting.speed, counting.reach]);
                    data.set(0xd4, counting.range[1]);
                    data.set(0xe0, counting.out_of_range_factor);
                    data.set(0x110, counting.flags);
                    instance = Some(data);
                }
                (0x2b, Ours::Weapon(Box::new(counting)))
            }
        };
        form.set(0x1a, number);
        Self {
            ours,
            record,
            explosion,
            has_missile,
            delivery,
            casting,
            hostile_effects,
            has_power,
            form,
            instance,
            _parts: parts,
        }
    }

    fn address(&self) -> [usize; 2] {
        [self.form.address(), self.instance.as_ref().map_or(0, Object::address)]
    }

    fn held(&self) -> Held<'_> {
        let missile = self.has_missile.then_some(Missile { record: &self.record, explosion: self.explosion.as_ref() });
        let power = |kind| Power {
            kind,
            delivery: Some(DELIVERIES[self.delivery]),
            casting: Some(CASTINGS[self.casting]),
            charge_seconds: self.form.get(about::CHARGE),
            missile,
            is_hostile: self.hostile_effects > 0,
            damage: self.form.get(about::DAMAGE),
        };
        let item = match &self.ours {
            Ours::Weapon(stats) => {
                Item::Weapon(Arm { stats, missile, power: self.has_power.then(|| power(PowerKind::Enchantment)) })
            }
            Ours::Magic(kind) => Item::Magic(power(*kind)),
            Ours::Worn => Item::Worn,
            Ours::Ammo => Item::Ammo,
            Ours::Other => Item::Other,
        };
        Held { item, is_playable: self.form.get::<u32>(about::IS_PLAYABLE) != 0 }
    }
}

/// How far somebody hits with something, if that matters.
fn hit_range(things: &[&Thing], item: &Item<'_>) -> f32 {
    let Item::Weapon(Arm { stats, .. }) = item else { return f32::MAX };
    if !matches!(stats.kind, Some(WeaponKind::Bow | WeaponKind::Gun)) {
        return f32::MAX;
    }
    let is_it = |thing: &&&Thing| matches!(&thing.ours, Ours::Weapon(own) if ptr::eq(&raw const **own, *stats));
    things.iter().find(is_it).unwrap().form.get(about::CHARGE)
}

/// Somebody with things in their hands.
struct Holder {
    person: Object,
    _process: Object,
    _list: Vec<[usize; 5]>,
    _array: Object,
}

impl Holder {
    fn new(held: &[Thing], bare: &Thing, uses_bare: bool, scale: f32) -> Self {
        let (mut person, mut process, mut array) = (Object::new(0xe00), Object::new(0x100), Object::new(0x20));
        let list: Vec<_> = held.iter().map(|thing| [thing.address()[0], thing.address()[1], 0, 0, 0]).collect();
        array.set(0, list.as_ptr());
        array.set(0x10, list.len() as u32);
        process.set(0x80, person.address());
        person.set(0x1a, super::world::IS_ACTOR);
        person.set(0x300, process.address());
        person.set(about::LIST, array.address());
        person.set(about::BARE, bare.address());
        person.set(about::USES_BARE, u32::from(uses_bare));
        person.set(about::SCALE, scale);
        Self { person, _process: process, _list: list, _array: array }
    }
}

/// Sets how fast things fall in the world, and gives ours with the same.
pub fn set_fall(game: &Game, random: &mut Random) -> f32 {
    let fall = random.between(300.0, 900.0);
    // SAFETY: a number in the image.
    unsafe { *game.global::<f32>(WORLD_GRAVITY) = fall };
    fall
}

proptest! {
    #![proptest_config(cases(10_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn ranges_of_things(seed: u32, count in 0_usize..5) {
        type OfItem = unsafe extern "win64" fn(usize, *const [usize; 2], *mut [f32; 2], usize);
        type Farthest = unsafe extern "win64" fn(usize, *const [usize; 2], usize) -> f32;
        type Accurate = unsafe extern "win64" fn(usize, usize, *const [usize; 2]) -> f32;
        type Damage = unsafe extern "win64" fn(usize, *const [usize; 2], usize, usize) -> f32;
        type Asks = unsafe extern "win64" fn(*const [usize; 2]) -> bool;
        type OfPerson = unsafe extern "win64" fn(usize, usize) -> f32;
        type AsksPerson = unsafe extern "win64" fn(usize) -> bool;

        let mut game = game();
        let mut random = Random::new(seed);
        let random = &mut random;
        let mut shared = Shared::default();
        let varied = if seed.is_multiple_of(2) { seed } else { 0 };
        let settings: RangeSettings = shared.vary(&game, varied);
        let (reach, bow): (Reach, Bow) = (shared.vary(&game, varied), shared.vary(&game, 0));
        let functions = form_functions();
        let things: Vec<_> = (0..count).map(|_| Thing::new(random, functions.as_ptr())).collect();
        // Bare hands are always a weapon.
        let bare = loop {
            let thing = Thing::new(random, functions.as_ptr());
            if matches!(thing.ours, Ours::Weapon(_)) {
                break thing;
            }
        };
        let (uses_bare, scale) = (random.below(2) == 0, random.between(0.5, 2.0));
        let holder = Holder::new(&things, &bare, uses_bare, scale);
        let Ours::Weapon(stats) = &bare.ours else { unreachable!() };
        let ranges = Ranges {
            settings: &settings,
            reach: &reach,
            bow: &bow,
            world_fall: set_fall(&game, random),
            scale,
            bare_reach: stats.reach,
        };
        let held: Vec<_> = things.iter().map(Thing::held).collect();
        let hands = Hands { held: &held, bare: bare.held(), uses_bare };
        let all: Vec<_> = things.iter().chain([&bare]).collect();
        let person = holder.person.address();

        /// The functions for all things in somebody's hands, and what counts for each.
        const OF_PERSON: [(usize, Counting); 5] = [
            (0x1_410b_82a0, Counting::Offensive),
            (0x1_410b_8320, Counting::Melee),
            (0x1_410b_8360, Counting::Physical),
            (0x1_410b_83a0, Counting::Primary),
            (0x1_410b_83e0, Counting::Shown),
        ];
        // SAFETY: the signatures of the originals, and things that have what these look at.
        unsafe {
            let of_item: OfItem = game.function(0x1_410b_7a30);
            let farthest: Farthest = game.function(0x1_410b_7eb0);
            let accurate: Accurate = game.function(0x1_410b_7ee0);
            let damage: Damage = game.function(0x1_410b_7f70);
            let offensive: Asks = game.function(0x1_410b_8170);
            let secondary: Asks = game.function(0x1_410b_8260);
            let of_person = OF_PERSON.map(|(address, counting)| (game.function::<OfPerson>(address), counting));
            let accurately: OfPerson = game.function(0x1_410b_82e0);
            let wanted: OfPerson = game.function(0x1_410b_84e0);
            let strikes: AsksPerson = game.function(0x1_410b_1e70);
            let casts: AsksPerson = game.function(0x1_410b_1ef0);
            let shoots: AsksPerson = game.function(0x1_410b_2080);
            replaced(&mut game, &FUNCTIONS, || -> Result<(), TestCaseError> {
                let nothing = ([0; 2], Item::Nothing);
                for (theirs, item) in all.iter().map(|thing| (thing.address(), thing.held().item)).chain([nothing]) {
                    let mut range = [0.0; 2];
                    of_item(person, &theirs, &mut range, 0);
                    let ours = ranges.of(&item);
                    prop_assert_eq!(ours, Range { min: range[0], max: range[1] }, "{:?}", item);
                    prop_assert_eq!(ours.max, farthest(person, &theirs, 0));
                    let limit = hit_range(&all, &item);
                    prop_assert_eq!(if ours.max < limit { ours.max } else { limit }, accurate(person, 0, &theirs));
                    prop_assert_eq!(item.damage_per_second(weapon_damage_here), damage(person, &theirs, 0, 0));
                    if theirs[0] != 0 {
                        prop_assert_eq!(item.is_offensive(), offensive(&theirs), "{:?}", item);
                        prop_assert_eq!(item.is_secondary(), secondary(&theirs));
                    }
                }
                for (theirs, counting) in of_person {
                    let ours = ranges.farthest(&hands, counting, BODIES, |_| f32::MAX);
                    prop_assert_eq!(ours, theirs(person, 0), "{:?} {:?}", counting, hands);
                }
                let ours = ranges.farthest(&hands, Counting::Offensive, BODIES, |item| hit_range(&all, item));
                prop_assert_eq!(ours, accurately(person, 0));
                prop_assert_eq!(ranges.wanted(&hands, BODIES), wanted(person, 0));
                prop_assert_eq!(
                    (hands.strike(), hands.cast(), hands.shoot()),
                    (strikes(person), casts(person), shoots(person))
                );
                Ok(())
            })?;
        }
    }
}

fn weapon_damage_here() -> f32 {
    WEAPON_DAMAGE
}

/// People who could be hit, and whom the game asks about them.
mod opponent {
    /// Whether somebody is dead, is there to be seen, and is an enemy.
    pub const IS_DEAD: usize = 0xd80;
    pub const IS_SHOWN: usize = 0xd84;
    pub const IS_HOSTILE: usize = 0xd88;
    /// How much the game helps the player to aim.
    pub const AIM_HELP: usize = 0xd8c;
    pub const IS_MOUNTED: usize = 0xd90;
    pub const HAS_AIM_TARGET: usize = 0xd94;
    pub const EYES: usize = 0xd98;
}

unsafe extern "win64" fn is_dead(person: usize, _essential_too: bool) -> bool {
    // SAFETY: somebody of the test.
    unsafe { at::<u32>(person, opponent::IS_DEAD) != 0 }
}
unsafe extern "win64" fn model(person: usize) -> usize {
    // SAFETY: as above.
    unsafe { at::<u32>(person, opponent::IS_SHOWN) as usize }
}
unsafe extern "win64" fn is_hostile(person: usize, _to: usize) -> bool {
    // SAFETY: as above.
    unsafe { at::<u32>(person, opponent::IS_HOSTILE) != 0 }
}
unsafe extern "win64" fn is_mounted(person: usize) -> bool {
    // SAFETY: as above.
    unsafe { at::<u32>(person, opponent::IS_MOUNTED) != 0 }
}
unsafe extern "win64" fn help_to_aim(
    player: usize,
    _target: usize,
    _node: usize,
    heading: *mut f32,
    _pitch: *mut f32,
) -> bool {
    // SAFETY: as above, and the game gives room for the result.
    unsafe { heading.write(at(player, opponent::AIM_HELP)) };
    true
}
/// Whom the game helps the player to aim at. It only looks whether there is somebody.
unsafe extern "win64" fn aim_target(player: usize, target: *mut usize) -> *mut usize {
    // SAFETY: as above.
    unsafe {
        if at::<u32>(player, opponent::HAS_AIM_TARGET) != 0 {
            *((player + 0x28) as *mut u32) += 1;
            target.write(player);
        }
    }
    target
}
unsafe extern "win64" fn eyes(
    person: usize,
    _stance: usize,
    place: *const [f32; 3],
    _rotation: usize,
    eyes: *mut [f32; 3],
) {
    // SAFETY: as above.
    unsafe {
        let offset = Vec3::from_array(at(person, opponent::EYES));
        eyes.write((Vec3::from_array(*place) + offset).to_array());
    }
}
unsafe extern "win64" fn rotation(person: usize, rotation: *mut [f32; 3]) -> *mut [f32; 3] {
    // SAFETY: as above.
    unsafe { rotation.write(at(person, 0xc0)) };
    rotation
}
/// Where somebody has their attack.
extern "win64" fn attack_of(person: usize) -> usize {
    person + CURRENT_ATTACK
}
const CURRENT_ATTACK: usize = 0xda8;
unsafe extern "win64" fn current_weapon(_person: usize, weapon: *mut [usize; 2]) -> *mut [usize; 2] {
    // SAFETY: as above.
    unsafe { weapon.write([0; 2]) };
    weapon
}
unsafe extern "win64" fn weapon_reach(person: usize) -> f32 {
    // SAFETY: as above.
    unsafe { at(person, answer::REACH) }
}
unsafe extern "win64" fn place_of(thing: usize, place: *mut [f32; 3]) -> usize {
    // SAFETY: as above.
    unsafe { place.write(at(thing, 0xd0)) };
    place as usize
}
unsafe extern "win64" fn distance_squared(one: *const [f32; 3], other: *const [f32; 3]) -> f32 {
    // SAFETY: both places that `place_of` has filled.
    unsafe { (Vec3::from_array(*one) - Vec3::from_array(*other)).length_squared() }
}
/// Something that stands in the way of the player, who sees nobody through it.
static OBSTACLE: Mutex<Option<usize>> = Mutex::new(None);
unsafe extern "win64" fn is_free(
    _who: usize,
    _start: usize,
    _end: usize,
    _layers: u64,
    _place: usize,
    hit: *mut usize,
    _part: usize,
) -> bool {
    let obstacle = *OBSTACLE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(obstacle) = obstacle {
        // SAFETY: the game gives room for the result.
        unsafe { hit.write(obstacle) };
    }
    obstacle.is_none()
}
unsafe extern "win64" fn part_of_body(person: usize, place: *mut [f32; 3], _part: u32) -> *mut [f32; 3] {
    // SAFETY: as above.
    unsafe { place.write(at(person, 0xd0)) };
    place
}

/// Where the game has its lists of people with the handles of those who are near, V.A.T.S., and what collides with what.
mod singletons {
    pub const LISTS: usize = 0x1_458c_ee98;
    pub const HANDLES: usize = 0x40;
    pub const V_A_T_S: usize = 0x1_458e_2a30;
    pub const LAYERS: usize = 0x1_458e_0ad8;
}

const STRIKE_FUNCTIONS: [(usize, *const c_void); 18] = [
    (0x1_410b_9200, nothing as *const c_void),
    (0x1_410b_2450, super::world::place_later as *const c_void),
    (0x1_4002_4370, is_mounted as *const c_void),
    (0x1_40d9_1080, is_hostile as *const c_void),
    (0x1_40ef_e680, help_to_aim as *const c_void),
    (0x1_40ef_e5b0, aim_target as *const c_void),
    (0x1_41c9_3980, nothing as *const c_void),
    (0x1_40db_8e40, nothing as *const c_void),
    (0x1_40e0_4e40, eyes as *const c_void),
    (0x1_40d7_0650, rotation as *const c_void),
    (0x1_40da_75d0, nothing as *const c_void),
    (0x1_40e0_0290, attack_of as *const c_void),
    (0x1_40df_fd20, current_weapon as *const c_void),
    (0x1_410a_eac0, weapon_reach as *const c_void),
    (0x1_4040_bcb0, place_of as *const c_void),
    (0x1_4039_0da0, distance_squared as *const c_void),
    (0x1_410b_8e40, is_free as *const c_void),
    (0x1_40e0_f2c0, nothing as *const c_void),
];

proptest! {
    #![proptest_config(cases(10_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn blows_hit_the_same(seed: u32, has_target: bool, strikes_as_player: bool) {
        type Facing = unsafe extern "win64" fn(usize, f32, usize) -> usize;
        type Within = unsafe extern "win64" fn(usize, usize, usize, f32, *mut f32, bool) -> bool;
        type WillHit = unsafe extern "win64" fn(usize, usize) -> bool;

        let mut game = game();
        let mut random = Random::new(seed);
        let random = &mut random;
        let mut shared = Shared::default();
        let settings: StrikeSettings = shared.vary(&game, if seed.is_multiple_of(2) { seed } else { 0 });
        // Another test may have left other numbers for where people will be.
        let _: Anticipation = shared.vary(&game, 0);
        let heights = game.settings::<f4_ai::combat::questions::distances::HeightSettings>(0);
        let mut world = World::new(&game, random);
        let (attacker, player) = (2, if strikes_as_player { 2 } else { 1 });
        set_player(&game, world.thing(player).address());
        let attack = Attack {
            flags: random.number(),
            attack_angle: random.between(-90.0, 90.0),
            strike_angle: random.between(5.0, 90.0),
            ..Attack::default()
        };
        let mut their_attack = Object::new(0x80);
        their_attack.set(0x28, attack.flags);
        their_attack.set(0x2c, [attack.attack_angle, attack.strike_angle]);
        let has_attack = random.below(3) > 0;
        let attack_address = if has_attack { their_attack.address() } else { 0 };
        for index in 1..=7 {
            let place = vector(random, 120.0);
            let thing = world.thing_mut(index);
            thing.place(place);
            thing.functions[0x600 / 8] = is_dead as *const c_void;
            thing.functions[0x460 / 8] = model as *const c_void;
            thing.functions[0x458 / 8] = nothing as *const c_void;
            thing.functions[0x898 / 8] = part_of_body as *const c_void;
            let object = &mut thing.actor;
            object.set(0x1a, super::world::IS_ACTOR);
            object.set(opponent::IS_DEAD, u32::from(random.below(4) == 0));
            object.set(opponent::IS_SHOWN, u32::from(random.below(5) > 0));
            object.set(opponent::IS_HOSTILE, random.below(2));
            object.set(opponent::AIM_HELP, random.between(-0.5, 0.5));
            object.set(opponent::IS_MOUNTED, u32::from(random.below(4) == 0));
            object.set(opponent::HAS_AIM_TARGET, random.below(2));
            object.set(opponent::EYES, vector(random, 10.0).to_array());
            object.set(CURRENT_ATTACK, attack_address);
            object.set(0x380, if has_target { 3_u32 } else { 0 });
        }

        let get = |index, offset| world.get::<u32>(index, offset) != 0;
        let (address, is_mounted) = (world.thing(attacker).address(), get(attacker, opponent::IS_MOUNTED));
        let has_help = strikes_as_player && !is_mounted && get(attacker, opponent::HAS_AIM_TARGET);
        let striker = Striker {
            eyes: world.place_of(attacker) + Vec3::from_array(world.get(attacker, opponent::EYES)),
            heading: world.get::<[f32; 3]>(attacker, 0xc0)[2],
            aim_help: if has_help { world.get(attacker, opponent::AIM_HELP) } else { 0.0 },
            attack: has_attack.then_some(&attack),
        };
        let standing = |index| f4_ai::combat::questions::distances::Standing {
            height: world.get(index, answer::HEIGHT),
            posture: if world.get::<f32>(index, answer::FLOAT_HEIGHT) > 0.0 {
                f4_ai::combat::questions::distances::Posture::Floating
            } else {
                f4_ai::combat::questions::distances::Posture::Standing
            },
            ..f4_ai::combat::questions::distances::Standing::at(world.place_of(index))
        };
        let depth = |index| world.get::<f32>(index, answer::DEPTH);
        let opponent = |index| Opponent {
            who: index,
            place: world.place_of(index),
            distance_squared: heights.melee_distance_squared(&standing(attacker), &standing(index)),
            extents: depth(index) + depth(attacker),
            is_dead: get(index, opponent::IS_DEAD),
            is_hostile: get(index, opponent::IS_HOSTILE),
        };

        // Who is near: everybody but the player.
        let near: Vec<u32> = (1..=7).filter(|&index| index != player).collect();
        let mut lists = Object::new(0x200);
        lists.set(singletons::HANDLES, near.as_ptr());
        lists.set(singletons::HANDLES + 0x10, near.len() as u32);
        let vats = Object::new(0x400);
        // SAFETY: the game has pointers to its lists there.
        unsafe {
            *game.global::<usize>(singletons::LISTS) = lists.address();
            *game.global::<usize>(singletons::V_A_T_S) = vats.address();
            *game.global::<usize>(singletons::LAYERS) = vats.address();
        }
        let obstacle = match random.below(3) {
            0 => None,
            1 => Some(world.thing(3).address()),
            _ => Some(address),
        };
        *OBSTACLE.lock().unwrap_or_else(PoisonError::into_inner) = obstacle;

        let (range, target, factor) = (random.between(20.0, 200.0), 3, random.between(0.5, 2.0));
        let is_striking = random.below(2) == 0;
        let mut offset = 0.0;
        let functions = [&STAND_INS[..], &STRIKE_FUNCTIONS].concat();
        // SAFETY: the signatures of the originals, and people who have what these look at.
        let (facing, is_within, will_hit) = unsafe {
            let facing: Facing = game.function(0x1_410a_e1c0);
            let within: Within = game.function(0x1_410b_04d0);
            let will_hit: WillHit = game.function(0x1_410a_e6b0);
            replaced(&mut game, &functions, || {
                let target = world.thing(target).address();
                (
                    facing(address, range, attack_address),
                    within(address, target, attack_address, factor, &mut offset, is_striking),
                    will_hit(address, target),
                )
            })
        };
        let ours = striker.offset(world.place_of(target), is_striking);
        prop_assert!((ours - offset).abs() <= 1e-3, "{ours} {offset}");
        prop_assert_eq!(settings.hits(&striker, offset, factor, get(target, opponent::IS_DEAD)), is_within);

        let counts = |index: &u32| {
            *index != attacker && get(*index, opponent::IS_SHOWN) && (strikes_as_player || !get(*index, opponent::IS_DEAD))
        };
        let own_target = (has_target && !strikes_as_player).then(|| opponent(3));
        let others = near.iter().copied().filter(counts).map(opponent);
        let the_player = (!strikes_as_player).then(|| opponent(player));
        let reach = settings.reach(range, is_mounted);
        let found = settings.facing(&striker, reach, own_target, others, the_player);
        // The player does not hit whom they do not see.
        let is_seen = |who: &u32| {
            !strikes_as_player || obstacle.is_none_or(|obstacle| obstacle == world.thing(*who).address())
        };
        let found = found.filter(is_seen).map_or(0, |who| world.thing(who).address());
        prop_assert_eq!(found, facing);

        // For hardly any time, everybody stays where they are.
        let stays = settings.expected_time() < 0.0167;
        let way = |index| if stays { Vec3::ZERO } else { Vec3::from_array(world.get(index, answer::WAY)) };
        let later = |index| world.place_of(index) + way(index);
        let distances = [
            (world.place_of(attacker) - world.place_of(target)).length_squared(),
            (later(attacker) - later(target)).length_squared(),
        ];
        let ours = world.get::<u32>(attacker, answer::IS_STRIKING) != 0
            && settings.will_hit(
                &striker,
                world.place_of(target),
                get(target, opponent::IS_DEAD),
                world.get(attacker, answer::REACH),
                depth(attacker) + depth(target),
                distances,
            );
        prop_assert_eq!(ours, will_hit);
    }
}

#[test]
fn being_near_enough_is_a_matter_of_squares() {
    assert!(is_in_range(24.9, 3.0, 2.0) && !is_in_range(25.0, 3.0, 2.0));
}

#[test]
#[ignore = "needs the game's executable"]
fn bare_hands_need_an_empty_slot() {
    const USES_BARE: usize = 0x1_410b_1da0;
    /// Where a weapon has the part that knows its slot, and that the function that gives it.
    const SLOT_OF: usize = 0xf0;
    const SLOT: usize = 0x38;
    unsafe extern "win64" fn slot_of(part: usize) -> usize {
        // SAFETY: a weapon of the test, which has its slot behind that.
        unsafe { at(part, 8) }
    }
    unsafe extern "win64" fn in_slot(process: usize, item: *mut [usize; 2], _slot: usize) -> *mut [usize; 2] {
        // SAFETY: a process of the test, which has the thing there, and room for the result.
        unsafe { item.write([at(process, 0x80), 0]) };
        item
    }

    let mut game = game();
    for (has_slot, has_process, is_empty) in
        [(true, true, true), (true, true, false), (true, false, true), (false, true, true)]
    {
        let (mut weapon, mut functions) = (Object::new(0x110), Object::new(0x40));
        let (mut person, mut process) = (Object::new(0xe00), Object::new(0x100));
        functions.set(SLOT, slot_of as *const c_void);
        weapon.set(SLOT_OF, functions.address());
        weapon.set(SLOT_OF + 8, if has_slot { functions.address() } else { 0 });
        process.set(0x80, if is_empty { 0 } else { weapon.address() });
        person.set(0x300, if has_process { process.address() } else { 0 });
        person.set(about::BARE, [weapon.address(), 0]);
        // SAFETY: the signature is that of the original, for somebody who has what it looks at.
        let theirs = unsafe {
            let uses_bare = game.function::<unsafe extern "win64" fn(usize) -> bool>(USES_BARE);
            let functions = [(0x1_40df_fd80, bare as *const c_void), (0x1_40e2_bf70, in_slot as *const c_void)];
            replaced(&mut game, &functions, || uses_bare(person.address()))
        };
        // Who is so far away that they have no process has nothing in any slot that one could ask for.
        let slot = (has_slot && has_process).then_some(());
        assert_eq!(uses_bare_hands(slot, |()| is_empty), theirs);
    }
}
