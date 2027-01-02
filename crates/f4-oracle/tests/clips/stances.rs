//! Where the head and the weapon are.

use std::ffi::CString;

use f4_animation::{
    library::GraphId,
    speeds::stances::{Hold, Posture, Stance, Stances},
};
use f4_core::random::Random;
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use glam::Vec3;

use crate::{
    original::{Address, array, field, with_stream},
    world::{graph_files, some},
};

/// Lets the game read a file, and gives its `IAnimationStanceData`.
fn load(game: &Game, id: GraphId, contents: &[u8]) -> Address {
    type Load = unsafe extern "win64" fn(*const Memory, *const i8, Address) -> bool;
    type Get = unsafe extern "win64" fn(*const u64, *mut Address) -> bool;
    let path = CString::new(format!(r"Meshes\AnimTextData\AnimationStanceData\{id}.txt")).unwrap();
    let data = Memory::new();
    let mut stances = 0;
    with_stream(game, contents, |stream| {
        // SAFETY: the signatures of `AnimationStanceDataSingletonDBData::LoadImpl`, which only writes the number into the
        // object, and of `GetStanceDataForSubgraph`.
        unsafe {
            assert!(game.function::<Load>(0x1_416a_d2e0)(&raw const *data, path.as_ptr(), stream));
            assert!(game.function::<Get>(0x1_416a_b5d0)(&id.0, &raw mut stances));
        }
    });
    stances
}

/// A `NiAVObject` of a size.
fn skeleton(size: f32) -> Box<Memory> {
    const SIZE: usize = 0x6c;
    let mut skeleton = Memory::new();
    skeleton.set(SIZE, size);
    skeleton
}

/// A function in the table of an object.
fn function<F: Copy>(game: &Game, object: Address, offset: usize) -> F {
    // SAFETY: the callers ask for functions that the object has, with their signatures.
    unsafe { game.function(field(field(object, 0), offset)) }
}

/// The places of head, torso and aim for each stance, by its number.
fn bodies(game: &Game, stances: Address, size: f32) -> Vec<(u32, [[f32; 3]; 3])> {
    type Generate = unsafe extern "win64" fn(Address, *const Memory, *mut Memory);
    let mut places = Memory::new();
    let generate: Generate = function(game, stances, 0x20);
    // SAFETY: the signature of `GenerateNodeLocationDataArray`, which fills an array.
    unsafe {
        generate(stances, &raw const *skeleton(size), &raw mut *places);
        array::<(u32, [[f32; 3]; 3])>(places.address()).to_vec()
    }
}

/// An `AnimationStanceFireLocationData<NiPoint3>` with the number of its stance.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
struct Shot {
    stance: u32,
    _a: u32,
    ahead: [f32; 3],
    size: [i8; 2],
    start: [f32; 2],
    step: [f32; 2],
    grid: *const [f32; 3],
}

fn shots(game: &Game, stances: Address, hold: u32, size: f32, offset: Vec3) -> Vec<Shot> {
    type Generate = unsafe extern "win64" fn(Address, u32, *const Memory, *const [f32; 3], *mut Memory);
    const { assert!(size_of::<Shot>() == 0x30) };
    let mut shots = Memory::new();
    let generate: Generate = function(game, stances, 0x28);
    // SAFETY: the signature of `GenerateFireLocationDataArray`, which fills an array.
    unsafe {
        generate(stances, hold << 16, &raw const *skeleton(size), &offset.to_array(), &raw mut *shots);
        array::<Shot>(shots.address()).to_vec()
    }
}

const POSTURES: [Posture; 6] = [
    Posture::Normal,
    Posture::Sneaking,
    Posture::VeryLowCover,
    Posture::LowCover,
    Posture::MiddleCover,
    Posture::HighCover,
];

/// The original turns the offset by a matrix, whose last bits differ from what a quaternion gives.
fn assert_near(ours: Vec3, theirs: [f32; 3]) {
    assert!(ours.abs_diff_eq(theirs.into(), 1e-3), "{ours}, {theirs:?}");
}

