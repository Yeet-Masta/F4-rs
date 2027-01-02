//! What appears when limbs are crippled, come off or burst.

use std::{
    ffi::c_void,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
};

use f4_core::{maths::Transform, random::Random};
use f4_forms::{Link, body::BodyParts, race::Race};
use f4_oracle::{
    game::Game,
    shading::{Memory, nothing},
};
use f4_scene::limbs::{
    has_breakable_armor, limb_of,
    wound::{self, End, Event},
};
use glam::{EulerRot, Mat3, Vec3};

use crate::{
    fake::Fake,
    records::{forms, part_in_game},
    shapes::{Object, ready},
};

fn raw<T>(link: Option<Link<T>>) -> u64 {
    link.map_or(0, |link| link.id.0.into())
}

/// The functions of `TESRace` for an event: explosion, pieces, how many, how large, marks, how many.
const CRIPPLED: [usize; 6] = [0x1_4060_3b40, 0x1_4060_3b70, 0x1_4060_3ba0, 0x1_4060_3bd0, 0x1_4060_3c00, 0x1_4060_3c30];
const SEVERED: [usize; 6] = [0x1_4060_3c60, 0x1_4060_3c90, 0x1_4060_3cc0, 0x1_4060_3cf0, 0x1_4060_3d20, 0x1_4060_3d50];
const BURST: [usize; 6] = [0x1_4060_3d80, 0x1_4060_3db0, 0x1_4060_3de0, 0x1_4060_3e10, 0x1_4060_3e40, 0x1_4060_3e70];

/// Where a race has its body parts.
const BODY: usize = 0x378;

/// The race and the health of the actor whose blood it is.
static RACE: AtomicUsize = AtomicUsize::new(0);
static HEALTH: Mutex<f32> = Mutex::new(0.0);

/// The virtual function of an actor that gives the race.
extern "win64" fn race(_: usize) -> usize {
    RACE.load(Relaxed)
}

/// The virtual function that gives the value of an actor.
extern "win64" fn value(_: usize, _: usize) -> f32 {
    *HEALTH.lock().unwrap()
}

