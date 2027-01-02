//! How fast somebody wants to go.

use f4_ai::{
    life::Movement,
    movement::speed::{
        feedback::{Feedback, FeedbackSettings, Passage, Seen},
        pace::{Paces, Quickness, Trip, Urge, is_turning},
        sprint::{Breath, Fuel, SprintSettings, Sprinter},
        way,
    },
    packages::rules::flags::Speed,
};
use f4_core::{formulas::movement::SprintCost, random::Random};
use f4_forms::Link;
use f4_oracle::game::game;
use f4_save::actor::Attention;
use glam::Vec3;

use crate::{
    loaded::loaded,
    original::{self, ACTION_POINTS, BATTERY, ENDURANCE, OTHER, World, amount, chance, pick, place},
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

/// What the game did while somebody sprinted.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Sprinted {
    cost: Option<f32>,
    breath: Option<u32>,
    pause: Option<f32>,
    ends: bool,
    speeds: bool,
}

thread_local! {
    static SPRINTED: std::cell::Cell<Sprinted> = const { std::cell::Cell::new(Sprinted { cost: None, breath: None, pause: None, ends: false, speeds: false }) };
    /// What somebody sprints with, by its place in the list of actor values, and what is left of it after.
    static FUEL: std::cell::Cell<(usize, f32)> = const { std::cell::Cell::new((0, 0.0)) };
    static SPEED: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

fn note(change: impl FnOnce(&mut Sprinted)) {
    let mut sprinted = SPRINTED.get();
    change(&mut sprinted);
    SPRINTED.set(sprinted);
}

#[test]
#[ignore = "needs the game's executable"]
fn sprints_take_the_same() {
    const SPRINT: usize = 0x1_40dc_2c40;
    const SECONDS: usize = 0x1_45b5_b6d0;
    /// Where the part for its state and that for its values have the functions that are replaced.
    const STATE_SPRINTS: usize = 0xf8;
    const STATE_SPEED: usize = 0x28;
    const CHANGE_VALUE: usize = 0x30;
    const TARGET: usize = 0x110;
    const IS_INVULNERABLE: usize = 0x20;
    const WEIGHT: usize = 0x3ac;
    const OTHER_FLAGS: usize = 0x43c;
    const BREATH_OUT: u32 = 0x6e;
    const BREATHE: u32 = 0x69;

    extern "win64" fn fuel(_: usize) -> usize {
        FUEL.get().0
    }
    extern "win64" fn change(_: usize, _: u32, _: usize, by: f32) {
        note(|it| it.cost = Some(-by));
        let (fuel, left) = FUEL.get();
        original::world(|world| {
            world.values.iter_mut().filter(|(place, _)| *place == fuel).for_each(|(_, value)| *value = left);
        });
    }
    extern "win64" fn breathe(_: usize, how: u32, _: bool) {
        note(|it| it.breath = Some(how));
    }
    extern "win64" fn pause(_: usize, _: usize, seconds: f32) {
        note(|it| it.pause = Some(seconds));
    }
    extern "win64" fn act(_: usize) -> bool {
        note(|it| it.ends = true);
        true
    }
    extern "win64" fn forget(_: usize) {
        note(|it| it.speeds = true);
    }
    extern "win64" fn speed(_: usize) -> f32 {
        SPEED.get()
    }
    extern "win64" fn pace(_: usize, speed: f32) -> f32 {
        speed
    }
    extern "win64" fn mount_of_player(_: usize, to: &mut u32) -> *const u32 {
        *to = 7;
        to
    }
    extern "win64" fn handle(_: usize, to: &mut u32) -> *const u32 {
        *to = HANDLE.get();
        to
    }
    extern "win64" fn sprints(state: usize) -> bool {
        // SAFETY: the movement is in the state.
        unsafe { *((state + 0x8) as *const u32) & u32::from(Movement::SPRINTS.bits()) != 0 }
    }
    extern "win64" fn is_invulnerable(_: usize) -> bool {
        IS_INVULNERABLE_NOW.get()
    }
    thread_local! {
        static HANDLE: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
        static IS_INVULNERABLE_NOW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    let mut game = game();
    let made = original::prepare(&mut game);
    // SAFETY: the stand-ins take the arguments of the originals that they look at, and the tables are this actor's own.
    unsafe {
        for (part, place, function) in [
            (place::STATE, STATE_SPRINTS, sprints as *const ()),
            (place::STATE, STATE_SPEED, speed as *const ()),
            (place::VALUES, CHANGE_VALUE, change as *const ()),
        ] {
            let table = *((made.actor + part) as *const usize);
            *((table + place) as *mut usize) = function as usize;
        }
        let target = original::zeros(0x200);
        *((target + IS_INVULNERABLE) as *mut usize) = is_invulnerable as *const () as usize;
        *((made.actor + TARGET) as *mut usize) = target;
    }
    let replaced: [(usize, *const ()); 8] = [
        (0x1_40df_7770, fuel as *const ()),
        (0x1_40d9_4090, breathe as *const ()),
        (0x1_40e4_7140, pause as *const ()),
        (0x1_40f1_e880, act as *const ()),
        (0x1_424c_bbc0, pace as *const ()),
        (0x1_40e0_f130, mount_of_player as *const ()),
        (0x1_4041_1410, handle as *const ()),
        (0x1_40db_7dd0, forget as *const ()),
    ];
    let mut random = Random::new(14);
    let mut test = |game: &f4_oracle::game::Game| {
        let mut ends = 0;
        for round in 0..20_000 {
            let (settings, points): (SprintSettings, SprintCost) =
                (game.settings(round % 50), game.settings(round % 50));
            let mut world = World::new(&mut random);
            world.posture.movement.set(Movement::SPRINTS, chance(&mut random, 2));
            let seconds = random.between(0.0, 0.1);
            let (place, fuel) = pick(
                &mut random,
                &[(ACTION_POINTS, Fuel::ActionPoints), (BATTERY, Fuel::Battery), (OTHER, Fuel::Other)],
            );
            FUEL.set((place, pick(&mut random, &[0.0, 1.0, -1.0, 20.0])));
            SPEED.set(pick(&mut random, &[0.0, 1.0, 1.5]));
            HANDLE.set(pick(&mut random, &[7, 8]));
            IS_INVULNERABLE_NOW.set(chance(&mut random, 4));
            let has_mark = chance(&mut random, 2);
            let weight = amount(&mut random, 100.0).abs();
            made.set(game, &world, 0);
            // SAFETY: the places are those of the original's fields, and of the length of a frame.
            unsafe {
                *((made.actor + WEIGHT) as *mut f32) = weight;
                *((made.actor + OTHER_FLAGS) as *mut u32) = u32::from(has_mark) << 1;
                *game.global::<f32>(SECONDS) = seconds;
            }
            let sprinter = Sprinter {
                is_player: world.is_player,
                sprints: world.posture.movement.contains(Movement::SPRINTS),
                is_overloaded: world.is_overloaded,
                runs_overloaded: world.runs_overloaded && world.value(ACTION_POINTS) != 0.0,
                pace: SPEED.get(),
                rides: matches!(
                    world.seat,
                    f4_ai::movement::speed::Seat::Mount | f4_ai::movement::speed::Seat::FlyingMount
                ),
                is_invulnerable: IS_INVULNERABLE_NOW.get(),
                carries_player: has_mark && HANDLE.get() == 7,
                fuel,
                weight,
                endurance: world.value(ENDURANCE),
            };
            let cost = sprinter.cost(seconds, &settings, &points);
            let breath = cost.and_then(|_| Breath::after(fuel, world.value(place), FUEL.get().1));
            let is_over = matches!(breath, Some(Breath::Out { .. }));
            let ours = Sprinted {
                cost: cost.map(|cost| cost * world.perk_factor),
                breath: match breath {
                    Some(Breath::Heavy) => Some(BREATHE),
                    Some(Breath::Out { gasps: true }) => Some(BREATH_OUT),
                    _ => None,
                },
                pause: is_over.then_some(settings.pause),
                ends: is_over,
                speeds: is_over,
            };
            SPRINTED.set(Sprinted::default());
            // SAFETY: the signature is that of the original.
            unsafe { game.function::<unsafe extern "win64" fn(usize)>(SPRINT)(made.actor) };
            assert_eq!(SPRINTED.get(), ours, "{sprinter:?}");
            ends += usize::from(is_over);
            // SAFETY: the actor has how it moves there.
            let movement = unsafe { *((made.actor + place::LIFE) as *const u32) };
            let wants = world.graph[11] == Some(true);
            assert_eq!(movement & u32::from(Movement::SPRINTS.bits()) != 0, wants);
        }
        println!("{ends} sprints end");
        assert!(ends > 500);
    };
    with_all(&mut game, &replaced, &mut test);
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
