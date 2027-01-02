//! How things fly, and where to aim.

use std::{f32::consts::TAU, ffi::c_void, ptr};

use f4_ai::{
    combat::questions::{
        directions::aim_at,
        distances::{Bounds, Goal},
        flight::{Archer, Flight, LeadSettings, Throw, Trail, farthest, passes, speed},
    },
    detection::BodyPart,
};
use f4_core::{formulas::archery::Bow, random::Random};
use f4_forms::projectile::Projectile;
use f4_oracle::game::game;
use glam::{Vec2, Vec3};
use proptest::prelude::*;

use super::{
    hands::set_fall,
    stage::{Object, Shared, replaced},
    world::{STAND_INS, World, answer, at, cases, vector},
};

type Place = *const [f32; 3];
type Found = *mut [f32; 3];

fn is_near(ours: Vec3, theirs: [f32; 3], tolerance: f32) -> bool {
    ours.to_array().iter().zip(theirs).all(|(ours, theirs)| (ours - theirs).abs() <= tolerance * ours.abs().max(1.0))
}

proptest! {
    #![proptest_config(cases(20_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn shots_are_aimed_the_same(seed: u32, is_high: bool) {
        type Angle = unsafe extern "win64" fn(f32, f32, f32, f32, bool) -> f32;
        type AngleAlong = unsafe extern "win64" fn(Found, f32, f32, bool) -> f32;
        type Time = unsafe extern "win64" fn(f32, f32, f32) -> f32;
        type Lead = unsafe extern "win64" fn(Found, Place, Place, Place, f32, f32, bool) -> usize;
        type Passes = unsafe extern "win64" fn(Place, Place, f32, Place, f32, Found) -> bool;
        type Farthest = unsafe extern "win64" fn(usize, f32) -> f32;

        let game = game();
        let mut random = Random::new(seed);
        let random = &mut random;
        let settings: LeadSettings = game.settings(0);
        let world_fall = set_fall(&game, random);
        let throw = if is_high { Throw::High } else { Throw::Low };
        let gravity = [0.0, random.between(0.05, 1.5)][random.below(2) as usize];
        let flight = Flight { speed: random.between(300.0, 6000.0), fall: gravity * world_fall, throw };
        let size = [0.5, 1.0, 300.0, 3000.0, 9000.0][random.below(5) as usize];
        let start = vector(random, 500.0);
        let goal = start + vector(random, size);
        let velocity = vector(random, 300.0) * random.below(3).min(1) as f32;
        let way = goal - start;
        let (distance, heading) = (way.truncate().length(), random.between(0.0, TAU));
        // SAFETY: the signatures of the originals, with room for the results.
        unsafe {
            if gravity > 0.0 {
                let angle = flight.angle(distance, way.z);
                let theirs = game.function::<Angle>(0x1_410a_fa50)(distance, way.z, flight.speed, flight.fall, is_high);
                prop_assert!((angle - theirs).abs() <= 1e-6, "{angle} {theirs}");
                let mut vector = way.to_array();
                let along = game.function::<AngleAlong>(0x1_410a_fb10);
                let theirs = along(&mut vector, flight.speed, gravity, is_high);
                prop_assert!((flight.angle_along(way) - theirs).abs() <= 1e-4);
            }
            let angle = random.between(-1.0, 1.0);
            let time = game.function::<Time>(0x1_410a_fb60)(distance, angle, flight.speed);
            prop_assert_eq!(flight.time(distance, angle), time);

            let mut theirs = [0.0; 3];
            let lead = game.function::<Lead>(0x1_410a_f320);
            let places = [start, goal, velocity].map(|place| place.to_array());
            lead(&mut theirs, &places[0], &places[1], &places[2], flight.speed, flight.fall, is_high);
            let ours = settings.aim_point(start, goal, velocity, &flight);
            prop_assert!(is_near(ours, theirs, 2e-4), "{ours} {theirs:?}");

            let passes_by = game.function::<Passes>(0x1_410b_0090);
            let has_place = passes_by(&places[0], &places[2], gravity, &places[1], heading, &mut theirs);
            let ours = passes(start, velocity, flight.fall, goal, heading);
            prop_assert_eq!(ours.is_some(), has_place);
            // If it flies along the line, where it crosses that is anywhere.
            if let Some(ours) = ours.filter(|place| place.is_finite() && place.length() < 1e5) {
                prop_assert!(is_near(ours, theirs, 1e-3), "{ours} {theirs:?}");
            }
        }

        let motions = [Projectile::MISSILE, Projectile::GRENADE, Projectile::BEAM, Projectile::FLAMES];
        let record = Projectile {
            flags: motions[random.below(4) as usize] | random.below(2),
            gravity,
            speed: random.between(100.0, 9000.0),
            range: random.between(100.0, 9000.0),
            ..Projectile::default()
        };
        let mut theirs = Object::new(0x180);
        theirs.set(0xc0, record.flags);
        theirs.set(0xc4, [record.gravity, record.speed, record.range]);
        let shot_with = [0.0, flight.speed][random.below(2) as usize];
        // SAFETY: as above, with a record that has what this looks at.
        let range = unsafe { game.function::<Farthest>(0x1_410a_fde0)(theirs.address(), shot_with) };
        prop_assert_eq!(farthest(&record, shot_with, world_fall), range);
    }
}

