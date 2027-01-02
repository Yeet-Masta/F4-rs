//! Where eyes point.

use std::cell::Cell;

use f4_ai::{
    combat::questions::directions::aim_along,
    life::Stance,
    movement::body::{
        angles::{Poise, full_turn},
        eyes::{Look, eye_axis, head_direction, head_heading},
        height::eye_level,
        set_sneaking,
    },
};
use f4_core::random::Random;
use f4_forms::race::RaceNumbers;
use f4_oracle::game::game;
use glam::{Mat3, Vec3, Vec4};

use crate::{
    original::{self, World, amount, chance, nature, place, race, vector},
    paces::with_all,
};

thread_local! {
    /// The head, by address, and where somebody aims without one.
    static HEAD: Cell<usize> = const { Cell::new(0) };
    static AIM: Cell<[f32; 2]> = const { Cell::new([0.0; 2]) };
    /// Where the camera of the player is, and how far that of the third person is beside it.
    static CAMERA: Cell<[Vec3; 2]> = const { Cell::new([Vec3::ZERO; 2]) };
}

extern "win64" fn head(_: usize) -> usize {
    HEAD.get()
}

extern "win64" fn aim<const AXIS: usize>(_: usize) -> f32 {
    AIM.get()[AXIS]
}

extern "win64" fn camera<const WHICH: usize>(_: usize, to: &mut Vec3) {
    *to = CAMERA.get()[WHICH];
}

/// A rotation as the game has it in memory: three columns of four numbers.
fn in_memory(rotation: Mat3) -> [Vec4; 3] {
    [rotation.x_axis, rotation.y_axis, rotation.z_axis].map(|column| column.extend(0.0))
}

