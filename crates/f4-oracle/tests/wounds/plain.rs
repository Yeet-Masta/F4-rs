//! What is only numbers: timers, forces, falls, and limbs that are hidden later.

use f4_ai::{
    life::{Depths, LifeState},
    movement::body::fall::Falls,
};
use f4_core::{formulas::hits::DeathForce, random::Random};
use f4_gameplay::wounds::{
    fall::Motion,
    limbs::lost::{Hidden, HideRules, Waiting},
    push::{Blow, PushRules},
};
use f4_oracle::game::game;
use glam::Vec3;

use super::{
    falls::{call, rules},
    game_side::{Patch, at, close, object, place, prepare, prepare_with, write},
    stage::{Stage, chance, set_stage, stage, vector},
};

crate::stand_ins! { numbers:
    0x1_40d8_6f30 depth(_actor: usize, _point: usize, _cell: usize, _: u32) -> f32 { ASKED.get().0 }
    0x1_4056_0d00 perks(which: u32, _actor: usize, damage: &mut f32) { assert_eq!(which, 58); *damage *= 0.75; }
    0x1_41d9_9310 distance(_walker: usize) -> f32 { ASKED.get().1 }
    0x1_40d7_9eb0 damage(_actor: usize, damage: f32, _: usize) -> bool { DAMAGE.set(Some(damage)); false }
    0x1_4043_8760 tell_of_fall(damage: f32) { assert_eq!(DAMAGE.get(), Some(damage)); TOLD.set(true); }
    0x1_41c9_3980 find(_model: usize, _name: usize, _: bool, _: bool) -> usize { 2 }
    0x1_41d7_f370 body(node: usize) -> usize { node }
    0x1_41d8_ce70 first_body(_model: usize) -> usize { 1 }
    0x1_41d7_f8a0 velocity(body: usize, to: &mut [f32; 4]) -> bool {
        *to = SPEEDS.get()[body - 1];
        true
    }
    0x1_40dc_d370 speed_squared(body: usize) -> f32 {
        let [x, y, z, _] = SPEEDS.get()[body - 1];
        x * x + y * y + z * z
    }
    0x1_41ba_3c40 update_part(_model: usize, _: usize) {}
}

thread_local! {
    static ASKED: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((0.0, 0.0)) };
    static DAMAGE: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
    static TOLD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// That of the first body that physics knows, and that of the head.
    static SPEEDS: std::cell::Cell<[[f32; 4]; 2]> = const { std::cell::Cell::new([[0.0; 4]; 2]) };
}

#[test]
#[ignore = "needs the game's executable"]
fn falls_hurt_the_same() {
    let mut game = game();
    let (cast, _patch) = prepare(&mut game);
    let _more = Patch::new(&mut game, &numbers());
    let mut random = Random::new(12);
    let mut harmed = 0;
    for case in 0..20_000u32 {
        let set = if case % 3 == 0 { 0 } else { case / 50 + 1 };
        let (falls, depths): (Falls, Depths) = (game.settings(set), game.settings(set));
        let mut mine = Stage::random(&mut random);
        mine.body.has_walker = mine.wounds.near.is_some();
        set_stage(mine.clone());
        cast.set(&game, &mine);
        let distance = random.between(-50.0, 2500.0);
        let depth = if chance(&mut random, 2) { 0.0 } else { random.between(0.0, 1.2) };
        let harm = |tolerance| {
            let harm = falls.harm(distance, depth, mine.body.is_player, tolerance, &depths);
            harm.map_or(0.0, |harm| harm * 0.75)
        };
        ASKED.set((depth, distance));
        let part = random.between(0.0, 1.0);
        let theirs = call!(game, 0x1_40dc_cfe0, fn(usize, f32, f32) -> f32, cast.actor, distance, part);
        let ours = harm(part);
        // The game's `powf` can differ in the last bits.
        let same = |theirs: f32, ours: f32| {
            (theirs - ours).abs() <= ours.abs() * 1e-5 || theirs.is_nan() && ours.is_nan() || theirs == ours
        };
        assert!(same(theirs, ours), "{theirs} {ours}: {distance} {depth} {part} {falls:?}");

        // A ragdoll tumbles.
        DAMAGE.set(None);
        TOLD.set(false);
        call!(game, 0x1_40d7_a080, fn(usize), cast.actor);
        let ours = harm(Falls::LIMP);
        let is_near = mine.wounds.near.is_some();
        assert_eq!(DAMAGE.get().is_some(), is_near && ours > 0.0, "{distance} {depth} {falls:?}");
        if let Some(theirs) = DAMAGE.get() {
            assert!(same(theirs, ours), "{theirs} {ours}");
            assert_eq!(TOLD.get(), mine.body.is_player);
            harmed += 1;
        }
    }
    assert!(harmed > 3_000, "{harmed}");
}

