//! Every kind of aim, through many steps: both sides have to find the same place, ask the same, and save the same.

use std::{
    ffi::c_void,
    ptr,
    sync::{
        MutexGuard,
        atomic::{AtomicUsize, Ordering},
    },
};

use f4_ai::combat::{
    aim::{Aim, AimFlags, AimSettings, Aims, Goal, Manner, Moment, Purpose, Rank, Shot, is_line_clear},
    controller::{AimKey, Choice, Class},
};
use f4_core::random::Random;
use f4_forms::{FormId, Link};
use f4_oracle::game::{Game, game};
use f4_world::{ReferenceKey, time::Clock};
use glam::Vec3;
use proptest::prelude::*;

use super::{
    buffers::{FIRST, Loading, Names, Saving, cases, form, our_load, our_save, prepare},
    stage::{Object, replaced, set_time},
    world::{
        PROJECTILE, Stage, THING, World, aimer, are_close, is_close, leans, reference, scene, settings, stand_ins,
        take_notes,
    },
};

/// The names of the classes, and where the game has their virtual functions.
const CLASSES: [(&str, usize); 6] = [
    ("CombatAimController", 0x1_42d5_91a8),
    ("CombatTrackTargetAimController", 0x1_42d5_9258),
    ("CombatMeleeAimController", 0x1_42d5_9308),
    ("CombatProjectileAimController", 0x1_42d5_93b8),
    ("CombatDisableAimController", 0x1_42d5_9468),
    ("CombatMatchTargetAimController", 0x1_42d5_9518),
];
const SHOOTS: usize = 3;
const DISABLES: usize = 4;

/// Virtual functions.
mod slot {
    pub const SAVE: usize = 0x18;
    pub const LOAD: usize = 0x20;
    pub const HIT_REFERENCE: usize = 0x28;
    pub const HIT_TARGET_AT: usize = 0x30;
    pub const HIT_TARGET: usize = 0x38;
    pub const HIT_TARGET_AT_NOW: usize = 0x40;
    pub const HIT_TARGET_NOW: usize = 0x48;
    pub const CAN_HIT: usize = 0x50;
    pub const HIT_PLACE: usize = 0x58;
    pub const UPDATE: usize = 0x68;
}

/// The data of an aim in a save.
fn made_up(class: usize, random: &mut Random) -> Vec<u8> {
    let mut data = Vec::new();
    let numbers = |count: usize, size: f32, data: &mut Vec<u8>, random: &mut Random| {
        (0..count).for_each(|_| data.extend(random.between(-size, size).to_le_bytes()));
    };
    numbers(3, 900.0, &mut data, random);
    // Nothing of its own, the target of the fighter, the player, or a thing.
    let target = random.below(4);
    data.extend(form(if target == 0 { 0 } else { FIRST + target }));
    data.extend(random.below(7).to_le_bytes());
    data.extend(random.below(7).to_le_bytes());
    data.extend((random.below(3) << 8 | random.below(3)).to_le_bytes());
    let mut flags = random.below(1 << 16);
    // Most aims count.
    flags &= !(AimFlags::DISABLED | AimFlags::INACTIVE).bits() | random.number();
    if class == DISABLES {
        flags |= random.below(4) << 30;
    }
    data.extend(flags.to_le_bytes());
    let time = |random: &mut Random| match random.below(5) {
        0 => f32::MIN,
        1 => 0.0,
        _ => -random.between(0.0, 3.0),
    };
    data.extend(time(random).to_le_bytes());
    data.extend(random.between(0.0, 1.0).to_le_bytes());
    if matches!(class, 1 | 2) {
        let distance = if random.below(3) == 0 { f32::MAX } else { random.between(0.0, 2000.0) };
        data.extend(distance.to_le_bytes());
        data.push(random.below(2) as u8);
    }
    if class == 2 {
        data.extend(random.between(0.0, 1500.0).to_le_bytes());
    }
    if class == SHOOTS {
        data.extend(form(if random.below(4) == 0 { 0 } else { PROJECTILE }));
        let speed = if random.below(3) == 0 { f32::MAX } else { random.between(300.0, 6000.0) };
        data.extend(speed.to_le_bytes());
        data.extend([0.0_f32, 90.0, 300.0][random.below(3) as usize].to_le_bytes());
        data.extend(random.between(0.0, 0.5).to_le_bytes());
        numbers(3, 900.0, &mut data, random);
        data.extend([0_u8; 8]);
        numbers(1, 3.0, &mut data, random);
        numbers(2, 0.7, &mut data, random);
        numbers(6, 900.0, &mut data, random);
        numbers(6, 40.0, &mut data, random);
        data.extend([0.0_f32, random.between(0.0, 1.5)][random.below(2) as usize].to_le_bytes());
        for most in [2.0, 1.0, 200.0, 2000.0] {
            data.extend(random.between(0.0, most).to_le_bytes());
        }
        data.extend(time(random).to_le_bytes());
        let name: &[u8] = if random.below(2) == 0 { b"" } else { b"ProjectileNode" };
        data.extend((name.len() as u16).to_le_bytes());
        data.extend(name);
    }
    data
}

