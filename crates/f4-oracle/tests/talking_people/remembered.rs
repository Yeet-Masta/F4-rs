//! What is remembered of lines: whether the player persuaded somebody with them, whether they were said and heard, and
//! what a save has of that.

use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    ffi::c_void,
};

use f4_core::random::Random;
use f4_forms::{FormId, Forms, Link, answer::Answer, dialogue::Topic, quest::Quest, scene::ActionKind};
use f4_gameplay::{
    dialogue::{Date, Memory},
    scenes::{Persuading, SmallTalk},
};
use f4_oracle::{game::Game, records::GameForm};
use f4_save::{FormNumbers, Part, PartContents, Reader, Writer, player::SpokenLines, quest::SharedQuests};

use crate::{
    acting::SMALL_TALK,
    stage::{Stage, World, chance, later, plugins, put, with_stage},
};

/// How the version of a save is called that the game writes.
const LATEST: u8 = u8::MAX;
/// How large the buffer for a save is.
const SIZE: u32 = 0x1_0000;
/// Where a buffer has its bytes, how many there can be, and how many there are.
const BYTES: usize = 0x8;
const ROOM: usize = 0x10;
const USED: usize = 0x14;

/// What the stand-ins know.
#[derive(Default)]
struct Known {
    numbers: FormNumbers,
    /// What the game has to save of each form, by its address.
    changes: HashMap<usize, u32>,
    /// What is left of a save that is loaded.
    loaded: VecDeque<u8>,
}

thread_local!(static KNOWN: RefCell<Known> = RefCell::default());

mod stand_ins {
    use super::*;

    /// `TESForm::AddChange`.
    pub extern "win64" fn add_change(form: usize, flags: u32) -> bool {
        KNOWN.with_borrow_mut(|known| *known.changes.entry(form).or_default() |= flags);
        true
    }

    /// `TESForm::RemoveChange`.
    pub extern "win64" fn remove_change(form: usize, flags: u32) {
        KNOWN.with_borrow_mut(|known| *known.changes.entry(form).or_default() &= !flags);
    }

    /// `BGSSaveGameBuffer::SaveFormID`.
    pub extern "win64" fn save_form(buffer: usize, form: usize, _: u32) {
        let buffer = GameForm { address: buffer };
        // SAFETY: the places and types are those of a form and of a buffer, which has room for all that is saved.
        unsafe {
            let id = FormId(GameForm { address: form }.get(0x14));
            let code = KNOWN.with_borrow_mut(|known| {
                let mut writer = Writer::new(&mut known.numbers);
                writer.form(id);
                writer.finish()
            });
            let (data, used): (usize, u32) = (buffer.get(BYTES), buffer.get(USED));
            for (place, &byte) in code.iter().enumerate() {
                put(&GameForm { address: data }, used as usize + place, byte);
            }
            put(&buffer, USED, used + code.len() as u32);
        }
    }

    /// `BGSLoadGameBuffer::LoadDataEndian`.
    pub extern "win64" fn load_data(_: usize, out: usize, size: u32, _: u32) {
        KNOWN.with_borrow_mut(|known| {
            for (place, byte) in known.loaded.drain(..size as usize).enumerate() {
                // SAFETY: the game wants so many bytes there.
                unsafe { put(&GameForm { address: out }, place, byte) };
            }
        });
    }

    /// `BGSLoadGameBuffer::LoadVariableSizedValue`. The lowest two bits say how many bytes it has.
    pub extern "win64" fn load_count(_: usize) -> u32 {
        KNOWN.with_borrow_mut(|known| {
            let size = 1 << (known.loaded[0] & 3);
            known.loaded.drain(..size).rev().fold(0, |number, byte| number << 8 | u32::from(byte)) >> 2
        })
    }

    /// `BGSLoadGameBuffer::LoadFormID`.
    pub extern "win64" fn load_form(_: usize, out: &mut u32) -> bool {
        KNOWN.with_borrow_mut(|known| {
            let code: Vec<u8> = known.loaded.drain(..3).collect();
            *out = Reader::new(&code, &known.numbers, LATEST).form().unwrap().0;
        });
        true
    }

