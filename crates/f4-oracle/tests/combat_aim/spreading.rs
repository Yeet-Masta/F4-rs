//! How shots spread and weapons kick: the same weapon in the same hands, through many steps.

use std::{
    f32::consts::TAU,
    ffi::c_void,
    sync::{Mutex, PoisonError},
};

use f4_ai::combat::{
    aim::{Handling, Holder, Shooter, Spread},
    formulas::Injuries,
};
use f4_core::random::Random;
use f4_forms::equipment::AimModel;
use f4_oracle::{
    game::{Game, game},
    numbers::same,
};
use glam::Vec2;
use proptest::prelude::*;

use super::{
    buffers::cases,
    stage::{Actor, Object, replaced, set_player},
};

/// What the game's functions are told about who holds the weapon.
#[derive(Clone, Copy, Debug, Default)]
struct Answers {
    is_sprinting: bool,
    pace: f32,
    crippled: u32,
    has_head_injury: bool,
    accuracy: f32,
    perks: Option<f32>,
    aim: [f32; 2],
}

static ANSWERS: Mutex<Option<Answers>> = Mutex::new(None);

fn answers() -> Answers {
    ANSWERS.lock().unwrap_or_else(PoisonError::into_inner).unwrap_or_default()
}

mod theirs {
    use super::answers;

    pub extern "win64" fn is_sprinting() -> bool {
        answers().is_sprinting
    }
    pub extern "win64" fn speed() -> f32 {
        77.0
    }
    pub extern "win64" fn pace(_state: usize, speed: f32) -> f32 {
        assert_eq!(speed, 77.0);
        answers().pace
    }
    pub extern "win64" fn crippled() -> u32 {
        answers().crippled
    }
    pub extern "win64" fn has_head_injury() -> bool {
        answers().has_head_injury
    }
    pub extern "win64" fn accuracy() -> f32 {
        answers().accuracy
    }
    pub extern "win64" fn has_perks(_actor: usize, entry_point: u8) -> bool {
        assert_eq!(entry_point, 0x86);
        answers().perks.is_some()
    }
    pub unsafe extern "win64" fn perks(_process: usize, arguments: *const (usize, *mut f32)) {
        // SAFETY: the caller gives the aim model and a place for the factor.
        unsafe { *(*arguments).1 *= answers().perks.unwrap() };
    }
    pub extern "win64" fn heading() -> f32 {
        answers().aim[0]
    }
    pub extern "win64" fn looking() -> f32 {
        -answers().aim[1]
    }
}

fn stand_ins() -> [(usize, *const c_void); 6] {
    [
        (0x1_424c_bbc0, theirs::pace as *const c_void),
        (0x1_4066_1790, theirs::crippled as *const c_void),
        (0x1_4066_16d0, theirs::has_head_injury as *const c_void),
        (0x1_4066_1300, theirs::accuracy as *const c_void),
        (0x1_4084_3920, theirs::perks as *const c_void),
        (0x1_40d9_8240, theirs::looking as *const c_void),
    ]
}

fn any_model(random: &mut Random) -> AimModel {
    let usual = AimModel::default();
    let mut vary = |value: f32| value * random.between(0.0, 3.0);
    AimModel {
        least_angle: vary(usual.least_angle),
        greatest_angle: vary(usual.greatest_angle),
        angle_per_shot: vary(usual.angle_per_shot),
        recovery: vary(usual.recovery),
        sneaking: vary(usual.sneaking),
        recoil_spring: vary(usual.recoil_spring),
        recoil_spring_aiming: vary(usual.recoil_spring_aiming),
        greatest_recoil: vary(usual.greatest_recoil),
        least_recoil: vary(usual.least_recoil),
        recoil_from_hip: vary(usual.recoil_from_hip),
        recoil_arc: vary(usual.recoil_arc),
        recoil_arc_turn: vary(20.0) - 30.0,
        aiming: vary(0.5),
        stability: vary(usual.stability),
        recovery_delay: random.below(150),
        runaway_shots: random.below(6),
    }
}

