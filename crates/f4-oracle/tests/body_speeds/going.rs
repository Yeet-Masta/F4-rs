//! How bodies turn and go at the end of a frame, and where their models are.

use std::cell::Cell;

use f4_ai::movement::body::{
    Nature,
    angles::{LookLimits, Looker, Poise, Steering},
    course::{Place, Turning, Way},
    place::of_model,
};
use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use glam::{Mat3, Vec3, Vec4};

use crate::{
    courses::{did, put, read, write},
    original::{self, Did, Made, World, amount, chance, nature, place, race, vector},
    paces::with_all,
};

const GO: usize = 0x1_40db_cb30;
const MODEL: usize = 0x1_40db_d2f0;
const TRANSFORM: usize = 0x1_40d7_05e0;
const CELL: usize = 0xb8;
const CELL_STATE: usize = 0x44;
const IS_LOADED: u8 = 8;
const TILT_IS_NEW: u32 = 1 << 6;
const HIGHEST: usize = 0x270;

thread_local! {
    static SLEEPS: Cell<bool> = const { Cell::new(false) };
    static GOES_THROUGH: Cell<bool> = const { Cell::new(false) };
    static IS_LED: Cell<bool> = const { Cell::new(false) };
}
extern "win64" fn sleeps(_: usize) -> bool {
    SLEEPS.get()
}
extern "win64" fn goes_through(_: usize) -> bool {
    GOES_THROUGH.get()
}
extern "win64" fn is_led(_: usize) -> bool {
    IS_LED.get()
}
extern "win64" fn walk(_: usize, _: f32, moved: &Vec3, _: bool) {
    did(Did::Go(*moved, Vec3::ZERO));
}
extern "win64" fn no(_: usize) -> bool {
    false
}
extern "win64" fn set_feet(actor: usize, feet: &Vec3) {
    write(actor + place::FEET, *feet);
}
extern "win64" fn rotate(_: usize, angles: &Vec3) {
    did(Did::Go(Vec3::ZERO, *angles));
}
extern "win64" fn set_angle<const AXIS: usize>(actor: usize, angle: f32) {
    write(actor + place::ANGLES + AXIS * 4, angle);
}
/// The functions that a body calls on its way.
const REPLACED: [(usize, *const ()); 12] = [
    (0x1_40e9_9520, sleeps as *const ()),
    (0x1_403e_df10, goes_through as *const ()),
    (0x1_40ea_d9f0, is_led as *const ()),
    (0x1_40d8_cd80, walk as *const ()),
    (0x1_4040_c060, set_feet as *const ()),
    (0x1_40da_8ba0, rotate as *const ()),
    (0x1_4040_be70, set_angle::<0> as *const ()),
    (0x1_4040_bf00, set_angle::<1> as *const ()),
    (0x1_4040_bf90, set_angle::<2> as *const ()),
    (0x1_40e0_f3d0, no as *const ()),
    (0x1_4124_a7c0, no as *const ()),
    (0x1_403f_3ae0, no as *const ()),
];

fn poise(world: &World, nature: Nature) -> Poise {
    let World { is_player, angles, tilt, posture, .. } = world;
    Poise { is_player: *is_player, angles: *angles, tilt: *tilt, flight: posture.flight, nature }
}

fn turning<'a>(world: &World, tilt_is_new: bool, highest: [f32; 2], limits: &'a LookLimits) -> Turning<'a> {
    let steering = Steering { is_held: false, knocked: world.posture.knocked, game_moves: world.game_moves };
    Turning {
        can_face: steering.can_face(world.life, world.sits != 0),
        tilt_is_new,
        looker: Looker {
            is_player: world.is_player,
            highest_pitch: Some(highest[0]),
            sits: matches!(world.sits, 3 | 4),
            ..Looker::default()
        },
        highest_roll: Some(highest[1]),
        limits,
    }
}