/// What blood counts as for a limb of an actor of a race.
fn blood_in_game(game: &Game, race_form: usize, limb: u8) -> u64 {
    let values = Fake::new(&[(1, value as *const c_void)]);
    let mut actor = Fake::actor(&[(145, race as *const c_void)]);
    actor.set(0x58, values.get::<usize>(0));
    actor.set(0x418, race_form);
    RACE.store(race_form, Relaxed);
    // SAFETY: the signature of `Actor::GetBloodImpactMaterial`, and what it reads of an actor.
    unsafe { game.function::<unsafe extern "win64" fn(usize, u32) -> u64>(0x1_40d7_16f0)(actor.address(), limb.into()) }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_effects_appear() {
    /// The setting `iPartialCrippleAV`.
    const PARTLY_CRIPPLED: f32 = 30.0;
    let mut game = ready();
    // SAFETY: the signature of `PowerArmor::IsLimbCoveredByPowerArmor`. Nobody wears any here.
    unsafe { game.replace(0x1_409c_cdd0, nothing as *const c_void) };
    for address in [0x1_4060_7ff0, 0x1_4003_0600, 0x1_4003_0420, 0x1_4003_01e0] {
        // What keeps the animations of races, which is not there. Nobody uses a result.
        // SAFETY: ours reads no arguments.
        unsafe { game.replace(address, nothing as *const c_void) };
    }
    let (races, bodies) = (forms::<Race>(&game), forms::<BodyParts>(&game));
    let mut random = Random::new(1);
    let (mut compared, mut own) = (0, 0);
    for (race, race_in_game) in &races {
        for _ in 0..6 {
            let (body, body_in_game) = &bodies[random.below(bodies.len() as u32) as usize];
            // SAFETY: a race has the address of its body parts here.
            unsafe { ((race_in_game.address + BODY) as *mut usize).write(body_in_game.address) };
            for part in body.parts.iter().map(Some).chain([None]) {
                let address = part.map_or(0, |part| part_in_game(body_in_game, part.numbers.kind));
                let kind = part.map_or(u32::MAX, |part| limb_of(part).0.into());
                for (event, [explosion, debris, count, scale, impacts, decals]) in
                    [(Event::Crippled, CRIPPLED), (Event::Severed, SEVERED), (Event::Burst, BURST)]
                {
                    let ours = wound::effects(race, part, event);
                    // SAFETY: the signatures of these functions of `TESRace`.
                    unsafe {
                        let link = |function| {
                            let function: unsafe extern "win64" fn(usize, usize) -> u64 = game.function(function);
                            function(race_in_game.address, address)
                        };
                        let number = |function| {
                            let function: unsafe extern "win64" fn(usize, usize) -> u8 = game.function(function);
                            function(race_in_game.address, address)
                        };
                        let scale: unsafe extern "win64" fn(usize, usize) -> f32 = game.function(scale);
                        assert_eq!(raw(ours.explosion), link(explosion), "{event:?}");
                        assert_eq!(raw(ours.debris), link(debris), "{event:?}");
                        assert_eq!(raw(ours.impacts), link(impacts), "{event:?}");
                        assert_eq!([ours.debris_count, ours.decal_count], [count, decals].map(number), "{event:?}");
                        assert_eq!(ours.debris_scale, scale(race_in_game.address, address), "{event:?}");
                    }
                    compared += 1;
                }
                let textures = [
                    (0x1_4060_3a60, wound::flesh_textures(race, part)),
                    (0x1_4060_3ad0, wound::cuff_textures(race, part)),
                ];
                for (function, textures) in textures {
                    // SAFETY: the signatures of `TESRace::GetMeatCapTextureSet` and `GetMeatCollarTextureSet`.
                    let expected = unsafe {
                        game.function::<unsafe extern "win64" fn(usize, u32) -> u64>(function)(
                            race_in_game.address,
                            kind,
                        )
                    };
                    assert_eq!(raw(textures), expected, "{function:#x} {kind} {part:?}");
                }
                let Some(part) = part else { continue };
                let health = random.between(-10.0, 60.0);
                *HEALTH.lock().unwrap() = health;
                let is_crippled = health <= if has_breakable_armor(race) { PARTLY_CRIPPLED } else { 0.0 };
                let blood = raw(wound::blood_material(race, Some(part), is_crippled));
                assert_eq!(
                    blood,
                    blood_in_game(&game, race_in_game.address, part.numbers.kind),
                    "{part:?} at {health}"
                );
                own += usize::from(blood != 0 && blood != raw(race.blood));
            }
        }
    }
    println!("{} races, {} bodies, {compared} events, {own} parts with their own blood", races.len(), bodies.len());
    assert!(compared > 5000 && own > 100, "only {compared} events, {own} parts with their own blood");
}

/// How fast the game lets a limb fly.
static VELOCITY: Mutex<Vec3> = Mutex::new(Vec3::ZERO);
/// The node of the trunk, or 0.
static TRUNK: AtomicUsize = AtomicUsize::new(0);

/// Stands for `bhkUtilFunctions::AddVelocity`.
unsafe extern "win64" fn keep_velocity(_: usize, velocity: *const [f32; 3], _: bool) {
    // SAFETY: the game passes a vector.
    *VELOCITY.lock().unwrap() = unsafe { *velocity }.into();
}

/// Stands for `ActorUtils::GetBodyPart3D`.
extern "win64" fn trunk(_: usize, _: usize) -> usize {
    TRUNK.load(Relaxed)
}

/// The virtual function of an actor that gives its model, which ours have here.
unsafe extern "win64" fn model(actor: Object) -> usize {
    // SAFETY: only called for the actor of this test.
    unsafe { actor.get(0x200) }
}

/// Where objects of a scene are in the world, and where that has the place.
const WORLD: usize = 0x70;
const PLACE: usize = WORLD + 0x30;

#[test]
#[ignore = "needs the game's executable"]
fn effects_are_in_the_same_place() {
    let mut game = ready();
    // SAFETY: the signatures of those that they stand for.
    unsafe {
        game.replace(0x1_41d8_cee0, keep_velocity as *const c_void);
        game.replace(0x1_40ca_5ac0, trunk as *const c_void);
    }
    let mut random = Random::new(7);
    for _ in 0..5000 {
        let mut vector = |most: f32| Vec3::from([(); 3].map(|()| random.between(-most, most)));
        let (angles, translation, other) = (vector(3.0), vector(5000.0), vector(5000.0));
        let rotation = Mat3::from_euler(EulerRot::XYZ, angles.x, angles.y, angles.z);
        let bone = Transform { rotation, translation, scale: random.between(0.5, 2.0) };
        let offset = random.between(-5.0, 30.0);
        let mut node = Memory::new();
        node.set_transform(WORLD, &bone);

        let mut result = Memory::new();
        type Setup = unsafe extern "win64" fn(usize, usize, *const Memory, f32, *mut Memory);
        // SAFETY: the signature of `Actor::SetupDismembermentGoreTransform`, which does not use the first two.
        unsafe { game.function::<Setup>(0x1_40d9_ed50)(0, 0, &raw const *node, offset, &raw mut *result) };
        let mut expected = Memory::new();
        expected.set_transform(0, &wound::place_on_bone(&bone, offset));
        is_near(&expected.get::<[f32; 16]>(0), &result.get(0), 1e-5);

        for (end, angle) in [(End::Body, -90.0_f32), (End::Limb, 90.0)] {
            let (mut turned, mut result) = (Memory::new(), Memory::new());
            type Multiply = unsafe extern "win64" fn(usize, *mut Memory, *const Memory) -> usize;
            // SAFETY: the signatures of `NiMatrix3::MakeYRotation` and of the product of two `NiMatrix3`.
            unsafe {
                let turn: unsafe extern "win64" fn(*mut Memory, f32) = game.function(0x1_402b_f470);
                turn(&raw mut *turned, angle.to_radians());
                let multiply: Multiply = game.function(0x1_4013_e380);
                multiply(node.address() + WORLD, &raw mut *result, &raw const *turned);
            }
            let mut expected = Memory::new();
            expected
                .set_transform(0, &Transform { rotation: wound::spray_rotation(rotation, end), ..Transform::IDENTITY });
            is_near(&expected.get::<[f32; 12]>(0), &result.get(0), 1e-5);
        }

        // A body without a node for the trunk flies from its middle.
        let has_trunk = random.below(2) == 0;
        let mut body = Memory::new();
        body.set(if has_trunk { PLACE } else { 0xb0 }, other.to_array());
        TRUNK.store(if has_trunk { body.address() } else { 0 }, Relaxed);
        let mut actor = Fake::actor(&[(139, model as *const c_void)]);
        actor.set(0x200, body.address());
        // SAFETY: the signature of `BGSDismembermentManager::AddDismembermentVelocityToLimb`.
        unsafe {
            let fly: unsafe extern "win64" fn(usize, usize, *const Memory) = game.function(0x1_402a_f2d0);
            fly(0, actor.address(), &raw const *node);
        }
        // The setting `fCombatDismemberedLimbVelocity`.
        let velocity = wound::velocity(translation, other, 150.0);
        is_near(&velocity.to_array(), &VELOCITY.lock().unwrap().to_array(), 1e-6);
    }
}

/// Compares numbers that the original computes with approximations, or in another order.
fn is_near<const N: usize>(ours: &[f32; N], theirs: &[f32; N], tolerance: f32) {
    let largest = theirs.iter().fold(1.0_f32, |largest, number| largest.max(number.abs()));
    let is_near = ours.iter().zip(theirs).all(|(a, b)| (a - b).abs() <= largest * tolerance);
    assert!(is_near, "{ours:?} instead of {theirs:?}");
}
