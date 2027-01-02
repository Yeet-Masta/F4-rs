//! Which impact a material has, and what an effect with an impact shows, for all materials and sets of the owner.

use std::{ffi::c_void, sync::Mutex};

use f4_core::{
    maths::{AngleOrder, Transform, rotation},
    random::Random,
};
use f4_forms::{
    Link,
    impact::{Impact, ImpactDirection},
};
use f4_gameplay::impact::{Contact, impact_on, ray};
use f4_oracle::{
    game::{Game, game},
    numbers::many_cases,
    shading::Memory,
};
use f4_scene::decals::{Decal, Hit, Quarter, look};
use glam::{Mat3, Vec3, Vec4};
use proptest::prelude::*;

use crate::{forms::Both, replace_all};

/// Game units in a meter, as the game has it.
pub const UNITS: f32 = 69.991_25;
/// The signature of `BGSImpactDataSet::GetImpactData`.
type Find = unsafe extern "win64" fn(usize, usize) -> usize;
pub const FIND_IMPACT: usize = 0x1_404a_cde0;

#[test]
#[ignore = "needs the game's executable and plugins"]
fn impacts_of_all_materials_match() {
    let mut game = game();
    let both = Both::get(&mut game);
    let mut found = 0;
    for set in &both.ours.impact_sets {
        for material in &both.ours.material_types {
            let [set, material] = [(set.id, "set"), (material.id, "material")];
            // SAFETY: the signature, with forms of these types.
            let theirs = unsafe { game.function::<Find>(FIND_IMPACT)(both.theirs[&set.0], both.theirs[&material.0]) };
            let ours = impact_on(&both.ours, Link::new(set.0), Link::new(material.0));
            assert_eq!(ours.map(|impact| impact.id), both.id_of(theirs), "{set:?} {material:?}");
            found += usize::from(ours.is_some());
        }
    }
    println!("{} sets, {} materials, {found} impacts", both.ours.impact_sets.len(), both.ours.material_types.len());
    assert!(found > 10_000);
}

fn vector(most: f32) -> impl Strategy<Value = Vec3> {
    [-most..most, -most..most, -most..most].prop_map(Vec3::from_array)
}

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn directions_of_effects_match(path in vector(50.0), normal in vector(1.0), is_from_behind: bool, kind in 0u32..3) {
        let game = game();
        let [their_path, their_normal] = [path, normal].map(|vector| vector.extend(0.0));
        let mut theirs = Vec4::ZERO;
        type Direct = unsafe extern "win64" fn(u32, *const Vec4, *const Vec4, bool, *mut Vec4);
        // SAFETY: the signature of `CalculateOrientationVector`, whose vectors are aligned as `Vec4` is.
        unsafe { game.function::<Direct>(0x1_404a_c180)(kind, &their_path, &their_normal, is_from_behind, &mut theirs) };
        let kind = [ImpactDirection::Surface, ImpactDirection::Path, ImpactDirection::Reflection][kind as usize];
        let ours = Contact { path, normal, is_from_behind }.effect_direction(kind);
        // The game divides by the length where we multiply by its inverse.
        prop_assert!(ours.distance(theirs.truncate()) < 2e-6, "{ours} instead of {theirs}");
    }
}

/// What the stand-ins for physics say, and what the game did.
#[derive(Clone, Default)]
struct World {
    cell: usize,
    physics: usize,
    material: usize,
    thing: usize,
    fraction: f32,
    normal: Vec3,
    is_ground: bool,
    takes_decals: bool,
    is_from_behind: bool,
    effect: Option<Effect>,
    sounds: Option<(usize, [bool; 2])>,
    decal: Option<Box<[u32; 0x100 / 4]>>,
    ray: [Vec3; 2],
}

#[derive(Clone, Debug)]
struct Effect {
    duration: f32,
    direction: Vec3,
    place: Vec3,
}

static WORLD: Mutex<Option<World>> = Mutex::new(None);

fn with<R>(action: impl FnOnce(&mut World) -> R) -> R {
    action(WORLD.lock().unwrap().as_mut().unwrap())
}

