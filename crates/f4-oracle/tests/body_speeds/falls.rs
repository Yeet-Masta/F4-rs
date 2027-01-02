//! Jumping, falling, and what it costs.

use std::cell::{Cell, RefCell};

use f4_ai::{
    life::Depths,
    movement::body::fall::{Falls, Jumper, Jumps, Landing, Support, begins_to_fall, can_be_hurt, distance},
};
use f4_core::random::Random;
use f4_oracle::game::game;

use crate::{
    original::{self, World, amount, chance, nature, pick, race},
    paces::with_all,
};

/// Game units in a meter.
const SCALE: f32 = 69.991_25;

thread_local! {
    /// Where the feet are, in meters.
    static FEET: Cell<f32> = const { Cell::new(0.0) };
    static NOTES: RefCell<Vec<Note>> = const { RefCell::new(Vec::new()) };
}

/// What the game did because of a fall or a jump.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Note {
    Harm(f32),
    Story(f32),
    Sound { is_heavy: bool },
    Leg { place: usize, by: f32 },
    Pain,
    Animation,
    Jump(f32),
    Drain(f32),
}

fn note(note: Note) {
    NOTES.with_borrow_mut(|notes| notes.push(note));
}

extern "win64" fn feet(_: usize, to: &mut [f32; 4], _: bool) {
    *to = [1.0, 2.0, FEET.get(), 0.0];
}

extern "win64" fn harm(_: usize, by: f32, _: u32) {
    note(Note::Harm(by));
}

extern "win64" fn story(by: f32) {
    note(Note::Story(by));
}

extern "win64" fn sound(_: usize, _: usize, name: *const i8, _: f32) {
    // SAFETY: the game gives the name of a sound.
    let name = unsafe { std::ffi::CStr::from_ptr(name) };
    note(Note::Sound { is_heavy: name.to_bytes().ends_with(b"Heavy") });
}

extern "win64" fn leg(_: usize, _: u32, place: usize, by: f32) {
    note(Note::Leg { place, by });
}

extern "win64" fn pain() {
    note(Note::Pain);
}

extern "win64" fn act(_: usize) -> bool {
    note(Note::Animation);
    DOES_ACT.get()
}

extern "win64" fn jump(_: usize, height: f32) {
    note(Note::Jump(height));
}

extern "win64" fn drain(by: f32) {
    note(Note::Drain(by));
}

/// The height of the water in a cell.
extern "win64" fn surface(_: usize, _: usize, to: &mut f32) {
    *to = original::world(|world| world.surface);
}

extern "win64" fn nothing() -> usize {
    0
}

extern "win64" fn fights(_: usize) -> bool {
    original::world(|world| world.is_in_combat)
}

thread_local!(static DOES_ACT: Cell<bool> = const { Cell::new(false) });

/// The functions that somebody who lands or jumps calls.
fn replaced() -> [(usize, *const ()); 16] {
    [
        (0x1_40d7_9eb0, harm as *const ()),
        (0x1_4043_8760, story as *const ()),
        (0x1_41ac_a530, sound as *const ()),
        (0x1_40df_7140, leg as *const ()),
        (0x1_40d5_bd90, pain as *const ()),
        (0x1_40f1_e880, act as *const ()),
        (0x1_41d9_8de0, jump as *const ()),
        (0x1_409c_b800, drain as *const ()),
        (0x1_403b_4d90, surface as *const ()),
        // The sound itself, what a workshop makes, and the feet on the ground.
        (0x1_41ac_9a70, nothing as *const ()),
        (0x1_41ac_cf10, nothing as *const ()),
        (0x1_41ac_8040, nothing as *const ()),
        (0x1_4021_af80, nothing as *const ()),
        (0x1_40fa_1670, nothing as *const ()),
        (0x1_40df_f2b0, fights as *const ()),
        (0x1_4006_b2a0, defaults as *const ()),
    ]
}

/// The default objects, of which only actions are asked for.
extern "win64" fn defaults() -> usize {
    thread_local!(static DEFAULTS: usize = original::zeros(0x1000));
    DEFAULTS.with(|defaults| *defaults)
}

