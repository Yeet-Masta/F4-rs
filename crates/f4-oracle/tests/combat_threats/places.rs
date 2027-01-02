//! Directions and distances: the same places and angles for both.

use std::{
    f32::consts::{FRAC_PI_4, TAU},
    ffi::c_void,
    ptr,
};

use f4_ai::combat::questions::{
    directions::{
        Arc, aim_along, aim_at, aim_from_body, along_aim, along_heading, angle_between, eighth, gained_distance,
        is_between, is_nearly_straight, is_to_the_right, turn_for_animation, with_body,
    },
    distances::{Bounds, HeightSettings, Posture, Standing},
};
use f4_core::{
    maths::{AngleOrder, rotation},
    random::Random,
};
use f4_oracle::game::{Game, game};
use glam::{Vec2, Vec3};
use proptest::prelude::*;

use super::{
    dangers::prepare_shapes,
    stage::{Object, replaced},
    world::{STAND_INS, World, answer, at, cases, vector},
};

type Place = *const [f32; 3];

/// A place. Every fourth time all its numbers are round, so that places are often the same or in one line.
fn place(random: &mut Random) -> Vec3 {
    let place = vector(random, 500.0);
    if random.below(4) == 0 { (place / 250.0).round() * 250.0 } else { place }
}

fn angle(random: &mut Random) -> f32 {
    if random.below(4) == 0 { FRAC_PI_4 * random.below(9) as f32 } else { random.between(0.0, TAU) }
}

fn is_near(one: impl AsRef<[f32]>, other: impl AsRef<[f32]>, tolerance: f32) -> bool {
    one.as_ref().iter().zip(other.as_ref()).all(|(one, other)| {
        (one - other).abs() <= tolerance * one.abs().max(1.0) || one.to_bits() == other.to_bits() || one == other
    })
}

/// Sines and cosines are not the same to the last bit where the game has functions of its own for them.
const SINES: f32 = 2e-6;

