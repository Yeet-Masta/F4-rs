//! Which limbs a hit breaks.

use std::{
    ffi::c_void,
    sync::{
        Mutex,
        atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed},
    },
};

use f4_core::{formulas::hits::LimbFate, maths::Transform, random::Random};
use f4_forms::body::{BodyPart, BodyParts};
use f4_oracle::{
    game::Game,
    shading::{Memory, nothing},
};
use f4_scene::limbs::{
    Ability, Limb, can_come_off, comes_off_whole,
    cut::{self, Flesh},
    fate::{Breaking, Hit, Odds, Victim},
    limb_of,
};

use glam::{EulerRot, Mat3, Vec3};

use crate::{
    fake::{Fake, with_replaced},
    records::{forms, part_in_game, title},
    shapes::{Object, ready},
};

/// The limbs that are lost, and those that are about to come off, each as bits.
static LOST: AtomicU64 = AtomicU64::new(0);
static COMING_OFF: AtomicU64 = AtomicU64::new(0);
/// Decides which conditions are used up.
static CRIPPLED: AtomicU64 = AtomicU64::new(0);
/// What the hit comes from, and the limbs that an explosion reaches.
static SOURCE: AtomicUsize = AtomicUsize::new(0);
static REACHED: AtomicUsize = AtomicUsize::new(0);
/// What the game breaks: the kind, whether it comes off, whether it bursts, whether the body is gone.
static BROKEN: Mutex<Vec<(u8, bool, bool, bool)>> = Mutex::new(Vec::new());

/// Whether the condition with this number is used up.
fn is_used_up(value: u64) -> bool {
    CRIPPLED.load(Relaxed) >> (value % 64) & 1 != 0
}

/// Stands for the value of an actor. Conditions have the number that links to them as their address.
extern "win64" fn value(_: usize, condition: u64) -> f32 {
    if is_used_up(condition) { 0.0 } else { 50.0 }
}

/// Stands for `TESObjectREFR::GetDismembermentAppliedTo3D`.
extern "win64" fn is_lost(_: usize, limb: u32) -> bool {
    limb < 26 && LOST.load(Relaxed) >> limb & 1 != 0
}

/// Stands for `BGSDismembermentManager::GatherQueuedBodyPartsForDismemberment`.
unsafe extern "win64" fn gather(_: usize, _: usize, limbs: usize) {
    /// What makes place for another one in such a list.
    const ADD: usize = 0x1_402c_0180;
    // SAFETY: the signature of that function of the game, which is at its address in this process.
    let add = unsafe { std::mem::transmute::<usize, unsafe extern "win64" fn(usize) -> *mut u32>(ADD) };
    for limb in (0..26).filter(|limb| COMING_OFF.load(Relaxed) >> limb & 1 != 0) {
        // SAFETY: the game passes a list, and the result is a place in it.
        unsafe { add(limbs).write(limb) };
    }
}

/// Stands for `Actor::GetActorHandle`.
unsafe extern "win64" fn handle(_: usize, result: *mut u32) -> *mut u32 {
    // SAFETY: the game passes a place for the handle.
    unsafe { *result = 1 };
    result
}

/// Stands for the search for the aggressor, who is gone.
unsafe extern "win64" fn find_nobody(_: usize, found: *mut usize) -> bool {
    // SAFETY: the game passes a place for the address.
    unsafe { *found = 0 };
    false
}

/// Stands for the search for what the hit comes from.
unsafe extern "win64" fn find_source(_: usize, found: *mut usize) -> bool {
    // SAFETY: as above.
    unsafe { *found = SOURCE.load(Relaxed) };
    true
}

/// Stands for `Explosion::GetAffectedLimbArray`.
extern "win64" fn reached(_: usize, _: usize) -> usize {
    REACHED.load(Relaxed)
}

