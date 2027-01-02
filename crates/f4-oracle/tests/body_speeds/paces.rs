//! How fast somebody wants to go.

use f4_ai::{
    life::Movement,
    movement::speed::{
        feedback::{Feedback, FeedbackSettings, Passage, Seen},
        pace::{Paces, Quickness, Trip, Urge, is_turning},
        way,
    },
    packages::rules::flags::Speed,
};
use f4_core::random::Random;
use f4_forms::Link;
use f4_oracle::game::game;
use f4_save::actor::Attention;
use glam::Vec3;

use crate::{
    loaded::loaded,
    original::{self, World, amount, chance, pick, place},
};

#[test]
#[ignore = "needs the game's executable and files"]
fn people_want_to_be_as_fast() {
    const WANTED_SPEED: usize = 0x1_40d8_7060;
    const WANTED_PACE: usize = 0x1_40d8_72f0;

    let (loaded, mut game) = (loaded(), game());
    let made = original::prepare(&mut game);
    let mut random = Random::new(11);
    for round in 0..40 {
        let paces: Paces = game.settings(round % 5);
        for race in loaded.forms.races.iter() {
            let mut world = World::new(&mut random);
            world.race = loaded.address(race.id);
            let attention = pick(&mut random, &[Attention::High, Attention::MiddleHigh]);
            made.set(&game, &world, attention as u8);
            let searches = chance(&mut random, 2);
            if searches {
                // SAFETY: the actor has its flags there.
                unsafe { *((made.actor + place::FLAGS) as *mut u32) |= 1 << 14 };
            }

            let posture = &world.posture;
            let urge = Urge {
                movement: posture.movement,
                attention: Some(attention),
                fights: world.is_in_combat,
                searches,
                blocks: world.graph[0xc] == Some(true),
                best: None,
            };
            let way = way(posture.flight, posture.movement, posture.stance);
            let movement = race.data.movement(way, &loaded.forms).unwrap();
            let top = race.data.top_speeds(Link::new(movement.id), &loaded.forms);
            assert_eq!(
                made.ask(&game, WANTED_SPEED, 0).to_bits(),
                urge.speed(&paces, top, None).to_bits(),
                "{world:?}"
            );

            // SAFETY: the signature is that of the original.
            let pace = unsafe {
                let ask = game.function::<unsafe extern "win64" fn(usize, bool, bool) -> f32>(WANTED_PACE);
                ask(made.actor, false, false)
            };
            assert_eq!(pace, paces.usual(posture.movement));
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn races_are_as_quick() {
    const QUICKNESS: [usize; 3] = [0x1_40d8_7570, 0x1_40d8_75a0, 0x1_40d8_75d0];
    const USUAL: usize = 0x1_40dc_3590;
    const PARAMETERS: [usize; 2] = [0x1_40da_f470, 0x1_40da_f5f0];

    let (loaded, mut game) = (loaded(), game());
    let made = original::prepare(&mut game);
    let races = loaded.forms.races.iter().map(|race| (loaded.address(race.id), Some(&race.data.numbers)));
    let mut unusual = 0;
    for (address, numbers) in races.chain([(0, None)]) {
        made.set(&game, &World { race: address, ..World::new(&mut Random::new(12)) }, 0);
        let ours = Quickness::of(numbers);
        let all = [ours.acceleration, ours.deceleration, ours.turning];
        unusual += usize::from(all != [1.0; 3]);
        assert_eq!(QUICKNESS.map(|address| made.ask(&game, address, 0)), all);
        for address in PARAMETERS {
            let mut parameters = 0_usize;
            // SAFETY: the signature is that of the original, which fills the pointer. What it points to has the numbers
            // behind three factors for turning and a speed.
            let theirs = unsafe {
                let ask = game.function::<unsafe extern "win64" fn(usize, &mut usize)>(address);
                ask(made.actor, &mut parameters);
                *((parameters + 0x20) as *const [f32; 3])
            };
            assert_eq!(theirs, all);
        }
    }
    let mut parameters = 0_usize;
    // SAFETY: as above, for the part of the actor for its state.
    let theirs = unsafe {
        let ask = game.function::<unsafe extern "win64" fn(usize, &mut usize) -> bool>(USUAL);
        ask(made.actor + place::STATE, &mut parameters);
        *((parameters + 0x20) as *const [f32; 3])
    };
    let Quickness { acceleration, deceleration, turning } = Quickness::USUAL;
    assert_eq!(theirs, [acceleration, deceleration, turning]);
    println!("{unusual} unusual");
    assert!(unusual > 20);
}

#[test]
#[ignore = "needs the game's executable"]
fn somebody_goes_on_in_the_same_way() {
    const CHOOSE: usize = 0x1_40e3_bae0;
    const PACKAGE: usize = 0x1_40e7_2d30;
    const HAS_SPEED: u32 = 1 << 13;
    type Choose = unsafe extern "win64" fn(usize, usize, f32, f32, f32, bool, bool) -> u32;

    extern "win64" fn package() -> usize {
        WANTED.with(|package| *package)
    }
    thread_local!(static WANTED: usize = original::zeros(0x100));

    let mut game = game();
    let made = original::prepare(&mut game);
    let mut random = Random::new(13);
    let mut trips = Vec::new();
    for _ in 0..20_000 {
        let world = World::new(&mut random);
        let speeds = [Speed::Walk, Speed::Jog, Speed::Run, Speed::FastWalk];
        let wanted = chance(&mut random, 4).then(|| random.below(4) as usize);
        let [distance, near, far] = [(); 3].map(|()| pick(&mut random, &[0.0, 1.0, 2.0, 3.0]));
        let trip = Trip {
            movement: if chance(&mut random, 8) { Movement::empty() } else { world.posture.movement },
            life: world.life,
            flight: world.posture.flight,
            fights: chance(&mut random, 8),
            wanted: wanted.map(|speed| speeds[speed]),
            is_forced_to_run: world.posture.is_forced_to_run,
            is_alarmed: chance(&mut random, 4),
            only_travels: chance(&mut random, 2),
            distance,
            near,
            far,
        };
        trips.push((world, trip, wanted));
    }
    // SAFETY: the signature is that of `GetActorPackageThatIsRunning`.
    unsafe {
        game.with_replaced(PACKAGE, package as *const _, |game| {
            for (mut world, trip, wanted) in trips {
                (world.posture.movement, world.is_in_combat) = (trip.movement, trip.fights);
                made.set(game, &world, 0);
                *((package() + 0x24) as *mut u32) = if wanted.is_some() { HAS_SPEED } else { 0 };
                *((package() + 0x2b) as *mut u8) = wanted.unwrap_or(0) as u8;
                let Trip { distance, near, far, is_alarmed, only_travels, .. } = trip;
                let choose = game.function::<Choose>(CHOOSE);
                let theirs = choose(made.process, made.actor, distance, near, far, is_alarmed, only_travels);
                assert_eq!(theirs, u32::from(trip.movement().bits()), "{trip:?}");
                // Nobody looks closely.
                *((made.process + 0x10) as *mut usize) = 0;
                let theirs = choose(made.process, made.actor, distance, near, far, is_alarmed, only_travels);
                *((made.process + 0x10) as *mut usize) = made.high;
                assert_eq!(theirs, u32::from(Trip::UNSEEN.bits()));
            }
        });
    }
}

/// Runs a test while all of these functions are replaced.
pub fn with_all(
    game: &mut f4_oracle::game::Game,
    replaced: &[(usize, *const ())],
    test: &mut dyn FnMut(&f4_oracle::game::Game),
) {
    match replaced {
        [] => test(game),
        [(address, function), rest @ ..] => {
            // The game's functions are put back after the innermost one has run.
            // SAFETY: the callers give stand-ins with the signatures of the originals.
            unsafe {
                let game: *mut _ = game;
                (*game).with_replaced(*address, function.cast(), |_| with_all(&mut *game, rest, test));
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn animations_hear_the_same() {
    const FEEDBACK: usize = 0x1_40e4_7570;
    const STEADY: usize = 0x170;
    let game = game();
    let high = original::zeros(0x5a0);
    let process = [0, 0, high, 0];
    let mut random = Random::new(15);
    let [mut disturbed, mut calm] = [0; 2];
    for round in 0..2000 {
        let settings: FeedbackSettings = game.settings(round % 50);
        let mut feedback = Feedback::default();
        let mut wanted = original::vector(&mut random, 10.0);
        // SAFETY: the time is there.
        unsafe { *((high + STEADY) as *mut f32) = 0.0 };
        for _ in 0..50 {
            if chance(&mut random, 10) {
                wanted = original::vector(&mut random, 10.0);
            }
            let got = match random.below(20) {
                0 => Vec3::ZERO,
                1 => original::vector(&mut random, 10.0),
                2 => wanted * 0.01,
                _ => wanted,
            };
            let seconds = if chance(&mut random, 20) { 0.0 } else { random.between(0.005, 0.1) };
            let passage =
                Passage { wanted, got, direction: amount(&mut random, 4.0), heading: amount(&mut random, 7.0) };
            let sample = [wanted.x, wanted.y, wanted.z, got.x, got.y, got.z, 0.0, passage.direction, passage.heading];
            let mut theirs = Seen::default();
            let mut result = [0.0_f32; 2];
            // SAFETY: the signature is that of the original.
            let is_heard = unsafe {
                let ask = game
                    .function::<unsafe extern "win64" fn(&[usize; 4], &[f32; 9], f32, &mut [f32; 2]) -> bool>(FEEDBACK);
                ask(&process, &sample, seconds, &mut result)
            };
            [theirs.speed, theirs.direction] = result;
            let ours = feedback.next(&passage, seconds, &settings);
            assert_eq!(ours, is_heard.then_some(theirs), "{passage:?} {seconds} {settings:?}");
            // SAFETY: as above.
            assert_eq!(unsafe { *((high + STEADY) as *const f32) }, feedback.0);
            calm += usize::from(feedback.0 >= settings.calm);
            disturbed += usize::from(feedback.0 == 0.0);
        }
    }
    println!("{disturbed} disturbed, {calm} calm");
    assert!(disturbed > 1000 && calm > 1000);
}

#[test]
#[ignore = "needs the game's executable"]
fn turning_begins_at_the_same_speed() {
    const LEAST: usize = 0x1_45ac_66e8;
    let game = game();
    // SAFETY: the game has worked out this number when it was started.
    let least = unsafe { *game.global::<f32>(LEAST) };
    assert!(is_turning(Vec3::new(0.0, 0.0, -least)) && !is_turning(Vec3::new(1.0, 1.0, least.next_down())), "{least}");
}