    /// `__RTDynamicCast`, for what is always of the kind that is wanted.
    pub extern "win64" fn cast(object: usize, _: u32, _: usize, _: usize, _: u32) -> usize {
        object
    }
}

/// What the game writes with one of its functions.
fn saved(game: &Game, function: usize) -> Vec<u8> {
    let mut bytes = vec![0_u8; SIZE as usize];
    let buffer = GameForm { address: vec![0_u64; 8].leak().as_ptr().expose_provenance() };
    // SAFETY: the places and types are those of `BGSSaveGameBuffer`, and the signature that of the originals.
    unsafe {
        put(&buffer, BYTES, bytes.as_mut_ptr().expose_provenance());
        put(&buffer, ROOM, SIZE);
        with_saves(game, || game.function::<unsafe extern "win64" fn(usize)>(function)(buffer.address));
        bytes[..buffer.get::<u32>(USED) as usize].to_vec()
    }
}

/// Gives the game the object that knows whether a save is only measured, without anything in it.
fn with_saves(game: &Game, action: impl FnOnce()) {
    const SAVES: usize = 0x1_45a7_35c8;
    let nothing = vec![0_u64; 0x100].leak().as_ptr().expose_provenance();
    // SAFETY: the game has a pointer there, which is put back.
    unsafe {
        let old = game.global::<usize>(SAVES).replace(nothing);
        action();
        game.global::<usize>(SAVES).write(old);
    }
}

/// Lets one of the game's functions load what was saved.
fn load(game: &Game, function: usize, saved: &[u8]) {
    KNOWN.with_borrow_mut(|known| known.loaded = saved.iter().copied().collect());
    // SAFETY: the signature is that of the originals. The stand-ins do not need the buffer.
    unsafe { game.function::<unsafe extern "win64" fn(usize)>(function)(0) };
    KNOWN.with_borrow(|known| assert!(known.loaded.is_empty()));
}

/// The results as a save has them, sorted, as the game writes them in the order of its table.
fn read_results(saved: &[u8]) -> SpokenLines {
    KNOWN.with_borrow(|known| {
        let reader = Reader::new(saved, &known.numbers, LATEST);
        let PartContents::SpokenLines(mut lines) = PartContents::read(Part::SpokenLines, reader).unwrap() else {
            unreachable!()
        };
        lines.persuasions.sort_unstable_by_key(|persuasion| persuasion.line);
        lines
    })
}

/// Lines of the owner that can persuade somebody, with the topics and the quest that they belong to.
fn challenges(forms: &Forms) -> Vec<(Link<Quest>, Vec<Link<Topic>>)> {
    let is_challenge = |answer: &Link<Answer>| forms.get(*answer).is_some_and(|answer| answer.data.challenge != 0);
    let has_any =
        |topic: &Link<Topic>| forms.get(*topic).is_some_and(|topic| topic.data.answers.iter().any(is_challenge));
    let mut quests: Vec<(Link<Quest>, Vec<Link<Topic>>)> = Vec::new();
    for scene in &forms.scenes {
        let Some(quest) = scene.data.quest else { continue };
        let topics = scene.data.actions.iter().filter_map(|action| match &action.kind {
            ActionKind::PlayerChoice { player, .. } => Some(player.lines),
            _ => None,
        });
        let topics: Vec<_> =
            topics.flatten().filter_map(|line| line.topic).filter(|topic| forms.get(*topic).is_some()).collect();
        if !topics.iter().any(has_any) {
            continue;
        }
        match quests.iter_mut().find(|(of, _)| *of == quest) {
            Some((_, all)) => all.extend(topics),
            None => quests.push((quest, topics)),
        }
    }
    for (_, topics) in &mut quests {
        topics.sort_unstable_by_key(|topic| topic.id);
        topics.dedup();
    }
    quests
}

/// Both sides, which remember the same.
struct Both<'a> {
    stage: &'a Stage,
    forms: &'a Forms,
    persuading: Persuading,
    memory: Memory,
    now: Date,
}