/// The model stands where the body does.
fn compare_models(game: &Game, made: &Made, body: &Place, heading: f32, scale: f32) {
    let feet: Vec3 = read(made.actor + place::FEET);
    SLEEPS.set(true);
    let ours = of_model(feet, &body.poise, heading, false, scale);
    // The original writes four numbers at once.
    let mut theirs = [Vec4::ZERO; 4];
    // SAFETY: the signatures are those of the originals.
    unsafe {
        game.function::<unsafe extern "win64" fn(usize, &mut [Vec4; 4])>(TRANSFORM)(made.actor, &mut theirs);
        game.function::<unsafe extern "win64" fn(usize)>(MODEL)(made.actor);
    }
    let model: [Vec4; 4] = read(original::made_model() + 0x30);
    for [x, y, z, translation] in [theirs, model] {
        let rotation = Mat3::from_cols(x.truncate(), y.truncate(), z.truncate());
        assert!(ours.rotation.abs_diff_eq(rotation, 1e-5), "{} {rotation}", ours.rotation);
        assert_eq!(translation.truncate(), ours.translation);
    }
    assert_eq!(theirs[3].w, ours.scale);
}

#[test]
#[ignore = "needs the game's executable"]
fn bodies_get_to_the_same_places() {
    let mut game = game();
    let made = original::prepare(&mut game);
    put(&made, &[(0, 0x650, set_feet as *const ())]);
    // Somebody hears about each way.
    let steering: usize = read(made.actor + place::STEERING);
    write(read::<usize>(steering) + 0x8, no as *const ());
    let cell = original::zeros(0x400);
    write(made.actor + CELL, cell);
    let mut random = Random::new(65);
    with_all(&mut game, &REPLACED, &mut |game| {
        let mut ways = [0; 3];
        for round in 0..20_000 {
            let limits: LookLimits = game.settings(round % 50);
            let (mut world, nature) = (World::new(&mut random), nature(&mut random));
            world.race = race(nature);
            // There is a model.
            world.look = Some(Vec3::ONE);
            let highest = [(); 2].map(|()| amount(&mut random, 120.0));
            write(world.race + HIGHEST, highest);
            let is_loaded = !chance(&mut random, 4);
            write(cell + CELL_STATE, if is_loaded { IS_LOADED } else { 3 });
            SLEEPS.set(chance(&mut random, 8));
            GOES_THROUGH.set(chance(&mut random, 2));
            IS_LED.set(chance(&mut random, 2));
            let tilt_is_new = chance(&mut random, 2);
            made.set(game, &world, 0);
            let controller = original::made_controller();
            write(controller + 0x300, if tilt_is_new { TILT_IS_NEW } else { 0 });

            let poise = poise(&world, nature);
            let turning = turning(&world, tilt_is_new, highest, &limits);
            let way = if !is_loaded || SLEEPS.get() {
                Way::Unseen
            } else if GOES_THROUGH.get() {
                Way::Through { is_led: world.is_player && IS_LED.get() }
            } else {
                Way::Physics
            };
            ways[match way {
                Way::Physics => 0,
                Way::Through { .. } => 1,
                Way::Unseen => 2,
            }] += 1;
            let [moved, turned] = [vector(&mut random, 10.0), vector(&mut random, 1.0)];
            let mut body = Place { feet: world.feet, poise };
            if way != Way::Unseen {
                body.turn(turned, world.angles.z, &turning);
            }
            let heading = body.poise.angles.z;
            let rotation = body.go(moved, heading, way);
            let mut ours = Vec::new();
            if way == Way::Physics {
                ours.push(Did::Go(moved, Vec3::ZERO));
            }
            ours.extend(rotation.map(|rotation| Did::Go(Vec3::ZERO, rotation)));

            // SAFETY: the signature is that of the original, which reads the way with four numbers at once.
            unsafe {
                let way = moved.extend(0.0);
                let go = game.function::<unsafe extern "win64" fn(usize, f32, &glam::Vec4, &Vec3)>(GO);
                go(made.actor, 0.1, &way, &turned);
            }
            assert_eq!(original::world(|world| std::mem::take(&mut world.did)), ours, "{way:?}");
            assert_eq!(read::<Vec3>(made.actor + place::ANGLES), body.poise.angles, "{world:?} {turned}");
            let feet: Vec3 = read(made.actor + place::FEET);
            assert!((feet - body.feet).length() < 2e-3, "{feet} {} {way:?}", body.feet);
            if let Some(tilt) = body.poise.tilt {
                assert_eq!([tilt.pitch, tilt.roll], read::<[f32; 2]>(controller + 0x334));
            }

            compare_models(game, &made, &body, heading, world.scale);
        }
        println!("{ways:?}");
        assert!(ways.iter().all(|count| *count > 1000));
    });
}
