//! What sprinting takes.

use std::cell::Cell;

use f4_ai::{
    life::Movement,
    movement::speed::{
        Seat,
        sprint::{Breath, Fuel, SprintSettings, Sprinter},
    },
};
use f4_core::{formulas::movement::SprintCost, random::Random};
use f4_oracle::game::{Game, game};

use crate::{
    original::{self, ACTION_POINTS, BATTERY, ENDURANCE, Made, OTHER, World, amount, chance, pick, place},
    paces::with_all,
};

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
    static SPRINTED: Cell<Sprinted> = const { Cell::new(Sprinted { cost: None, breath: None, pause: None, ends: false, speeds: false }) };
    /// What somebody sprints with, by its place in the list of actor values, and what is left of it after.
    static FUEL: Cell<(usize, f32)> = const { Cell::new((0, 0.0)) };
    static SPEED: Cell<f32> = const { Cell::new(0.0) };
}

fn note(change: impl FnOnce(&mut Sprinted)) {
    let mut sprinted = SPRINTED.get();
    change(&mut sprinted);
    SPRINTED.set(sprinted);
}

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
    static HANDLE: Cell<u32> = const { Cell::new(0) };
    static IS_INVULNERABLE_NOW: Cell<bool> = const { Cell::new(false) };
}

/// The functions that somebody who sprints calls.
const REPLACED: [(usize, *const ()); 8] = [
    (0x1_40df_7770, fuel as *const ()),
    (0x1_40d9_4090, breathe as *const ()),
    (0x1_40e4_7140, pause as *const ()),
    (0x1_40f1_e880, act as *const ()),
    (0x1_424c_bbc0, pace as *const ()),
    (0x1_40e0_f130, mount_of_player as *const ()),
    (0x1_4041_1410, handle as *const ()),
    (0x1_40db_7dd0, forget as *const ()),
];

/// Gives this actor functions of its own where the game asks its parts.
fn put(made: &Made) {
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
}

fn sprinter(world: &World, fuel: Fuel, weight: f32, has_mark: bool) -> Sprinter {
    Sprinter {
        is_player: world.is_player,
        sprints: world.posture.movement.contains(Movement::SPRINTS),
        is_overloaded: world.is_overloaded,
        runs_overloaded: world.runs_overloaded && world.value(ACTION_POINTS) != 0.0,
        pace: SPEED.get(),
        rides: matches!(world.seat, Seat::Mount | Seat::FlyingMount),
        is_invulnerable: IS_INVULNERABLE_NOW.get(),
        carries_player: has_mark && HANDLE.get() == 7,
        fuel,
        weight,
        endurance: world.value(ENDURANCE),
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn sprints_take_the_same() {
    let mut game = game();
    let made = original::prepare(&mut game);
    put(&made);
    let mut random = Random::new(14);
    let mut test = |game: &Game| {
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
            let sprinter = sprinter(&world, fuel, weight, has_mark);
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
    with_all(&mut game, &REPLACED, &mut test);
}
