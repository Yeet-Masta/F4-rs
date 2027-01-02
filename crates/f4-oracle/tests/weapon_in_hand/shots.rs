//! One shot sets off the same in the same order, and weapons charge the same.

use std::cell::{Cell, RefCell};

use f4_core::{formulas::archery::Bow, random::Random};
use f4_forms::equipment::Shooting;
use f4_gameplay::armed::{
    Action, Deed, Others,
    muzzle::Start,
    shooting::{Charging, Gunner, Rumble, Trigger},
};
use f4_oracle::game::{Game, game};
use glam::{Vec2, Vec3};

use super::{
    forms::loaded,
    scene::{self, Note, Person, STAND_INS, Scene, at, chance, did, played},
    stage::{Object, replaced},
};

/// What the stand-ins answer about a shot.
#[derive(Clone, Copy, Debug, Default)]
struct Known {
    start: Option<[f32; 2]>,
    fights: bool,
    must_hit: bool,
    spreads: bool,
    /// Whether the first projectile costs nothing. Every second one after it is the other way round.
    is_free: bool,
    fails: bool,
}

thread_local! {
    static KNOWN: Cell<Known> = Cell::new(Known::default());
    static LAUNCHED: RefCell<Vec<[u32; 2]>> = const { RefCell::new(Vec::new()) };
    /// The round that the game takes, and after how many notes.
    static SPENT: Cell<(u32, usize)> = const { Cell::new((0, 0)) };
    static SMALL_MOTOR: Cell<f32> = const { Cell::new(0.0) };
}

/// Where the shots of a spread go: each a little farther.
fn astray(aim: Vec2, pellet: usize) -> Vec2 {
    aim + Vec2::new(0.01, -0.02) * (pellet + 1) as f32
}

/// Whether a projectile costs a round, by its number in the shot. The game asks only the first one.
fn costs(number: u32) -> bool {
    KNOWN.get().is_free == (number % 2 == 0)
}

/// Lets a projectile go. Some do not come into the world, but the first one always does: the game crashes without it.
fn launch(aim: Vec2) -> Option<bool> {
    let number = LAUNCHED.with_borrow_mut(|launched| {
        launched.push(aim.to_array().map(f32::to_bits));
        launched.len() as u32
    });
    let known = KNOWN.get();
    (number == 1 || !known.fails).then_some(costs(number))
}

/// Our side.
struct Ours(Scene);

impl Others for Ours {
    fn act(&mut self, deed: Deed) {
        self.0.act(deed);
    }

    fn animate(&mut self, _: Action, _: &mut f4_ai::life::Posture) -> bool {
        unreachable!("a shot begins no animation")
    }

    fn is_unequipping(&self) -> bool {
        false
    }
}

impl Gunner for Ours {
    fn spread(&mut self, aim: Vec2, count: u8) -> Option<Vec<Vec2>> {
        KNOWN.get().spreads.then(|| (0..usize::from(count)).map(|pellet| astray(aim, pellet)).collect())
    }

    fn launch(&mut self, start: Start) -> Option<bool> {
        launch(start.aim)
    }
}

macro_rules! answers {
    ($($address:literal $name:ident($($argument:tt: $type:ty),*) $(-> $result:ty)? $body:block)*) => {
        $(extern "win64" fn $name($($argument: $type),*) $(-> $result)? $body)*

        const ANSWERS: &[(usize, *const std::ffi::c_void)] = &[$(($address, $name as *const _)),*];
    };
}

/// Where an order for a shot has its heading, and how far down.
const AIM: usize = 0x4c;

/// A projectile that the game holds on to. It costs a round unless it has a flag.
fn projectile(number: u32) -> usize {
    static PROJECTILES: std::sync::LazyLock<[usize; 2]> =
        std::sync::LazyLock::new(|| [0; 2].map(|_| scene::leaked(0x400)));
    const FLAGS: usize = 0x260;
    const IS_FREE: u32 = 1 << 20;
    let costs = costs(number);
    let projectile = PROJECTILES[usize::from(costs)];
    // SAFETY: the objects are never freed, and have these two numbers.
    unsafe {
        ((projectile + 0x28) as *mut u32).write(0x200);
        ((projectile + FLAGS) as *mut u32).write(if costs { 0 } else { IS_FREE });
    }
    projectile
}

