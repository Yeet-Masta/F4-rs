//! Falling, dying, and coming back.

use std::collections::HashMap;

use f4_ai::life::{ActorLife, Deed, Harm, Kill, Life, LifeState, Mortality, Patience, Rules};
use f4_core::{formulas::experience::Rewards, random::Random};
use f4_oracle::game::{Game, game};
use f4_world::ActorKey;

use super::{
    original::{Cast, FRAME, IS_INVULNERABLE, handle, place, prepare, write},
    stage::{Note, PEOPLE, Stage, chance, random_life, set_stage, stage},
};

/// Something that happens to somebody.
#[derive(Clone, Copy, Debug)]
enum Act {
    SetState(LifeState),
    Kill(Kill),
    AskToKill { attacker: Option<ActorKey>, damage: f32, is_told: bool, is_limp: bool },
    FallDown,
    GetUp,
    PassOut(bool),
    Restrain(bool),
    Reanimate(bool),
    FinishDeath,
    EndDying { is_moving: bool, since: f32, now: f32, scale: f32 },
    HoldDeath(bool),
    ReleaseDeath(bool),
    ForgetBlows,
    WaitForDeath(f32),
    Recover { before: f32, change: f32 },
    Harm(Harm),
    Return(bool),
    Reset,
    ClearBody,
}

/// What one test asks of the game.
struct Theirs<'g> {
    game: &'g Game,
    cast: &'g Cast,
}