/// Stands for the step of `DismemberLimbs` that lets a limb come off.
unsafe extern "win64" fn keep_broken(_: usize, part: Object, severs: bool, bursts: bool, without_body: bool, _: bool) {
    if severs || bursts {
        // SAFETY: the game passes a part of a body, which has its kind here.
        let kind = unsafe { part.get(0x115) };
        BROKEN.lock().unwrap().push((kind, severs, bursts, without_body));
    }
}

/// A virtual function that gives the object that it is called for, such as for its model.
extern "win64" fn itself(this: usize) -> usize {
    this
}

/// The virtual function of an actor that gives the race, which ours have here.
unsafe extern "win64" fn race(actor: Object) -> usize {
    // SAFETY: only called for the actor of this test.
    unsafe { actor.get(RACE) }
}
const RACE: usize = 0x418;

struct Body {
    parts: Vec<BodyPart>,
    has_breakable_armor: bool,
}

impl Victim for Body {
    fn parts(&self) -> &[BodyPart] {
        &self.parts
    }

    fn is_crippled(&self, part: &BodyPart) -> bool {
        part.numbers.actor_value.is_some_and(|value| is_used_up(value.id.0.into()))
    }

    fn is_lost(&self, limb: Limb) -> bool {
        LOST.load(Relaxed) >> limb.0 & 1 != 0
    }

    fn is_coming_off(&self, limb: Limb) -> bool {
        COMING_OFF.load(Relaxed) >> limb.0 & 1 != 0
    }

    fn has_breakable_armor(&self) -> bool {
        self.has_breakable_armor
    }
}