impl Both<'_> {
    fn address(&self, answer: Link<Answer>) -> usize {
        self.stage.game_forms.get(Some(answer)).unwrap().address
    }

    /// Calls a function of the game that belongs to a form.
    fn call<R>(&self, function: usize, form: usize) -> R {
        // SAFETY: the callers give functions with this signature.
        unsafe { self.stage.game.function::<unsafe extern "win64" fn(usize) -> R>(function)(form) }
    }

    fn set_result(&mut self, answer: Link<Answer>, has_worked: bool) {
        self.persuading.set_result(self.forms, answer, has_worked, self.now);
        // SAFETY: the signature is that of `TESTopicInfo::SetSuccessLevel`.
        unsafe {
            let set = self.stage.game.function::<unsafe extern "win64" fn(usize, i32)>(0x1_4062_1d50);
            set(self.address(answer), i32::from(has_worked));
        }
    }

    fn hear(&mut self, answer: Link<Answer>) {
        self.memory.finish(self.forms, answer, self.now);
        self.call::<()>(0x1_4062_3580, self.address(answer));
        // SAFETY: the signature is that of `TESTopicInfo::SetHasPlayerHeardAlready`.
        unsafe {
            self.stage.game.function::<unsafe extern "win64" fn(usize, bool)>(0x1_4062_13c0)(
                self.address(answer),
                true,
            );
        }
    }

    fn let_time_pass(&mut self, hours: f32) {
        self.now = later(self.now, hours);
        self.stage.set_date(self.now);
        self.persuading.wake(&mut self.memory, self.now);
        self.call::<()>(0x1_40eb_86d0, self.stage.player.address);
    }

    /// Lets everything be tried again in a quest.
    fn forget(&mut self, quest: Link<Quest>, topics: &[Link<Topic>]) {
        self.persuading.forget_quest(self.forms, &mut self.memory, quest);
        for &topic in topics {
            // `TESTopic::ResetChallengeInfos`.
            self.call::<()>(0x1_4061_aaf0, self.stage.game_forms.get(Some(topic)).unwrap().address);
        }
    }

    /// Begins with another game on both sides, and loads what this one would save.
    fn save_and_load(&mut self, answers: &[Link<Answer>]) {
        const SAVE: usize = 0x1_4062_3960;
        const LOAD: usize = 0x1_4062_39a0;
        let game = &self.stage.game;
        let ours = self.persuading.save();
        let theirs = saved(game, SAVE);
        assert_eq!(ours, read_results(&theirs));
        for &answer in answers {
            let address = self.address(answer);
            let changes = KNOWN.with_borrow(|known| known.changes.get(&address).copied().unwrap_or(0));
            assert_eq!(self.memory.changes(answer).bits(), changes, "{answer:?}");
        }
        let changed = self.memory.changed();
        assert_eq!(changed.len(), answers.iter().filter(|answer| !self.memory.changes(**answer).is_empty()).count());
        // When lines can be tried again belongs to what a save has of the player. So both sides go on with that.
        self.memory = Memory::default();
        self.persuading.load(&SpokenLines { persuasions: Vec::new() });
        for &answer in answers {
            let address = self.address(answer);
            let buffer = GameForm { address: vec![0_u64; 0x20].leak().as_ptr().expose_provenance() };
            let changes = KNOWN.with_borrow(|known| known.changes.get(&address).copied().unwrap_or(0));
            // SAFETY: the signatures are those of `TESTopicInfo::Revert`, `LoadGame` and `SetSuccessLevel`, and the
            // places and types those of `BGSLoadFormBuffer`.
            unsafe {
                put(&buffer, 0x40, changes);
                put(&buffer, 0x44, changes);
                game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_4062_3d00)(address, buffer.address);
                assert_eq!(said_and_heard(address), [false; 2], "{answer:?}");
                game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_4062_3ca0)(address, buffer.address);
                game.function::<unsafe extern "win64" fn(usize, i32)>(0x1_4062_1d50)(address, -1);
            }
        }
        for (answer, changes) in changed {
            self.memory.load(answer, changes);
        }
        load(game, LOAD, &theirs);
        self.persuading.load(&ours);
    }

    fn check(&self, topic: Link<Topic>) {
        let result = |number: i32| (number != -1).then_some(number == 1);
        let form = self.stage.game_forms.get(Some(topic)).unwrap().address;
        // `TESTopic::GetTopicChallengeSuccess`, and `TESTopicInfo::GetSuccessLevel`.
        let theirs = result(self.call(0x1_4061_aa60, form));
        assert_eq!(self.persuading.result_of_topic(self.forms, topic), theirs, "{topic:?}");
        for &answer in &self.forms.get(topic).unwrap().data.answers {
            let address = self.address(answer);
            assert_eq!(self.persuading.result(answer), result(self.call(0x1_4062_1cb0, address)), "{answer:?}");
            let ours = [self.memory.is_said(answer), self.memory.is_heard(answer)];
            assert_eq!(ours, said_and_heard(address), "{answer:?}");
        }
    }
}