/// The record in the order that the game has it in memory.
fn in_memory(model: &AimModel) -> [u32; 16] {
    [
        model.least_angle.to_bits(),
        model.greatest_angle.to_bits(),
        model.angle_per_shot.to_bits(),
        model.recovery.to_bits(),
        model.recovery_delay,
        model.sneaking.to_bits(),
        model.recoil_spring.to_bits(),
        model.recoil_spring_aiming.to_bits(),
        model.greatest_recoil.to_bits(),
        model.least_recoil.to_bits(),
        model.recoil_from_hip.to_bits(),
        model.runaway_shots,
        model.recoil_arc.to_bits(),
        model.recoil_arc_turn.to_bits(),
        model.aiming.to_bits(),
        model.stability.to_bits(),
    ]
}

/// Everybody that the game looks at.
struct Hands {
    actor: Actor,
    player: Object,
    _camera: Object,
    camera_state: Object,
    _moves: Box<[*const c_void; 0x20]>,
}

impl Hands {
    fn new(game: &Game) -> Self {
        const CAMERA: usize = 0x1_458c_eb28;

        let mut actor = Actor::new(game, 1);
        let mut moves = Box::new([std::ptr::null(); 0x20]);
        moves[0x28 / 8] = theirs::speed as *const c_void;
        moves[0xf8 / 8] = theirs::is_sprinting as *const c_void;
        actor.actor.set(0x128, moves.as_ptr());
        actor.functions[0x858 / 8] = theirs::has_perks as *const c_void;
        actor.functions[0x638 / 8] = theirs::heading as *const c_void;
        let mut player = Object::new(0xe10);
        player.set(0, actor.functions.as_ptr());
        let (mut camera, camera_state) = (Object::new(0x30), Object::new(0x30));
        camera.set(0x28, camera_state.address());
        // SAFETY: a pointer in the image.
        unsafe { *game.global::<usize>(CAMERA) = camera.address() };
        Self { actor, player, _camera: camera, camera_state, _moves: moves }
    }

    /// Makes up how somebody holds the weapon, for both sides.
    fn change(&mut self, game: &Game, is_player: bool, random: &mut Random) -> Holder {
        /// The first state of the camera that shows the player from behind.
        const FROM_BEHIND: u32 = 8;
        const HAS_SCOPE: u8 = 4;

        // The game has the player in two places. Only who holds the weapon is compared with the first one.
        set_player(game, self.player.address());
        if is_player {
            // SAFETY: a pointer in the image.
            unsafe { *game.global::<usize>(0x1_459d_6fd0) = self.actor.address() };
        }
        let gun = random.below(9);
        let stance = random.below(6);
        self.actor.actor.set(0x134, gun << 14 | stance << 11);
        let camera = FROM_BEHIND - 1 + random.below(3);
        let flags = random.below(8) as u8;
        self.camera_state.set(0x20, camera);
        self.player.set(0xe01, flags);
        let answers = Answers {
            is_sprinting: random.below(5) == 0,
            pace: random.between(-0.5, 3.0),
            crippled: random.below(4),
            has_head_injury: random.below(3) == 0,
            accuracy: random.between(0.0, 1.2),
            perks: (random.below(2) == 0).then(|| random.between(0.2, 1.5)),
            aim: [random.between(0.0, 6.0), random.between(-0.5, 0.5)],
        };
        *ANSWERS.lock().unwrap_or_else(PoisonError::into_inner) = Some(answers);
        Holder {
            is_sighted: gun == 6 || gun == 8,
            is_sneaking: stance == 1,
            is_sprinting: answers.is_sprinting,
            pace: answers.pace,
            injuries: Injuries::new(answers.crippled, true),
            has_head_injury: answers.has_head_injury,
            perks: answers.perks.unwrap_or(1.0),
            shooter: if is_player {
                Shooter::Player { is_seen_from_behind: camera >= FROM_BEHIND && flags & HAS_SCOPE == 0 }
            } else {
                Shooter::Other { accuracy: answers.accuracy }
            },
        }
    }
}

/// The game's list of directions for the projectiles of a shot.
#[repr(C)]
struct Directions {
    _memory: usize,
    data: *mut [f32; 2],
    _size: usize,
    count: u32,
}

/// Whether two directions are nearly the same. Matrices are multiplied in another order here. A heading can also jump by
/// a full turn, and for who aims straight up or down it says nothing.
fn are_close(ours: Vec2, theirs: [f32; 2]) -> bool {
    const TOLERANCE: f32 = 2e-5;

    let turn = (ours.x - theirs[0]).rem_euclid(TAU);
    let turn = turn.min(TAU - turn) * ours.y.cos();
    turn < TOLERANCE && (ours.y.sin() - theirs[1].sin()).abs() < TOLERANCE
}