/// Lets the game break limbs.
fn break_in_game(game: &Game, body: usize, hit: &Hit<'_>, has_breakable_armor: bool) -> Vec<(u8, bool, bool, bool)> {
    let mut race_form = Memory::new();
    race_form.set(0x1d8, u32::from(has_breakable_armor) << 12);
    race_form.set(0x378, body);
    let mut values = Fake::new(&[(1, value as *const c_void)]);
    values.set(8, 0_usize);
    let mut actor = Fake::actor(&[(139, itself as *const c_void), (145, race as *const c_void)]);
    actor.set(RACE, race_form.address());
    actor.set(0x58, values.get::<usize>(0));

    let source = Fake::actor(&[(180, itself as *const c_void)]);
    SOURCE.store(if hit.reached.is_some() { source.address() } else { 0 }, Relaxed);
    let limbs: Vec<[u32; 6]> =
        hit.reached.unwrap_or_default().iter().map(|limb| [limb.0.into(), 0, 0, 0, 0, 0]).collect();
    let mut list = Memory::new();
    list.set(0, limbs.as_ptr());
    list.set(0x10, limbs.len() as u32);
    REACHED.store(list.address(), Relaxed);

    let mut data = Memory::new();
    data.set(0xc4, u32::from(hit.is_explosion) << 5);
    data.set(0xd0, hit.limb.map_or(-1, |limb| i32::from(limb.0)));
    let mut weapon = Fake::new(&[]);
    weapon.set(0x1a, 0x2b_u8);
    let behavior = match hit.weapon_insists {
        None => 0_u32,
        Some(LimbFate::Severed) => 1,
        Some(LimbFate::Exploded) => 2,
        Some(LimbFate::Whole) => 3,
    };
    weapon.set(0x2b0, behavior);
    let weapon = [weapon.address(), 0];
    type Function = unsafe extern "win64" fn(*const Memory, *const Memory, &[usize; 2], u32, bool, bool, bool);
    // SAFETY: the signature of `DismemberLimbs`, and what it reads of the actor, the hit and the weapon.
    unsafe {
        game.function::<Function>(0x1_40d9_da90)(
            &raw const *actor,
            &raw const *data,
            &weapon,
            0,
            hit.is_bloody_mess,
            hit.must_sever,
            hit.must_burst,
        );
    }
    std::mem::take(&mut BROKEN.lock().unwrap())
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_limbs_break() {
    let functions = [
        (0x1_4040_9a60, is_lost as *const c_void),
        (0x1_402a_db60, gather as *const c_void),
        (0x1_40d8_9690, handle as *const c_void),
        (0x1_4002_3870, find_nobody as *const c_void),
        (0x1_4000_ac90, find_source as *const c_void),
        (0x1_40fa_fed0, reached as *const c_void),
        (0x1_40dc_9b40, keep_broken as *const c_void),
    ];
    // SAFETY: the signatures of those that they stand for.
    unsafe { with_replaced(&mut ready(), &functions, hit_all_bodies) };
}

/// Lets random hits break the limbs of all kinds of bodies.
fn hit_all_bodies(game: &Game) {
    /// How often for each kind of body.
    const HITS: u32 = 3000;
    let bodies = forms::<BodyParts>(game);
    let mut counts = [0_usize; 4];
    for (number, (ours, theirs)) in bodies.iter().enumerate() {
        let mut dice = Random::new(number as u32);
        let mut body = Body { parts: ours.parts.clone(), has_breakable_armor: false };
        body.parts.sort_by_key(limb_of);
        for _ in 0..HITS {
            body.has_breakable_armor = dice.below(3) == 0;
            // What can happen to the parts is random, but for some hits.
            if dice.below(4) != 0 {
                for part in &mut body.parts {
                    let flags = dice.number() as u8;
                    let [burst, sever] = [(); 2].map(|()| (dice.below(5) * 25) as u8);
                    part.numbers.flags = flags;
                    part.numbers.explosion_chance = burst;
                    part.numbers.nonlethal_tear_chance = sever;
                    let theirs = part_in_game(theirs, part.numbers.kind) as *mut u8;
                    // SAFETY: a part has its flags and its chances here.
                    unsafe {
                        theirs.add(0x114).write(flags);
                        theirs.add(0x118).cast::<[u8; 2]>().write([burst, sever]);
                    }
                }
            }
            let few = |dice: &mut Random| {
                let [a, b] = [(); 2].map(|()| u64::from(dice.number() & dice.number()));
                a & b
            };
            LOST.store(few(&mut dice), Relaxed);
            COMING_OFF.store(few(&mut dice), Relaxed);
            CRIPPLED.store(u64::from(dice.number()) << 32 | u64::from(dice.number()), Relaxed);
            let limbs: Vec<_> = (0..dice.below(6)).map(|_| Limb(dice.below(26) as u8)).collect();
            let limb = match dice.below(4) {
                0 => Limb::TORSO,
                _ => body.parts.get(dice.below(body.parts.len() as u32) as usize).map_or(Limb(25), limb_of),
            };
            // An explosion can only burst a trunk that is there.
            let has_torso = body.parts.iter().any(|part| limb_of(part) == Limb::TORSO);
            let insists = [None, Some(LimbFate::Severed), Some(LimbFate::Exploded), Some(LimbFate::Whole)];
            let hit = Hit {
                limb: (dice.below(20) != 0).then_some(limb),
                weapon_insists: insists[dice.below(4) as usize],
                is_bloody_mess: dice.below(2) == 0 && (has_torso || limb != Limb::TORSO),
                is_explosion: dice.below(2) == 0,
                reached: (dice.below(3) == 0).then_some(&limbs),
                must_sever: dice.below(5) == 0,
                must_burst: dice.below(5) == 0,
            };
            let seed = dice.number();
            let odds = Odds { usual: game.settings(seed), bloody_mess: game.settings(seed) };
            let mut random = game.random(seed);
            let broken = odds.broken_limbs(&body, &hit, &mut random);
            let broken: Vec<_> = broken
                .iter()
                .map(|it| {
                    let Breaking { severs, bursts } = it.how;
                    (it.part.numbers.kind, severs, bursts, it.without_body)
                })
                .collect();
            let expected = break_in_game(game, theirs.address, &hit, body.has_breakable_armor);
            assert_eq!(broken, expected, "{hit:?} on {}", title(ours));
            // As many dice were thrown.
            // SAFETY: the signature of `BSRandom::UnsignedInt`.
            let next = unsafe { game.function::<unsafe extern "win64" fn(u32) -> u32>(0x1_41b1_2c80)(1 << 20) };
            assert_eq!(random.below(1 << 20), next, "{hit:?} on {}", title(ours));
            for (_, severs, bursts, without_body) in broken {
                counts[0] += 1;
                counts[1] += usize::from(severs);
                counts[2] += usize::from(bursts);
                counts[3] += usize::from(without_body);
            }
        }
    }
    let [all, severed, burst, without_body] = counts;
    println!("{} bodies, {all} limbs: {severed} come off, {burst} burst, {without_body} without a body", bodies.len());
    assert!(counts.iter().all(|&count| count > 1000), "{counts:?}");
}

/// What the game keeps about a limb that is to come off, or nothing if it is not on the list.
static LISTED: Mutex<Option<[u8; 0xa0]>> = Mutex::new(None);

/// Stands for `DismemberStateRing::TryPush`.
unsafe extern "win64" fn list(_: usize, limb: *const [u8; 0xa0]) -> bool {
    // SAFETY: the game passes a `DISMEMBERMENT_CREATION_DATA`, which is that large.
    *LISTED.lock().unwrap() = Some(unsafe { *limb });
    true
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_limbs_can_come_off() {
    /// What the game keeps: the kind, and whether the limb comes off as it is in the mesh.
    const KIND: usize = 0x8c;
    const COMES_OFF_WHOLE: usize = 0x9d;
    let all = |game: &Game| {
        for (kind, comes_off_whole) in (0..26).flat_map(|kind| [(kind, false), (kind, true)]) {
            let mut part = BodyPart::default();
            part.numbers.kind = kind;
            part.numbers.flags = if comes_off_whole { Ability::ComeOffWhole as u8 } else { 0 };
            let mut limb = Memory::new();
            limb.set(KIND, u32::from(kind));
            limb.set(COMES_OFF_WHOLE, comes_off_whole);
            // SAFETY: the signature of `BGSDismembermentManager::QueueDismemberment`.
            unsafe {
                game.function::<unsafe extern "win64" fn(usize, *const Memory)>(0x1_402a_db30)(0, &raw const *limb);
            }
            let is_listed = LISTED.lock().unwrap().take().is_some();
            assert_eq!(can_come_off(&part), is_listed, "{kind}, {comes_off_whole}");
        }
    };
    // SAFETY: the signature of `DismemberStateRing::TryPush`.
    unsafe { with_replaced(&mut ready(), &[(0x1_402a_fc70, list as *const c_void)], all) };
}

#[test]
#[ignore = "needs the game's executable and files"]
fn limbs_are_cut_where_they_are_hit() {
    let functions = [
        (0x1_402a_fc70, list as *const c_void),
        // The search for the limbs that came off before, and what makes ready the skeleton at rest.
        (0x1_41c9_3980, nothing as *const c_void),
        (0x1_4029_9250, nothing as *const c_void),
        (0x1_4029_93d0, nothing as *const c_void),
        // `Actor::GetActorHandle`
        (0x1_4002_29c0, handle as *const c_void),
    ];
    // SAFETY: the signatures of those that they stand for, and nobody uses what the others give.
    unsafe { with_replaced(&mut ready(), &functions, hit_all_bones) };
}

/// Lets hits cut the limbs of all kinds of bodies, each at a random place of a bone.
fn hit_all_bones(game: &Game) {
    /// Where an object of a scene is in the world.
    const WORLD: usize = 0x70;
    let mut random = Random::new(3);
    let (mut cuts, mut limited) = (0, 0);
    for (body, body_in_game) in forms::<BodyParts>(game) {
        for part in &mut body.parts.clone() {
            // Whether it is cut, and not taken from the mesh, is not the question of `comes_off_whole` alone.
            if !can_come_off(part) || Ability::ComeOffWhole.is_of(part) {
                continue;
            }
            for _ in 0..50 {
                // No part of the owner's plugins has limits, so some are made up.
                if random.below(2) == 0 {
                    let least = random.between(-10.0, 10.0);
                    let most = [0.0, random.between(least, 20.0)][random.below(2) as usize];
                    part.numbers.gore_position = [least, most, [0.0, 4.5][random.below(2) as usize]];
                    part.numbers.gore_angles = [0.0, 0.0, [-1.0, 0.0, 0.5, 20.0, 50.0][random.below(5) as usize]];
                    let theirs = part_in_game(&body_in_game, part.numbers.kind) + 0xcc;
                    let limits = [part.numbers.gore_position, part.numbers.gore_angles];
                    // SAFETY: a part has these numbers here.
                    unsafe { (theirs as *mut [[f32; 3]; 2]).write(limits) };
                }
                let mut vector = |most: f32| Vec3::from([(); 3].map(|()| random.between(-most, most)));
                let (angles, translation, hit_at) = (vector(3.0), vector(500.0), vector(25.0));
                let bone = Transform {
                    rotation: Mat3::from_euler(EulerRot::XYZ, angles.x, angles.y, angles.z),
                    translation,
                    scale: random.between(0.5, 2.0),
                };
                let mut node = Fake::actor(&[(4, itself as *const c_void)]);
                node.set(8, 0x200_u32);
                node.set_transform(WORLD, &bone);
                let mut collision = Memory::new();
                collision.set(0x10, node.address());
                let mut hit = Memory::new();
                hit.set(0, bone.point(hit_at).extend(1.0).to_array());
                hit.set(0x30, collision.address());

                let race_form = Memory::new();
                let mut actor = Fake::actor(&[(145, race as *const c_void)]);
                actor.set(RACE, race_form.address());
                let (root, is_at_rest, weapon, cause) = (0_usize, true, [0_usize; 2], 0_u32);
                let context = [
                    (&raw const root).addr(),
                    actor.address(),
                    hit.address(),
                    (&raw const is_at_rest).addr(),
                    weapon.as_ptr().addr(),
                    (&raw const cause).addr(),
                ];
                type Function = unsafe extern "win64" fn(*const usize, usize, bool, bool, bool, bool);
                // SAFETY: the signature of the step of `DismemberLimbs` for each limb, and what it refers to: the root of
                // the body, the actor, the hit, whether the pose does not matter, the weapon, and the cause of death.
                unsafe {
                    let part = part_in_game(&body_in_game, part.numbers.kind);
                    game.function::<Function>(0x1_40dc_9b40)(context.as_ptr(), part, true, false, false, false);
                }
                let limb = LISTED.lock().unwrap().take().expect("a limb that comes off");
                let number = |at: usize| f32::from_le_bytes(limb[at..at + 4].try_into().unwrap());
                let offset = cut::wanted_offset(&part.numbers, hit_at.x);
                let flesh = Flesh::of(part);
                // The original turns the place of the hit back with other steps.
                assert!((offset - number(0x80)).abs() < 1e-3, "{offset} instead of {}", number(0x80));
                assert_eq!([flesh.radius, flesh.tessellation], [number(0x84), number(0x88)]);
                assert_eq!([part.numbers.kind, part.numbers.segment], [limb[0x8c], limb[0x94]]);
                assert_eq!(comes_off_whole(part), limb[0x9d] != 0);
                cuts += 1;
                limited += usize::from(offset != hit_at.x);
            }
        }
    }
    println!("{cuts} cuts, {limited} of them not where the hit was");
    assert!(cuts > 5000 && limited > 1000, "only {cuts} cuts, {limited} of them not where the hit was");
}
