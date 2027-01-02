//! Where people look, and how they lean.

use f4_ai::movement::body::angles::{LookLimits, Looker, Poise, Steering, full_turn, limit_roll, quarter};
use f4_core::{maths::heading, random::Random};
use f4_oracle::game::game;
use glam::Vec3;

use crate::{
    original::{self, World, amount, chance, nature, pick, place, race},
    paces::with_all,
};

thread_local! {
    /// The rider, by address, and whether the camera decides where the player looks.
    static RIDER: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static CAMERA_LEADS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static WAS_PLACED_DEAD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

extern "win64" fn rider(_: usize, to: &mut usize) -> bool {
    *to = RIDER.get();
    *to != 0
}

extern "win64" fn camera_leads(_: usize) -> bool {
    CAMERA_LEADS.get()
}

extern "win64" fn was_placed_dead(_: usize) -> bool {
    WAS_PLACED_DEAD.get()
}

/// Sets all angles without telling anybody about it.
extern "win64" fn set_angles(actor: usize, angles: &[f32; 3]) {
    // SAFETY: the actor has its angles there.
    unsafe { *((actor + place::ANGLES) as *mut [f32; 3]) = *angles };
}

extern "win64" fn set_angle<const AXIS: usize>(actor: usize, angle: f32) {
    // SAFETY: as above.
    unsafe { *((actor + place::ANGLES + AXIS * 4) as *mut f32) = angle };
}

#[test]
#[ignore = "needs the game's executable"]
fn people_look_and_lean_as_far() {
    const SET_PITCH: usize = 0x1_40d9_82c0;
    const CHANGE_PITCH: usize = 0x1_40d9_84a0;
    const LEAN: usize = 0x1_40d9_8520;
    const SET_HEADING: usize = 0x1_40d7_20c0;
    const TURN: usize = 0x1_40d7_2200;
    const FACE: usize = 0x1_40d7_2190;
    const PITCH: usize = 0x1_40d9_8240;
    const OF_MODEL: usize = 0x1_40d7_0650;
    const IS_ON_CEILING: usize = 0x1_40da_75d0;
    const SET_ALL: usize = 0x1_40da_8ba0;
    const IS_FIXED: usize = 0x1_40d7_2050;
    const CAN_TURN: usize = 0x1_40dc_3910;
    const CAN_ROTATE: usize = 0x1_40d8_9cd0;
    const PITCH_OF_PROCESS: usize = 0xb8;
    const IS_HELD: u32 = 1 << 4;
    const HIGHEST: usize = 0x270;
    type Set = unsafe extern "win64" fn(usize, f32);

    extern "win64" fn looks_beside_path(_: usize, to: &mut u32) -> *const u32 {
        *to = LOOKS_BESIDE_PATH.get();
        to
    }
    extern "win64" fn nothing() -> usize {
        0
    }
    thread_local!(static LOOKS_BESIDE_PATH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) });

    let replaced: [(usize, *const ()); 12] = [
        (0x1_40e0_f3d0, rider as *const ()),
        (0x1_4124_a7c0, camera_leads as *const ()),
        (0x1_403f_3ae0, was_placed_dead as *const ()),
        (0x1_4040_bd70, set_angles as *const ()),
        (0x1_4040_be70, set_angle::<0> as *const ()),
        (0x1_4040_bf00, set_angle::<1> as *const ()),
        (0x1_4040_bf90, set_angle::<2> as *const ()),
        (0x1_40e4_62f0, looks_beside_path as *const ()),
        // The body in the world of physics turns too.
        (0x1_41d7_f860, nothing as *const ()),
        (0x1_41d9_a9d0, nothing as *const ()),
        (0x1_41d7_fa50, nothing as *const ()),
        (0x1_4169_a0a0, nothing as *const ()),
    ];
    let mut game = game();
    let made = original::prepare(&mut game);
    // The rider is never let go of for good.
    let rider = original::zeros(0x500);
    let mut random = Random::new(31);
    with_all(&mut game, &replaced, &mut |game| {
        let [mut limited, mut upside_down, mut fixed] = [0; 3];
        for round in 0..20_000 {
            let limits: LookLimits = game.settings(round % 50);
            let (mut world, nature) = (World::new(&mut random), nature(&mut random));
            world.race = race(nature);
            if chance(&mut random, 2) {
                let level = [0.0, 0.08, 0.09, std::f32::consts::PI, -std::f32::consts::PI, 3.06, 3.05, 3.2];
                world.angles = Vec3::from([(); 3].map(|()| pick(&mut random, &level)));
            }
            let has_race = !chance(&mut random, 8);
            let highest = [(); 2].map(|()| amount(&mut random, 120.0));
            let weapon = world.posture.weapon;
            let rider_now = chance(&mut random, 3).then_some(weapon);
            let is_held = chance(&mut random, 3);
            CAMERA_LEADS.set(chance(&mut random, 2));
            WAS_PLACED_DEAD.set(chance(&mut random, 8));
            RIDER.set(if rider_now.is_some() { rider } else { 0 });
            LOOKS_BESIDE_PATH.set(u32::from(chance(&mut random, 3)));
            let attention = random.below(2) as u8;
            made.set(game, &world, attention);
            // SAFETY: the places are those of the original's fields.
            unsafe {
                *((world.race + HIGHEST) as *mut [f32; 2]) = highest;
                *((rider + place::STANCE) as *mut u32) = (weapon as u32) << 1;
                *((rider + 0x28) as *mut u32) = 0x3ff;
                *((made.actor + place::FLAGS) as *mut u32) |= u32::from(is_held) * IS_HELD;
            }

            let poise = Poise {
                is_player: world.is_player,
                angles: world.angles,
                tilt: world.tilt,
                flight: world.posture.flight,
                nature,
            };
            assert_eq!(made.ask(game, PITCH, 0).to_bits(), poise.pitch().to_bits());
            assert_eq!(made.is(game, IS_ON_CEILING, 0), poise.is_on_ceiling(), "{poise:?}");
            upside_down += usize::from(poise.is_on_ceiling());
            let mut angles = Vec3::ZERO;
            // SAFETY: the signature is that of the original.
            unsafe { game.function::<unsafe extern "win64" fn(usize, &mut Vec3)>(OF_MODEL)(made.actor, &mut angles) };
            assert_eq!(angles, poise.of_model(world.angles.z, WAS_PLACED_DEAD.get()), "{poise:?}");

            let steering = Steering { is_held, knocked: world.posture.knocked, game_moves: world.game_moves };
            fixed += usize::from(steering.is_fixed());
            assert_eq!(made.is(game, IS_FIXED, 0), steering.is_fixed(), "{steering:?}");
            assert_eq!(made.is(game, CAN_TURN, place::STATE), !steering.is_fixed());
            let freedom = crate::speeds::hold(&world, nature).freedom();
            let looks_beside_path = attention == 0 && LOOKS_BESIDE_PATH.get() != 0;
            assert_eq!(made.is(game, CAN_ROTATE, 0), freedom.can_turn(world.posture.flight, looks_beside_path));

            let read = || {
                // SAFETY: the actor has its angles there.
                unsafe { *((made.actor + place::ANGLES) as *const Vec3) }
            };
            let wanted = amount(&mut random, 8.0);
            let can_face = steering.can_face(world.life, world.sits != 0);
            // SAFETY: the signatures are those of the originals.
            unsafe {
                game.function::<Set>(SET_HEADING)(made.actor, wanted);
                let ours = if can_face { full_turn(wanted) } else { world.angles.z };
                assert_eq!(read().z.to_bits(), ours.to_bits(), "{wanted} {world:?}");
                game.function::<Set>(TURN)(made.actor, wanted);
                let ours = if can_face { full_turn(ours + wanted) } else { ours };
                assert_eq!(read().z.to_bits(), ours.to_bits());
            }

            // They turn to somebody else, unless that one is right above them.
            let way = if chance(&mut random, 8) { Vec3::Z } else { original::vector(&mut random, 50.0) };
            let goal = world.feet + way;
            let before = read().z;
            // SAFETY: the signature is that of the original, and somebody else has their place where the actor does.
            unsafe {
                *((rider + place::FEET) as *mut Vec3) = goal;
                game.function::<unsafe extern "win64" fn(usize, usize)>(FACE)(made.actor, rider);
            }
            let heading = heading(goal - world.feet).filter(|_| can_face).map_or(before, full_turn);
            assert_eq!(read().z, heading, "{way}");

            if !has_race {
                // SAFETY: nobody needs the race any more.
                unsafe { *((made.actor + place::RACE) as *mut usize) = 0 };
            }
            let [highest_pitch, highest_roll] = highest.map(|highest| has_race.then_some(highest));
            let looker = Looker {
                is_player: world.is_player,
                highest_pitch,
                rider: rider_now,
                camera_leads: CAMERA_LEADS.get(),
                sits: matches!(world.sits, 3 | 4),
            };
            // SAFETY: as above.
            unsafe {
                game.function::<Set>(SET_PITCH)(made.actor, wanted);
                let ours = limits.limit(wanted, &looker);
                assert_eq!(read().x.to_bits(), ours.to_bits(), "{wanted} {looker:?} {limits:?}");
                limited += usize::from(ours != wanted);
                if world.is_player {
                    // What others see of it is the other way round.
                    assert_eq!(*((made.middle_high + PITCH_OF_PROCESS) as *const f32), -ours);
                }
                game.function::<Set>(CHANGE_PITCH)(made.actor, wanted);
                assert_eq!(read().x, limits.limit(wanted + ours, &looker));
                game.function::<Set>(LEAN)(made.actor, wanted);
                assert_eq!(read().y.to_bits(), limit_roll(wanted + world.angles.y, highest_roll).to_bits());
                if has_race {
                    let all = original::vector(&mut random, 7.0);
                    game.function::<unsafe extern "win64" fn(usize, &Vec3)>(SET_ALL)(made.actor, &all);
                    assert_eq!(read(), poise.allowed(all));
                }
            }
        }
        println!("{limited} limited, {upside_down} upside down, {fixed} fixed");
        assert!(limited > 1000 && upside_down > 20 && fixed > 1000);
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn directions_are_in_the_same_quarter() {
    const QUARTER: usize = 0x1_40dc_cf70;
    let game = game();
    let mut random = Random::new(32);
    for _ in 0..20_000 {
        let direction = amount(&mut random, 20.0);
        // SAFETY: the signature is that of the original.
        let theirs = unsafe { game.function::<unsafe extern "win64" fn(f32) -> u32>(QUARTER)(direction) };
        assert_eq!(theirs, quarter(direction), "{direction}");
    }
}