/// Compares a file in all stances, and returns how many bodies, shots and places in grids there were.
fn compare(game: &Game, id: GraphId, data: &[u8], random: &mut Random) -> [usize; 3] {
    let ours = Stances::read(data).unwrap();
    let theirs = load(game, id, data);
    let size = random.between(0.5, 2.0);
    let offset =
        if random.below(3) == 0 { Vec3::ZERO } else { Vec3::from([(); 3].map(|()| random.signed_unit() * 50.0)) };
    let bodies = bodies(game, theirs, size);
    let mut counts = [0; 3];
    for (number, posture) in POSTURES.into_iter().enumerate() {
        for is_sighted in [false, true] {
            let stance = Stance { posture, is_sighted };
            // `GetStanceKey` of the game.
            let key = number as u32 | u32::from(is_sighted) << 8;
            let body = ours.body(stance);
            let original = bodies.iter().find(|(there, _)| *there == key);
            assert_eq!(body.is_some(), original.is_some());
            if let (Some(body), Some((_, places))) = (body, original) {
                let joints = [body.head, body.torso, body.aim];
                assert_eq!(joints.map(|joint| joint.point(size, Vec3::ZERO).to_array()), *places);
                counts[0] += 1;
            }
            for hold in [0_u32, 1, 2, 0x100, 0x200, 0x201, 0x202, 0x300, 0x301, 0x400, 0x401] {
                let [attack, place, ..] = hold.to_le_bytes();
                let shot = ours.shot(stance, Hold { attack, place });
                let original = shots(game, theirs, hold, size, offset).into_iter().find(|shot| shot.stance == key);
                assert_eq!(shot.is_some(), original.is_some(), "{stance:?} {hold:x}");
                let (Some(shot), Some(original)) = (shot, original) else { continue };
                counts[1] += 1;
                assert_near(shot.ahead.point(size, offset), original.ahead);
                let count = usize::try_from(original.size[0]).unwrap() * usize::try_from(original.size[1]).unwrap();
                let Some(grid) = &shot.grid else {
                    assert_eq!(count, 0);
                    continue;
                };
                assert_eq!(
                    (grid.size.map(u8::cast_signed), grid.start, grid.step),
                    (original.size, original.start, original.step)
                );
                // SAFETY: the game has made so many places.
                let places = unsafe { std::slice::from_raw_parts(original.grid, count) };
                assert_eq!(grid.joints.len(), count);
                for (joint, place) in grid.joints.iter().zip(places) {
                    assert_near(joint.point(size, offset), *place);
                }
                counts[2] += count;
            }
        }
    }
    counts
}

fn add(sum: &mut [usize; 3], counts: [usize; 3]) {
    sum.iter_mut().zip(counts).for_each(|(sum, count)| *sum += count);
}

#[test]
#[ignore = "needs the game and its files"]
fn heads_and_weapons_are_in_the_same_places() {
    let game = &mut *game();
    let files = graph_files(game.behaviors(), "AnimationStanceData");
    assert!(files.len() > 2700);
    let mut random = Random::new(9);
    let mut counts = [0; 3];
    for (&id, path) in some(&files, 250) {
        let data = game.behaviors().file(path).unwrap();
        add(&mut counts, compare(game, id, &data, &mut random));
    }
    println!("bodies, shots, places in grids: {counts:?}");
    assert!(counts[0] > 1000 && counts[1] > 1000 && counts[2] > 100_000, "{counts:?}");
}

/// The second kind of file, and grids of any size, which the game's own files do not have.
#[test]
#[ignore = "needs the game and its files"]
fn made_up_stances_are_the_same() {
    let game = &mut *game();
    game.behaviors();
    let mut random = Random::new(10);
    let mut counts = [0; 3];
    for round in 0..300 {
        let is_plain = random.below(2) == 0;
        let name = if is_plain { "NiPoint3" } else { "AnimationBoneTransform" };
        let mut data = vec![name.len() as u8 + 1];
        data.extend(name.bytes().chain([0, 1, 0, 0, 0]));
        let joint = |data: &mut Vec<u8>, random: &mut Random| {
            if !is_plain {
                let turn = glam::Quat::from_rotation_x(random.angle()) * glam::Quat::from_rotation_z(random.angle());
                // Some files of add-ons have a rotation that is none.
                let turn = if random.below(5) == 0 { glam::Quat::from_xyzw(0.0, 0.0, 0.0, 0.0) } else { turn };
                data.extend([turn.w, turn.x, turn.y, turn.z].iter().flat_map(|number| number.to_le_bytes()));
            }
            data.extend((0..3).flat_map(|_| (random.signed_unit() * 100.0).to_le_bytes()));
        };
        // The same stance can be there twice.
        let key = |random: &mut Random| random.below(6) | random.below(2) << 8;
        let count = random.below(8);
        data.extend(count.to_le_bytes());
        for _ in 0..count {
            data.extend(key(&mut random).to_le_bytes());
            (0..3).for_each(|_| joint(&mut data, &mut random));
        }
        let count = random.below(8);
        data.extend(count.to_le_bytes());
        for _ in 0..count {
            data.extend((key(&mut random) | random.below(2) << 16 | random.below(2) << 24).to_le_bytes());
            joint(&mut data, &mut random);
            let size = [random.below(4) as u8, random.below(4) as u8];
            data.extend(size);
            data.extend((0..4).flat_map(|_| (random.signed_unit() * 30.0).to_le_bytes()));
            (0..size[0] * size[1]).for_each(|_| joint(&mut data, &mut random));
        }
        add(&mut counts, compare(game, GraphId(1_000_000 + round), &data, &mut random));
    }
    assert!(counts[0] > 500 && counts[1] > 300 && counts[2] > 500, "{counts:?}");
}
