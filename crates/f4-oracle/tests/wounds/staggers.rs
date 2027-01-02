//! Staggering, recoiling, blocking and crying out.

use std::collections::HashMap;

use f4_core::random::Random;
use f4_gameplay::wounds::{
    Cry, Deed, HitPart, Rules, Stumble,
    limbs::{Arm, Condition},
};
use f4_oracle::game::{Game, game};

use super::{
    falls::{call, kind, rules},
    game_side::{Cast, Patch, at, place, prepare, values, write},
    stage::{Note, Stage, chance, set_stage, stage},
};

/// The setting `bUseHitLocationAnim`, and what the game stumbles for.
const USES_PLACES: usize = 0x1_4379_2908;
const STUMBLE: usize = 0x1_459d_bf48;

/// A `HitData`, which the game reads with instructions that need this alignment.
#[repr(align(16))]
struct Hit([u32; 0x38]);

#[derive(Clone, Copy, Debug)]
enum Act {
    Stagger { strength: u8, why: Stumble, hit: Option<u8> },
    Recoil(bool),
    Block,
    Pain { cry: Cry, now: f32, is_paused: bool },
    LoseUse(Condition),
}

fn theirs(game: &Game, cast: &Cast, act: Act) {
    let Cast { actor, menus, .. } = *cast;
    match act {
        Act::Stagger { strength, why, hit } => {
            let action = match why {
                Stumble::Blow => 0x218usize,
                Stumble::Feet => STUMBLE,
            };
            // `HitData` has the limb there. The part with a number has it where the graph's number is.
            let mut data = Hit([0; 0x38]);
            data.0[0xd0 / 4] = u32::from(hit.unwrap_or(0));
            // SAFETY: the model stands for the part, and is large enough.
            unsafe { write(cast.model + 0x115, hit.unwrap_or(0)) };
            let data = if hit.is_some() { data.0.as_ptr().addr() } else { 0 };
            call!(game, 0x1_40da_6a40, fn(usize, i32, usize, usize), actor, strength.into(), action, data);
        }
        Act::Recoil(is_large) => call!(game, 0x1_40da_69c0, fn(usize, bool), actor, is_large),
        Act::Block => call!(game, 0x1_40da_68e0, fn(usize), actor),
        Act::Pain { cry, now, is_paused } => {
            // SAFETY: the places of the original's fields.
            unsafe {
                write(actor + place::CLOCK, now);
                write(menus + 0x1e0, u32::from(is_paused));
            }
            call!(game, 0x1_40db_4cf0, fn(usize, bool, bool), actor, cry.is_heard, cry.blurs);
        }
        Act::LoseUse(limb) => {
            let value = match limb {
                Condition::Leg => 0x128,
                Condition::Arm(Arm::Left) => 0x118,
                Condition::Arm(Arm::Right) => 0x1f8,
            };
            // SAFETY: the list of the test. A part has its value there.
            let value: usize = unsafe { at(values() + value) };
            let mut part = [0usize; 0x30];
            part[PART_VALUE / 8] = value;
            call!(game, 0x1_40d9_e520, fn(usize, usize), actor, part.as_ptr().addr());
        }
    }
}

/// Where a body part has its value.
const PART_VALUE: usize = 0x100;

