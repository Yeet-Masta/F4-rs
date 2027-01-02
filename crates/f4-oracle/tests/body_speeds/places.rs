//! Whether people are at a place.

use f4_ai::{
    life::Movement,
    movement::body::{
        height::measured,
        place::{Visitor, in_water, way_in_world},
    },
};
use f4_core::random::Random;
use f4_oracle::game::game;
use glam::Vec3;

use crate::original::{self, World, amount, chance, pick};

const SCALE: f32 = 69.991_25;

#[test]
#[ignore = "needs the game's executable"]
fn people_are_at_the_same_places() {
    const IS_AT: usize = 0x1_40da_2650;
    const LOCATION: usize = 0x1_40d7_04e0;
    const CELL: usize = 0xb8;
    /// Where a cell says whether it has water.
    const HAS_WATER: usize = 0x40;

    let mut game = game();
    let made = original::prepare(&mut game);
    let cell = original::zeros(0x400);
    let mut random = Random::new(51);
    let [mut there, mut under] = [0; 2];
    for _ in 0..50_000 {
        let world = World::new(&mut random);
        made.set(&game, &world, 2);
        let has_water = chance(&mut random, 2);
        // SAFETY: the places are those of the original's fields.
        unsafe {
            *((made.actor + CELL) as *mut usize) = cell;
            *((cell + HAS_WATER) as *mut u8) = if has_water { 2 } else { 0 };
        }
        let height = measured(world.lowest.z, world.highest.z, world.scale);
        let visitor = Visitor {
            feet: world.feet,
            height,
            support: world.tilt.map(|_| world.support),
            radius: SCALE * world.radius,
            is_quadruped: world.is_quadruped,
        };
        let radius = amount(&mut random, 200.0);
        let near = Vec3::from([(); 3].map(|()| amount(&mut random, 250.0)));
        let above = pick(&mut random, &[-30.0, 30.0 + height, -29.0, 0.0, 158.0, near.z]);
        let place = world.feet + near.with_z(above);
        let [reaches, height_counts] = [(); 2].map(|()| chance(&mut random, 2));
        // SAFETY: the signature is that of the original.
        let is_at = unsafe {
            let ask = game.function::<unsafe extern "win64" fn(usize, &Vec3, f32, bool, bool) -> bool>(IS_AT);
            ask(made.actor, &place, radius, reaches, height_counts)
        };
        assert_eq!(is_at, visitor.is_at(place, radius, reaches, height_counts), "{visitor:?} {place} {radius}");
        there += usize::from(is_at);

        // SAFETY: as above. What it gives is a place in the actor or in the part for those close by.
        let location =
            unsafe { *game.function::<unsafe extern "win64" fn(usize) -> *const Vec3>(LOCATION)(made.actor) };
        let swims = world.posture.movement.contains(Movement::SWIMS);
        let surface = (swims && has_water && world.surface != -f32::MAX).then_some(world.surface);
        assert_eq!(location, in_water(world.feet, height, surface), "{world:?}");
        under += usize::from(location != world.feet);
    }
    println!("{there} are there, {under} in water");
    assert!(there > 1000 && under > 1000);
}

#[test]
#[ignore = "needs the game's executable"]
fn ways_lead_in_the_same_direction() {
    const GO: usize = 0x1_40dc_82d0;
    let game = game();
    let mut random = Random::new(52);
    for _ in 0..20_000 {
        let heading = amount(&mut random, 7.0);
        let pitch = if chance(&mut random, 2) { 0.0 } else { amount(&mut random, 2.0) };
        let way = original::vector(&mut random, 100.0);
        let start = original::vector(&mut random, 1000.0);
        let [mut theirs, mut place] = [way, start].map(|it| it.extend(0.0));
        // SAFETY: the signature is that of the original, which changes both vectors.
        unsafe {
            let go = game.function::<unsafe extern "win64" fn(*mut glam::Vec4, f32, *mut glam::Vec4, f32)>(GO);
            go(&raw mut place, heading, &raw mut theirs, pitch);
        }
        let ours = way_in_world(way, heading, pitch);
        // The original has other formulas for sines, which are off in the last bits.
        let tolerance = 1e-6 * (way.length() + 1.0);
        assert!((ours - theirs.truncate()).length() < tolerance, "{ours} {theirs}");
        assert!((start + ours - place.truncate()).length() < tolerance + 1e-3);
    }
}