/// An aim on both sides.
struct Pair {
    ours: Aim,
    theirs: Object,
    class: usize,
}

type Call<A, R> = unsafe extern "win64" fn(usize, A) -> R;

impl Pair {
    /// Lets both read the same data.
    fn new(game: &Game, stage: &Stage, class: usize, data: &[u8], clock: Clock) -> Self {
        let (name, functions) = CLASSES[class];
        let mut ours = Aim::of_class(Class::named(name)).unwrap();
        our_load(data, |reader| ours.load(&Names, clock, reader));
        let mut theirs = Object::new(0xd0);
        theirs.set(0, functions);
        theirs.set(8, 1000_u32);
        let mut pair = Self { ours, theirs, class };
        let mut buffer = Loading::new(data);
        // SAFETY: `LoadGame` of the class.
        unsafe { pair.function::<Call<*mut Loading<'_>, ()>>(game, slot::LOAD)(pair.address(), &mut buffer) };
        assert_eq!(buffer.position as usize, data.len());
        pair.theirs.set(0x10, stage.controller.address());
        if let Manner::Shoot(shooting) = &pair.ours.manner
            && shooting.node.is_some()
        {
            pair.theirs.set(0xb8, stage.node.address());
        }
        pair
    }

    fn address(&self) -> usize {
        self.theirs.address()
    }

    /// One of its virtual functions.
    unsafe fn function<F: Copy>(&self, game: &Game, slot: usize) -> F {
        // SAFETY: the caller vouches for the type, and the table has an address there.
        unsafe { game.function(*game.global::<usize>(CLASSES[self.class].1 + slot)) }
    }

    fn saves(&self, game: &Game, clock: Clock) -> [Vec<u8>; 2] {
        let mut buffer = Saving::new();
        // SAFETY: `SaveGame` of the class.
        unsafe { self.function::<Call<*mut Saving, ()>>(game, slot::SAVE)(self.address(), &mut buffer) };
        [our_save(|writer| self.ours.save(&Names, clock, writer)), buffer.written()]
    }
}

/// What happens to an aim.
#[derive(Clone, Copy, Debug)]
enum Step {
    Update,
    UpdateIfDue,
    Renew,
    CanHit(f32),
    CanHitFrom(Vec3, Option<u32>, Goal),
    IsInRange,
    IsInArc(f32),
    SetPlace(Vec3),
    Clear,
    BeginFiring,
    EndFiring,
    Ranks,
}

impl Step {
    fn any(class: usize, random: &mut Random) -> Self {
        let mut place = || {
            let mut number = || (random.between(-900.0, 900.0) * 8.0).round() / 8.0;
            Vec3::new(number(), number(), number() / 8.0)
        };
        let places = [place(), place()];
        let degrees = [10.0, 60.0, 180.0, 400.0][random.below(4) as usize];
        let stance = (random.below(2) == 0).then(|| random.below(6) | random.below(2) << 8);
        let goal = match random.below(4) {
            0 => Goal::Target,
            1 => Goal::TargetAt(places[1]),
            2 => Goal::Reference(reference(1 + random.below(3) as usize)),
            _ => Goal::Place { place: places[1], rotation: Vec3::Z * random.between(0.0, 6.0) },
        };
        // These need a stance in the game.
        let stance = match goal {
            Goal::Target | Goal::TargetAt(_) => stance,
            Goal::Reference(_) | Goal::Place { .. } => stance.or(Some(1)),
        };
        match random.below(if class == SHOOTS { 17 } else { 11 }) {
            0..3 => Self::Update,
            3 => Self::UpdateIfDue,
            4 => Self::Renew,
            5 => Self::SetPlace(places[0]),
            6 => Self::Clear,
            7 => Self::Ranks,
            8 | 9 | 11 => Self::CanHitFrom(places[0], stance, goal),
            10 | 12 | 13 => Self::CanHit(degrees),
            14 => Self::IsInRange,
            15 => Self::IsInArc(degrees),
            _ if random.below(2) == 0 => Self::BeginFiring,
            _ => Self::EndFiring,
        }
    }