fn ours(rules: &Rules, stage: &mut Stage, act: Act) {
    stage.hurt(rules, |hurt| match act {
        Act::Stagger { strength, why, hit } => hurt.stagger(strength, why, hit.map(HitPart)),
        Act::Recoil(is_large) => hurt.recoil(is_large),
        Act::Block => hurt.block(),
        Act::Pain { cry, now, is_paused } => hurt.feel_pain(cry, now, is_paused),
        Act::LoseUse(limb) => hurt.lose_use(limb),
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn people_stagger_and_cry_the_same() {
    let mut game = game();
    let (cast, _patch) = prepare(&mut game);
    // SAFETY: a setting of the game.
    unsafe { *game.global::<u8>(USES_PLACES) = 1 };
    let mut random = Random::new(77);
    let mut seen = HashMap::<String, usize>::new();
    let mut current = rules(&game, 0);
    for case in 0..60_000u32 {
        if case % 100 == 0 {
            current = rules(&game, if case % 300 == 0 { 0 } else { case });
        }
        let mut mine = Stage::random(&mut random);
        mine.body.is_paralyzed &= chance(&mut random, 4);
        let flag = chance(&mut random, 2);
        let act = match random.below(8) {
            0..3 => Act::Stagger {
                strength: random.below(5) as u8,
                why: if flag { Stumble::Blow } else { Stumble::Feet },
                hit: (!chance(&mut random, 3)).then(|| random.below(26) as u8),
            },
            3 => Act::Recoil(flag),
            4 => Act::Block,
            5 => Act::LoseUse(match random.below(3) {
                0 => Condition::Leg,
                1 => Condition::Arm(Arm::Left),
                _ => Condition::Arm(Arm::Right),
            }),
            _ => Act::Pain {
                cry: Cry { is_heard: flag, blurs: chance(&mut random, 2) },
                now: random.between(0.0, 6.0),
                is_paused: chance(&mut random, 4),
            },
        };
        cast.set(&game, &mine);
        let before = mine.clone();
        set_stage(before.clone());
        theirs(&game, &cast, act);
        ours(&current, &mut mine, act);
        let about = || format!("case {case}: {act:?}\n{before:#?}\n{current:?}");
        let notes = stage(|stage| stage.notes.clone());
        assert_eq!(notes, mine.notes, "{}", about());
        cast.compare(&mine, about);
        for note in &mine.notes {
            *seen.entry(kind(note)).or_default() += 1;
        }
    }
    let mut seen: Vec<_> = seen.into_iter().collect();
    seen.sort_by_key(|(_, count)| *count);
    println!("{} kinds: {seen:?}", seen.len());
    assert!(seen.len() >= 14 && seen[0].1 > 50, "{seen:?}");
}

extern "win64" fn nearest(_: usize, sphere: &[f32; 4], _: bool) -> usize {
    SPHERE.set(*sphere);
    super::game_side::cast().bones[NEAREST.get()]
}

extern "win64" fn part_of(_: usize, kind: u32) -> usize {
    // A body without most parts.
    if kind % 3 == 0 && kind < 26 { super::game_side::cast().bones[kind as usize] } else { 0 }
}

extern "win64" fn limb_of(_: usize, node: usize) -> u32 {
    super::game_side::cast().bones.iter().position(|bone| *bone == node).map_or(u32::MAX, |kind| kind as u32)
}

thread_local! {
    static SPHERE: std::cell::Cell<[f32; 4]> = const { std::cell::Cell::new([0.0; 4]) };
    static NEAREST: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_part_reacts_to_hits() {
    let mut game = game();
    let (cast, _patch) = prepare(&mut game);
    let _more = Patch::new(
        &mut game,
        &[(0x1_4063_be50, nearest as _), (0x1_4055_f600, part_of as _), (0x1_40d9_cab0, limb_of as _)],
    );
    let parts = f4_forms::body::BodyParts {
        parts: (0..26u8)
            .filter(|kind| kind % 3 == 0)
            .map(|kind| f4_forms::body::BodyPart {
                numbers: f4_forms::body::BodyPartNumbers { kind, ..Default::default() },
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    // SAFETY: a setting of the game, and the kinds of the parts.
    unsafe {
        *game.global::<u8>(USES_PLACES) = 1;
        for (kind, bone) in cast.bones.iter().enumerate() {
            write(bone + 0x115, kind as u8);
        }
    }
    let mut random = Random::new(3);
    let (mut named, mut found) = (0, 0);
    for _ in 0..3_000 {
        let mut mine = Stage::random(&mut random);
        let limb = random.below(27).checked_sub(1);
        NEAREST.set(random.below(26) as usize);
        cast.set(&game, &mine);
        set_stage(mine.clone());
        let mut data = Hit([0; 0x38]);
        data.0[0] = 700f32.to_bits();
        data.0[0xd0 / 4] = limb.unwrap_or(u32::MAX);
        call!(game, 0x1_40da_6c90, fn(usize, usize), cast.actor, data.0.as_ptr().addr());
        let hit = HitPart::of(&parts, limb.map(|limb| limb as u8), || Some(NEAREST.get() as u8));
        mine.hurt(&Rules::default(), |hurt| hurt.show_hit_part(hit));
        let theirs = stage(|stage| stage.notes.clone());
        assert_eq!(theirs, mine.notes, "{limb:?}, {}", NEAREST.get());
        if let Some(Note::Did(Deed::SetHitPart(kind))) = mine.notes.first() {
            if Some(u32::from(*kind)) == limb { named += 1 } else { found += 1 }
        }
    }
    let [x, .., radius] = SPHERE.get();
    assert!((radius / x - HitPart::REACH / 700.0).abs() < 1e-6, "{radius} of {x}");
    assert!(named > 300 && found > 300, "{named} {found}");
}
