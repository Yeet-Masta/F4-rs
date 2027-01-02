//! How high people are.

use f4_ai::{
    life::Stance,
    movement::body::height::{Heights, KnownHeight, LookingHeight, Pose, PoseHeights, eye_level, measured},
};
use f4_core::random::Random;
use f4_oracle::game::game;

use crate::original::{self, World, amount, chance};

/// Where the part for those who are close has the heights of poses, and what is added to the head.
const POSES: usize = 0x370;
const ABOVE_HEAD: usize = 0x3a0;
/// Where the part for those close by has the height.
const HEIGHT: usize = 0x2bc;
/// Where the remembered values have the height of the eyes, and the bits that say which are known.
const EYES: usize = 0x14;
const KNOWN: usize = 0x2c;
const EYES_ARE_KNOWN: u32 = 1 << 9;
/// Whether somebody is a ragdoll, in the flags of an actor.
const IS_LIMP: u32 = 1 << 18;
/// The usual height of eyes, in the player.
const USUAL_EYES: usize = 0xb90;
/// How high a node stands, in a node.
const PLACE: usize = 0xa8;
const SCALE: f32 = 69.991_25;

thread_local! {
    /// The head of the model, by address, and how high the box of a limp body is, in meters.
    static HEAD: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static LIMP: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
    /// Where people look at the actor, by the animations of a pose.
    static LOOKED_AT: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

extern "win64" fn head(_: usize) -> usize {
    HEAD.get()
}

extern "win64" fn limp_body() -> usize {
    usize::from(LIMP.get().is_some())
}

extern "win64" fn limp_box(_: usize, to: &mut [[f32; 4]; 2]) -> bool {
    *to = [[1.0, 2.0, 0.0, 0.0], [3.0, 5.0, LIMP.get().unwrap_or(0.0), 0.0]];
    true
}

extern "win64" fn looked_at(_: usize, _: u32, _: usize) -> f32 {
    LOOKED_AT.get()
}

#[test]
#[ignore = "needs the game's executable"]
fn people_are_as_high() {
    const BODY: usize = 0x1_40d8_66a0;
    const NOW: usize = 0x1_40d8_6a10;
    const EYES_NOW: usize = 0x1_40d8_6b20;
    const EYES_STANDING: usize = 0x1_40d8_96e0;
    const CAN_SNEAK: usize = 0x1_40d8_6eb0;
    const SNEAKING: usize = 0x1_40d8_6930;
    const LOOK: usize = 0x1_40dc_3450;
    const LOOK_IN_POSE: usize = 0x1_40d8_6e40;
    const IN_POSE: usize = 0x1_40d8_6c30;
    const EYES_IN_POSE: usize = 0x1_40d8_6da0;
    const ALL: usize = 0x1_40d8_6c70;
    const OF_MOVEMENT: [(usize, usize); 1] = [(0x1_40dc_33b0, 0x128)];

    let replaced: [(usize, *const ()); 4] = [
        (0x1_40e7_8520, head as *const ()),
        (0x1_40e7_8eb0, limp_body as *const ()),
        (0x1_41d8_10c0, limp_box as *const ()),
        (0x1_40e0_4dd0, looked_at as *const ()),
    ];
    let mut game = game();
    let made = original::prepare(&mut game);
    let node = original::zeros(0x200);
    let mut random = Random::new(21);
    crate::paces::with_all(&mut game, &replaced, &mut |game| {
        for round in 0..20_000 {
            let settings: LookingHeight = game.settings(round % 50);
            let mut world = World::new(&mut random);
            if world.is_player {
                // Their eyes are those of the camera.
                world.is_player = false;
            }
            if chance(&mut random, 8) {
                world.look = world.look.map(|look| look.with_z(0.0));
            }
            let attention = random.below(3) as u8;
            made.set(game, &world, attention);
            let mut poses = PoseHeights(
                [(); 6]
                    .map(|()| [(); 2].map(|()| if chance(&mut random, 3) { 0.0 } else { amount(&mut random, 150.0) })),
            );
            if chance(&mut random, 3) {
                poses = PoseHeights::default();
            }
            let usual = amount(&mut random, 120.0);
            let [known_height, known_eyes] =
                [(); 2].map(|()| chance(&mut random, 2).then(|| random.between(1.0, 150.0)));
            let limp = chance(&mut random, 3).then(|| amount(&mut random, 2.0));
            let is_limp_now = limp.is_some()
                && matches!(
                    world.posture.knocked,
                    f4_ai::life::KnockedDown::WaitingForGame | f4_ai::life::KnockedDown::Waiting
                );
            let top = chance(&mut random, 2).then(|| [amount(&mut random, 5000.0), amount(&mut random, 20.0)]);
            LIMP.set(limp);
            HEAD.set(if top.is_some() { node } else { 0 });
            LOOKED_AT.set(if chance(&mut random, 2) { 0.0 } else { amount(&mut random, 100.0) });
            // SAFETY: the places are those of the original's fields.
            let set_known = || unsafe {
                *((made.middle_high + POSES) as *mut PoseHeights) = poses;
                *((made.middle_high + ABOVE_HEAD) as *mut f32) = top.map_or(0.0, |[_, above]| above);
                *((node + PLACE) as *mut f32) = top.map_or(0.0, |[place, _]| place);
                *((made.high + HEIGHT) as *mut f32) = known_height.unwrap_or(0.0);
                *((made.cached + EYES) as *mut f32) = known_eyes.unwrap_or(-1.0);
                *((made.cached + KNOWN) as *mut u32) = if known_eyes.is_some() { EYES_ARE_KNOWN } else { 0 };
                *((made.player + USUAL_EYES) as *mut f32) = usual;
                *((made.actor + original::place::FLAGS) as *mut u32) = if limp.is_some() { IS_LIMP } else { 0 };
            };

            let measure = || measured(world.lowest.z, world.highest.z, world.scale);
            let is_close = attention == 0;
            let limp_height = limp.filter(|_| is_limp_now).map(|height| height * SCALE);
            let mut known = KnownHeight::default();
            known.set(known_height.unwrap_or(0.0));
            let mut body = || if is_close { known.get(measure, limp_height) } else { measure() };
            let first = body();
            set_known();
            assert_eq!(made.ask(game, BODY, 0).to_bits(), first.to_bits(), "{world:?}");
            // Once more, now that it is known.
            let body = body();
            assert_eq!(made.ask(game, BODY, 0).to_bits(), body.to_bits(), "{world:?}");

            let eyes = known_eyes
                .unwrap_or_else(|| eye_level(world.look.map(|look| look.z), world.feet.z, usual, world.scale));
            let heights = Heights { body, eyes, poses };
            let pose = Pose::of(&world.posture);
            let top = top.map(|[place, above]| above + (place - world.feet.z));
            assert_eq!(made.ask(game, EYES_STANDING, 0).to_bits(), eyes.to_bits());
            // Nothing but the eyes is remembered by that.
            set_known();
            assert_eq!(made.ask(game, BODY, 0).to_bits(), first.to_bits());
            if body.to_bits() != made.ask(game, BODY, 0).to_bits() {
                continue;
            }

            let ours = [
                heights.now(pose, top),
                heights.eyes_in_pose(pose),
                heights.looked_at(pose, LOOKED_AT.get(), &settings),
                body,
            ];
            let theirs = [(NOW, 0), (EYES_NOW, 0), (LOOK, original::place::STATE), OF_MOVEMENT[0]]
                .map(|(address, part)| made.ask(game, address, part));
            assert_eq!(theirs.map(f32::to_bits), ours.map(f32::to_bits), "{heights:?} {pose:?} {world:?}");
            assert_eq!(made.is(game, CAN_SNEAK, 0), heights.can_sneak());

            let other = Pose { stance: Stance::from_number(random.below(6) as u8), aims: chance(&mut random, 2) };
            let key = [other.stance as u8, u8::from(other.aims), 0];
            // SAFETY: the signatures are those of the originals.
            unsafe {
                let sneaking = game.function::<unsafe extern "win64" fn(usize, bool) -> f32>(SNEAKING);
                let sneaks = [heights.in_pose(Pose::SNEAKING), heights.eyes_in_pose(Pose::SNEAKING)];
                assert_eq!([false, true].map(|eyes| sneaking(made.actor, eyes)), sneaks);
                let in_pose = [IN_POSE, EYES_IN_POSE, LOOK_IN_POSE].map(|address| {
                    game.function::<unsafe extern "win64" fn(usize, &[u8; 3]) -> f32>(address)(made.actor, &key)
                });
                let ours = [
                    heights.in_pose(other),
                    heights.eyes_in_pose(other),
                    heights.looked_at(other, LOOKED_AT.get(), &settings),
                ];
                assert_eq!(in_pose, ours, "{other:?}");

                // A list with room for six numbers of its own.
                let mut list = [0_u64; 6];
                list[0] = 0x8000_0000 | 6;
                game.function::<unsafe extern "win64" fn(usize, &mut [u64; 6])>(ALL)(made.actor, &mut list);
                let all = list[1..4].iter().flat_map(|pair| [*pair as u32, (pair >> 32) as u32].map(f32::from_bits));
                assert_eq!(all.collect::<Vec<_>>(), heights.in_all_stances());
                assert_eq!(list[4], 6);
            }
        }
    });
}