    fn ours(self, aim: &mut Aim, moment: &mut Moment<'_, World>) -> [u32; 2] {
        let clock = moment.clock;
        let answer = match self {
            Self::Update => {
                aim.update(moment);
                false
            }
            Self::UpdateIfDue => {
                aim.update_if_due(moment);
                false
            }
            Self::Renew => {
                aim.renew(moment);
                false
            }
            Self::CanHit(degrees) => aim.can_hit(degrees, moment),
            Self::CanHitFrom(place, stance, goal) => aim.can_hit_from(place, stance, goal, moment),
            Self::IsInRange => aim.is_in_range(moment),
            Self::IsInArc(degrees) => aim.is_in_arc(degrees, moment),
            Self::SetPlace(place) => {
                aim.set_place(place, clock);
                false
            }
            Self::Clear => {
                aim.clear();
                false
            }
            Self::BeginFiring => {
                aim.begin_firing(clock);
                false
            }
            Self::EndFiring => {
                aim.end_firing();
                false
            }
            Self::Ranks => return aim.ranks().unwrap_or([u32::MAX; 2]),
        };
        [answer.into(), 0]
    }

    /// The same in the game.
    unsafe fn theirs(self, game: &Game, pair: &Pair, stage: &Stage) -> [u32; 2] {
        let address = pair.address();
        // SAFETY: functions of `CombatAimController` and `CombatProjectileAimController`, with their signatures. The
        // arguments outlive the calls.
        unsafe {
            let simple = |function: usize| game.function::<unsafe extern "win64" fn(usize)>(function)(address);
            let answer = match self {
                Self::Update => {
                    pair.function::<unsafe extern "win64" fn(usize)>(game, slot::UPDATE)(address);
                    false
                }
                Self::UpdateIfDue => {
                    simple(0x1_4088_e190);
                    false
                }
                Self::Renew => {
                    simple(0x1_40ff_0a80);
                    false
                }
                Self::CanHit(degrees) => pair.function::<Call<f32, bool>>(game, slot::CAN_HIT)(address, degrees),
                Self::CanHitFrom(place, stance, goal) => Self::their_hit(game, pair, stage, place, stance, goal),
                Self::IsInRange => game.function::<unsafe extern "win64" fn(usize) -> bool>(0x1_40ff_2030)(address),
                Self::IsInArc(degrees) => game.function::<Call<f32, bool>>(0x1_40ff_20e0)(address, degrees),
                Self::SetPlace(place) => {
                    let function = if pair.class == SHOOTS { 0x1_40ff_1f90 } else { 0x1_40fe_f4e0 };
                    game.function::<Call<&[f32; 3], ()>>(function)(address, &place.to_array());
                    false
                }
                Self::Clear => {
                    simple(0x1_40fe_f510);
                    false
                }
                Self::BeginFiring => {
                    simple(0x1_40ff_2e50);
                    false
                }
                Self::EndFiring => {
                    simple(0x1_40ff_2e70);
                    false
                }
                Self::Ranks => {
                    if pair.theirs.get::<u32>(0x34) & 0x4003 != 1 {
                        return [u32::MAX; 2];
                    }
                    let score = |rank| game.function::<Call<u32, u32>>(0x1_40fe_f520)(address, rank);
                    return [score(pair.theirs.get(0x28)), score(pair.theirs.get(0x2c))];
                }
            };
            [answer.into(), 0]
        }
    }