#[test]
#[ignore = "needs the game's executable"]
fn bodies_rest_at_the_same_speed() {
    let mut game = game();
    // Here the game looks by itself whether somebody lies still.
    let (cast, _patch) = prepare_with(&mut game, &[0x1_40da_4880]);
    let _more = Patch::new(&mut game, &numbers());
    let mut random = Random::new(4);
    let mut rests = [0; 2];
    for _ in 0..20_000 {
        let mut mine = Stage::random(&mut random);
        mine.body.has_model = true;
        set_stage(mine.clone());
        cast.set(&game, &mine);
        let is_in_water = chance(&mut random, 2);
        let speeds = [0, 1].map(|_| vector(&mut random, 0.4));
        SPEEDS.set(speeds.map(|speed| speed.extend(0.0).to_array()));
        // SAFETY: the actor has its flags there.
        unsafe { write(cast.actor + place::FLAGS, u32::from(is_in_water) << 18) };
        let theirs = call!(game, 0x1_40da_4880, fn(usize) -> bool, cast.actor);
        let motion = Motion { root: speeds[0].length(), head: speeds[1].length() };
        assert_eq!(theirs, motion.is_rest(is_in_water), "{motion:?} {is_in_water}");
        rests[usize::from(theirs)] += 1;
    }
    assert!(rests.iter().all(|count| *count > 1_000), "{rests:?}");
}

extern "win64" fn mass(_: usize, _info: usize) -> f32 {
    ASKED.get().0
}

#[test]
#[ignore = "needs the game's executable"]
fn blows_push_bodies_the_same() {
    let mut game = game();
    let (cast, _patch) = prepare(&mut game);
    let _more = Patch::new(&mut game, &numbers());
    let mut random = Random::new(31);
    // The values of an actor give the mass here.
    // SAFETY: the actor has a table of its own for its values.
    let (table, old) = unsafe {
        let table: usize = at(cast.actor + place::VALUES);
        (table, at::<usize>(table + 8))
    };
    // SAFETY: as above.
    unsafe { write(table + 8, mass as *const std::ffi::c_void) };
    for case in 0..20_000u32 {
        let mut mine = Stage::random(&mut random);
        mine.body.has_model = true;
        mine.body.life = LifeState::Dying;
        let mut close = mine.wounds.close.unwrap_or_default();
        close.push.is_allowed = !chance(&mut random, 5);
        mine.wounds.close = mine.wounds.close.map(|_| close);
        set_stage(mine.clone());
        cast.set(&game, &mine);
        let seed = if case % 3 == 0 { 0 } else { case / 40 + 1 };
        let (forces, push): (DeathForce, PushRules) = (game.settings(seed), game.settings(seed));
        let blow = Blow {
            damage: random.between(-20.0, 90.0),
            factor: random.between(0.0, 3.0),
            direction: if chance(&mut random, 20) { Vec3::ZERO } else { vector(&mut random, 2.0) },
            place: vector(&mut random, 900.0),
            is_ranged: chance(&mut random, 2),
            has_attacker: !chance(&mut random, 3),
        };
        let weight = random.between(0.0, 60.0);
        ASKED.set((weight, 0.0));
        type Push = unsafe extern "win64" fn(usize, usize, f32, f32, &[f32; 3], &[f32; 3], bool, usize);
        // SAFETY: the signature of the original.
        unsafe {
            game.function::<Push>(0x1_40e0_74f0)(
                cast.actor,
                if blow.has_attacker { cast.other } else { 0 },
                blow.damage,
                blow.factor,
                &blow.direction.to_array(),
                &blow.place.to_array(),
                blow.is_ranged,
                0,
            );
        }
        let notes = stage(|stage| stage.notes.clone());
        if !mine.wounds.push().is_allowed {
            assert!(notes.is_empty(), "{notes:?}");
            continue;
        }
        let pushes: Vec<_> = notes
            .iter()
            .filter_map(|note| match note {
                super::stage::Note::Did(f4_gameplay::wounds::Deed::PushAway { from, force }) => Some((*from, *force)),
                _ => None,
            })
            .collect();
        let (from, force) = blow.push(weight, &forces, &push);
        let [(theirs, strength)] = pushes[..] else { panic!("{notes:?}") };
        // Places go to meters and back.
        assert!(theirs.abs_diff_eq(from, 2e-3), "{theirs} {from}: {blow:?}");
        assert!((strength - force).abs() <= force.abs() * 1e-6 || !force.is_finite(), "{strength} {force}");
    }
    // SAFETY: as above.
    unsafe { write(table + 8, old) };
}