unsafe extern "win64" fn physics_of_cell(_: usize) -> usize {
    with(|world| world.physics)
}
/// Stands for `bhkWorld::PickObject`.
unsafe extern "win64" fn cast_ray(_: usize, ray: *mut u8) -> bool {
    with(|world| {
        // SAFETY: a `bhkPickData` has the start of the ray and its direction with its length, and the normal, the body, the part and the layer of the hit at these places.
        unsafe {
            let way = ray.add(0x30).cast::<Vec4>().read_unaligned();
            world.ray = [ray.add(0x20).cast::<Vec3>().read_unaligned(), way.truncate() * way.w].map(|ray| ray * UNITS);
            ray.add(0x70).cast::<Vec4>().write_unaligned(world.normal.extend(0.0));
            ray.add(0xa0).cast::<[u32; 3]>().write_unaligned([0, 0, 0]);
            ray.add(0xac).cast::<u32>().write_unaligned(if world.is_ground { 1 << 16 } else { 4 << 16 });
        }
    });
    true
}
unsafe extern "win64" fn hit_fraction(_: usize) -> f32 {
    with(|world| world.fraction)
}
unsafe extern "win64" fn material_of_shape(_: usize, _: u32) -> u32 {
    1
}
unsafe extern "win64" fn nothing_shown(_: usize, _: u32) -> usize {
    0
}
unsafe extern "win64" fn thing_of(_: usize) -> usize {
    with(|world| world.thing)
}
unsafe extern "win64" fn takes_decals(_: usize) -> bool {
    with(|world| world.takes_decals)
}
unsafe extern "win64" fn cell_at(_: usize, _: usize) -> usize {
    with(|world| world.cell)
}
unsafe extern "win64" fn is_from_behind(_: usize, _: usize) -> bool {
    with(|world| world.is_from_behind)
}
/// Stands for `BSTempEffectParticle::Spawn`.
unsafe extern "win64" fn show_effect(
    _: usize,
    duration: f32,
    _: usize,
    direction: *const Vec3,
    place: *const Vec3,
    _: f32,
    _: u32,
    _: usize,
) -> usize {
    // SAFETY: the game gives two vectors.
    let effect = unsafe { Effect { duration, direction: direction.read_unaligned(), place: place.read_unaligned() } };
    with(|world| world.effect = Some(effect));
    0
}
unsafe extern "win64" fn add_decal(_: usize, decal: *const [u32; 0x100 / 4], _: bool, _: usize) {
    // SAFETY: the data of a decal has 0xf0 bytes, and the stack goes on behind it.
    let copy = Box::new(unsafe { decal.read_unaligned() });
    with(|world| world.decal = Some(copy));
}

impl World {
    /// The field of the decal's data at an offset.
    fn field<T: Copy>(&self, offset: usize) -> T {
        let decal = self.decal.as_ref().expect("a decal");
        assert!(offset + size_of::<T>() <= size_of_val(&**decal));
        // SAFETY: just checked that it is inside. Only numbers are read.
        unsafe { decal.as_ptr().byte_add(offset).cast::<T>().read_unaligned() }
    }
}

fn seed(game: &Game, seed: u32) {
    // SAFETY: the signature of `BSRandom::Init`.
    unsafe { game.function::<unsafe extern "win64" fn(u32)>(0x1_41b1_2b10)(seed) };
}

/// Where an effect comes from.
struct From {
    place: Vec3,
    /// The angles of the thing, if the effect turns with it.
    angles: Option<Vec3>,
    /// How the thing sees it.
    direction: Vec3,
    length: f32,
}

/// Lets the game play an effect at a made-up thing.
fn play(game: &mut Game, world: World, set: usize, from: From) -> World {
    const MANAGER: usize = 0x1_459d_a120;
    const ADD_DECAL: usize = 0x1_4018_0860;
    let mut reference = Memory::new();
    reference.set(0xb8, world.cell);
    reference.set(0xd0, from.place);
    reference.set(0xc0, from.angles.unwrap_or_default());
    *WORLD.lock().unwrap() = Some(world);
    crate::sounds::listen_to(|impact, played, _| with(|world| world.sounds = Some((impact, played))));
    let functions: [(usize, *const c_void); 11] = [
        (0x1_403b_49a0, physics_of_cell as _),
        (0x1_41d7_0640, cast_ray as _),
        (0x1_41d7_2ff0, hit_fraction as _),
        (0x1_41d8_c310, material_of_shape as _),
        (0x1_41d8_c5f0, nothing_shown as _),
        (0x1_4040_8580, thing_of as _),
        (0x1_4018_2510, takes_decals as _),
        (0x1_400f_8c40, cell_at as _),
        (0x1_41d8_d220, is_from_behind as _),
        (0x1_4073_4560, show_effect as _),
        (crate::sounds::PLAY_SOUNDS, crate::sounds::play_sounds as _),
    ];
    // SAFETY: these have the signatures of the functions that they stand for.
    unsafe { replace_all(game, &functions) };
    with(|world| crate::sounds::set_material(game, world.material));
    let (path, turns) = (from.direction.extend(0.0), from.angles.is_some());
    let name = 0usize;
    type Play = unsafe extern "win64" fn(usize, usize, usize, *const usize, *const Vec4, f32, bool, bool) -> bool;
    // SAFETY: the signature of `PlayImpactEffect`. All that it asks the thing for is there.
    // Other tests need the game's own `AddDecal`.
    unsafe {
        game.with_replaced(ADD_DECAL, add_decal as *const c_void, |game| {
            let manager = *game.global::<usize>(MANAGER);
            game.function::<Play>(0x1_40d1_a280)(
                manager,
                reference.address(),
                set,
                &name,
                &path,
                from.length,
                turns,
                false,
            );
        });
    }
    WORLD.lock().unwrap().take().unwrap()
}