    unsafe fn their_hit(game: &Game, pair: &Pair, stage: &Stage, place: Vec3, stance: Option<u32>, goal: Goal) -> bool {
        type Place = [f32; 3];
        type Two = unsafe extern "win64" fn(usize, &u32, &Place) -> bool;
        type Three = unsafe extern "win64" fn(usize, &u32, &Place, &Place) -> bool;
        type Now = unsafe extern "win64" fn(usize, &Place, &Place) -> bool;
        type Reference = unsafe extern "win64" fn(usize, &u32, &Place, usize) -> bool;
        type Exact = unsafe extern "win64" fn(usize, &u32, &Place, &Place, &Place) -> bool;

        let address = pair.address();
        let from = place.to_array();
        // SAFETY: virtual functions with these signatures.
        unsafe {
            match (goal, stance) {
                (Goal::Target, None) => pair.function::<Call<&Place, bool>>(game, slot::HIT_TARGET_NOW)(address, &from),
                (Goal::Target, Some(stance)) => pair.function::<Two>(game, slot::HIT_TARGET)(address, &stance, &from),
                (Goal::TargetAt(to), None) => {
                    pair.function::<Now>(game, slot::HIT_TARGET_AT_NOW)(address, &from, &to.to_array())
                }
                (Goal::TargetAt(to), Some(stance)) => {
                    pair.function::<Three>(game, slot::HIT_TARGET_AT)(address, &stance, &from, &to.to_array())
                }
                (Goal::Reference(to), stance) => {
                    let who = (1..=THING).find(|&who| reference(who) == to).unwrap();
                    let to = stage.people[who].address();
                    pair.function::<Reference>(game, slot::HIT_REFERENCE)(address, &stance.unwrap(), &from, to)
                }
                (Goal::Place { place, rotation }, stance) => {
                    let (rotation, to) = (rotation.to_array(), place.to_array());
                    pair.function::<Exact>(game, slot::HIT_PLACE)(address, &stance.unwrap(), &from, &rotation, &to)
                }
            }
        }
    }
}

/// Whether the saves of two aims for a shot have the same numbers except for a few of the last bits. Two forms of three
/// bytes stand between the numbers.
fn are_saves_close(ours: &[u8], theirs: &[u8]) -> bool {
    const FORMS: [usize; 2] = [12, 39];
    const NAME: usize = 158;

    let numbers = |data: &[u8]| -> Vec<u32> {
        let [first, second] = FORMS;
        let parts = [&data[..first], &data[first + 3..second], &data[second + 3..data.len().min(NAME)]];
        parts.iter().flat_map(|part| part.as_chunks().0).map(|&number| u32::from_le_bytes(number)).collect()
    };
    let is_same = |(&a, &b): (&u32, &u32)| a == b || is_close(f32::from_bits(a), f32::from_bits(b));
    ours.len() == theirs.len()
        && ours.len() > NAME
        && FORMS.iter().all(|&form| ours[form..][..3] == theirs[form..][..3])
        && ours[NAME..] == theirs[NAME..]
        && numbers(ours).iter().zip(&numbers(theirs)).all(is_same)
}

/// The time of a frame, for both sides.
fn set_frame(game: &Game, seconds: f32) {
    // SAFETY: a number in the image.
    unsafe { *game.global::<f32>(0x1_45b5_b6d0) = seconds };
}

/// Where the game has the projectile.
static THE_PROJECTILE: AtomicUsize = AtomicUsize::new(0);

/// The form with a number, while the game loads.
extern "win64" fn form_by_id(id: u32) -> usize {
    if id == PROJECTILE {
        return THE_PROJECTILE.load(Ordering::Relaxed);
    }
    scene(|scene| scene.person(id)).unwrap_or(0)
}

/// Everything is what it is asked for here.
extern "win64" fn cast(object: usize) -> usize {
    object
}

/// Runs `action` while the made-up world answers the game.
pub fn with_stand_ins<R>(game: &mut Game, action: impl FnOnce(&Game) -> R) -> R {
    let pointer = ptr::from_ref(game);
    let mut functions = stand_ins();
    functions.push((0x1_4015_2c90, form_by_id as *const c_void));
    functions.push((0x1_4293_6c62, cast as *const c_void));
    // SAFETY: stand-ins with the signatures of what they replace. Nothing else uses the game meanwhile.
    unsafe { replaced(game, &functions, || action(&*pointer)) }
}

fn run(seed: u32, class: usize) -> Result<(), TestCaseError> {
    let mut game = game();
    prepare(&mut game);
    let settings: AimSettings = settings(&game, if seed % 4 == 0 { 0 } else { seed });
    let mut random = Random::new(seed);
    let mut stage = Stage::new(&game);
    THE_PROJECTILE.store(stage.projectile.address(), Ordering::Relaxed);
    let mut now = 50.0;
    let mut clock = set_time(&game, now);
    stage.change(&mut random, clock);
    let data = made_up(class, &mut random);
    with_stand_ins(&mut game, |game| {
        let mut pair = Pair::new(game, &stage, class, &data, clock);
        let [ours, theirs] = pair.saves(game, clock);
        prop_assert_eq!(&ours, &theirs, "right after it was read");
        // Only times can be rounded on their way through the clock.
        prop_assert_eq!(&ours[..27], &data[..27]);
        let mut has_leaned = false;
        for index in 0..12 {
            if random.below(3) > 0 {
                now += random.between(0.0, 0.7);
                clock = set_time(game, now);
            }
            if random.below(4) == 0 {
                stage.change(&mut random, clock);
            }
            let seconds = random.between(0.0, 0.1);
            set_frame(game, seconds);
            let step = Step::any(class, &mut random);
            let chance = random.number();
            let (sight, target, may_attack) = scene(|scene| (scene.sight.unwrap(), scene.target, scene.may_attack));
            take_notes();
            let mut moment = Moment {
                aimer: aimer(&sight, target),
                world: &mut World,
                settings: &settings,
                random: &mut Random::new(chance),
                clock,
                seconds,
            };
            let our_answer = step.ours(&mut pair.ours, &mut moment);
            let (our_notes, our_next) = (take_notes(), moment.random.number());
            let our_attack = scene(|scene| std::mem::replace(&mut scene.may_attack, may_attack));
            game.random(chance);
            // SAFETY: see there.
            let their_answer = unsafe { step.theirs(game, &pair, &stage) };
            let their_notes = take_notes();
            // SAFETY: `BSRandom::UnsignedInt`.
            let their_next = unsafe { game.function::<unsafe extern "win64" fn() -> u32>(0x1_41b1_2cf0)() };
            prop_assert_eq!(our_answer, their_answer, "{} {:?}", index, step);
            has_leaned |= leans();
            if !(has_leaned && are_close(&our_notes, &their_notes)) {
                prop_assert_eq!(our_notes, their_notes, "{} {:?}", index, step);
            }
            prop_assert_eq!(our_next, their_next, "{} {:?}", index, step);
            prop_assert_eq!(our_attack, stage.may_attack(), "{} {:?}", index, step);
            scene(|scene| scene.may_attack = our_attack);
            let [ours, theirs] = pair.saves(game, clock);
            if !(has_leaned && are_saves_close(&ours, &theirs)) {
                prop_assert_eq!(ours, theirs, "{} {:?} {:?}", index, step, pair.ours);
            }
        }
        Ok(())
    })
}

/// What somebody asks about the aims of a fighter.
struct Asked {
    item: u32,
    slot: u32,
    stance: u32,
    from: [f32; 3],
    to: [f32; 3],
}

/// What the game answers. Hits and lines are at the target and at a place.
struct Answers {
    target: Option<ReferenceKey>,
    place: Option<[f32; 3]>,
    hits: Option<[bool; 2]>,
    lines: Option<[bool; 2]>,
}

fn their_answers(game: &Game, controller: usize, asked: &Asked, has_target: bool) -> Answers {
    type Place = [f32; 3];
    type Two = unsafe extern "win64" fn(usize, &u32, &Place) -> bool;
    type Three = unsafe extern "win64" fn(usize, &u32, &Place, &Place) -> bool;

    let Asked { item, slot, stance, from, to } = asked;
    let number = item << 8 | slot;
    // SAFETY: `GetAimTarget`, `GetAimLocation`, both `CheckAim` and both `CheckLOS` of `CombatController`, with their
    // signatures.
    unsafe {
        let mut handle = 99_u32;
        game.function::<unsafe extern "win64" fn(usize, &mut u32, u32) -> usize>(0x1_408a_0320)(
            controller,
            &mut handle,
            number,
        );
        let mut place: Place = [0.0; 3];
        let has_place = game.function::<unsafe extern "win64" fn(usize, u32, &mut Place) -> bool>(0x1_408a_0240)(
            controller, number, &mut place,
        );
        let two = |function| game.function::<Two>(function)(controller, stance, from);
        let three = |function| game.function::<Three>(function)(controller, stance, from, to);
        Answers {
            target: handle.checked_sub(1).map(|who| reference(who as usize)),
            place: has_place.then_some(place),
            hits: has_target.then(|| [two(0x1_408a_04e0), three(0x1_408a_06c0)]),
            lines: has_target.then(|| [two(0x1_408a_06f0), three(0x1_408a_07c0)]),
        }
    }
}

/// Tells the game that a shot has left, from a weapon or from a spell.
fn end_their_shot(game: &Game, controller: usize, item: u32, slot: u32, is_weapon: bool) {
    let mut weapon = Object::new(0x20);
    weapon.set(0x14, item);
    let mut shot = Object::new(0x260);
    let (form, place) = if is_weapon { (0x238, 0x250) } else { (0x1c8, 0x1d0) };
    shot.set(form, weapon.address());
    shot.set(place, slot);
    // SAFETY: `FiredProjectile` of `CombatController`, with its signature.
    unsafe { game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_4089_db30)(controller, shot.address()) }
}

