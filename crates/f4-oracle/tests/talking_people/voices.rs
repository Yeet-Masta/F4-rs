//! How long lines last, what happens when in them, and what ends them.

use std::collections::BTreeMap;

use f4_core::random::Random;
use f4_forms::{Forms, Link, answer::Answer, scene::Scene};
use f4_gameplay::{
    dialogue::{Date, Memory, Occasion},
    talking::{Around, Body, InScene, Reason, Speaker, Stage as Around2, TalkSettings, Waiting, What},
};
use f4_oracle::{game::Game, records::GameForm};

use crate::{
    backstage::{Backstage, Done, ordinary_body},
    made_up,
    original::{self, Person, actor, near},
    stage::{Stage, with_stage},
};

/// The mark of an actor who has said as much as counts.
const COUNTS_AS_SAID: u32 = 1 << 1;

/// How many frames each life has.
const FRAMES: u32 = 150;

/// Something that happens to a speaker.
#[derive(Clone, Copy, Debug)]
enum Deed {
    Nothing,
    Say { answer: Option<Link<Answer>>, is_order: bool },
    SaySoon { what: What, answer: Link<Answer> },
    Stop { is_forced: bool },
    Fade,
    StartVoice,
    TalkWithPlayer(bool),
    MakeSmallTalk,
    SkipRest,
    Settle,
    MoveAway,
    ComeBack,
}

fn pick<T: Copy>(dice: &mut Random, all: &[T]) -> T {
    all[dice.below(all.len() as u32) as usize]
}

fn deed(dice: &mut Random, forms: &Forms, answers: &[Link<Answer>], is_near: bool) -> Deed {
    let answer = pick(dice, answers);
    match dice.below(60) {
        // Packages and scripts give no orders to those who are far away.
        0..8 => Deed::Say { answer: Some(answer), is_order: is_near && dice.below(4) == 0 },
        8 if is_near => Deed::Say { answer: None, is_order: dice.below(2) == 0 },
        9 => Deed::SaySoon { what: What::On(Occasion::HELLO), answer },
        10 => {
            let topic = forms.get(answer).unwrap().data.topic.unwrap();
            Deed::SaySoon { what: What::Topic { topic, answer: Some(answer) }, answer }
        }
        11 | 12 => Deed::Stop { is_forced: dice.below(2) == 0 },
        13 => Deed::Fade,
        14..18 => Deed::StartVoice,
        18 => Deed::TalkWithPlayer(dice.below(2) == 0),
        19 => Deed::MakeSmallTalk,
        23 => Deed::SkipRest,
        24 => Deed::Settle,
        20 if is_near && dice.below(3) == 0 => Deed::MoveAway,
        21 | 22 if !is_near => Deed::ComeBack,
        _ => Deed::Nothing,
    }
}

/// Changes a few facts about a speaker.
fn change(dice: &mut Random, body: &mut Body) {
    match dice.below(40) {
        1 => body.has_model = dice.below(5) != 0,
        2 => body.has_head = dice.below(5) != 0,
        3 => body.is_simple = dice.below(3) == 0,
        4 => body.is_eating = dice.below(3) == 0,
        5 => body.is_in_power_armor = dice.below(4) == 0,
        6 => body.is_busy = dice.below(4) == 0,
        7 => body.has_recorded_gestures = dice.below(2) == 0,
        11 => body.gives_command = body.is_player && dice.below(3) == 0,
        8 => body.is_in_flavor = dice.below(3) == 0,
        9 | 10 => {
            let scene = Link::<Scene>::new(f4_forms::FormId(pick(dice, &made_up::SCENES)));
            body.scene = (dice.below(3) != 0).then_some(InScene {
                scene,
                is_interruptible: dice.below(2) == 0,
                is_paused: dice.below(3) == 0,
            });
        }
        _ => {}
    }
}

type ProcessGreet = unsafe extern "win64" fn(usize, usize, usize, usize, bool, bool, bool, bool) -> bool;
type OfActor = unsafe extern "win64" fn(usize, bool);
type Queue = unsafe extern "win64" fn(usize, usize, u32, u32, usize, usize);
type Handler = unsafe extern "win64" fn(usize, usize, usize) -> bool;