#[test]
#[ignore = "needs the game's executable"]
fn falls_cost_the_same() {
    const HARM: usize = 0x1_40dc_cfe0;
    const LANDS: usize = 0x1_40db_e170;
    const LANDS_LIMP: usize = 0x1_40d7_a080;
    const SEED: usize = 0x1_41b1_2b10;
    /// Where somebody hears about the end of a movement, where a cell has whether it has water and its flags, and where
    /// a body in the world of physics has what matters here.
    const LISTENER: usize = 0x150;
    const CELL: usize = 0xb8;
    const CELL_FLAGS: usize = 0x10;
    const IS_PERSISTENT: u32 = 1 << 4;
    const START: usize = 0x328;
    const FLAGS: usize = 0x300;
    const HAS_LANDED: u32 = 1 << 7;
    const WAS_IN_AIR: usize = 0x442;
    const RISE: usize = 0x168;
    const LEGS: [usize; 2] = [0x128, 0x208];
    type Lands = unsafe extern "win64" fn(usize, &[f32; 4], usize) -> u32;

    let mut game = game();
    let made = original::prepare(&mut game);
    let cell = original::zeros(0x400);
    let table = original::zeros(0x400);
    // SAFETY: the place in the table is that of the function that says where a body is.
    unsafe { *((table + 0x198) as *mut usize) = feet as *const () as usize };
    let mut random = Random::new(41);
    with_all(&mut game, &replaced(), &mut |game| {
        let [mut hurt, mut heavy, mut legs] = [0; 3];
        for round in 0..20_000 {
            let (falls, depths): (Falls, Depths) = (game.settings(round % 50), game.settings(round % 50));
            let (mut world, nature) = (World::new(&mut random), nature(&mut random));
            world.race = race(nature);
            world.tilt = Some(world.tilt.unwrap_or_default());
            world.look = world.look.or(Some(glam::Vec3::ONE));
            if !chance(&mut random, 4) {
                world.surface = -f32::MAX;
            }
            let (start, feet) = (amount(&mut random, 4000.0), amount(&mut random, 20.0));
            let is_persistent = chance(&mut random, 4);
            let has_landed = !chance(&mut random, 4);
            FEET.set(feet);
            made.set(game, &world, 2);
            let rise = amount(&mut random, 20.0);
            let was_in_air = chance(&mut random, 2);
            let controller = original::made_controller();
            // SAFETY: the places are those of the original's fields, and the table is that of the body.
            unsafe {
                *((made.actor + CELL) as *mut usize) = cell;
                *((cell + CELL_FLAGS) as *mut u32) = if is_persistent { IS_PERSISTENT } else { 0 };
                *(controller as *mut usize) = table;
                *((controller + START) as *mut f32) = start;
                *((controller + FLAGS) as *mut u32) = if has_landed { HAS_LANDED } else { 0 };
                *((controller + WAS_IN_AIR) as *mut bool) = was_in_air;
                *((controller + RISE) as *mut f32) = rise;
            }

            let height = f4_ai::movement::body::height::measured(world.lowest.z, world.highest.z, world.scale);
            let depth = Depths::depth(world.surface, world.feet.z, height);
            let harm_of = |distance: f32, tolerance: f32| {
                let harm = falls.harm(distance, depth, world.is_player, tolerance, &depths);
                harm.map_or(0.0, |harm| harm * world.perk_factor)
            };
            let fallen = amount(&mut random, 3000.0);
            let tolerance = pick(&mut random, &[1.0, Falls::LIMP]);
            // SAFETY: the signature is that of the original.
            let theirs = unsafe {
                let ask = game.function::<unsafe extern "win64" fn(usize, f32, f32) -> f32>(HARM);
                ask(made.actor, fallen, tolerance)
            };
            assert_eq!(theirs.to_bits(), harm_of(fallen, tolerance).to_bits(), "{fallen} {world:?}");

            let fallen = distance(start, feet * SCALE);
            NOTES.take();
            // SAFETY: the signatures are those of the originals.
            unsafe {
                game.function::<unsafe extern "win64" fn(u32)>(SEED)(round);
                game.function::<Lands>(LANDS)(made.actor + LISTENER, &[0.0; 4], 0);
            }
            let mut ours = Vec::new();
            if begins_to_fall(was_in_air, world.support, rise * SCALE) {
                ours.push(Note::Animation);
            }
            let landing = if has_landed && can_be_hurt(nature, is_persistent) {
                falls.landing(harm_of(fallen, 1.0), &mut Random::new(round))
            } else {
                None
            };
            if let Some(Landing { harm, legs: hurt_legs, is_heavy }) = landing {
                ours.push(Note::Harm(harm));
                if world.is_player {
                    ours.extend([Note::Story(harm), Note::Sound { is_heavy }]);
                }
                let of_leg = |(place, by): (usize, Option<f32>)| by.map(|by| Note::Leg { place, by: -by });
                ours.extend(LEGS.into_iter().zip(hurt_legs).filter_map(of_leg));
                ours.push(Note::Pain);
                hurt += 1;
                heavy += usize::from(is_heavy);
                legs += hurt_legs.iter().flatten().count();
            }
            assert_eq!(NOTES.take(), ours, "{falls:?} {world:?}");

            // A ragdoll.
            // SAFETY: as above.
            unsafe { game.function::<unsafe extern "win64" fn(usize)>(LANDS_LIMP)(made.actor) };
            let harm = harm_of(fallen, Falls::LIMP);
            let mut ours = Vec::new();
            if harm > 0.0 {
                ours.push(Note::Harm(harm));
                ours.extend(world.is_player.then_some(Note::Story(harm)));
            }
            assert_eq!(NOTES.take(), ours);
        }
        println!("{hurt} hurt, {heavy} heavy, {legs} legs");
        assert!(hurt > 1000 && heavy > 50 && legs > 500);
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn jumps_are_as_high() {
    const JUMP: usize = 0x1_40d7_3770;
    const CONTROLS: usize = 0x1_40e0_f810;
    /// The actor value that changes jumps, as the form of a default object, and where a form has its type.
    const MODIFIER: usize = 0x1_45a0_1610;
    const TYPE: usize = 0x1a;
    const ACTOR_VALUE: u8 = 0x62;
    const OTHER_FLAGS: usize = 0x43c;
    const MAY_NOT_JUMP: u32 = 1 << 3;

    /// Who controls somebody: themselves.
    extern "win64" fn controls(actor: usize, to: &mut usize) -> bool {
        *to = actor;
        // SAFETY: the actor has how often it is used there, which the game counts down again.
        unsafe { *((actor + 0x28) as *mut u32) += 1 };
        true
    }

    let mut game = game();
    let made = original::prepare(&mut game);
    let modifier = original::zeros(0x100);
    // SAFETY: a form has its type there, and the game a pointer to one.
    unsafe {
        *((modifier + TYPE) as *mut u8) = ACTOR_VALUE;
        *game.global::<usize>(MODIFIER) = modifier;
    }
    let mut random = Random::new(42);
    let all = [&replaced()[..], &[(CONTROLS, controls as *const ())]].concat();
    with_all(&mut game, &all, &mut |game| {
        let mut jumped = 0;
        for round in 0..20_000 {
            let jumps: Jumps = game.settings(round % 50);
            let mut world = World::new(&mut random);
            let change = amount(&mut random, 3.0);
            world.values[6] = (modifier, change);
            DOES_ACT.set(chance(&mut random, 2));
            let may_jump = !chance(&mut random, 4);
            made.set(game, &world, 0);
            // SAFETY: the actor has its flags there.
            unsafe { *((made.actor + OTHER_FLAGS) as *mut u32) = if may_jump { 0 } else { MAY_NOT_JUMP } };
            let wanted = amount(&mut random, 200.0);
            NOTES.take();
            // SAFETY: the signature is that of the original.
            unsafe { game.function::<unsafe extern "win64" fn(usize, f32)>(JUMP)(made.actor, wanted) };

            let jumper = Jumper {
                crippled_legs: world.crippled_legs,
                is_restricted: !may_jump,
                support: world.tilt.map(|_| world.support),
                fights: world.is_in_combat,
            };
            let mut ours = Vec::new();
            if jumper.can_begin() {
                ours.push(Note::Animation);
                if jumper.jumps(DOES_ACT.get()) {
                    ours.push(Note::Jump(jumps.height(wanted, world.scale, world.support, change)));
                    if world.is_player && world.wears_power_armor {
                        ours.push(Note::Drain(jumps.battery_drain));
                    }
                    jumped += 1;
                }
            }
            assert_eq!(NOTES.take(), ours, "{world:?}");
        }
        println!("{jumped} jumped");
        assert!(jumped > 1000);
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn people_fall_at_the_same_time() {
    const IS_FALLING: usize = 0x1_40d7_29f0;
    const IS_JUMPING: usize = 0x1_40d7_2930;
    const CONTROLS: usize = 0x1_40e0_f810;
    const WANTED_SUPPORT: usize = 0x1_40dc_5e80;
    const SUPPORT: usize = 0x1_40dc_3850;
    const IS_SNEAKING: usize = 0x1_4002_43e0;
    const IS_AVOIDED: usize = 0x1_40db_9270;
    const RISE: usize = 0x168;

    extern "win64" fn controls(actor: usize, to: &mut usize) -> bool {
        *to = actor;
        // SAFETY: as in the test above.
        unsafe { *((actor + 0x28) as *mut u32) += 1 };
        true
    }
    extern "win64" fn has_keyword(_: usize, _: usize, _: usize) -> bool {
        DOES_ACT.get()
    }
    let mut game = game();
    let made = original::prepare(&mut game);
    // SAFETY: the actor has a table there whose second function asks for keywords.
    unsafe {
        let table = original::zeros(0x80);
        *((table + 0x8) as *mut usize) = has_keyword as *const () as usize;
        *((made.actor + 0x50) as *mut usize) = table;
    }
    let mut random = Random::new(43);
    let replaced = [(CONTROLS, controls as *const ()), (0x1_4019_bf50, nothing as *const ())];
    with_all(&mut game, &replaced, &mut |game| {
        for _ in 0..20_000 {
            let (mut world, nature) = (World::new(&mut random), nature(&mut random));
            world.race = race(nature);
            DOES_ACT.set(chance(&mut random, 2));
            let rise = pick(&mut random, &[-10.1, -10.0, -10.002, 0.0, 12.0]);
            made.set(game, &world, 0);
            // SAFETY: the body has its velocity there.
            unsafe { *((original::made_controller() + RISE) as *mut f32) = rise };
            let has_body = world.tilt.is_some();
            let support = world.support;
            assert_eq!(made.is(game, IS_FALLING, 0), has_body && support.is_falling(rise * SCALE), "{rise}");
            assert_eq!(made.is(game, IS_JUMPING, 0), has_body && support.is_jumping(nature));
            // SAFETY: the signatures are those of the originals.
            unsafe {
                let ask =
                    |address, part| game.function::<unsafe extern "win64" fn(usize) -> u32>(address)(made.actor + part);
                let posture = &world.posture;
                let wanted = Support::wanted(posture.movement, posture.flight, nature, world.wears_power_armor);
                assert_eq!(ask(WANTED_SUPPORT, 0), wanted as u32);
                let now = if has_body { support } else { Support::Ground };
                assert_eq!(ask(SUPPORT, original::place::STATE), now as u32);
            }
            let posture = &world.posture;
            let rides =
                matches!(world.seat, f4_ai::movement::speed::Seat::Mount | f4_ai::movement::speed::Seat::FlyingMount);
            let sneaks = f4_ai::movement::body::is_sneaking(posture, world.wears_power_armor, rides);
            assert_eq!(made.is(game, IS_SNEAKING, 0), sneaks);
            assert_eq!(made.is(game, IS_AVOIDED, 0), nature.is_avoided(posture.flight, DOES_ACT.get()));
        }
    });
}