fn run(seed: u32, is_player: bool) -> Result<(), TestCaseError> {
    let mut game = game();
    let settings: Handling = game.settings(if seed % 4 == 0 { 0 } else { seed });
    let mut random = Random::new(seed);
    let mut hands = Hands::new(&game);
    let model = any_model(&mut random);
    let mut ours = Spread::new(model);
    let data = in_memory(&model);
    let theirs = Object::new(0xa0);
    let address = theirs.address();
    let pointer = std::ptr::from_ref(&*game);
    // SAFETY: functions of `AimModel` with their signatures, and stand-ins with those of what they replace.
    unsafe {
        replaced(&mut game, &stand_ins(), || {
            let game = &*pointer;
            game.function::<unsafe extern "win64" fn(usize, usize, &[u32; 16])>(0x1_4084_2230)(
                address,
                hands.actor.address(),
                &data,
            );
            let mut holder = hands.change(game, is_player, &mut random);
            for index in 0..30 {
                if random.below(3) == 0 {
                    holder = hands.change(game, is_player, &mut random);
                }
                let chance = random.number();
                game.random(chance);
                let mut same_chance = Random::new(chance);
                let step = random.below(6);
                match step {
                    0..=1 => {
                        let seconds = random.between(0.0, 0.2);
                        ours.update(&holder, &settings, seconds);
                        game.function::<unsafe extern "win64" fn(usize, f32)>(0x1_4084_22f0)(address, seconds);
                    }
                    2..=3 => {
                        ours.shoot(&holder, &settings, &mut same_chance);
                        game.function::<unsafe extern "win64" fn(usize)>(0x1_4084_29a0)(address);
                    }
                    4 => {
                        let aim = is_player.then(|| Vec2::from(answers().aim));
                        let ours = ours.take_kick(aim);
                        let mut kick = [0.0; 2];
                        game.function::<unsafe extern "win64" fn(usize, &mut [f32; 2])>(0x1_4084_2f90)(
                            address, &mut kick,
                        );
                        let is_same = same(ours.x, kick[0]) && same(ours.y, kick[1]);
                        prop_assert!(is_same, "{index} {ours} {kick:?} {holder:?}");
                    }
                    _ => {
                        let count = [0, 1, 2, 7, 12][random.below(5) as usize];
                        let aim = Vec2::new(random.between(-3.0, 6.0), random.between(-1.0, 1.0));
                        let factor = random.between(0.0, 1.5);
                        let ours = ours.directions(aim, factor, count, &holder, &settings, &mut same_chance);
                        let mut room = vec![[0.0_f32; 2]; count];
                        let mut list =
                            Directions { _memory: 0, data: room.as_mut_ptr(), _size: count, count: count as u32 };
                        type Calculate = unsafe extern "win64" fn(usize, f32, f32, f32, &mut Directions);
                        game.function::<Calculate>(0x1_4084_24e0)(address, aim.x, aim.y, factor, &mut list);
                        prop_assert_eq!(ours.len(), room.len());
                        for (ours, theirs) in ours.iter().zip(&room) {
                            prop_assert!(are_close(*ours, *theirs), "{ours} {theirs:?}");
                        }
                    }
                }
                prop_assert_eq!(same_chance.number(), {
                    game.function::<unsafe extern "win64" fn() -> u32>(0x1_41b1_2cf0)()
                });
                let [mut widest, mut narrowest] = [0.0_f32; 2];
                game.function::<unsafe extern "win64" fn(usize, &mut f32, &mut f32)>(0x1_4084_2c40)(
                    address,
                    &mut widest,
                    &mut narrowest,
                );
                let radius = game.function::<unsafe extern "win64" fn(usize) -> f32>(0x1_4084_2f40)(address);
                let radii = ours.radii(&holder, &settings);
                prop_assert_eq!(radii, [narrowest, widest], "{} {:?}", index, holder);
                prop_assert!(same(ours.radius(&holder, &settings), radius), "{index} {step}");
                prop_assert_eq!(ours.width, theirs.get::<f32>(0x90), "{} {}", index, step);
            }
            Ok(())
        })
    }
}

proptest! {
    #![proptest_config(cases(1_500))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn weapons_spread_and_kick_the_same(seed: u32, is_player: bool) {
        run(seed, is_player)?;
    }
}