proptest! {
    #![proptest_config(cases(20_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn directions_of_places(seed: u32) {
        let game = game();
        let mut random = Random::new(seed);
        let random = &mut random;
        let [one, two, three] = [place(random), place(random), place(random)];
        let (a, b, c) = (one.to_array(), two.to_array(), three.to_array());
        let (first, second) = (angle(random), angle(random));

        // SAFETY: functions of numbers and places, with the signatures of the originals.
        unsafe {
            let between = game.function::<unsafe extern "win64" fn(Place, Place, Place) -> bool>(0x1_410b_87a0);
            prop_assert_eq!(is_between(one, [two, three]), between(&a, &b, &c));
            let side = game.function::<unsafe extern "win64" fn(Place, Place, Place) -> bool>(0x1_410b_8840);
            prop_assert_eq!(is_to_the_right(three, one, two), side(&a, &b, &c));
            let gain = game.function::<unsafe extern "win64" fn(Place, Place, Place) -> f32>(0x1_410b_7720);
            // The parts are added up in another order, and can nearly cancel each other.
            prop_assert!((gained_distance([one, two], three) - gain(&a, &b, &c)).abs() <= 1e-3);

            // The place where one stands is the first, and then come the goal and the one to compare with.
            let compare = game.function::<unsafe extern "win64" fn(Place, Place, Place) -> f32>(0x1_410b_8640);
            let theirs = compare(&a, &b, &c);
            let ours = angle_between(one, two, three);
            prop_assert!(is_near([ours], [theirs], 1e-6), "{ours} {theirs}");
            let straight = game.function::<unsafe extern "win64" fn(f32, f32) -> bool>(0x1_410b_8770);
            prop_assert_eq!(is_nearly_straight(first * 0.5, second * 0.5), straight(first * 0.5, second * 0.5));
            let way = game.function::<unsafe extern "win64" fn(Place, Place, Place, f32) -> bool>(0x1_410b_8720);
            prop_assert_eq!(is_nearly_straight(theirs, second * 0.5), way(&a, &b, &c, second * 0.5));
            let part = game.function::<unsafe extern "win64" fn(f32) -> i32>(0x1_410b_8920);
            prop_assert_eq!(eighth(first - 3.0) as i32, part(first - 3.0));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn aims_and_vectors(seed: u32) {
        type OfHeading = unsafe extern "win64" fn(f32, *mut [f32; 3]) -> usize;
        type OfAim = unsafe extern "win64" fn(f32, f32, *mut [f32; 3]) -> usize;
        type OfBody = unsafe extern "win64" fn(f32, f32, Place, *mut [f32; 3]) -> usize;
        type Aim = unsafe extern "win64" fn(Place, *mut f32, *mut f32);
        type AimOfBody = unsafe extern "win64" fn(Place, Place, *mut f32, *mut f32);
        type AimAt = unsafe extern "win64" fn(*mut [f32; 3], Place, Place) -> usize;
        type InArc = unsafe extern "win64" fn(Place, Place, f32, f32) -> bool;

        let game = game();
        let mut random = Random::new(seed);
        let random = &mut random;
        let aim = Vec2::new(angle(random), random.between(-1.5, 1.5));
        let leaning = random.below(2) as f32;
        let body = Vec3::new(random.between(-1.5, 1.5) * leaning, random.between(-1.5, 1.5) * leaning, angle(random));
        let [start, goal] = [place(random), place(random)];
        let mut theirs = [0.0; 3];
        let (mut heading, mut down) = (0.0, 0.0);
        // SAFETY: as above, with room for the results.
        unsafe {
            game.function::<OfHeading>(0x1_410b_7830)(aim.x, &mut theirs);
            prop_assert!(is_near(along_heading(aim.x).to_array(), theirs, SINES));
            game.function::<OfAim>(0x1_410b_7880)(aim.x, aim.y, &mut theirs);
            prop_assert!(is_near(along_aim(aim).to_array(), theirs, SINES));
            game.function::<OfBody>(0x1_410b_78e0)(aim.x, aim.y, &body.to_array(), &mut theirs);
            prop_assert!(is_near(with_body(body, along_aim(aim)).to_array(), theirs, SINES));

            let vector = goal - start;
            game.function::<Aim>(0x1_410b_8990)(&vector.to_array(), &mut heading, &mut down);
            prop_assert!(is_near(aim_along(vector).to_array(), [heading, down], 1e-6), "{vector} {heading} {down}");
            if vector != Vec3::ZERO {
                game.function::<AimOfBody>(0x1_410b_8aa0)(&vector.to_array(), &body.to_array(), &mut heading, &mut down);
                let ours = aim_from_body(body, vector);
                // Straight to the left and to the right are the same.
                let is_same = is_near([ours.x], [heading], 1e-4) || ours.x.abs() + heading.abs() > TAU - 0.01;
                let is_steep = (ours.y.abs() - 1.57).abs() < 0.01;
                prop_assert!(is_steep || is_same && is_near([ours.y], [down], 1e-4), "{ours} {heading} {down}");
                game.function::<AimAt>(0x1_410a_f070)(&mut theirs, &start.to_array(), &goal.to_array());
                let ours = aim_at(start, goal);
                // NiASin is a little off on its own.
                prop_assert!(is_near([ours.y, 0.0, ours.x], theirs, 3e-4), "{ours} {theirs:?}");
            }
            // Not exactly at a round angle, where the last bit decides.
            let width = angle(random) + 1e-3;
            let in_arc = game.function::<InArc>(0x1_410b_8b10)(&start.to_array(), &goal.to_array(), aim.x, width);
            prop_assert_eq!(Arc::level(width).contains(goal, start, aim), in_arc, "{} {} {:?} {}", start, goal, aim, width);
        }
    }
}

/// How something is turned, of which the game asks it. `f4_core` has its own test for that, and here both begin with the
/// same numbers: the search for a distance makes more of the smallest difference.
unsafe extern "win64" fn orientation(object: usize, matrix: *mut [[f32; 4]; 3]) -> *mut [[f32; 4]; 3] {
    // SAFETY: something of the test, and the game gives room for the result.
    unsafe {
        let angles = Vec3::from_array(at(object, 0xc0));
        let axes = rotation::from_angles(AngleOrder::Zyx, angles).to_cols_array_2d();
        matrix.write(axes.map(|[x, y, z]| [x, y, z, 0.0]));
    }
    matrix
}

unsafe extern "win64" fn lowest(object: usize, corner: *mut [f32; 3]) -> *mut [f32; 3] {
    // SAFETY: the game gives back an object of the test, and room for the result.
    unsafe { corner.write(at(object, answer::VELOCITY)) };
    corner
}

unsafe extern "win64" fn highest(object: usize, corner: *mut [f32; 3]) -> *mut [f32; 3] {
    // SAFETY: as above.
    unsafe { corner.write(at(object, answer::WAY)) };
    corner
}

/// Where the game keeps how fast things fall in the world.
pub const WORLD_GRAVITY: usize = 0x1_45ad_87c0;

/// Something with a box.
fn any_bounds(random: &mut Random, functions: *const *const c_void) -> (Bounds, Object) {
    let (one, other) = (vector(random, 100.0), vector(random, 100.0));
    let bounds =
        Bounds { place: place(random), rotation: vector(random, 3.0), min: one.min(other), max: one.max(other) + 1.0 };
    let mut object = Object::new(0xe00);
    object.set(0, functions);
    object.set(0xd0, bounds.place.to_array());
    object.set(0xc0, bounds.rotation.to_array());
    object.set(answer::VELOCITY, bounds.min.to_array());
    object.set(answer::WAY, bounds.max.to_array());
    (bounds, object)
}

proptest! {
    #![proptest_config(cases(5_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn distances_of_boxes(seed: u32) {
        let mut game = game();
        prepare_shapes(&game);
        let mut random = Random::new(seed);
        let random = &mut random;
        let mut functions = Box::new([ptr::null::<c_void>(); 0x140]);
        functions[0x498 / 8] = lowest as *const c_void;
        functions[0x4a0 / 8] = highest as *const c_void;
        let [(one, their_one), (other, their_other)] = [(); 2].map(|()| any_bounds(random, functions.as_ptr()));
        let place = place(random);
        let stand_ins = [(0x1_4040_8790, orientation as *const c_void)];
        // SAFETY: the signatures of the originals, and objects that have what they look at.
        let (between, to_place) = unsafe {
            let between: unsafe extern "win64" fn(usize, usize) -> f32 = game.function(0x1_410b_6e20);
            let to_place: unsafe extern "win64" fn(usize, Place) -> f32 = game.function(0x1_410b_7100);
            replaced(&mut game, &stand_ins, || {
                (between(their_one.address(), their_other.address()), to_place(their_one.address(), &place.to_array()))
            })
        };
        prop_assert_eq!(one.distance_squared_to(place), to_place);
        prop_assert_eq!(one.distance_squared(&other), between);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn distances_of_people(seed: u32) {
        let mut game = game();
        let mut random = Random::new(seed);
        let random = &mut random;
        let settings: HeightSettings = game.settings(if seed.is_multiple_of(2) { seed } else { 0 });
        let world = World::new(&game, random);
        let [one, other] = [1, 2].map(|index| world.thing(index).address());
        let standing = |index| Standing {
            place: world.place_of(index),
            height: world.get(index, answer::HEIGHT),
            posture: if world.get::<f32>(index, answer::FLOAT_HEIGHT) > 0.0 {
                Posture::Floating
            } else if world.get::<u32>(index, answer::HAS_MUZZLE) != 0 {
                Posture::OnCeiling
            } else {
                Posture::Standing
            },
        };
        let (ours, theirs) = compare_people(&mut game, &settings, [one, other], [standing(1), standing(2)]);
        prop_assert!(is_near(ours, theirs, 1e-6), "{ours:?} {theirs:?}");

        // Whether somebody would hit something from where they aim.
        type InArc = unsafe extern "win64" fn(usize, Place, Place, f32, f32) -> bool;
        let (start, goal) = (place(random), place(random) + 0.5);
        let arc = Arc { width: angle(random) + 1e-3, height: angle(random) + 1e-3 };
        let aim = Vec2::new(world.get(1, answer::AIM_HEADING), world.get(1, answer::AIM_DOWN));
        // SAFETY: the signature of the original, and somebody who has what it looks at.
        let is_inside = unsafe {
            let in_arc: InArc = game.function(0x1_410b_0800);
            replaced(&mut game, &STAND_INS, || {
                in_arc(one, &start.to_array(), &goal.to_array(), arc.width, arc.height)
            })
        };
        prop_assert_eq!(arc.contains(goal, start, aim), is_inside);

        // How far somebody in a fight turns to their target.
        let (mut person, fighter) = (Object::new(0xe00), Object::new(0x10));
        person.set(0, world.get::<usize>(1, 0));
        person.set(0xd0, world.place_of(1).to_array());
        person.set(0x328, fighter.address());
        let heading = angle(random);
        person.set(answer::HEADING, heading);
        let mut way = 1.0;
        // SAFETY: the signature of the original, and somebody who has what it looks at.
        let turn = unsafe {
            game.function::<unsafe extern "win64" fn(usize, usize, *mut f32) -> f32>(0x1_410a_ebd0)(
                person.address(), other, &mut way,
            )
        };
        prop_assert!(is_near([turn_for_animation(heading, world.place_of(1), world.place_of(2))], [turn], 1e-6));
    }
}

/// The gap in height, the distance for who walks, and that for a blow.
fn compare_people(
    game: &mut Game,
    settings: &HeightSettings,
    [one, other]: [usize; 2],
    [ours, our_target]: [Standing; 2],
) -> ([f32; 3], [f32; 3]) {
    /// Somebody hangs from the ceiling who has a muzzle here.
    unsafe extern "win64" fn is_on_ceiling(person: usize) -> bool {
        // SAFETY: somebody of the test.
        unsafe { at::<u32>(person, answer::HAS_MUZZLE) != 0 }
    }
    type OfPlaces = unsafe extern "win64" fn(Place, Place, f32, f32) -> f32;
    type OfPeople = unsafe extern "win64" fn(usize, usize) -> f32;

    let (a, b) = (ours.place.to_array(), our_target.place.to_array());
    let (high, other_high) = (ours.height, our_target.height);
    let functions = [&STAND_INS[..], &[(0x1_40da_75d0, is_on_ceiling as *const c_void)]].concat();
    // SAFETY: the signatures of the originals, and people who have what they look at.
    let theirs = unsafe {
        let gap: OfPlaces = game.function(0x1_410b_6680);
        let walking: OfPlaces = game.function(0x1_410b_6740);
        let melee: OfPeople = game.function(0x1_410b_6b70);
        replaced(game, &functions, || {
            [gap(&a, &b, high, other_high), walking(&a, &b, high, other_high), melee(one, other)]
        })
    };
    let ours = [
        settings.gap(&ours, &our_target),
        settings.walking_distance_squared(&ours, &our_target),
        settings.melee_distance_squared(&ours, &our_target),
    ];
    (ours, theirs)
}