answers! {
    0x1_40fc_ada0 set_start(order: usize) -> bool {
        let start = KNOWN.get().start;
        if let Some(aim) = start {
            // SAFETY: the order has its angles there.
            unsafe { ((order + AIM) as *mut [f32; 2]).write(aim) };
        }
        start.is_some()
    }
    0x1_40df_f2b0 fights(_actor: usize) -> bool { KNOWN.get().fights }
    0x1_40e7_9360 must_hit(_process: usize) -> bool { KNOWN.get().must_hit }
    0x1_40e7_93a0 is_harmless(_process: usize) -> bool { false }
    0x1_4009_8100 forced_target(_extra: usize, to: &mut u32) -> *const u32 { *to = 0; to }
    0x1_4000_ac90 resolve(_handle: usize, to: &mut usize) -> bool { *to = 0; false }
    0x1_4000_ab60 resolve_other(_handle: usize, to: &mut usize) -> bool { *to = 0; false }
    0x1_40e7_92b0 play_shot(_process: usize, _actor: usize, _index: u32) { did(Deed::PlayShot); }
    0x1_4047_e380 play_shot_of_trap(_source: usize, _weapon: usize) { did(Deed::PlayShot); }
    0x1_40e0_1600 spread_of(_actor: usize, _index: u32) -> usize {
        if KNOWN.get().spreads { 0x10 } else { 0 }
    }
    0x1_4084_24e0 spread(_spread: usize, heading: f32, pitch: f32, _factor: f32, to: usize) {
        /// Where a list has its items, and how many there are.
        const ITEMS: usize = 8;
        const COUNT: usize = 0x18;
        let (items, count): (usize, u32) = (at(to + ITEMS), at(to + COUNT));
        for pellet in 0..count as usize {
            // SAFETY: the list has so many pairs of numbers.
            unsafe { ((items + pellet * 8) as *mut Vec2).write(astray(Vec2::new(heading, pitch), pellet)) };
        }
    }
    0x1_40fc_a260 launch_in_game(to: &mut u32, order: usize) -> *const u32 {
        let launched = launch(Vec2::from_array(at(order + AIM)));
        *to = launched.map_or(0, |_| LAUNCHED.with_borrow(Vec::len) as u32);
        to
    }
    0x1_4035_9c50 resolve_projectile(handle: &u32, to: &mut usize) -> bool {
        *to = if *handle == 0 { 0 } else { projectile(*handle) };
        *to != 0
    }
    0x1_4035_a1e0 tell(_source: usize, _event: usize) { did(Deed::TellFired); }
    0x1_4084_29a0 kick(_spread: usize) { did(Deed::Kick); }
    0x1_41b2_6070 shake(motor: u32, strength: f32, seconds: f32) { shaken(motor, strength, seconds, None); }
    0x1_41b2_61c0 shake_in_waves(motor: u32, strength: f32, seconds: f32, pattern: u32, period: u32) {
        shaken(motor, strength, seconds, Some((pattern, period)));
    }
    0x1_40d5_b030 remove_thrown(_queue: usize, _actor: usize, _weapon: usize, _index: u32) { did(Deed::RemoveThrown); }
    0x1_4065_cb60 loudness(level: u32, _factor: f32) -> u32 { level }
    0x1_40da_6df0 make_noise(_actor: usize, level: u32) { did(Deed::MakeNoise(level)); }
    0x1_4034_a9d0 eject(_shooter: usize, _weapon: usize, _index: u32) { did(Deed::EjectCase); }
}

/// The game shakes the small motor first, and then the large one. Both are one deed.
fn shaken(motor: u32, strength: f32, seconds: f32, pattern: Option<(u32, u32)>) {
    /// The number of the small one.
    const SMALL: u32 = 1;
    if motor == SMALL {
        SMALL_MOTOR.set(strength);
    } else {
        did(Deed::Rumble(Rumble { strength: [strength, SMALL_MOTOR.get()], seconds, pattern }));
    }
}

/// Takes the rounds of a shot: a virtual function of theirs.
extern "win64" fn spend(_actor: usize, _weapon: usize, _index: u32, rounds: u32) -> u32 {
    SPENT.set((rounds, scene::noted()));
    0
}