unsafe extern "win64" fn lowest(object: usize, corner: Found) -> Found {
    // SAFETY: the game gives back something of the test, and room for the result.
    unsafe { corner.write((Vec3::from_array(at(object, answer::WAY)) - 200.0).to_array()) };
    corner
}
unsafe extern "win64" fn highest(object: usize, corner: Found) -> Found {
    // SAFETY: as above.
    unsafe { corner.write((Vec3::from_array(at(object, answer::WAY)) + 300.0).to_array()) };
    corner
}
/// Each part of a body is somewhere else.
unsafe extern "win64" fn part(object: usize, place: Found, part: u32) -> Found {
    // SAFETY: as above.
    unsafe { place.write((Vec3::from_array(at(object, 0xd0)) + Vec3::splat(part as f32 * 10.0)).to_array()) };
    place
}
/// The actor value that makes projectiles faster is the only one that anybody has here.
unsafe extern "win64" fn skill(values: usize) -> f32 {
    // SAFETY: the values are a part of somebody.
    unsafe { at(values - 0x58, answer::GRAVITY) }
}
extern "win64" fn nothing() -> usize {
    0
}

proptest! {
    #![proptest_config(cases(10_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn targets_are_aimed_at_the_same(seed: u32, part_number in 0_u32..5, is_high: bool) {
        type Spot = unsafe extern "win64" fn(Found, usize, u32) -> usize;
        type Aim = unsafe extern "win64" fn(Found, Place, usize, f32, f32, u32) -> usize;
        type Lead = unsafe extern "win64" fn(Found, Place, usize, f32, f32, u32, bool) -> usize;
        type Speed = unsafe extern "win64" fn(usize, usize, *const [usize; 2]) -> f32;
        type Nearest = unsafe extern "win64" fn(usize, Place, f32, Found);

        let mut game = game();
        let mut random = Random::new(seed);
        let random = &mut random;
        let settings: LeadSettings = game.settings(0);
        let bow: Bow = Shared::default().vary(&game, 0);
        let world_fall = set_fall(&game, random);
        let mut world = World::new(&game, random);
        for index in [1, 4] {
            let functions = &mut world.thing_mut(index).functions;
            functions[0x498 / 8] = lowest as *const c_void;
            functions[0x4a0 / 8] = highest as *const c_void;
            functions[0x898 / 8] = part as *const c_void;
        }
        // Somebody or something.
        let target = [1, 4][random.below(2) as usize];
        let place = world.place_of(target);
        let way = Vec3::from_array(world.get(target, answer::WAY));
        let goal = if target == 1 {
            let of_body = |part| {
                let number = match part {
                    BodyPart::Eyes => 1.0,
                    BodyPart::Head => 2.0,
                    BodyPart::Torso => 3.0,
                    BodyPart::Feet => 4.0,
                };
                place + Vec3::splat(number * 10.0)
            };
            Goal::Person(of_body)
        } else {
            Goal::Thing(Bounds { place, rotation: Vec3::ZERO, min: way - 200.0, max: way + 300.0 })
        };
        let body_part = [None, Some(BodyPart::Eyes), Some(BodyPart::Head), Some(BodyPart::Torso), Some(BodyPart::Feet)]
            [part_number as usize];
        let spot = goal.spot(body_part);
        let velocity = Vec3::from_array(world.get(target, answer::VELOCITY));
        let start = vector(random, 2000.0);
        let (shot_speed, gravity) = (random.between(500.0, 6000.0), random.between(0.0, 600.0));
        let throw = if is_high { Throw::High } else { Throw::Low };

        // What flew, or a beam.
        let (seconds, last_seconds) = (random.between(0.0, 2.0), random.between(0.0, 2.0));
        let aim = Vec2::new(random.between(0.0, TAU), random.between(-1.5, 1.5));
        let (length, near) = (random.between(100.0, 3000.0), vector(random, 600.0));
        let is_beam = random.below(2) == 0;
        let (mut flying, mut record) = (Object::new(0x300), Object::new(0x180));
        let flying_place = vector(random, 300.0);
        record.set(0xc0, if is_beam { Projectile::BEAM } else { Projectile::MISSILE });
        flying.set(0xc0, [aim.y, 0.0, aim.x]);
        flying.set(0xd0, flying_place.to_array());
        flying.set(0x18c, velocity.to_array());
        flying.set(0x220, [length, seconds]);

        // A bow or another weapon, with parts or without.
        let archer = Archer { weapon_speed: random.between(0.3, 1.5), skill: world.get(1, answer::GRAVITY) };
        let is_bow = random.below(2) == 0;
        let (mut weapon, mut parts) = (Object::new(0x300), Object::new(0x120));
        let mut functions = Box::new([ptr::null::<c_void>(); 0x40]);
        functions[0x198 / 8] = nothing as *const c_void;
        weapon.set(0, functions.as_ptr());
        weapon.set(0x1a, 0x2b_u8);
        weapon.set(0x2cf, if is_bow { 7_u8 } else { 9 });
        weapon.set(0x260, archer.weapon_speed);
        parts.set(8, 1000_u32);
        parts.set(0xc8, archer.weapon_speed);
        let item = [weapon.address(), [0, parts.address()][random.below(2) as usize]];
        let values = Box::new([skill as *const c_void; 4]);
        world.thing_mut(1).actor.set(0x58, values.as_ptr());
        let motions = [Projectile::MISSILE, Projectile::BEAM, Projectile::FLAMES];
        let shot = Projectile {
            flags: motions[random.below(3) as usize],
            speed: random.between(100.0, 9000.0),
            ..Projectile::default()
        };
        let mut their_shot = Object::new(0x180);
        their_shot.set(0xc0, shot.flags);
        their_shot.set(0xc8, shot.speed);

        let [mut their_spot, mut offset, mut their_aim, mut their_lead, mut their_nearest] = [[0.0; 3]; 5];
        let (address, start_place) = (world.thing(target).address(), start.to_array());
        let mut stand_ins = STAND_INS.to_vec();
        extern "win64" fn itself(object: usize) -> usize {
            // SAFETY: what flies has its record there.
            unsafe { at(object, 0x280) }
        }
        flying.set(0x280, record.address());
        stand_ins.push((0x1_40fc_e280, itself as *const c_void));
        // SAFETY: the signatures of the originals, and things that have what these look at.
        let their_speed = unsafe {
            let spot_of: Spot = game.function(0x1_410a_ed90);
            let offset_of: Spot = game.function(0x1_410a_ed20);
            let aim_of: Aim = game.function(0x1_410a_eed0);
            let lead_of: Lead = game.function(0x1_410a_f210);
            let speed_of: Speed = game.function(0x1_410a_f8c0);
            let nearest_of: Nearest = game.function(0x1_410b_02e0);
            replaced(&mut game, &stand_ins, || {
                spot_of(&mut their_spot, address, part_number);
                offset_of(&mut offset, address, part_number);
                aim_of(&mut their_aim, &start_place, address, shot_speed, gravity, part_number);
                lead_of(&mut their_lead, &start_place, address, shot_speed, gravity, part_number, is_high);
                nearest_of(flying.address(), &near.to_array(), last_seconds, &mut their_nearest);
                speed_of(world.thing(1).address(), their_shot.address(), &item)
            })
        };
        prop_assert!(is_near(spot, their_spot, 1e-6), "{spot} {their_spot:?}");
        prop_assert!(is_near(spot - place, offset, 1e-4));
        let low = Flight { speed: shot_speed, fall: gravity, throw: Throw::Low };
        let ours = settings.aim(start, spot, velocity, &low);
        prop_assert!(is_near(Vec3::new(ours.y, 0.0, ours.x), their_aim, 1e-3), "{ours} {their_aim:?}");
        prop_assert_eq!(aim_at(start, settings.aim_point(start, spot, velocity, &low)), ours);
        let lead = settings.aim_point(start, spot, velocity, &Flight { throw, ..low });
        prop_assert!(is_near(lead, their_lead, 1e-3), "{lead} {their_lead:?}");

        let trail = if is_beam { Trail::Beam { aim, length } } else { Trail::Flown { velocity, seconds } };
        let nearest = trail.nearest(flying_place, near, last_seconds);
        prop_assert!(is_near(nearest, their_nearest, 1e-3), "{nearest} {their_nearest:?}");
        prop_assert_eq!(speed(&shot, is_bow.then_some(archer), &bow), their_speed);
        let _ = world_fall;
    }
}