/// Does something to the speaker of the game, and gives whether that was possible.
fn do_theirs(stage: &Stage, person: &Person, deed: Deed) -> bool {
    const WITH_PLAYER: u32 = 1 << 3;
    const SMALL_TALK: u32 = 1;
    let (game, this, process) = (&stage.game, person.form.address, person.process.address);
    let address = |answer: Link<Answer>| stage.game_forms.get(Some(answer)).unwrap();
    let more = |bit: u32, is_set: bool| {
        let flags: u32 = person.get(actor::MORE_FLAGS);
        person.set(actor::MORE_FLAGS, if is_set { flags | bit } else { flags & !bit });
    };
    // SAFETY: the signatures are those of the originals.
    unsafe {
        match deed {
            Deed::Nothing => {}
            Deed::Say { answer, is_order } => {
                let answer = answer.map(address);
                let topic = answer.as_ref().map_or(person.empty_topic(), |answer| answer.get(0x20));
                let answer = answer.map_or(0, |answer| answer.address);
                let greet = game.function::<ProcessGreet>(0x1_40e2_aaa0);
                return greet(process, this, topic, answer, false, false, false, is_order);
            }
            Deed::SaySoon { what, answer } => {
                person.set_answer_for_occasion(address(answer).address);
                let topic = match what {
                    What::Topic { topic, .. } => stage.game_forms.get(Some(topic)).unwrap().address,
                    What::On(_) => 0,
                };
                game.function::<Queue>(0x1_40e3_a7d0)(process, this, 7, 88, topic, 0);
            }
            Deed::Stop { is_forced } => game.function::<OfActor>(0x1_40da_8ed0)(this, is_forced),
            Deed::Fade => game.function::<unsafe extern "win64" fn(usize)>(0x1_40da_9400)(this),
            Deed::StartVoice => {
                game.function::<Handler>(0x1_40f6_f980)(0, this, 0);
            }
            Deed::TalkWithPlayer(is_with_player) => more(WITH_PLAYER, is_with_player),
            Deed::MakeSmallTalk => more(SMALL_TALK, true),
            Deed::SkipRest => game.function::<unsafe extern "win64" fn(usize)>(0x1_40e3_ab70)(process),
            Deed::Settle => {
                // As `BGSSceneActionDialogue::StartAction` does in between.
                const IS_OVER: u32 = 3 << 7;
                if person.get::<u32>(actor::FLAGS) & IS_OVER == IS_OVER && person.get::<f32>(actor::LEFT) > 0.0 {
                    person.set(actor::LEFT, -1.0_f32);
                }
            }
            Deed::MoveAway => {
                // As `Actor::MovetoMiddleHigh`, which then gives up what only those have who are near.
                game.function::<OfActor>(0x1_40da_8ed0)(this, false);
                game.function::<unsafe extern "win64" fn(usize)>(0x1_4009_4c80)(person.get(actor::EXTRA));
                person.leave();
            }
            Deed::ComeBack => {}
        }
    }
    true
}

/// Does something to our speaker, and gives whether that was possible.
fn do_ours(ours: &mut Speaker, on: &mut Around2<'_, Backstage>, deed: Deed) -> bool {
    match deed {
        Deed::Nothing | Deed::ComeBack => true,
        Deed::Say { answer, is_order } => {
            let reason = if is_order { Reason::Order } else { Reason::Topic };
            ours.say(on, answer, None, reason)
        }
        Deed::SaySoon { what, answer } => {
            on.performer.chosen = Some(answer);
            ours.say_soon(on, Waiting { what, speaker: None, listener: None });
            true
        }
        Deed::Stop { is_forced } => {
            ours.stop(on, is_forced);
            true
        }
        Deed::Fade => {
            ours.fade(on);
            true
        }
        Deed::StartVoice => {
            ours.start_voice(on);
            true
        }
        Deed::TalkWithPlayer(is_with_player) => {
            ours.set_with_player(is_with_player);
            true
        }
        Deed::MakeSmallTalk => {
            ours.make_small_talk();
            true
        }
        Deed::SkipRest => {
            ours.skip_rest();
            true
        }
        Deed::Settle => {
            ours.settle();
            true
        }
        Deed::MoveAway => {
            ours.move_away(on);
            true
        }
    }
}