#[test]
#[ignore = "needs the game's executable and the owner's plugins"]
#[expect(clippy::too_many_lines, reason = "most of it sets up what the game reads")]
fn a_shot_does_the_same() {
    /// `TESObjectWEAP::Fire`.
    const FIRE: usize = 0x1_4034_d490;
    const CAMERA: usize = 0x1_458c_eb28;
    const VATS: usize = 0x1_458e_2a30;
    const MENUS: usize = 0x1_458d_0898;
    const MENU_MODE: usize = 0x1e0;
    const CELL: usize = 0xb8;
    const FORM_KIND: usize = 0x1a;
    const IS_PERSON: u8 = 0x41;
    const IS_THING: u8 = 0x40;
    const AMMO: usize = 0x10;
    const HELD_FUNCTIONS: usize = 0x1_42d4_2758;

    let mut game = game();
    let forms = loaded(&mut game);
    let game = &mut *game;
    let functions: *const Game = game;
    let mut random = Random::new(41);
    let mut menus = Object::new(0x400);
    let ammo = forms.forms.ammo.iter().next().unwrap().id;
    let answers = [STAND_INS, ANSWERS].concat();
    let mut counts = [0; 5];
    // SAFETY: as for drawing.
    unsafe {
        *game.global::<usize>(CAMERA) = scene::leaked(0x400);
        *game.global::<usize>(VATS) = scene::leaked(0x100);
        *game.global::<usize>(MENUS) = menus.address();
        replaced(game, &answers, || {
            let game = &*functions;
            for round in 0..super::rounds(6000) {
                let mut person = Person::new(forms, game, 1, &mut random);
                let is_player = chance(&mut random, 2);
                if is_player {
                    person.become_player(game);
                }
                let is_held = is_player || !chance(&mut random, 4);
                let needs_ammo = chance(&mut random, 2);
                // A trap always has the ammunition of its weapon.
                let has_ammo = if is_held { !chance(&mut random, 4) } else { needs_ammo };
                person.held[0].set_ammo(if needs_ammo { forms.address(ammo) } else { 0 });
                person.held[0].data.set(0, HELD_FUNCTIONS);
                person.held[0].data.set(AMMO, if has_ammo { forms.address(ammo) } else { 0 });
                person.body.actor.set(CELL, 0x10_usize);
                person.body.actor.set(FORM_KIND, if is_held { IS_PERSON } else { IS_THING });
                person.body.functions[0x780 / 8] = spend as *const _;
                let in_menu = chance(&mut random, 4);
                menus.set(MENU_MODE, u32::from(in_menu));
                let aim = [random.between(-3.0, 3.0), random.between(-1.0, 1.0)];
                let known = Known {
                    start: (!chance(&mut random, 8)).then_some(aim),
                    fights: chance(&mut random, 2),
                    must_hit: chance(&mut random, 3),
                    spreads: is_held && !chance(&mut random, 4),
                    is_free: chance(&mut random, 4),
                    fails: chance(&mut random, 4),
                };
                KNOWN.set(known);
                LAUNCHED.take();
                SPENT.set((0, 0));
                let held = &person.held[0];
                let (weapon, index) = (held.instance(forms), held.index.0);
                let theirs = played(&Scene::default(), || {
                    type Fire = unsafe extern "win64" fn(&[usize; 2], usize, u32, usize, usize);
                    game.function::<Fire>(FIRE)(&weapon, person.body.address(), index, 0, 0);
                });
                let (their_launches, their_spent) = (LAUNCHED.take(), SPENT.get());

                let shooting: Option<&Shooting> = held.form.data.shooting.as_ref();
                let trigger = Trigger {
                    stats: &held.stats,
                    shooting,
                    is_held,
                    shakes_gamepad: is_player && has_ammo && !in_menu,
                    always_hits: is_held && known.must_hit && !known.fights,
                };
                let mut ours = Ours(Scene::default());
                let mut spent = (0, 0);
                if let Some(aim) = known.start.filter(|_| has_ammo || !needs_ammo) {
                    let start = Start { origin: Vec3::ZERO, aim: Vec2::from_array(aim) };
                    let rounds = trigger.fire(start, &mut ours);
                    if !known.spreads {
                        // Nothing kicks that does not spread its shots.
                        ours.0.notes.retain(|note| *note != Note::Did(Deed::Kick));
                    }
                    if is_held {
                        spent = (rounds, ours.0.notes.len());
                    }
                    trigger.finish(&mut ours);
                }
                let context = format!("round {round}: {known:?} {trigger:?} {has_ammo} {needs_ammo}");
                assert_eq!(ours.0.notes, theirs, "{context}");
                assert_eq!(LAUNCHED.take(), their_launches, "{context}");
                assert_eq!(spent, their_spent, "{context}");
                for note in theirs {
                    let kind = match note {
                        Note::Did(Deed::Rumble(_)) => 0,
                        Note::Did(Deed::RemoveThrown) => 1,
                        Note::Did(Deed::EjectCase) => 2,
                        Note::Did(Deed::Kick) => 3,
                        Note::Did(Deed::PlayShot) => 4,
                        _ => continue,
                    };
                    counts[kind] += 1;
                }
            }
        });
    }
    assert!(counts.iter().all(|&count| count > 100), "{counts:?}");
}