#[test]
#[ignore = "needs the game's executable"]
fn timers_run_out_the_same() {
    let mut game = game();
    let (cast, _patch) = prepare(&mut game);
    let mut random = Random::new(8);
    let mut ended = 0;
    for case in 0..20_000u32 {
        let current = rules(&game, if case % 3 == 0 { 0 } else { case });
        let push: PushRules = game.settings(if case % 3 == 0 { 0 } else { case });
        let mut mine = Stage::random(&mut random);
        mine.body.thinks = true;
        cast.set(&game, &mine);
        set_stage(mine.clone());
        let (process, actor) = (cast.process, cast.actor);
        const IN_KILL_MOVE: u32 = 1 << 14;
        // SAFETY: the actor has its flags there.
        unsafe { write(actor + place::OTHER_FLAGS, IN_KILL_MOVE) };
        let seconds = random.between(0.0, 1.5);
        call!(game, 0x1_40e7_a670, fn(usize, usize, f32), process, actor, seconds);
        let ends = mine.wounds.pass(seconds, &mut mine.posture);
        // SAFETY: as above.
        assert_eq!(unsafe { at::<u32>(actor + place::OTHER_FLAGS) } & IN_KILL_MOVE == 0, ends);
        ended += usize::from(ends);
        cast.compare(&mine, || format!("{mine:#?}"));

        let (number, flag, direction) = (random.between(-5.0, 5.0), chance(&mut random, 2), vector(&mut random, 3.0));
        let direction = if chance(&mut random, 9) { direction * 1e-7 } else { direction };
        let is_limp = mine.wounds.falls_limp();
        assert_eq!(call!(game, 0x1_40d7_87c0, fn(usize) -> bool, actor), is_limp);
        assert_eq!(call!(game, 0x1_40e7_95d0, fn(usize) -> bool, process), is_limp);
        assert_eq!(call!(game, 0x1_40e4_5f10, fn(usize) -> f32, process), mine.wounds.push().force);
        assert_eq!(call!(game, 0x1_40e4_5ff0, fn(usize) -> bool, process), mine.wounds.push().is_allowed);
        let theirs = call!(game, 0x1_40e4_5f90, fn(usize) -> *const [f32; 3], process);
        // SAFETY: the game gives a place.
        assert_eq!(unsafe { *theirs }, mine.wounds.push().direction.to_array());

        call!(game, 0x1_40e7_9d60, fn(usize), process);
        mine.wounds.begin_kill_move(&current.timers);
        if case % 2 == 0 {
            call!(game, 0x1_40d7_87f0, fn(usize, bool), actor, flag);
        } else {
            call!(game, 0x1_40e7_95f0, fn(usize, bool), process, flag);
        }
        call!(game, 0x1_40e7_3bd0, fn(usize, bool), process, !flag);
        // A condition is known by its address there, and by its number here.
        call!(game, 0x1_40e3_5e70, fn(usize, usize), process, case as usize);
        let crippled = call!(game, 0x1_40e3_5e90, fn(usize) -> usize, process);
        if mine.wounds.close.is_some() {
            assert_eq!(crippled, case as usize);
        }
        call!(game, 0x1_40e3_ba60, fn(usize, f32), process, number);
        call!(game, 0x1_40e4_8600, fn(usize, f32), process, number);
        call!(game, 0x1_40e4_7900, fn(usize, f32), process, number);
        call!(game, 0x1_40e4_5f40, fn(usize, f32), process, number);
        call!(game, 0x1_40e4_6010, fn(usize, bool), process, flag);
        call!(game, 0x1_40e4_5fb0, fn(usize, &[f32; 3]), process, &direction.to_array());
        if case % 2 == 0 {
            call!(game, 0x1_40e4_5f60, fn(usize), process);
        }
        if let Some(known) = &mut mine.wounds.close {
            known.stagger_direction = number;
            let strength = call!(game, 0x1_40e3_bac0, fn(usize) -> f32, process);
            assert_eq!(strength, known.stagger_strength);
            known.reaction_seconds = number;
            known.bump_direction = number;
            known.push.force = number;
            known.push.is_allowed = flag;
            known.push.aim(direction);
            if case % 2 == 0 {
                known.push.clear(&push);
            }
            let asked = [0x1_40e3_ba80, 0x1_40e4_8620, 0x1_40e4_7920]
                .map(|address| call!(game, address, fn(usize) -> f32, process));
            assert_eq!(asked, [number; 3]);
        }
        if let Some(known) = &mut mine.wounds.near {
            known.falls_limp = flag;
            known.is_fleeing = !flag;
        }
        compare_directions(&cast, &mine);
    }
    assert!(ended > 1_000, "{ended}");
}