/// Lets a frame go by, as `Actor::Process` and `Actor::UpdateAnimation` do.
fn update_theirs(game: &Game, person: &Person) {
    const NEAR: usize = 0x10;
    let (this, process) = (person.form.address, person.process.address);
    // SAFETY: the signatures are those of the originals.
    unsafe {
        game.function::<OfActor>(0x1_40da_9af0)(this, false);
        game.function::<OfActor>(0x1_40d9_2c60)(this, true);
        let near: usize = person.process.get(NEAR);
        if near != 0 && person.near.get::<bool>(near::IS_GIVEN) {
            let greet = game.function::<ProcessGreet>(0x1_40e2_aaa0);
            greet(process, this, 0, 0, false, false, false, false);
        } else if near != 0 && person.near.get::<u32>(near::WAITING) != 0 {
            game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_40e3_a9c0)(process, this);
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn lines_last_as_long() {
    let records = made_up::records();
    let forms = made_up::forms(&records);
    let answers = made_up::answers(&forms);
    with_stage(|stage| {
        original::load(stage, &records, &forms);
        original::with_stand_ins(stage, |stage| {
            // `F4_LIVES` lets more of them pass.
            let lives = std::env::var("F4_LIVES").map_or(3_000, |lives| lives.parse().unwrap());
            let mut seen: BTreeMap<String, u32> = BTreeMap::new();
            // What was heard once can be interrupted in the next lives, too.
            let mut memory = Memory::default();
            for life in 0..lives {
                let settings: TalkSettings = stage.game.settings(if life % 2 == 0 { 0 } else { life });
                live(stage, &forms, &answers, &settings, life, &mut memory, &mut seen);
            }
            println!("{seen:?}");
            assert!(seen.len() == 34 && seen.values().all(|&times| times > 20), "{seen:?}");
        });
    });
}

fn live(
    stage: &mut Stage,
    forms: &Forms,
    answers: &[Link<Answer>],
    settings: &TalkSettings,
    life: u32,
    memory: &mut Memory,
    seen: &mut BTreeMap<String, u32>,
) {
    let mut dice = Random::new(life);
    let person = Person::new(stage, forms);
    let (mut ours, mut backstage) = (Speaker::default(), Backstage::new(life));
    person.set_world(backstage.clone());
    let mut body = Body { is_player: life % 5 == 0, ..ordinary_body() };
    for _ in 0..60 {
        change(&mut dice, &mut body);
    }
    let mut log = Vec::new();
    for frame in 1..FRAMES {
        let seconds = pick(&mut dice, &[0.016, 0.1, 0.4, 1.0]);
        change(&mut dice, &mut body);
        body.has_persuaded = body.is_player && dice.below(6) == 0;
        let deed = deed(&mut dice, forms, answers, body.is_near);
        body.is_near |= matches!(deed, Deed::ComeBack);
        let around = Around {
            seconds,
            now: Date { year: 2287, month: 9, day: 23, hour: 7.5 },
            is_silent: life % 7 == 0,
            is_menu_open: dice.below(2) == 0,
            is_loading: dice.below(10) == 0,
        };
        backstage.begin_frame(frame, seconds);
        let in_earshot = dice.below(8) != 0;
        backstage.is_in_earshot = in_earshot;
        person.begin_frame(frame, seconds);
        person.prepare(&stage.game, body, around, backstage.is_in_earshot);

        let performer = &mut backstage;
        let mut on = Around2 { forms, memory: &mut *memory, settings, around, body, performer };
        if let Deed::ComeBack = deed {
            *on.performer = Backstage::new(life ^ frame << 12);
            on.performer.begin_frame(frame, seconds);
            on.performer.is_in_earshot = in_earshot;
        }
        let can = do_ours(&mut ours, &mut on, deed);
        if let Deed::ComeBack = deed {
            person.come_back(&stage.game, on.performer.clone(), body, around);
        }
        let theirs = do_theirs(stage, &person, deed);
        log.push(format!("{frame}: {deed:?} {:?}", on.performer.done));
        body.is_near &= !matches!(deed, Deed::MoveAway);
        compare(&stage.game, &ours, &person, &mut backstage, can == theirs, life, &log, seen);
        // What waits is chosen when it is said.
        let waiting = answers[(life as usize * 7 + frame as usize) % answers.len()];
        person.set_answer_for_occasion(stage.game_forms.get(Some(waiting)).unwrap().address);
        backstage.chosen = Some(waiting);
        let performer = &mut backstage;
        let mut on = Around2 { forms, memory: &mut *memory, settings, around, body, performer };
        ours.update(&mut on);
        update_theirs(&stage.game, &person);
        log.push(format!("{frame}: update {seconds} {:?}", on.performer.done));
        compare(&stage.game, &ours, &person, &mut backstage, true, life, &log, seen);
        let performer = &mut backstage;
        let mut on = Around2 { forms, memory: &mut *memory, settings, around, body, performer };
        ours.wait_for_voice(&mut on);
        // SAFETY: the signature is that of `Actor::UpdateAnimation`.
        unsafe { stage.game.function::<unsafe extern "win64" fn(usize, f32)>(0x1_40d7_dba0)(person.form.address, 0.0) };
        log.push(format!("{frame}: body {:?}", on.performer.done));
        // Who still waits to say something would begin with it here.
        if body.is_near && ours.waiting().len() == 0 {
            let can = ours.is_interruptible(&on);
            assert_eq!(can, person.is_interruptible(&stage.game), "life {life}, frame {frame}");
            *seen.entry(format!("is interruptible {can}")).or_default() += 1;
        }
        compare(&stage.game, &ours, &person, &mut backstage, true, life, &log, seen);
    }
}

/// Both sides must have done the same, and be in the same state.
#[expect(clippy::too_many_arguments, reason = "half of them only say where a difference is")]
#[track_caller]
fn compare(
    game: &Game,
    ours: &Speaker,
    person: &Person,
    backstage: &mut Backstage,
    can: bool,
    life: u32,
    log: &[String],
    seen: &mut BTreeMap<String, u32>,
) {
    let tail = || {
        let told: Vec<&str> =
            log.iter().map(String::as_str).filter(|line| !line.ends_with("[]") || line.contains('{')).collect();
        told[told.len().saturating_sub(14)..].join("\n")
    };
    let theirs = person.take_done();
    for done in &theirs {
        *seen.entry(name(done)).or_default() += 1;
    }
    assert_eq!(std::mem::take(&mut backstage.done), theirs, "life {life}\n{}", tail());
    assert!(can, "whether it was possible, life {life}\n{}", tail());
    let left: f32 = person.get(actor::LEFT);
    let length: f32 = person.get(actor::LENGTH);
    let flags: u32 = person.get(actor::FLAGS);
    let is_talking = !(flags >> 7 & 3 == 3 && left <= 0.0);
    assert_eq!((ours.is_talking(), ours.times()), (is_talking, (left, length)), "life {life}\n{}", tail());
    // SAFETY: the signature is that of `Actor::GetPercentVoiceDone`.
    let percent =
        unsafe { game.function::<unsafe extern "win64" fn(usize) -> f32>(0x1_40d7_a4e0)(person.form.address) };
    assert_eq!(ours.percent_done(), percent);
    assert_eq!(ours.counts_as_said(), person.get::<u32>(actor::MORE_FLAGS) & COUNTS_AS_SAID != 0, "life {life}");
    if !person.is_near() {
        assert!(!ours.is_given());
        return;
    }
    // SAFETY: the place and type are those of the original.
    let given: bool = unsafe { person.near.get(near::IS_GIVEN) };
    assert_eq!(ours.is_given(), given, "life {life}\n{}", tail());
    // SAFETY: the places and types are those of the part of `AIProcess` for those who are near.
    let (line, until): (usize, f32) = unsafe { (person.near.get(near::LINE), person.near.get(near::UNTIL_HELLO)) };
    let line = (line != 0).then(|| {
        // SAFETY: as in `DialogueItem`, which has the place of its response there, and then three flags.
        unsafe { GameForm { address: line }.get::<(u32, [bool; 3])>(0x38) }
    });
    // SAFETY: as above. It is the number of those who wait.
    let waiting: u32 = unsafe { person.near.get(near::WAITING) };
    assert_eq!(ours.waiting().len(), waiting as usize, "what waits, life {life}\n{}", tail());
    // SAFETY: as above.
    let topic: u32 = unsafe { person.process.get(original::TOPIC) };
    let our_line = ours.line().map(|line| {
        let place = line.place.map_or(u32::MAX, |place| place as u32);
        (place, [line.is_cut_short, line.can_be_skipped, line.shows_subtitle])
    });
    assert_eq!(
        (our_line, ours.until_hello(), ours.topic().map_or(0, |topic| topic.id.0)),
        (line, until, topic),
        "life {life}\n{}",
        tail()
    );
}

/// What kind of thing it is, for the count of them.
fn name(done: &Done) -> String {
    let text = format!("{done:?}");
    let words = text.split(|letter: char| !letter.is_ascii_alphabetic()).filter(|word| !word.is_empty());
    words
        .take(3)
        .filter(|word| !matches!(*word, "Cue" | "file" | "is" | "also" | "answer"))
        .collect::<Vec<_>>()
        .join(" ")
}