#[test]
#[ignore = "needs the game's executable"]
fn eyes_point_in_the_same_direction() {
    const HEADING: usize = 0x1_40d8_9730;
    const ANGLES: usize = 0x1_40d8_98a0;
    const LOOK: usize = 0x1_40d8_9a70;
    const LOOK_OF_PLAYER: usize = 0x1_40ea_3d90;
    const HEADING_OF_PLAYER: usize = 0x1_40ea_6af0;
    const ROTATION: usize = 0x70;
    const RACE_FLAGS: usize = 0x1d8;
    const USUAL_EYES: usize = 0xb90;
    const HEADING_IN_SEAT: usize = 0xbc0;
    const PLAYER_CAMERA: usize = 0x1_458c_eb28;
    type LookOf = unsafe extern "win64" fn(usize, &mut Vec3, &mut Vec3, bool);

    let replaced: [(usize, *const ()); 5] = [
        (0x1_40e7_8520, head as *const ()),
        (0x1_40db_6ec0, aim::<0> as *const ()),
        (0x1_40db_7010, aim::<1> as *const ()),
        (0x1_4124_9f70, camera::<0> as *const ()),
        (0x1_4124_a6b0, camera::<1> as *const ()),
    ];
    let mut game = game();
    let made = original::prepare(&mut game);
    let (node, its_camera) = (original::zeros(0x200), original::zeros(0x200));
    let mut random = Random::new(71);
    with_all(&mut game, &replaced, &mut |game| {
        for _ in 0..20_000 {
            let (mut world, nature) = (World::new(&mut random), nature(&mut random));
            world.is_player = false;
            world.race = race(nature);
            let angles = vector(&mut random, 3.0);
            let rotation = if chance(&mut random, 4) {
                // A head that looks straight up.
                Mat3::from_cols(Vec3::Z, Vec3::Z, Vec3::Z)
            } else {
                f4_ai::movement::body::place::orientation(angles)
            };
            let axis = random.below(4);
            let has_head = !chance(&mut random, 4);
            AIM.set([(); 2].map(|()| amount(&mut random, 3.0)));
            HEAD.set(if has_head { node } else { 0 });
            CAMERA.set([(); 2].map(|()| vector(&mut random, 100.0)));
            let has_shoulder = chance(&mut random, 2);
            let usual = amount(&mut random, 120.0);
            let in_seat = amount(&mut random, 7.0);
            made.set(game, &world, 2);
            // SAFETY: the places are those of the original's fields, and nobody else uses the camera.
            unsafe {
                *((node + ROTATION) as *mut [Vec4; 3]) = in_memory(rotation);
                *((world.race + RACE_FLAGS) as *mut u32) |= axis << 5;
                *((made.player + USUAL_EYES) as *mut f32) = usual;
                *((made.cached + 0x2c) as *mut u32) = 0;
                // The player here is not the actor, but has the same places.
                *((made.player + HEADING_IN_SEAT) as *mut f32) = in_seat;
                *((made.player + place::ANGLES) as *mut Vec3) = world.angles;
                *game.global::<usize>(PLAYER_CAMERA) = its_camera;
                let state = its_camera + 0x100;
                *((its_camera + 0x28) as *mut usize) = state;
                *((state + 0x20) as *mut u32) = if has_shoulder { 8 } else { 7 };
            }
            let numbers = RaceNumbers { more_flags: axis << 5, ..RaceNumbers::default() };
            let direction = eye_axis(&numbers).filter(|_| has_head).map(|axis| head_direction(rotation, axis));
            let heading = direction.map_or(AIM.get()[0], head_heading);
            assert_eq!(made.ask(game, HEADING, 0), heading, "{direction:?}");
            let aim = direction.map_or(AIM.get(), |direction| {
                let aim = aim_along(direction);
                [aim.x, aim.y]
            });
            let (mut theirs, mut origin, mut to) = ([0.0_f32; 2], Vec3::ZERO, Vec3::ZERO);
            // SAFETY: the signatures are those of the originals.
            unsafe {
                let [heading, pitch] = &mut theirs;
                game.function::<unsafe extern "win64" fn(usize, &mut f32, &mut f32)>(ANGLES)(
                    made.actor, heading, pitch,
                );
            }
            assert_eq!(theirs, aim);

            let is_close = |ours: &Look, origin: Vec3, to: Vec3| {
                // The original has other formulas for sines.
                ours.origin == origin && (ours.direction - to).length() < 1e-6
            };
            // SAFETY: as above.
            unsafe { game.function::<LookOf>(LOOK)(made.actor, &mut origin, &mut to, false) };
            let level = eye_level(world.look.map(|look| look.z), world.feet.z, usual, world.scale);
            let ours = Look::of_person(world.feet, level, world.angles.z);
            assert!(is_close(&ours, origin, to), "{ours:?} {origin} {to}");

            // SAFETY: as above.
            unsafe { game.function::<LookOf>(LOOK_OF_PLAYER)(made.actor, &mut origin, &mut to, true) };
            let poise = Poise {
                is_player: false,
                angles: world.angles,
                tilt: world.tilt,
                flight: world.posture.flight,
                nature,
            };
            let [camera, shoulder] = CAMERA.get();
            let shoulder = has_shoulder.then_some(shoulder);
            let ours = Look::of_player(world.feet, camera, shoulder, world.angles.z, poise.pitch());
            assert!(is_close(&ours, origin, to), "{ours:?} {origin} {to}");

            // SAFETY: as above.
            let heading =
                unsafe { game.function::<unsafe extern "win64" fn(usize) -> f32>(HEADING_OF_PLAYER)(made.player) };
            assert_eq!(heading, full_turn(world.angles.z + in_seat));
        }
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn people_begin_to_sneak_in_the_same_way() {
    const SET: usize = 0x1_40db_85b0;
    thread_local!(static CHANGES: Cell<[u32; 2]> = const { Cell::new([0; 2]) });
    extern "win64" fn tell_animations(_: usize, _: usize, _: bool) {
        let [animations, scripts] = CHANGES.get();
        CHANGES.set([animations + 1, scripts]);
    }
    extern "win64" fn tell_scripts(_: usize) {
        let [animations, scripts] = CHANGES.get();
        CHANGES.set([animations, scripts + 1]);
    }
    let replaced: [(usize, *const ()); 2] =
        [(0x1_4081_d3d0, tell_animations as *const ()), (0x1_4043_5a70, tell_scripts as *const ())];
    let mut game = game();
    let made = original::prepare(&mut game);
    with_all(&mut game, &replaced, &mut |game| {
        for number in 0..6 {
            for sneaks in [false, true] {
                let mut world = World::new(&mut Random::new(72));
                world.posture.stance = Stance::from_number(number);
                made.set(game, &world, 0);
                CHANGES.set([0; 2]);
                // SAFETY: the signature is that of the original, and the actor has its stance there.
                let stance = unsafe {
                    game.function::<unsafe extern "win64" fn(usize, bool) -> bool>(SET)(made.actor, sneaks);
                    *((made.actor + place::STANCE) as *const u32) >> 11 & 7
                };
                let mut ours = world.posture.stance;
                let is_new = set_sneaking(&mut ours, sneaks);
                assert_eq!(stance, ours as u32);
                assert_eq!(CHANGES.get(), [u32::from(is_new), u32::from(is_new && sneaks)]);
            }
        }
    });
}