macro_rules! call {
    ($theirs:expr, $address:literal, fn($($type:ty),*) $(-> $result:ty)?, $($argument:expr),*) => {
        // SAFETY: the function has this signature.
        unsafe { $theirs.game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}

impl Theirs<'_> {
    fn address(&self, key: Option<ActorKey>) -> usize {
        // Handles count people from 1.
        match handle(key) {
            0 => 0,
            number => self.cast.addresses()[number as usize - 1],
        }
    }

    /// Lets the game do something. Returns its answer, if it has one.
    fn run(&self, act: Act) -> Option<bool> {
        let (actor, process) = (self.cast.actor(), self.cast.process());
        let (is_player, has_process) = stage(|stage| (stage.subject.is_player(), stage.subject.thinks()));
        match act {
            Act::SetState(state) if is_player => {
                call!(self, 0x1_40e9_c0c0, fn(usize, u32), actor, state.number().into());
            }
            Act::SetState(state) => call!(self, 0x1_40d9_8580, fn(usize, u32), actor, state.number().into()),
            Act::Kill(Kill { attacker, damage, is_told, is_limp }) => {
                let attacker = self.address(attacker);
                if is_player {
                    call!(
                        self,
                        0x1_40eb_aee0,
                        fn(usize, usize, f32, bool, bool),
                        actor,
                        attacker,
                        damage,
                        is_told,
                        is_limp
                    );
                } else {
                    call!(
                        self,
                        0x1_40db_27b0,
                        fn(usize, usize, f32, bool, bool),
                        actor,
                        attacker,
                        damage,
                        is_told,
                        is_limp
                    );
                }
            }
            Act::AskToKill { attacker, damage, is_told, is_limp } => {
                let attacker = self.address(attacker);
                call!(
                    self,
                    0x1_40d7_8330,
                    fn(usize, usize, f32, bool, bool),
                    actor,
                    attacker,
                    damage,
                    is_told,
                    is_limp
                );
            }
            Act::FallDown => call!(self, 0x1_40d9_8c60, fn(usize, bool), actor, true),
            Act::GetUp => call!(self, 0x1_40d9_8c60, fn(usize, bool), actor, false),
            Act::PassOut(is_so) => call!(self, 0x1_40d8_9f50, fn(usize, bool), actor, is_so),
            Act::Restrain(is_so) => call!(self, 0x1_40d8_a0d0, fn(usize, bool), actor, is_so),
            Act::Reanimate(is_so) => call!(self, 0x1_40d8_a130, fn(usize, bool), actor, is_so),
            Act::FinishDeath => call!(self, 0x1_40da_8870, fn(usize), actor),
            Act::EndDying { is_moving, since, now, scale } => {
                DYING.set((is_moving, now, scale));
                // SAFETY: the process has the hour there.
                unsafe { write(process + 0x48, since) };
                if has_process {
                    call!(self, 0x1_40e3_c000, fn(usize, usize), process, actor);
                }
            }
            Act::HoldDeath(by_script) if has_process => call!(self, 0x1_40e7_9b40, fn(usize, bool), process, by_script),
            Act::ReleaseDeath(by_script) if has_process => {
                call!(self, 0x1_40e7_9ca0, fn(usize, bool, usize), process, by_script, actor);
            }
            Act::ForgetBlows if has_process => call!(self, 0x1_40e7_9d20, fn(usize), process),
            Act::WaitForDeath(seconds) if has_process => {
                call!(self, 0x1_40e7_a670, fn(usize, usize, f32), process, actor, seconds);
            }
            Act::WaitForDeath(_) | Act::HoldDeath(_) | Act::ReleaseDeath(_) | Act::ForgetBlows => {}
            Act::Recover { before, change } => call!(self, 0x1_40e0_7860, fn(usize, f32, f32), actor, before, change),
            Act::Harm(harm) => {
                IS_INVULNERABLE.set(harm.is_invulnerable);
                FACTOR.set(harm.player_factor);
                // SAFETY: the actor has its flags there.
                unsafe {
                    let flags = (actor + place::OTHER_FLAGS) as *mut u32;
                    *flags = *flags & !(1 << 14) | u32::from(harm.is_in_kill_move) << 14;
                }
                let attacker = self.address(harm.attacker);
                return Some(call!(self, 0x1_40d7_9eb0, fn(usize, f32, usize) -> bool, actor, harm.damage, attacker));
            }
            // The player is never reset.
            Act::Reset if is_player => {}
            Act::Reset => {
                let is_forced = stage(|stage| stage.reset.is_forced);
                call!(self, 0x1_40d7_4ed0, fn(usize, bool), actor, is_forced);
            }
            Act::ClearBody => call!(self, 0x1_40d7_5180, fn(usize), actor),
            Act::Return(resets) => {
                if is_player {
                    // The game would free the one from here.
                    // SAFETY: the actor has its process there.
                    unsafe { write(actor + place::PROCESS, 0usize) };
                    call!(self, 0x1_40ea_1ed0, fn(usize, bool, bool), actor, resets, false);
                } else {
                    call!(self, 0x1_40d7_8d50, fn(usize, bool, bool), actor, resets, false);
                }
            }
        }
        None
    }
}

thread_local! {
    static DYING: std::cell::Cell<(bool, f32, f32)> = const { std::cell::Cell::new((false, 0.0, 0.0)) };
    static FACTOR: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

extern "win64" fn is_moving(_: usize, _: bool, _: bool) -> bool {
    DYING.get().0
}

extern "win64" fn hour_of_day(_: usize) -> f32 {
    DYING.get().1
}

extern "win64" fn time_scale(_: usize) -> f32 {
    DYING.get().2
}

extern "win64" fn difficulty_factor(_: u32, _: usize, _: bool) -> f32 {
    FACTOR.get()
}

fn ours(rules: &Rules, life: &mut Life, stage: &mut Stage, act: Act) -> Option<bool> {
    let (who, scene, back, reset) = (stage.subject, stage.scene, stage.back, stage.reset);
    let flies = stage.fly_state() != 0;
    let mut actor = ActorLife { rules, who: &who, life, others: stage };
    match act {
        Act::SetState(state) => actor.set_state(state),
        Act::Kill(kill) => actor.kill(&kill, &scene),
        Act::AskToKill { attacker, damage, is_told, is_limp } => actor.ask_to_kill(attacker, damage, is_told, is_limp),
        Act::FallDown => actor.fall_down(),
        Act::GetUp => actor.get_up(),
        Act::PassOut(is_so) => actor.set_unconscious(is_so),
        Act::Restrain(is_so) => actor.set_restrained(is_so),
        Act::Reanimate(is_so) => actor.set_reanimated(is_so),
        Act::FinishDeath => actor.finish_death(),
        Act::EndDying { is_moving, since, now, scale } => {
            actor.end_dying(is_moving, f4_ai::life::hours_between(since, now), scale);
        }
        Act::HoldDeath(by_script) => actor.hold_death(by_script),
        Act::ReleaseDeath(by_script) => actor.release_death(by_script),
        Act::ForgetBlows => {
            if let Some(near) = &mut actor.life.near {
                near.deferral.forget();
            }
        }
        Act::WaitForDeath(seconds) => actor.wait_for_death(seconds, flies),
        Act::Recover { before, change } => actor.recover(before, change),
        Act::Harm(harm) => return Some(actor.harm(&harm)),
        Act::Return(resets) => actor.resurrect(resets, &back),
        Act::Reset if who.is_player() => {}
        Act::Reset => actor.reset(&reset),
        Act::ClearBody => actor.clear_body(reset.was_seen, &reset.body),
    }
    None
}

fn random_act(random: &mut Random, stage: &Stage) -> Act {
    let attacker = (!chance(random, 6)).then(|| stage.keys[random.below(PEOPLE as u32) as usize]);
    let flag = chance(random, 2);
    match random.below(29) {
        0..3 => Act::SetState(LifeState::ALL[random.below(9) as usize]),
        3..10 => {
            Act::Kill(Kill { attacker, damage: random.between(0.0, 90.0), is_told: flag, is_limp: chance(random, 3) })
        }
        10 => Act::AskToKill { attacker, damage: random.between(0.0, 90.0), is_told: flag, is_limp: chance(random, 2) },
        11 => Act::FallDown,
        12 => Act::GetUp,
        13 => Act::PassOut(flag),
        14 => Act::Restrain(flag),
        15 => Act::Reanimate(flag),
        16 => Act::FinishDeath,
        17 => Act::EndDying {
            is_moving: flag,
            since: random.between(0.0, 24.0),
            now: random.between(0.0, 24.0),
            scale: if chance(random, 2) { 20.0 } else { random.between(1.0, 20_000.0) },
        },
        18 => Act::HoldDeath(flag),
        19 => Act::ReleaseDeath(flag),
        20 => match flag {
            true => Act::ForgetBlows,
            false => Act::Recover { before: random.between(-40.0, 40.0), change: random.between(-20.0, 40.0) },
        },
        21 => Act::Harm(Harm {
            damage: random.between(-5.0, 60.0),
            attacker,
            player_factor: random.between(0.0, 3.0),
            is_invulnerable: chance(random, 8),
            is_in_kill_move: chance(random, 8),
        }),
        22 | 23 => Act::Return(flag),
        24 => Act::ClearBody,
        25 | 26 => Act::WaitForDeath(random.between(0.0, 4.0)),
        _ => Act::Reset,
    }
}

/// Whether the game does this without calling anybody, so that it leaves only a [mark](Cast::has_marks).
fn is_silent(deed: Deed) -> bool {
    matches!(
        deed,
        Deed::RestoreLook
            | Deed::UseFurnitureAtOnce
            | Deed::EndKillMove
            | Deed::StandNormally
            | Deed::ForgetPosture
            | Deed::MarkDown(_)
            | Deed::MarkPlayerDead
    )
}

/// What kind of thing a note is about, to count them: all names in it that are no keys.
fn kind(note: &impl std::fmt::Debug) -> String {
    let text = format!("{note:?}");
    let names =
        text.split(|letter: char| !letter.is_alphanumeric()).filter(|name| name.starts_with(char::is_uppercase));
    let names: Vec<_> = names.filter(|name| !["Some", "None", "ActorKey", "Did", "Played"].contains(name)).collect();
    names.join(" ")
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_follows_from_lives_and_deaths() {
    let mut game = game();
    let cast = prepare(&mut game);
    for (address, function) in [
        (0x1_41d7_1190, is_moving as *const std::ffi::c_void),
        (0x1_40d1_dae0, hour_of_day as _),
        (0x1_40d1_dc90, time_scale as _),
        (0x1_4066_4c50, difficulty_factor as _),
    ] {
        // SAFETY: the stand-ins have the signatures of the originals.
        unsafe { game.replace(address, function) };
    }
    let theirs = Theirs { game: &game, cast: &cast };
    let cases = std::env::var("F4_LIVES").map_or(60_000, |cases| cases.parse().expect("a number"));
    let mut seen = HashMap::<String, usize>::new();
    let mut rules = Rules::default();
    for case in 0..cases {
        let mut random = Random::new(case + 1);
        if case % 50 == 0 {
            // Others than the defaults in most cases.
            let seed = if case % 150 == 0 { 0 } else { case };
            rules = Rules {
                mortality: game.settings::<Mortality>(seed),
                patience: game.settings::<Patience>(seed),
                rewards: game.settings::<Rewards>(seed),
            };
        }
        let mut stage = Stage::random(&mut random);
        if stage.scene.force == 1.0 {
            stage.scene.force = rules.mortality.no_force;
        }
        let mut life = random_life(&mut random, &stage);
        set_stage(stage.clone());
        cast.set(&game, &stage, &life);
        // SAFETY: a number of the game.
        unsafe { *game.global::<f32>(FRAME) = 0.0 };
        for step in 0..1 + random.below(5) {
            let act = random_act(&mut random, &stage);
            stage.notes.clear();
            super::stage::stage(|stage| stage.notes.clear());
            let before = life.clone();

            let run = || theirs.run(act);
            let theirs = match act {
                Act::Return(_) | Act::Reset => Cast::returning(run),
                _ => run(),
            };
            let answer = ours(&rules, &mut life, &mut stage, act);

            let (silent, loud): (Vec<Note>, Vec<Note>) = stage.notes.iter().copied().partition(|note| match note {
                Note::Did(deed) => is_silent(*deed),
                Note::Played(_) => false,
            });
            let notes = super::stage::stage(|stage| stage.notes.clone());
            let about = || format!("case {case}, step {step}: {act:?}\n{before:?}\n{stage:#?}");
            pretty(&notes, &loud, about);
            assert_eq!(theirs, answer, "{}", about());
            assert_eq!(cast.life(&life), life, "{}", about());
            let silent: Vec<Deed> = silent
                .into_iter()
                .filter_map(|note| if let Note::Did(deed) = note { Some(deed) } else { None })
                .collect();
            assert!(cast.has_marks(&silent), "{silent:?} {}", about());
            for note in &stage.notes {
                *seen.entry(kind(note)).or_default() += 1;
            }
            *seen.entry(format!("- {}", kind(&act))).or_default() += 1;
            if stage.notes.contains(&Note::Did(Deed::ForgetReactions)) {
                // Nobody is angry any more after that.
                stage.scene.is_angry_with_player = false;
                super::stage::stage(|stage| stage.scene.is_angry_with_player = false);
            }
            if matches!(act, Act::Return(_) | Act::Reset) {
                // Now they stand, and nothing of the scene holds any more.
                break;
            }
        }
    }
    // All deeds, news and animations, and all that can happen.
    assert!(seen.len() >= 188, "{}: {seen:?}", seen.len());
    let mut seen: Vec<_> = seen.into_iter().collect();
    seen.sort_by_key(|(_, count)| *count);
    println!("{} kinds: {seen:?}", seen.len());
}

/// Compares what both did, and shows the first difference.
fn pretty(theirs: &[Note], ours: &[Note], about: impl Fn() -> String) {
    let same = theirs.iter().zip(ours).take_while(|(theirs, ours)| theirs == ours).count();
    assert!(
        same == theirs.len() && same == ours.len(),
        "after {:?}\nthe game: {:?}\nours: {:?}\n{}",
        &ours[same.saturating_sub(4)..same],
        &theirs[same..theirs.len().min(same + 6)],
        &ours[same..ours.len().min(same + 6)],
        about()
    );
}
