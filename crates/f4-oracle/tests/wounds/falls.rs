//! Being thrown, paralyzed, lying and getting up.

use std::collections::HashMap;

use f4_core::random::Random;
use f4_gameplay::wounds::{Acting, Cry, Deed, Lying, Meanwhile, Rules, fall};
use f4_oracle::game::{Game, game};
use glam::{Vec3, Vec3Swizzles};

use super::{
    game_side::{Cast, IS_STANDING, OPEN_MENU, place, prepare, write},
    stage::{Note, Stage, chance, set_stage, stage, vector},
};

macro_rules! call {
    ($game:expr, $address:expr, fn($($type:ty),*) $(-> $result:ty)?, $($argument:expr),*) => {
        // SAFETY: the function has this signature.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}
pub(super) use call;

pub fn rules(game: &Game, seed: u32) -> Rules {
    Rules {
        timers: game.settings(seed),
        falls: game.settings(seed),
        pain: game.settings(seed),
        bumps: game.settings(seed),
    }
}

/// What kind of thing a note is, to count them.
pub fn kind(note: &Note) -> String {
    let text = format!("{note:?}");
    text.split(|letter: char| !letter.is_alphabetic())
        .filter(|word| {
            word.len() > 1 && !["Did", "Played", "Some", "None", "ActorKey", "Vec", "inf", "NaN"].contains(word)
        })
        .filter(|word| word.starts_with(char::is_uppercase))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Something that happens to somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    AskToThrow(Vec3, f32),
    Throw(Vec3, f32),
    Paralyze,
    Update,
    Stand(bool),
    Limp { frees: bool, unlocks: bool },
    Late(bool),
    StopAiming,
    CanFall(bool),
    IsLimp,
    IsOut,
    LiesCrippled,
    MovesWithBones { dies: bool },
    AskForPain(Cry),
    AskForChange,
}

fn theirs(game: &Game, cast: &Cast, act: Act) -> Option<bool> {
    let Cast { actor, process, near, .. } = *cast;
    let thinks = stage(|stage| stage.body.thinks);
    match act {
        Act::AskToThrow(from, force) if thinks => {
            call!(game, 0x1_40e7_3f40, fn(usize, usize, &[f32; 3], f32), process, actor, &from.to_array(), force);
        }
        Act::Throw(from, force) if thinks => {
            call!(game, 0x1_40e8_3a60, fn(usize, usize, &[f32; 3], f32), process, actor, &from.to_array(), force);
        }
        Act::Paralyze if thinks => call!(game, 0x1_40e7_3c10, fn(usize, usize), process, actor),
        Act::Update if thinks => call!(game, 0x1_40e7_3f80, fn(usize, usize), process, actor),
        Act::Stand(legs_count) if thinks => {
            IS_STANDING.set(true);
            call!(game, 0x1_40e7_43e0, fn(usize, usize, bool), process, actor, legs_count);
            IS_STANDING.set(false);
        }
        Act::AskToThrow(..) | Act::Throw(..) | Act::Paralyze | Act::Update | Act::Stand(_) => {}
        Act::Limp { frees, unlocks } => {
            #[repr(C)]
            struct Limp(usize, bool, bool, bool);
            call!(game, 0x1_40d7_0010, fn(usize, &Limp), actor, &Limp(cast.other, frees, unlocks, false));
        }
        Act::Late(died_unseen) => {
            let flags = (actor + place::FLAGS) as *mut u32;
            // SAFETY: the actor has its flags there.
            unsafe { *flags = *flags & !(1 << 11) | u32::from(died_unseen) << 11 };
            let is_player = stage(|stage| stage.body.is_player);
            call!(game, if is_player { 0x1_40ee_d3c0 } else { 0x1_40d7_d580 }, fn(usize), actor);
            // SAFETY: as above.
            return Some(unsafe { *flags } >> 11 & 1 != 0);
        }
        // The game gives this part without looking whether it is there.
        Act::StopAiming if stage(|stage| stage.wounds.near.is_some()) => {
            call!(game, 0x1_40e8_5150, fn(usize, usize), near, actor);
        }
        Act::StopAiming => {}
        Act::CanFall(dead_count) => {
            return Some(call!(game, 0x1_40d8_9dd0, fn(usize, bool) -> bool, actor, dead_count));
        }
        Act::IsLimp => return Some(call!(game, 0x1_40d8_a160, fn(usize) -> bool, actor)),
        Act::IsOut => return Some(call!(game, 0x1_40d8_9d90, fn(usize) -> bool, actor)),
        Act::LiesCrippled => return Some(call!(game, 0x1_40d8_9db0, fn(usize) -> bool, actor)),
        Act::MovesWithBones { dies } => {
            // SAFETY: as above.
            unsafe { write(actor + place::OTHER_FLAGS, u32::from(dies) << 8) };
            return Some(call!(game, 0x1_40db_0710, fn(usize) -> bool, actor));
        }
        Act::AskForPain(cry) => call!(game, 0x1_40da_2350, fn(usize, bool, bool), actor, cry.is_heard, cry.blurs),
        Act::AskForChange => call!(game, 0x1_40d9_8da0, fn(usize), actor),
    }
    None
}

fn ours(rules: &Rules, stage: &mut Stage, act: Act) -> Option<bool> {
    let Stage { scene, walks_at, keeps_out_of_walls, is_ragdoll, has_still_face, keys, .. } = *stage;
    stage.hurt(rules, |hurt| {
        match act {
            Act::AskToThrow(from, force) => hurt.ask_to_throw(from, force),
            Act::Throw(from, force) => hurt.throw(from, force, walks_at, keeps_out_of_walls),
            Act::Paralyze => hurt.paralyze(),
            Act::Update => hurt.update_fall(&scene),
            Act::Stand(legs_count) => hurt.stand_up(legs_count, is_ragdoll, has_still_face),
            Act::Limp { frees, unlocks } => hurt.fall_limp(Some(keys[1]), frees, unlocks),
            Act::Late(mut died_unseen) => {
                hurt.fall_late(keys[0], &mut died_unseen, keeps_out_of_walls);
                return Some(died_unseen);
            }
            Act::StopAiming if hurt.wounds.near.is_some() => hurt.stop_aiming(),
            Act::StopAiming => {}
            Act::CanFall(dead_count) => return Some(hurt.can_fall(dead_count)),
            Act::IsLimp => return Some(hurt.is_limp()),
            Act::IsOut => return Some(hurt.is_knocked_out()),
            Act::LiesCrippled => return Some(hurt.lies_crippled()),
            Act::MovesWithBones { dies } => return Some(hurt.moves_with_bones(dies, is_ragdoll)),
            Act::AskForPain(cry) => hurt.ask_for_pain(cry),
            Act::AskForChange => hurt.ask_for_change(),
        }
        None
    })
}

fn random_act(random: &mut Random) -> Act {
    let (flag, other) = (chance(random, 2), chance(random, 2));
    let force = if chance(random, 8) { 0.0 } else { random.between(0.0, 180.0) };
    match random.below(23) {
        0 => Act::AskToThrow(vector(random, 900.0), force),
        1..5 => Act::Throw(vector(random, 900.0), force),
        5..7 => Act::Paralyze,
        7..11 => Act::Update,
        11..13 => Act::Stand(flag),
        13 => Act::Limp { frees: flag, unlocks: other },
        14 => Act::Late(!chance(random, 4)),
        15 => Act::StopAiming,
        16 => Act::CanFall(flag),
        17 => Act::IsLimp,
        18 => Act::IsOut,
        19 => Act::MovesWithBones { dies: flag },
        20 => Act::AskForPain(Cry { is_heard: flag, blurs: other }),
        21 => Act::LiesCrippled,
        _ => Act::AskForChange,
    }
}

/// How the game has somebody lie: the head, and the bone below the root.
fn lay_down(cast: &Cast, stage: &mut Stage, random: &mut Random) {
    const PLACE: usize = 0xa0;
    if chance(random, 4) {
        return;
    }
    let (head, root) = (vector(random, 300.0), vector(random, 300.0));
    let root = if chance(random, 10) { Vec3::new(head.x, head.y, root.z) } else { root };
    let counts = !chance(random, 4);
    // SAFETY: the bones are made by the test, and the root has one below it.
    unsafe {
        let below: usize = super::game_side::at(super::game_side::at::<usize>(cast.bones[18] + 0x128));
        write(cast.bones[1] + PLACE, head.to_array());
        write(below + PLACE, root.to_array());
        // Whether the capsule still carries them. Then it does not matter on which side they lie.
        write(cast.walker + 0x300, u32::from(!counts));
    }
    let lies_on_back = chance(random, 2);
    stage.scene.lying = Some(Lying { to_head: head - root, is_on_back: lies_on_back && counts });
}

/// Places that the game turned into meters and back, and directions from its own square root: in the last bits.
fn same(theirs: &Note, ours: &Note) -> bool {
    // With some settings, a push is without end.
    let close = |one: f32, other: f32| one == other || (one - other).abs() < 1e-3 || one.is_nan() && other.is_nan();
    let near = |one: Vec3, other: Vec3| (0..3).all(|axis| close(one[axis], other[axis]));
    match (theirs, ours) {
        (Note::Did(Deed::PushAway { from, force }), Note::Did(Deed::PushAway { from: place, force: other })) => {
            near(*from, *place) && force == other
        }
        (
            Note::Did(Deed::PushWalker { velocity, seconds }),
            Note::Did(Deed::PushWalker { velocity: way, seconds: other }),
        ) => near(*velocity, *way) && close(*seconds, *other),
        _ => theirs == ours,
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_fall_and_get_up_the_same() {
    let mut game = game();
    let (cast, _patch) = prepare(&mut game);
    let mut random = Random::new(41);
    let mut seen = HashMap::<String, usize>::new();
    let mut current = rules(&game, 0);
    for case in 0..60_000u32 {
        if case % 100 == 0 {
            current = rules(&game, if case % 300 == 0 { 0 } else { case });
        }
        let mut mine = Stage::random(&mut random);
        if mine.body.thinks && !mine.body.has_walker {
            // Somebody who lies has a capsule, which the game does not check.
            mine.scene.lying = None;
        } else {
            lay_down(&cast, &mut mine, &mut random);
        }
        cast.set(&game, &mine);
        for step in 0..3 {
            let act = random_act(&mut random);
            mine.notes.clear();
            let before = mine.clone();
            set_stage(before.clone());
            let theirs = theirs(&game, &cast, act);
            let answer = ours(&current, &mut mine, act);
            let about = || format!("case {case}, step {step}: {act:?}\n{before:#?}\n{current:?}");
            let notes = stage(|stage| stage.notes.clone());
            let is_same = notes.len() == mine.notes.len() && notes.iter().zip(&mine.notes).all(|(a, b)| same(a, b));
            assert!(is_same, "the game: {notes:?}\nours: {:?}\n{}", mine.notes, about());
            assert_eq!(theirs, answer, "{}", about());
            cast.compare(&mine, about);
            for note in &mine.notes {
                *seen.entry(kind(note)).or_default() += 1;
            }
            if let Some(answer) = answer {
                *seen.entry(format!("{answer} {}", kind(&Note::Did(Deed::Halt)))).or_default() += 1;
            }
        }
    }
    let mut seen: Vec<_> = seen.into_iter().collect();
    seen.sort_by_key(|(_, count)| *count);
    println!("{} kinds: {seen:?}", seen.len());
    assert!(seen.len() >= 35 && seen[0].1 > 20, "{seen:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn people_are_held_still_the_same() {
    const ACTS: u32 = 1 << 1;
    const VOICE_WAITS: u32 = 1 << 20;
    /// What is loaded and saved, with the bits that say so.
    const SAVES: usize = 0x1_45a7_3360;
    const SAVE_STATE: usize = 0x360;
    let mut game = game();
    let (cast, _patch) = prepare(&mut game);
    let saves = super::game_side::zeros(0x400);
    // SAFETY: the game has a pointer there.
    unsafe { *game.global::<usize>(SAVES) = saves };
    let mut random = Random::new(6);
    for case in 0..10_000 {
        let mut mine = Stage::random(&mut random);
        cast.set(&game, &mine);
        set_stage(mine.clone());
        let mut acting = Acting { acts: chance(&mut random, 2), voice_waits: chance(&mut random, 2) };
        let menu = random.below(4) as usize;
        let meanwhile = Meanwhile { is_menu_open: menu == 1 || menu == 2, is_loading: chance(&mut random, 2) };
        let (acts, holds_voice) = (chance(&mut random, 2), chance(&mut random, 2));
        OPEN_MENU.set(menu);
        let bits = |acting: Acting| (u32::from(acting.acts) * ACTS) | (u32::from(acting.voice_waits) * VOICE_WAITS);
        // SAFETY: the actor has its flags there, and the saves their state.
        unsafe {
            write(cast.actor + place::FLAGS, bits(acting));
            write(saves + SAVE_STATE, u32::from(meanwhile.is_loading) << 1);
        }
        call!(game, 0x1_40d8_c870, fn(usize, bool, bool), cast.actor, acts, holds_voice);
        mine.hurt(&Rules::default(), |hurt| hurt.set_acting(&mut acting, acts, holds_voice, meanwhile));
        assert_eq!(stage(|stage| stage.notes.clone()), mine.notes, "case {case}: {meanwhile:?} {mine:#?}");
        // SAFETY: as above.
        assert_eq!(unsafe { super::game_side::at::<u32>(cast.actor + place::FLAGS) }, bits(acting));
    }
    OPEN_MENU.set(0);
}

#[test]
#[ignore = "needs the game's executable"]
fn movement_turns_the_same() {
    let mut game = game();
    let (cast, _patch) = prepare(&mut game);
    let mut random = Random::new(5);
    for _ in 0..5_000 {
        let mut mine = Stage::random(&mut random);
        mine.body.is_paralyzed = true;
        mine.body.thinks = true;
        set_stage(mine.clone());
        cast.set(&game, &mine);
        let (way, heading) = (vector(&mut random, 50.0), random.between(-7.0, 7.0));
        let mut theirs = way.to_array();
        // SAFETY: the actor has its heading there, and the function has this signature.
        unsafe { write(cast.actor + place::HEADING, heading) };
        assert!(call!(game, 0x1_40db_07b0, fn(usize, &mut [f32; 3]) -> bool, cast.actor, &mut theirs));
        let ours = fall::turn_movement(way, heading);
        // The game has its own sine.
        assert!(ours.abs_diff_eq(Vec3::from_array(theirs), 1e-3), "{way} by {heading}: {theirs:?}, {ours}");
        assert!((ours.xy().length() - way.xy().length()).abs() < 1e-3);
    }
}