/// What a fighter does with all their aims together.
fn run_list(seed: u32) -> Result<(), TestCaseError> {
    const OWNERS: u32 = 3;

    let mut game = game();
    prepare(&mut game);
    let settings: AimSettings = settings(&game, 0);
    let mut random = Random::new(seed);
    let mut stage = Stage::new(&game);
    THE_PROJECTILE.store(stage.projectile.address(), Ordering::Relaxed);
    let clock = set_time(&game, 50.0);
    stage.change(&mut random, clock);
    set_frame(&game, 0.03);
    with_stand_ins(&mut game, |game| {
        let mut ours = Aims::default();
        let mut keys: Choice<AimKey> = Choice::default();
        let mut theirs = Vec::new();
        for _ in 0..random.below(5) {
            let class = random.below(CLASSES.len() as u32) as usize;
            let data = made_up(class, &mut random);
            let Pair { ours: mut aim, theirs: mut memory, .. } = Pair::new(game, &stage, class, &data, clock);
            // Most can be found.
            let (item, slot) = (random.below(OWNERS), random.below(2));
            aim.purpose = Purpose::new(FormId(item), slot as u8);
            memory.set(0x30, item << 8 | slot);
            aim.flags.insert(AimFlags::ACTIVE);
            if random.below(3) > 0 {
                aim.flags.remove(AimFlags::DISABLED | AimFlags::INACTIVE | AimFlags::NO_AIMING);
            }
            memory.set(0x34, aim.flags.bits());
            keys.add(ours.insert(aim));
            theirs.push((memory, class));
        }
        let addresses: Vec<usize> = theirs.iter().map(|(memory, _)| memory.address()).collect();
        let best = random.below(5) as usize;
        let wanted = keys.all().get(best).copied();
        keys.choose(|key| (Some(key) == wanted).then_some(1));
        let controller = &mut stage.controller;
        controller.set(0x98, addresses.as_ptr());
        controller.set(0xa8, addresses.len() as u32);
        controller.set(0xb0, addresses.get(best).copied().unwrap_or(0));
        let controller = stage.controller.address();
        let (sight, target) = scene(|scene| (scene.sight.unwrap(), scene.target));
        let chance = random.number();
        let place = Vec3::new(random.between(-500.0, 500.0), random.between(-500.0, 500.0), 0.0);
        let to = Vec3::new(random.between(-500.0, 500.0), random.between(-500.0, 500.0), 0.0);
        let stance = random.below(6);
        let (item, slot) = (random.below(OWNERS), random.below(2));
        let purpose = Purpose::new(FormId(item), slot as u8);

        take_notes();
        let mut moment = Moment {
            aimer: aimer(&sight, target),
            world: &mut World,
            settings: &settings,
            random: &mut Random::new(chance),
            clock,
            seconds: 0.03,
        };
        let our_target = ours.target_for(&keys, purpose, &moment);
        let our_place = ours.place_for(&keys, purpose, &mut moment);
        let our_hits = target
            .is_some()
            .then(|| [None, Some(to)].map(|to| ours.can_hit_from(&keys, place, stance, to, &mut moment)));
        let our_lines = target
            .map(|who| [scene(|scene| scene.places[who]), to].map(|to| is_line_clear(place, stance, to, &moment)));
        ours.end_shot(&keys, purpose);
        let our_notes = take_notes();

        game.random(chance);
        let asked = Asked { item, slot, stance, from: place.to_array(), to: to.to_array() };
        let theirs_say = their_answers(game, controller, &asked, target.is_some());
        let is_same = |ours: Vec3, theirs: [f32; 3]| {
            ours.to_array() == theirs || leans() && ours.to_array().iter().zip(theirs).all(|(&a, b)| is_close(a, b))
        };
        prop_assert_eq!(our_target, theirs_say.target);
        prop_assert_eq!(our_place.is_some(), theirs_say.place.is_some());
        if let (Some(ours), Some(theirs)) = (our_place, theirs_say.place) {
            prop_assert!(is_same(ours, theirs), "{ours:?} {theirs:?}");
        }
        prop_assert_eq!(our_hits, theirs_say.hits);
        prop_assert_eq!(our_lines, theirs_say.lines);
        end_their_shot(game, controller, item, slot, random.below(2) == 0);
        let their_notes = take_notes();
        prop_assert!(our_notes == their_notes || leans() && are_close(&our_notes, &their_notes));
        for (&key, (memory, _)) in keys.all().iter().zip(&theirs) {
            prop_assert_eq!(ours.get(key).unwrap().flags.bits(), memory.get::<u32>(0x34));
        }
        Ok(())
    })
}

