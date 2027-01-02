//! Where people look, and how they lean.

use std::{cell::Cell, f32::consts::PI};

use f4_ai::{
    life::Weapon,
    movement::body::{
        Nature,
        angles::{LookLimits, Looker, Poise, Steering, full_turn, limit_roll, quarter},
    },
};
use f4_core::{maths::heading, random::Random};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use crate::{
    original::{self, Made, World, amount, chance, nature, pick, place, race},
    paces::with_all,
};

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

thread_local! {
    /// The rider, by address, and whether the camera decides where the player looks.
    static RIDER: Cell<usize> = const { Cell::new(0) };
    static CAMERA_LEADS: Cell<bool> = const { Cell::new(false) };
    static WAS_PLACED_DEAD: Cell<bool> = const { Cell::new(false) };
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

extern "win64" fn looks_beside_path(_: usize, to: &mut u32) -> *const u32 {
    *to = LOOKS_BESIDE_PATH.get();
    to
}
extern "win64" fn nothing() -> usize {
    0
}
thread_local!(static LOOKS_BESIDE_PATH: Cell<u32> = const { Cell::new(0) });

/// The functions that everybody calls who looks somewhere.
const REPLACED: [(usize, *const ()); 12] = [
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

/// Somebody who looks somewhere, as both sides see them.
struct Somebody {
    world: World,
    nature: Nature,
    /// How far up and down, and to the side.
    highest: [f32; 2],
    /// The weapon of who rides on them.
    rider: Option<Weapon>,
    is_held: bool,
    attention: u8,
}

impl Somebody {
    fn new(random: &mut Random) -> Self {
        let (mut world, nature) = (World::new(random), nature(random));
        world.race = race(nature);
        if chance(random, 2) {
            let level = [0.0, 0.08, 0.09, PI, -PI, 3.06, 3.05, 3.2];
            world.angles = Vec3::from([(); 3].map(|()| pick(random, &level)));
        }
        CAMERA_LEADS.set(chance(random, 2));
        WAS_PLACED_DEAD.set(chance(random, 8));
        LOOKS_BESIDE_PATH.set(u32::from(chance(random, 3)));
        Self {
            highest: [(); 2].map(|()| amount(random, 120.0)),
            rider: chance(random, 3).then_some(world.posture.weapon),
            is_held: chance(random, 3),
            attention: random.below(2) as u8,
            world,
            nature,
        }
    }

    /// Lets the actor of the game be like that. `rider` is where it finds the other one.
    fn set(&self, game: &Game, made: &Made, rider: usize) {
        RIDER.set(if self.rider.is_some() { rider } else { 0 });
        made.set(game, &self.world, self.attention);
        // SAFETY: the places are those of the original's fields. The rider is never let go of for good.
        unsafe {
            *((self.world.race + HIGHEST) as *mut [f32; 2]) = self.highest;
            *((rider + place::STANCE) as *mut u32) = (self.rider.unwrap_or_default() as u32) << 1;
            *((rider + 0x28) as *mut u32) = 0x3ff;
            *((made.actor + place::FLAGS) as *mut u32) |= u32::from(self.is_held) * IS_HELD;
        }
    }

    fn poise(&self) -> Poise {
        let World { is_player, angles, tilt, posture, .. } = &self.world;
        Poise { is_player: *is_player, angles: *angles, tilt: *tilt, flight: posture.flight, nature: self.nature }
    }

    fn steering(&self) -> Steering {
        Steering { is_held: self.is_held, knocked: self.world.posture.knocked, game_moves: self.world.game_moves }
    }
}

/// The angles of the actor now.
fn angles_of(made: &Made) -> Vec3 {
    // SAFETY: the actor has its angles there.
    unsafe { *((made.actor + place::ANGLES) as *const Vec3) }
}

/// Runs a test for 20,000 people.
fn for_everybody(seed: u32, mut test: impl FnMut(&Game, &Made, usize, Somebody, &mut Random)) {
    let mut game = game();
    let made = original::prepare(&mut game);
    let rider = original::zeros(0x500);
    let mut random = Random::new(seed);
    with_all(&mut game, &REPLACED, &mut |game| {
        for _ in 0..20_000 {
            let somebody = Somebody::new(&mut random);
            somebody.set(game, &made, rider);
            test(game, &made, rider, somebody, &mut random);
        }
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn people_stand_in_the_same_way() {
    let [mut upside_down, mut fixed] = [0; 2];
    for_everybody(31, |game, made, _, somebody, _| {
        let (world, poise, steering) = (&somebody.world, somebody.poise(), somebody.steering());
        assert_eq!(made.ask(game, PITCH, 0).to_bits(), poise.pitch().to_bits());
        assert_eq!(made.is(game, IS_ON_CEILING, 0), poise.is_on_ceiling(), "{poise:?}");
        upside_down += usize::from(poise.is_on_ceiling());
        let mut angles = Vec3::ZERO;
        // SAFETY: the signature is that of the original.
        unsafe { game.function::<unsafe extern "win64" fn(usize, &mut Vec3)>(OF_MODEL)(made.actor, &mut angles) };
        assert_eq!(angles, poise.of_model(world.angles.z, WAS_PLACED_DEAD.get()), "{poise:?}");

        fixed += usize::from(steering.is_fixed());
        assert_eq!(made.is(game, IS_FIXED, 0), steering.is_fixed(), "{steering:?}");
        assert_eq!(made.is(game, CAN_TURN, place::STATE), !steering.is_fixed());
        let freedom = crate::speeds::hold(world, somebody.nature).freedom();
        let looks_beside_path = somebody.attention == 0 && LOOKS_BESIDE_PATH.get() != 0;
        assert_eq!(made.is(game, CAN_ROTATE, 0), freedom.can_turn(world.posture.flight, looks_beside_path));
    });
    println!("{upside_down} upside down, {fixed} fixed");
    assert!(upside_down > 20 && fixed > 1000);
}

#[test]
#[ignore = "needs the game's executable"]
fn people_turn_to_the_same_headings() {
    for_everybody(33, |game, made, rider, somebody, random| {
        let world = &somebody.world;
        let wanted = amount(random, 8.0);
        let can_face = somebody.steering().can_face(world.life, world.sits != 0);
        // SAFETY: the signatures are those of the originals.
        unsafe {
            game.function::<Set>(SET_HEADING)(made.actor, wanted);
            let ours = if can_face { full_turn(wanted) } else { world.angles.z };
            assert_eq!(angles_of(made).z.to_bits(), ours.to_bits(), "{wanted} {world:?}");
            game.function::<Set>(TURN)(made.actor, wanted);
            let ours = if can_face { full_turn(ours + wanted) } else { ours };
            assert_eq!(angles_of(made).z.to_bits(), ours.to_bits());
        }

        // They turn to somebody else, unless that one is right above them.
        let way = if chance(random, 8) { Vec3::Z } else { original::vector(random, 50.0) };
        let goal = world.feet + way;
        let before = angles_of(made).z;
        // SAFETY: the signature is that of the original, and somebody else has their place where the actor does.
        unsafe {
            *((rider + place::FEET) as *mut Vec3) = goal;
            game.function::<unsafe extern "win64" fn(usize, usize)>(FACE)(made.actor, rider);
        }
        let heading = heading(goal - world.feet).filter(|_| can_face).map_or(before, full_turn);
        assert_eq!(angles_of(made).z, heading, "{way}");
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn people_look_and_lean_as_far() {
    let (mut limited, mut round) = (0, 0);
    for_everybody(34, |game, made, _, somebody, random| {
        round += 1;
        let limits: LookLimits = game.settings(round % 50);
        let (world, wanted) = (&somebody.world, amount(random, 8.0));
        let all = original::vector(random, 7.0);
        // SAFETY: the signature is that of the original, and the actor has its angles and its race there.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize, &Vec3)>(SET_ALL)(made.actor, &all);
            assert_eq!(angles_of(made), somebody.poise().allowed(all));
            *((made.actor + place::ANGLES) as *mut Vec3) = world.angles;
        }
        let has_race = !chance(random, 8);
        if !has_race {
            // SAFETY: as above. Nobody needs the race any more.
            unsafe { *((made.actor + place::RACE) as *mut usize) = 0 };
        }
        let [highest_pitch, highest_roll] = somebody.highest.map(|highest| has_race.then_some(highest));
        let looker = Looker {
            is_player: world.is_player,
            highest_pitch,
            rider: somebody.rider,
            camera_leads: CAMERA_LEADS.get(),
            sits: matches!(world.sits, 3 | 4),
        };
        // SAFETY: the signatures are those of the originals.
        unsafe {
            game.function::<Set>(SET_PITCH)(made.actor, wanted);
            let ours = limits.limit(wanted, &looker);
            assert_eq!(angles_of(made).x.to_bits(), ours.to_bits(), "{wanted} {looker:?} {limits:?}");
            limited += usize::from(ours != wanted);
            if world.is_player {
                // What others see of it is the other way round.
                assert_eq!(*((made.middle_high + PITCH_OF_PROCESS) as *const f32), -ours);
            }
            game.function::<Set>(CHANGE_PITCH)(made.actor, wanted);
            assert_eq!(angles_of(made).x, limits.limit(wanted + ours, &looker));
            game.function::<Set>(LEAN)(made.actor, wanted);
            assert_eq!(angles_of(made).y.to_bits(), limit_roll(wanted + world.angles.y, highest_roll).to_bits());
        }
    });
    println!("{limited} limited");
    assert!(limited > 1000);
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