/// Whether an answer of the game was said, and was heard.
fn said_and_heard(address: usize) -> [bool; 2] {
    const IS_HEARD: u16 = 0x4000;
    let form = GameForm { address };
    // SAFETY: the places and types are those of `TESTopicInfo`.
    unsafe { [form.get::<u8>(0x43) != 0, form.get::<u16>(0x44) & IS_HEARD != 0] }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_lines_are_remembered() {
    /// Where the player has the lines that can be tried again, and where that has what stands for its end.
    const REPEATABLE: usize = 0x858;
    const END_OF_MAP: usize = 0x10;
    const RESTING: usize = 0x828;
    const ROUNDS: u32 = 60;

    let plugins = plugins();
    let forms = &plugins.forms;
    with_stage(|stage| {
        // SAFETY: the places and types are those of `PlayerCharacter`. Both maps are of the same kind.
        unsafe { put(&stage.player, REPEATABLE + END_OF_MAP, stage.player.get::<usize>(RESTING + END_OF_MAP)) };
        let mut world = World::new();
        let quests = challenges(forms);
        for &topic in quests.iter().flat_map(|(_, topics)| topics) {
            if stage.game_forms.get(Some(topic)).is_none() {
                stage.load_topic(&plugins, &mut world, forms.get(topic).unwrap());
                stage.know_forms_of(&forms.get(topic).unwrap().data.answers);
            }
        }
        let all = [
            (0x1_4015_2950, stand_ins::add_change as *const c_void),
            (0x1_4015_29b0, stand_ins::remove_change as *const c_void),
            (0x1_40d0_9aa0, stand_ins::save_form as *const c_void),
            (0x1_40d0_6e20, stand_ins::load_data as *const c_void),
            (0x1_40d0_6dc0, stand_ins::load_count as *const c_void),
            (0x1_40d0_6bc0, stand_ins::load_form as *const c_void),
        ];
        KNOWN.take();
        let (mut tried, mut again, mut levels) = (0, 0, [0; 8]);
        stage.with_all_replaced(&all, |stage| {
            // SAFETY: the game calls a function through this pointer, which is put back below.
            let old =
                unsafe { stage.game.global::<usize>(0x1_42c1_8050).replace(stand_ins::cast as *const c_void as usize) };
            let now = Date { year: 2287, month: 9, day: 23, hour: 7.5 };
            let mut both = Both { stage, forms, persuading: Persuading::default(), memory: Memory::default(), now };
            stage.set_date(now);
            for (place, (quest, topics)) in quests.iter().enumerate() {
                let answers: Vec<_> =
                    topics.iter().flat_map(|topic| &forms.get(*topic).unwrap().data.answers).copied().collect();
                // There are only few of those that can be tried on another day.
                let can_repeat = |answer: &Link<Answer>| forms.get(*answer).unwrap().data.challenge >= 5;
                let repeatable: Vec<_> = answers.iter().copied().filter(can_repeat).collect();
                let rounds = if repeatable.is_empty() { ROUNDS } else { 20 * ROUNDS };
                let mut dice = Random::new(place as u32);
                for round in 0..rounds {
                    let some = if round % 2 == 0 && !repeatable.is_empty() { &repeatable } else { &answers };
                    let answer = some[dice.below(some.len() as u32) as usize];
                    match dice.below(12) {
                        0..5 => {
                            let challenge = forms.get(answer).unwrap().data.challenge;
                            let theirs: u32 = both.call(0x1_4062_1a60, both.address(answer));
                            assert_eq!(challenge, theirs, "{answer:?}");
                            levels[challenge as usize] += 1;
                            both.set_result(answer, chance(round, place as u32) % 2 == 0);
                            tried += 1;
                        }
                        5..8 => both.hear(answer),
                        8 | 9 => {
                            let before = both.persuading.save().persuasions.len();
                            both.let_time_pass([0.3, 2.0, 9.0, 20.0, 26.0][dice.below(5) as usize]);
                            again += before - both.persuading.save().persuasions.len();
                        }
                        10 if round % 3 == 0 => both.forget(*quest, topics),
                        10 => {}
                        _ => both.save_and_load(&answers),
                    }
                    topics.iter().for_each(|&topic| both.check(topic));
                }
                // The next quest begins with nothing, as saves have all lines.
                let everything: Vec<_> = both.persuading.save().persuasions.iter().map(|one| one.line).collect();
                for line in everything {
                    // SAFETY: the signature is that of `TESTopicInfo::SetSuccessLevel`.
                    unsafe {
                        let set = stage.game.function::<unsafe extern "win64" fn(usize, i32)>(0x1_4062_1d50);
                        set(both.address(Link::new(line)), -1);
                    }
                }
                both.persuading = Persuading::default();
                both.memory = Memory::default();
            }
            // SAFETY: as above.
            unsafe { stage.game.global::<usize>(0x1_42c1_8050).write(old) };
        });
        println!("{} quests, {tried} results, {again} could be tried again, levels {levels:?}", quests.len());
        assert!(tried > 1_000 && again > 100, "{tried} {again}");
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn small_talk_is_saved_in_the_same_way() {
    const SAVE: usize = 0x1_4058_f810;
    const LOAD: usize = 0x1_4058_f8a0;
    with_stage(|stage| {
        let all = [(0x1_40d0_6e20, stand_ins::load_data as *const c_void)];
        stage.with_all_replaced(&all, |stage| {
            let [is_running, until_next] = SMALL_TALK;
            for (runs, seconds) in [(false, 0.0), (true, 12.5), (false, -3.0), (true, f32::MAX)] {
                // SAFETY: the places and types are those of the original.
                let now = || unsafe { (*stage.game.global::<bool>(is_running), *stage.game.global::<f32>(until_next)) };
                // SAFETY: as above.
                unsafe {
                    *stage.game.global::<bool>(is_running) = runs;
                    *stage.game.global::<f32>(until_next) = seconds;
                }
                let ours = SmallTalk { is_running: runs, until_next: seconds };
                let theirs = saved(&stage.game, SAVE);
                let mut shared =
                    SharedQuests { reserved: Vec::new(), is_random_scene_playing: !runs, random_scene_timer: 7.0 };
                ours.save(&mut shared);
                let mut numbers = FormNumbers::default();
                let mut writer = Writer::new(&mut numbers);
                PartContents::Quests(shared.clone()).write(&mut writer);
                // What quests reserve is before it, and there is nothing behind it.
                let all = writer.finish();
                assert!(!theirs.is_empty() && all.ends_with(&theirs), "{all:?}, {theirs:?}");
                // SAFETY: as above.
                unsafe {
                    *stage.game.global::<bool>(is_running) = !runs;
                    *stage.game.global::<f32>(until_next) = 1.0;
                }
                load(&stage.game, LOAD, &theirs);
                assert_eq!(now(), (runs, seconds));
                assert_eq!(SmallTalk::from(&shared), ours);
            }
            // SAFETY: as above.
            unsafe {
                *stage.game.global::<bool>(is_running) = false;
                *stage.game.global::<f32>(until_next) = 0.0;
            }
        });
    });
}