/// How fast every projectile flies.
const SPEED: f32 = 1234.5;

/// What a new aim is made from.
struct Parts {
    class: usize,
    number: u32,
    near: f32,
    far: f32,
    place: Vec3,
    remembers: bool,
    has_projectile: bool,
    explosion: Option<f32>,
    area_in_feet: Option<u32>,
    is_direct: bool,
}

/// What our new aim saves, and the one that the game makes from the same.
fn saves_of_new(
    mut game: MutexGuard<'_, Game>,
    stage: &mut Stage,
    ours: Aim,
    parts: &Parts,
    clock: Clock,
) -> [Vec<u8>; 2] {
    extern "win64" fn speed() -> f32 {
        SPEED
    }
    extern "win64" fn area(spell: usize) -> i32 {
        // SAFETY: the object that the test made.
        unsafe { *ptr::with_exposed_provenance(spell + AREA) }
    }
    extern "win64" fn nothing() {}
    extern "win64" fn is_spell(item: usize) -> bool {
        // SAFETY: as above.
        unsafe { *ptr::with_exposed_provenance::<u8>(item + 0x1a) == SPELL }
    }
    const SPELL: u8 = 0x16;
    /// Where nothing else is looked at.
    const AREA: usize = 0x40;
    const WEAPON: u8 = 0x2b;

    let &Parts { class, number, near, far, place, remembers, has_projectile, explosion, area_in_feet, is_direct } =
        parts;
    let mut theirs = Object::new(0xd0);
    let mut burst = Object::new(0x140);
    burst.set(0x128, near);
    stage.projectile.set(0xe8, explosion.map_or(0, |_| burst.address()));
    // The area belongs to a spell, or to the one that a weapon is enchanted with.
    let functions = Box::new([is_spell as *const c_void; 0x100]);
    let [mut spell, mut item] = [(); 2].map(|()| Object::new(0x100));
    let (has_spell, feet) = (area_in_feet.is_some(), area_in_feet.unwrap_or(0));
    for (object, kind) in [(&mut spell, SPELL), (&mut item, if is_direct && has_spell { SPELL } else { WEAPON })] {
        object.set(0, functions.as_ptr());
        object.set(0x1a, kind);
        object.set(AREA, feet);
    }
    item.set(0xd0, if has_spell { spell.address() } else { 0 });
    let pointer = ptr::from_ref(&*game);
    let mut functions = stand_ins();
    functions.push((0x1_410a_f8c0, speed as *const c_void));
    functions.push((0x1_4007_9270, area as *const c_void));
    functions.push((0x1_408a_00c0, nothing as *const c_void));
    let (address, controller) = (theirs.address(), stage.controller.address());
    // SAFETY: the constructors of all classes, and stand-ins for what they call.
    unsafe {
        replaced(&mut game, &functions, || {
            let game = &*pointer;
            match class {
                0 => game.function::<unsafe extern "win64" fn(usize, usize, u32, &[f32; 3])>(0x1_40fe_f1b0)(
                    address,
                    controller,
                    number,
                    &place.to_array(),
                ),
                1 => game.function::<unsafe extern "win64" fn(usize, usize, u32, f32, bool)>(0x1_40ff_0e40)(
                    address, controller, number, far, remembers,
                ),
                2 => game.function::<unsafe extern "win64" fn(usize, usize, u32, f32, f32)>(0x1_40ff_13d0)(
                    address, controller, number, near, far,
                ),
                SHOOTS => {
                    type New = unsafe extern "win64" fn(usize, usize, usize, &[usize; 2], usize, f32, u32);
                    let projectile = if has_projectile { stage.projectile.address() } else { 0 };
                    game.function::<New>(0x1_40ff_1a00)(
                        address,
                        controller,
                        projectile,
                        &[item.address(), 0],
                        0,
                        far,
                        number,
                    );
                }
                DISABLES => game.function::<unsafe extern "win64" fn(usize, usize, u32, u32)>(0x1_40ff_4bc0)(
                    address,
                    controller,
                    number,
                    number << 30,
                ),
                _ => game.function::<unsafe extern "win64" fn(usize, usize, &u32, u32)>(0x1_40ff_4ed0)(
                    address,
                    controller,
                    &stage.people[THING].handle(),
                    number,
                ),
            }
            theirs.set(0x10, controller);
            Pair { ours, theirs, class }.saves(game, clock)
        })
    }
}