#[test]
#[ignore = "needs the game's executable and the owner's plugins"]
fn weapons_charge_the_same() {
    /// `GetEquippedWeaponChargeProgress`, and what it asks.
    const CHARGE: usize = 0x1_4066_17f0;
    const VATS: usize = 0x1_458e_2a30;
    const SPREAD: usize = 0x20;
    const SINCE_SHOT: usize = 0x94;
    const ROUNDS: usize = 0x18;
    const HELD_FUNCTIONS: usize = 0x1_42d4_2758;
    thread_local! {
        static HELD: Cell<[f32; 3]> = const { Cell::new([0.0; 3]) };
    }
    extern "win64" fn held_now(_: usize) -> f32 {
        HELD.get()[0]
    }
    extern "win64" fn held_before(_: usize) -> f32 {
        HELD.get()[1]
    }
    extern "win64" fn speed(_: usize, _: usize, _: u32) -> f32 {
        HELD.get()[2]
    }

    let mut game = game();
    let forms = loaded(&mut game);
    let game = &mut *game;
    let functions: *const Game = game;
    let bow: Bow = game.settings(6);
    let mut random = Random::new(14);
    let mut vats = Object::new(0x100);
    let mut spread = Object::new(0x100);
    let answers = [
        (0x1_40f4_3c10, held_now as *const std::ffi::c_void),
        (0x1_40f4_3c40, held_before as *const _),
        (0x1_4065_fa90, speed as *const _),
    ];
    // SAFETY: as above.
    unsafe {
        *game.global::<usize>(VATS) = vats.address();
        replaced(game, &answers, || {
            let game = &*functions;
            for round in 0..super::rounds(6000) {
                let mut person = Person::new(forms, game, 1, &mut random);
                let is_player = chance(&mut random, 2);
                if is_player {
                    person.become_player(game);
                }
                let held = [0; 3].map(|_| random.between(0.0, 3.0));
                HELD.set(held);
                let (mode, before, rounds) = (random.below(4), chance(&mut random, 2), random.below(2));
                let has_spread = !chance(&mut random, 4);
                let since = random.between(0.0, 3000.0);
                vats.set(0x40, mode);
                spread.set(SINCE_SHOT, since);
                let data = &mut person.held[0].data;
                data.set(0, HELD_FUNCTIONS);
                data.set(ROUNDS, rounds);
                data.set(SPREAD, if has_spread { spread.address() } else { 0 });
                let charge = game.function::<unsafe extern "win64" fn(usize, usize, bool) -> f32>(CHARGE);
                let theirs = charge(person.item(0), person.body.address(), before);
                let stats = &person.held[0].stats;
                let holds = is_player && stats.flags & f4_forms::equipment::Weapon::HOLD_FOR_POWER != 0;
                let charging = if holds {
                    Charging::Trigger { held: held[usize::from(before)], is_loaded: rounds != 0, speed: held[2] }
                } else {
                    Charging::Alone(has_spread.then_some(since))
                };
                let ours = charging.power(stats, &bow, mode == 1);
                assert_eq!(ours.to_bits(), theirs.to_bits(), "round {round}: {charging:?} {stats:?} {mode}");
            }
        });
    }
}
