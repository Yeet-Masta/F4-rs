//! Effects that throw decals.

use std::{ffi::c_void, sync::Mutex};

use f4_core::{maths::Transform, random::Random};
use f4_forms::material;
use f4_oracle::{game::game, shading::Memory};
use f4_scene::decals::{
    Hit, Quarter,
    spray::{Spray, SprayReach},
};
use glam::{Mat3, Vec3, Vec4};

use crate::{choice::UNITS, replace_all};

/// Where the drop hits, what the game has asked, and the decal that it makes.
struct Flight {
    hit: Option<Hit>,
    physics: usize,
    ray: [Vec3; 2],
    decal: Option<Box<[u32; 0xf0 / 4]>>,
}

static FLIGHT: Mutex<Option<Flight>> = Mutex::new(None);

unsafe extern "win64" fn physics_of_cell(_: usize) -> usize {
    FLIGHT.lock().unwrap().as_ref().unwrap().physics
}
unsafe extern "win64" fn layers(_: u32, _: bool) -> u64 {
    0
}
/// Stands for `bhkWorld::PickObject`, which gives a list of hits here.
unsafe extern "win64" fn cast_ray(_: usize, ray: *const u8) -> bool {
    let mut flight = FLIGHT.lock().unwrap();
    let flight = flight.as_mut().unwrap();
    // SAFETY: a `bhkPickData` has the start and the way at these places, and where to put hits.
    unsafe {
        flight.ray = [0x20, 0x30].map(|offset| ray.add(offset).cast::<Vec3>().read_unaligned() * UNITS);
        let list = ray.add(0xd0).cast::<*mut u8>().read();
        if let Some(hit) = flight.hit {
            let first = list.add(0x20).cast::<*mut u8>().read();
            first.cast::<[Vec4; 2]>().write([(hit.place / UNITS).extend(0.0), hit.normal.extend(0.0)]);
            first.add(0x40).cast::<u32>().write(0);
            list.add(0x28).cast::<u32>().write(1);
        }
    }
    flight.hit.is_some()
}
unsafe extern "win64" fn nothing() -> usize {
    0
}
unsafe extern "win64" fn some_cell(_: usize, _: usize) -> usize {
    1
}
/// Stands for `TESObjectCELL::AddDecal`.
unsafe extern "win64" fn add_decal(_: usize, decal: *const [u32; 0xf0 / 4], _: bool) {
    // SAFETY: the data of a decal has this size.
    FLIGHT.lock().unwrap().as_mut().unwrap().decal = Some(Box::new(unsafe { decal.read() }));
}

#[test]
#[ignore = "needs the game's executable"]
fn drops_match() {
    const INTERFACE: usize = 0x1_458d_0898;
    let mut game = game();
    let functions: [(usize, *const c_void); 7] = [
        (0x1_403b_49a0, physics_of_cell as _),
        (0x1_41da_5830, layers as _),
        (0x1_41d7_0640, cast_ray as _),
        (0x1_41d8_c5f0, nothing as _),
        (0x1_4040_8580, nothing as _),
        (0x1_400f_8c40, some_cell as _),
        (0x1_403b_b610, add_decal as _),
    ];
    // SAFETY: the signatures are the same, or arguments and results are not used.
    unsafe { replace_all(&mut game, &functions) };
    let [interface, mut impact, mut effect, mut object, mut physics, mut inner, mut bodies] =
        [(); 7].map(|()| Memory::new());
    inner.set(0x20, bodies.address());
    physics.set(0x60, inner.address());
    // The body is ground.
    bodies.set(0x46, 1u16);
    // SAFETY: where the game has the menus. None pauses it.
    let old = unsafe { game.global::<usize>(INTERFACE).replace(interface.address()) };
    let mut random = Random::new(31);
    let [mut landed, mut ended] = [0; 2];
    for seed in 1..4000u32 {
        let reach: SprayReach = game.settings(if seed % 3 == 0 { seed } else { 0 });
        let mut vector = |most: f32| Vec3::from_array([(); 3].map(|()| random.between(-most, most)));
        let turn = vector(3.0);
        let source = Transform {
            rotation: Mat3::from_rotation_x(turn.x) * Mat3::from_rotation_z(turn.y),
            translation: vector(500.0),
            scale: 1.0,
        };
        let normal = vector(1.0).normalize();
        let hit = (random.below(4) != 0).then(|| Hit { place: source.translation + normal * 20.0, normal });
        let age = random.between(0.0, 1.2);
        let flags = random.below(32) as u8;
        let width = random.between(1.0, 30.0);
        let look = material::Decal { width: [width, width * 2.0], flags, ..material::Decal::default() };
        let count = random.below(3);

        impact.set(0x68, 1usize);
        impact.set(0x98, look.width);
        impact.set(0xb5, flags);
        effect.set(0x10, 2.0f32);
        effect.set(0x18, 1usize);
        effect.set(0x20, age * 2.0);
        effect.set(0x30, object.address());
        object.set_transform(0x70, &source);
        let mut emitter = [count as usize, impact.address(), effect.address()];
        *FLIGHT.lock().unwrap() = Some(Flight { hit, physics: physics.address(), ray: [Vec3::ZERO; 2], decal: None });
        // SAFETY: the signatures of `BSRandom::Init` and of `BGSDecalEmitter::Update`, which begins with the count.
        unsafe {
            game.function::<unsafe extern "win64" fn(u32)>(0x1_41b1_2b10)(seed);
            game.function::<unsafe extern "win64" fn(*mut usize)>(0x1_4018_2e10)(emitter.as_mut_ptr());
        }
        let Flight { ray: [start, way], decal, .. } = FLIGHT.lock().unwrap().take().unwrap();

        let mut numbers = Random::new(seed);
        let mut spray = Spray::new(count);
        let drop = spray.throw(&source, age, &look, &reach, &mut numbers);
        let is_finished = emitter[0].to_le_bytes()[4] != 0;
        assert_eq!(drop.is_none(), is_finished, "{count} at {age}");
        let Some(drop) = drop else {
            ended += 1;
            continue;
        };
        // The ray is in meters, so places go there and back.
        assert!(start.distance(drop.start) < 1e-2 && way.distance(drop.end - drop.start) < 1e-2, "{way} {drop:?}");
        assert_eq!(decal.is_some(), hit.is_some());
        let (Some(theirs), Some(hit)) = (decal, hit) else { continue };
        let ours = spray.land(drop, hit, &look, &mut numbers);
        landed += 1;
        let number = |offset: usize| f32::from_bits(theirs[offset / 4]);
        let vector = |offset: usize| Vec3::new(number(offset), number(offset + 4), number(offset + 8));
        assert!(vector(0x30).distance(ours.place) < 1e-2);
        assert_eq!(vector(0x8c), ours.size);
        let quarter = theirs[0xcc / 4].to_le_bytes()[0];
        assert_eq!(ours.quarter, Some(quarter).filter(|&all| all != 0xff).map(|number| Quarter::ALL[number as usize]));
        assert_eq!(emitter[0] as u32, count - 1);
        let rotation = Mat3::from_cols(vector(0x00), vector(0x10), vector(0x20));
        // The game has a faster but less exact sine.
        assert!(rotation.abs_diff_eq(ours.rotation, 1e-5), "{rotation} instead of {}", ours.rotation);
    }
    // SAFETY: as above.
    unsafe { game.global::<usize>(INTERFACE).write(old) };
    let _: SprayReach = game.settings(0);
    println!("{landed} landed, {ended} ended");
    assert!(landed > 800 && ended > 1000);
}