/// Checks what the game made of an impact.
fn check(impact: &Impact, both: &Both, world: &World, (hit, path): (Hit, Vec3), random: &mut Random) {
    let effect = world.effect.as_ref().expect("an effect");
    let contact = Contact { path, normal: hit.normal, is_from_behind: world.is_from_behind };
    assert_eq!(effect.duration, impact.duration);
    assert!(effect.direction.distance(contact.effect_direction(impact.direction)) < 2e-6);
    // The ray is in meters, so places go there and back.
    assert!(effect.place.distance(hit.place) < 1e-3, "{} instead of {}", effect.place, hit.place);
    assert_eq!(world.sounds.expect("sounds").1, [true; 2]);

    let look = look(&both.ours, impact).filter(|_| world.is_ground || world.takes_decals && world.thing != 0);
    assert_eq!(world.decal.is_some(), look.is_some());
    let Some((_, look)) = look else { return };
    let ours = Decal::of_effect(&look, hit, random);
    assert_eq!(world.field::<usize>(0x78), both.their(impact.textures));
    assert_eq!(world.field::<usize>(0x80), both.their(impact.other_textures));
    assert!(ours.place.distance(world.field(0x30)) < 1e-3);
    // For skin, the game takes the triangles that face this way, which are those on the far side of a body.
    assert!(ours.rotation.z_axis.distance(-world.field::<Vec3>(0x40)) < 1e-6);
    let size: Vec3 = world.field(0x8c);
    assert_eq!(ours.size, size);
    // The game has a faster but less exact sine.
    let rotation = Mat3::from_cols(world.field(0x00), world.field(0x10), world.field(0x20));
    assert!(ours.rotation.abs_diff_eq(rotation, 1e-5), "{} instead of {rotation}", ours.rotation);
    let quarter = match world.field::<u8>(0xcc) {
        0xff => None,
        number => Some(Quarter::ALL[usize::from(number)]),
    };
    assert_eq!(ours.quarter, quarter);
    let numbers: [f32; 4] = [0xa0, 0xb0, 0xb4, 0xbc].map(|offset| world.field(offset));
    assert_eq!(numbers, [look.parallax_scale, look.shininess, impact.angle, f32::from(look.color[0]) * (1.0 / 255.0)]);
    let flags: [u8; 5] = [0xce, 0xcf, 0xd0, 0xd1, 0xd2].map(|offset| world.field(offset));
    use f4_forms::material::Decal as Look;
    let bits = [Look::PARALLAX_SHADOWS, Look::HAS_HOLES, Look::BLENDS, Look::MULTIPLIES];
    assert_eq!(flags[..4], bits.map(|bit| u8::from(look.flags & bit != 0)));
    assert_eq!(flags[4], look.parallax_passes);
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn effects_of_all_impacts_match() {
    let mut game = game();
    let both = Both::get(&mut game);
    let [cell, mut physics, mut inner, mut bodies, mut thing] = [(); 5].map(|()| Memory::new());
    bodies.set(0x48, 0usize);
    inner.set(0x20, bodies.address());
    physics.set(0x60, inner.address());
    thing.set(0x28, 1000u32);
    let mut random = Random::new(1);
    let mut decals = 0;
    for impact in both.ours.impacts.iter().cycle().take(both.ours.impacts.len() * 5) {
        // A set with this impact, if there is one.
        let pair = both.ours.impact_sets.iter().find_map(|set| {
            let (material, _) = set.data.impacts.iter().find(|(_, link)| link.id == impact.id)?;
            Some((set.id, *material))
        });
        let Some((set, material)) = pair else { continue };
        let number = random.number();
        let normal = Vec3::from_array([(); 3].map(|()| random.signed_unit())).normalize();
        let (fraction, length) = (random.unit(), random.between(10.0, 500.0));
        let mut vector = || Vec3::from_array([(); 3].map(|()| random.signed_unit()));
        let (direction, angles) = (vector(), vector() * 3.0);
        let angles = (random.below(2) == 0).then_some(angles);
        let from = From { place: normal * 300.0, angles, direction, length };
        let place = Transform {
            rotation: rotation::from_angles(AngleOrder::Zxy, angles.unwrap_or_default()),
            translation: from.place,
            scale: 1.0,
        };
        let (start, way) = ray(&place, direction, length, angles.is_some());
        let world = World {
            cell: cell.address(),
            physics: physics.address(),
            material: both.their(Some(material)),
            thing: if random.below(3) == 0 { 0 } else { thing.address() },
            fraction,
            normal,
            is_ground: random.below(2) == 0,
            takes_decals: random.below(4) != 0,
            is_from_behind: random.below(4) == 0,
            ..World::default()
        };
        seed(&game, number);
        let world = play(&mut game, world, both.theirs[&set], from);
        let [their_start, their_way] = world.ray;
        // The ray is in meters, so places go there and back.
        assert!(start.distance(their_start) < 1e-3 && way.distance(their_way) < 1e-3, "{way} instead of {their_way}");
        let hit = Hit { place: start + way * fraction, normal };
        check(&impact.data, both, &world, (hit, way.normalize()), &mut Random::new(number));
        decals += usize::from(world.decal.is_some());
    }
    println!("{} impacts, {decals} decals", both.ours.impacts.len());
    assert!(decals > 500);
}