/// Compares, but for the last bits of a direction, as the game has its own square root.
fn compare_directions(cast: &super::game_side::Cast, mine: &Stage) {
    let mut mine = mine.clone();
    if let Some(known) = &mut mine.wounds.close {
        // SAFETY: the process has this there.
        let theirs: [f32; 3] = unsafe { at(cast.close + close::PUSH) };
        let theirs = Vec3::from_array(theirs);
        assert!(theirs.abs_diff_eq(known.push.direction, 1e-6), "{theirs} {}", known.push.direction);
        known.push.direction = theirs;
    }
    cast.compare(&mine, || format!("{mine:#?}"));
}

crate::stand_ins! { hiding:
    0x1_40d9_e3b0 hide(_actor: usize, limb: u32, model: usize, instead: usize, is_burst: bool) {
        HIDDEN.with_borrow_mut(|hidden| hidden.push(Hidden {
            limb: limb as u8,
            models: (model, (instead != 0).then_some(instead)),
            is_burst,
        }));
    }
}

thread_local!(static HIDDEN: std::cell::RefCell<Vec<Hidden<usize>>> = const { std::cell::RefCell::new(Vec::new()) });

#[test]
#[ignore = "needs the game's executable"]
fn limbs_are_hidden_at_the_same_time() {
    /// Where an object of the game counts who knows it.
    const COUNT: usize = 8;
    let mut game = game();
    let (cast, _patch) = prepare(&mut game);
    let _more = Patch::new(&mut game, &hiding());
    let mut random = Random::new(55);
    let models: Vec<usize> = (0..24).map(|_| object(0x200, &[])).collect();
    let mut shown = 0;
    for case in 0..1_500u32 {
        let hide: HideRules = game.settings(if case % 3 == 0 { 0 } else { case });
        let mut mine = Stage::random(&mut random);
        mine.body.thinks = true;
        mine.wounds.near = Some(mine.wounds.near.unwrap_or_default());
        cast.set(&game, &mine);
        set_stage(mine.clone());
        let mut waiting = Waiting::default();
        // Each model belongs to one limb, as the game stops counting below 0.
        for step in 0..12 {
            if chance(&mut random, 2) {
                let limb = Hidden {
                    limb: random.below(16) as u8,
                    models: (models[step], chance(&mut random, 2).then(|| models[12 + step])),
                    is_burst: chance(&mut random, 2),
                };
                call!(
                    game,
                    0x1_40e7_8610,
                    fn(usize, u32, usize, usize, bool),
                    cast.process,
                    limb.limb.into(),
                    limb.models.0,
                    limb.models.1.unwrap_or(0),
                    limb.is_burst
                );
                waiting.add(limb);
            }
            // Somebody else gives up one of the models: only the list knows it.
            let gone = models[random.below(24) as usize];
            let is_gone = chance(&mut random, 4);
            // SAFETY: the object counts there.
            let count: u32 = unsafe { at(gone + COUNT) };
            if is_gone {
                // SAFETY: as above. One for each limb in the list would keep it alive in the game too, so this is the
                // smallest number with which the game takes it for gone.
                unsafe { write(gone + COUNT, 1u32) };
            }
            let seconds = random.between(0.0, 0.3);
            let in_vats = chance(&mut random, 2);
            // SAFETY: the state of V.A.T.S. that the function looks at.
            unsafe { write(cast.vats + 0x40, if in_vats { PLAYBACK } else { 0 }) };
            call!(game, 0x1_40e7_8710, fn(usize, usize, f32), cast.process, cast.actor, seconds);
            let ours = waiting.pass(seconds, in_vats, &hide, |limb| {
                is_gone && (limb.models.0 == gone || limb.models.1 == Some(gone))
            });
            let theirs = HIDDEN.take();
            shown += ours.len();
            assert_eq!(theirs, ours, "case {case}");
            // SAFETY: as above.
            unsafe { write(gone + COUNT, count.max(1_000_000)) };
        }
        call!(game, 0x1_40e8_5180, fn(usize), cast.near);
        // SAFETY: the list begins there.
        assert_eq!(unsafe { at::<usize>(cast.near + 0x230) }, 0);
        waiting.clear();
        assert!(waiting.pass(10.0, false, &hide, |_| false).is_empty());
    }
    assert!(shown > 2_000, "{shown}");
}

/// The state of V.A.T.S. in which it shows what was chosen.
const PLAYBACK: u32 = 1;