/// Aims as they are when somebody makes one.
fn run_new(seed: u32) -> Result<(), TestCaseError> {
    const RANKS: [Rank; 7] =
        [Rank::None, Rank::VeryLow, Rank::Low, Rank::Medium, Rank::High, Rank::VeryHigh, Rank::Critical];

    let mut game = game();
    prepare(&mut game);
    let settings = settings(&game, seed);
    let mut random = Random::new(seed);
    let mut stage = Stage::new(&game);
    let clock = set_time(&game, 50.0);
    stage.change(&mut random, clock);
    stage.allow_attacks(true);

    let number = random.below(7);
    let rank = RANKS[number as usize];
    let [near, far] = [random.between(0.0, 900.0), random.between(0.0, 3000.0)];
    let class = random.below(CLASSES.len() as u32) as usize;
    let remembers = random.below(2) == 0;
    let place = Vec3::new(near, far, 1.0);
    let (has_projectile, explosion) = (random.below(4) > 0, (random.below(2) == 0).then_some(near));
    let area_in_feet = (random.below(2) == 0).then(|| random.below(60));
    let is_direct = random.below(2) == 0;
    let ours = match class {
        0 => Aim::at(place, rank, clock),
        1 => Aim::follow(far, remembers, rank),
        2 => Aim::strike(near, far, rank),
        SHOOTS => {
            let blast_radius = Shot::blast_radius(explosion, area_in_feet, &settings);
            let projectile = has_projectile.then(|| Link::new(FormId(PROJECTILE)));
            Aim::shoot(Shot { projectile, speed: SPEED, blast_radius, range: far, node: None }, rank, &settings)
        }
        DISABLES => Aim::disable(AimFlags::from_bits_retain(number << 30), rank, &mut World),
        _ => Aim::copy(reference(THING), rank),
    };
    let parts =
        Parts { class, number, near, far, place, remembers, has_projectile, explosion, area_in_feet, is_direct };
    let saves = saves_of_new(game, &mut stage, ours, &parts, clock);
    prop_assert_eq!(&saves[0], &saves[1]);
    prop_assert_eq!(scene(|scene| scene.may_attack), stage.may_attack());
    Ok(())
}

proptest! {
    #![proptest_config(cases(3_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn fighters_use_their_aims_alike(seed: u32) {
        run_list(seed)?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn new_aims_are_the_same(seed: u32) {
        run_new(seed)?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn aims_go_the_same_way(seed: u32, class in 0..CLASSES.len()) {
        run(seed, class)?;
    }
}
