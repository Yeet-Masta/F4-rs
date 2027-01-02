//! Whole days on the street, step by step: who greets the player, who chats with whom, who mutters something, and who
//! begins to talk with the player.

use std::collections::BTreeMap;

use f4_ai::conversation::{
    Around, Chat, People, Stage as Talking, TalkSettings, Talks,
    greeting::Approach,
    meeting::{Meeting, Step},
    remarks::{Incident, PlayerAction},
};
use f4_ai::packages::rules::kind::Kind;
use f4_core::random::Random;
use f4_forms::{Link, answer::Answer};
use f4_gameplay::dialogue::{Memory, Topics};

use crate::{
    original::{self, Frame, Original},
    parts, remembered, rules,
    stage::{Plugins, Stage, World, changed_plugins, with_stage},
    steps::{self, Steps},
    street::{CROWD, Choices, Facts, Street, keys, once_in, pick},
    with_player,
    words::{self, Library, Words},
};

/// How many streets there are, and how many steps each goes on.
const STREETS: u32 = 200;
const STEPS: u32 = 200;

type Simple = unsafe extern "win64" fn(usize);
type WithSomebody = unsafe extern "win64" fn(usize, usize);

/// What is done with somebody in a step.
#[derive(Clone, Copy, Debug)]
enum Turn {
    LookForWords,
    WantPartner,
    CanChat(usize, bool),
    Speak(Option<Link<Answer>>, bool),
    Talk(Approach),
    CryOut,
    Arrange(usize),
    EndMeeting,
    GoToMeeting,
    GoUnseen,
    KeepMeeting,
    Step(Steps),
}

#[test]
#[ignore = "needs the game's executable and files"]
fn people_on_the_street_say_the_same() {
    let plugins: &'static Plugins = Box::leak(Box::new(changed_plugins()));
    let topics: &'static Topics = Box::leak(Box::new(Topics::new(&plugins.forms)));
    let streets = std::env::var("F4_STREETS").map_or(STREETS, |count| count.parse().unwrap());
    with_stage(|stage| {
        let mut world = World::new();
        let library = Library::new(stage, plugins, &mut world);
        // What was said stays said from street to street, as it does in the game.
        let mut mind = Some((world, Memory::default()));
        original::link_scenes(stage, &plugins.forms);
        original::number_topics(stage, &library.topics);
        let choices = Choices {
            topics: library.topics.clone(),
            scenes: plugins.forms.scenes.iter().map(|scene| Link::new(scene.id)).collect(),
            talks: words::talks(&plugins.forms),
            answers: library.answers(&plugins.forms),
        };
        stage.set_date(words::NOW);
        rules::stay_the_same(&stage.game);
        let mut seen = BTreeMap::new();
        for seed in 1..=streets {
            let before = mind.take().unwrap();
            mind = Some(one_street(stage, plugins, topics, &library, &choices, seed, before, &mut seen));
        }
        println!("{seen:#?}");
        for (what, least) in
            [("Says", 10_000), ("SaysOn", 500), ("Requests", 150), ("Opens", 5_000), ("StepsAside", 50)]
        {
            assert!(seen.get(what).is_some_and(|count| *count > least * streets / STREETS), "{what}");
        }
    });
}

/// One step on both sides.
pub struct Both<'a, 'b> {
    pub stage: &'a mut Stage,
    pub theirs: &'a Original,
    pub talks: &'a mut Talks,
    pub ours: &'a mut Street<'static>,
    settings: TalkSettings,
    pub around: Around,
    seen: &'a mut BTreeMap<String, u32>,
    plugins: &'b Plugins,
    pub choices: &'b Choices,
}

impl Both<'_, '_> {
    pub fn seconds(&self) -> f32 {
        self.around.seconds
    }

    /// Lets both do something, and compares all that came of it. Chance begins anew each time.
    pub fn compare<R: PartialEq + std::fmt::Debug>(
        &mut self,
        what: impl std::fmt::Display,
        seed: u32,
        ours: impl FnOnce(&mut Talks, &mut Talking<'_, Street<'static>>) -> R,
        theirs: impl FnOnce(&Stage, &Original) -> R,
    ) {
        self.stage.seed(seed);
        self.ours.words.dice = Random::new(seed);
        self.ours.words.world.begin(self.ours.words.world.seed);
        let mut talking =
            Talking { forms: &self.plugins.forms, settings: &self.settings, around: self.around, people: self.ours };
        let result = ours(self.talks, &mut talking);
        let original = theirs(self.stage, self.theirs);
        let notes = std::mem::take(&mut self.ours.notes);
        let original_notes = original::take_notes();
        assert_eq!(notes, original_notes, "{what}");
        assert_eq!(result, original, "{what}");
        for note in &notes {
            let name = format!("{note:?}");
            *self.seen.entry(name.split(['(', ' ']).next().unwrap().to_owned()).or_default() += 1;
        }
        for who in 0..CROWD {
            let ours = self.talks.get(self.ours.keys[who]).unwrap();
            assert_eq!(ours, &self.theirs.talk(who), "{what}: {who} of {:?}", self.ours.keys);
        }
        for who in 0..CROWD {
            let somebody = &self.ours.crowd[who];
            let is_paused = somebody.person.scene.is_some_and(|scene| scene.is_paused);
            let ours = (is_paused, somebody.scene_ends, somebody.looks_around);
            assert_eq!(ours, self.theirs.scene(who, somebody.person.scene.is_some()), "{what}: {who}");
        }
        self.ours.words.world.check_asked();
        self.stage.check_dice(&mut self.ours.words.dice);
        let [chatterers, seekers] = self.theirs.waiting();
        let ours: Vec<_> = self.talks.chatterers().map(|who| self.ours.who(who)).collect();
        assert_eq!(ours, chatterers, "{what}");
        let ours: Vec<_> = self.talks.seekers().iter().rev().map(|who| self.ours.who(*who)).collect();
        assert_eq!(ours, seekers, "{what}");
        let moods = self.theirs.moods();
        assert_eq!([self.talks.has_chatter(), self.talks.is_greeting_player()], moods.map(|mood| mood.is_some()));
        assert_eq!(self.talks.pauses().for_all, self.theirs.pause(), "{what}");
    }
}

#[expect(clippy::too_many_arguments, reason = "all of it is the same for all streets")]
fn one_street(
    stage: &mut Stage,
    plugins: &'static Plugins,
    topics: &'static Topics,
    library: &Library,
    choices: &Choices,
    seed: u32,
    (mut world, memory): (World, Memory),
    seen: &mut BTreeMap<String, u32>,
) -> (World, Memory) {
    let mut random = Random::new(seed * 7919);
    let running = library.some(&mut random);
    let teller = words::teller(stage, library, &running, seed);
    world.begin(seed);
    let keys = keys();
    let forms = &plugins.forms;
    let mut facts = Facts::new(&mut random, choices, keys);
    let street = |world, memory| Street {
        keys,
        crowd: Vec::new(),
        distances: [[0.0; CROWD]; CROWD],
        speaker: None,
        menu_works: true,
        shared: [0; CROWD],
        meetings: [Meeting { first: keys[0], second: keys[0], has_scene: false }; CROWD],
        can_search: true,
        moment: facts.moment,
        can_skip: false,
        lost: Vec::new(),
        has_kept_scene: false,
        is_kept_to_package: false,
        chats: 0,
        notes: Vec::new(),
        words: Words { forms, topics, running: running.clone(), memory, dice: Random::new(1), world },
    };
    let (mut ours, mut theirs) = (street(world, memory), street(World::new(), Memory::default()));
    ours.take(&facts);
    theirs.take(&facts);
    let settings = stage.game.settings::<TalkSettings>(if seed % 4 == 0 { seed } else { 0 });
    let mut dice = Random::new(seed);
    stage.seed(seed);
    let original = Original::new(stage, theirs, teller);
    original.set_crowd(&(0..CROWD).collect::<Vec<_>>());
    let mut talks = Talks::default();
    for key in keys {
        talks.begin(key);
        talks.come_near(key, &mut dice, &settings);
    }

    let mut both = Both {
        stage,
        theirs: &original,
        talks: &mut talks,
        ours: &mut ours,
        settings,
        around: Around::default(),
        seen,
        plugins,
        choices,
    };
    for step in 0..STEPS {
        facts.change(&mut random, choices, keys);
        both.ours.take(&facts);
        original::street(|street| street.take(&facts));
        let frame = Frame {
            seconds: pick(&mut random, &[0.016, 0.3, 1.0, 2.5]),
            is_targeting: once_in(&mut random, 40),
            is_building: once_in(&mut random, 40),
            is_crafting: once_in(&mut random, 40),
            is_menu_open: once_in(&mut random, 40),
            has_player_begun: once_in(&mut random, 40),
            is_crowded: once_in(&mut random, 20),
            is_resting: once_in(&mut random, 20),
            is_feeding: once_in(&mut random, 40),
        };
        original.show(both.stage, &frame);
        both.around = Around {
            player: keys[0],
            seconds: frame.seconds,
            is_targeting: frame.is_targeting,
            is_building: frame.is_building,
            is_menu_open: frame.is_menu_open,
            has_player_begun: frame.has_player_begun,
            is_crafting: frame.is_crafting,
            is_feeding: frame.is_feeding,
            is_resting: frame.is_resting,
            is_crowded: frame.is_crowded,
            ignores_detection: once_in(&mut random, 10),
        };
        original::write(original.lists + 0x30, !both.around.ignores_detection);
        let is_important = once_in(&mut random, 40);
        both.talks.set_important_talk(is_important);
        original::write(original::body(0).actor + 0xa00, is_important);
        one_step(&mut both, &mut random, &choices.answers, seed * 1000 + step);
    }
    (ours.words.world, ours.words.memory)
}

fn one_step(both: &mut Both<'_, '_>, random: &mut Random, answers: &[Link<Answer>], seed: u32) {
    let keys = both.ours.keys;
    both.compare(
        "a frame",
        seed,
        |talks, _| talks.begin_frame(),
        |stage, _| {
            // SAFETY: the signature is that of `AIProcessUtils::UpdateGreetingIdleChatterTickets`.
            unsafe { stage.game.function::<unsafe extern "win64" fn()>(0x1_40e3_4ad0)() };
        },
    );
    for who in 1..CROWD {
        let answer = once_in(random, 2).then(|| pick(random, answers));
        let turn = match random.below(28) {
            0..7 => Turn::LookForWords,
            7..10 => Turn::WantPartner,
            10 => Turn::CanChat(random.below(CROWD as u32) as usize, once_in(random, 2)),
            11 | 12 => Turn::Speak(answer, once_in(random, 2)),
            13 => Turn::CryOut,
            14 => Turn::Arrange(random.below(CROWD as u32) as usize),
            15 | 16 => Turn::EndMeeting,
            17..20 => Turn::GoToMeeting,
            20 => Turn::GoUnseen,
            21 | 22 => Turn::KeepMeeting,
            23..26 => Turn::Step(Steps::random(random, &both.choices.topics)),
            _ => Turn::Talk(pick(random, &[Approach::Forced(answer), Approach::Chosen(answer), Approach::Ended])),
        };
        take_turn(both, who, turn, seed + who as u32);
    }
    with_player::go_on(both, seed);
    parts::go_on(both, random, seed);
    remembered::same_in_saves(both, random);
    rules::hold(both, random, seed);
    both.compare(
        "chatter",
        seed,
        |talks, stage| talks.let_one_chatter(stage),
        // SAFETY: the signature is that of `ProcessLists::PopIdleChatterActorList`.
        |stage, original| unsafe { stage.game.function::<Simple>(0x1_40f0_64f0)(original.lists) },
    );
    both.compare(
        "a search",
        seed,
        |talks, stage| talks.let_one_search(stage, &keys),
        // SAFETY: the signature is that of `ProcessLists::PopRandomDialogueActorList`.
        |stage, original| unsafe { stage.game.function::<Simple>(0x1_40f0_67b0)(original.lists) },
    );
    if both.ours.chats > 0 && once_in(random, 3) {
        // One of the last few.
        let chat = both.ours.chats - random.below(both.ours.chats.min(3));
        let has_scene = once_in(random, 2);
        both.compare(
            "an answer",
            seed,
            |talks, stage| talks.finish_request(Chat(chat), has_scene, &keys, stage.people.random(), stage.settings),
            |stage, _| {
                let event = [chat, u32::from(has_scene)];
                // SAFETY: the signature is that of `RandomDialogueStoryEventProcessor::ProcessEvent`.
                unsafe {
                    let process =
                        stage.game.function::<unsafe extern "win64" fn(usize, &[u32; 2], usize)>(0x1_40e6_d270);
                    process(0, &event, 0);
                }
            },
        );
    }
    react(both, random, seed);
    pass_time(both, random, seed);
}

/// Lets somebody go on with a package of an older kind.
fn go_on_with_meeting(both: &mut Both<'_, '_>, who: usize, turn: Turn, seed: u32) {
    let (key, it) = (both.ours.keys[who], original::body(who));
    let shown = both.ours.crowd[who].clone();
    let somebody = &shown;
    let running = somebody.person.running();
    // The original only comes here with a package, and goes on with a talk only in a meeting. It reads others as one.
    let is_possible = match turn {
        Turn::GoToMeeting => running.is_some(),
        Turn::KeepMeeting => somebody.target == Some(0) || running.is_none_or(|it| it == Kind::InGameDialogue),
        _ => true,
    };
    if !is_possible {
        return;
    }
    let target = somebody.target.map(|target| both.ours.keys[target]);
    let reach = somebody.reach.map(|reach| reach as f32);
    let is_there = somebody.places[2];
    both.compare(
        format_args!("{who}: {turn:?}, {shown:#?}"),
        seed,
        |talks, stage| match turn {
            Turn::GoToMeeting => talks.go_to_meeting(stage, key, target, reach),
            Turn::GoUnseen => talks.go_to_meeting_unseen(stage, key, target, is_there),
            _ => {
                talks.keep_meeting(stage, key, target, original::RADIUS);
                Step::GoesOn
            }
        },
        |stage, _| {
            let function = match turn {
                Turn::GoToMeeting => 0x1_40e5_a200,
                Turn::GoUnseen => 0x1_40e8_33e0,
                _ => 0x1_40e8_3100,
            };
            // SAFETY: the signatures are those of `AIProcess::ProcessDialogueActivate_High`,
            // `ProcessDialogueActivate_MiddleHigh` and `ProcessDialogue_MiddleHigh`.
            unsafe { stage.game.function::<WithSomebody>(function)(it.process, it.actor) };
            original::take_step()
        },
    );
}

fn take_turn(both: &mut Both<'_, '_>, who: usize, turn: Turn, seed: u32) {
    if matches!(turn, Turn::GoToMeeting | Turn::GoUnseen | Turn::KeepMeeting) {
        return go_on_with_meeting(both, who, turn, seed);
    }
    if let Turn::Step(steps) = turn {
        return steps::go_on(both, who, steps, seed);
    }
    let keys = both.ours.keys;
    let (key, it) = (keys[who], original::body(who));
    let address = |stage: &Stage, answer: Option<Link<Answer>>| {
        answer.map_or(0, |answer| stage.game_forms.get(Some(answer)).unwrap().address)
    };
    let shown = both.ours.crowd[who].person;
    both.compare(
        format_args!("{who}: {turn:?}, {shown:#?}"),
        seed,
        |talks, stage| match turn {
            Turn::LookForWords => {
                talks.look_for_words(stage, key);
                false
            }
            Turn::WantPartner => {
                talks.want_partner(stage, key);
                false
            }
            Turn::CanChat(other, must_notice) => talks.can_chat(stage, key, keys[other], must_notice),
            Turn::Speak(answer, is_activated) => talks.speak_to_player(stage, key, answer, is_activated),
            Turn::Talk(approach) => talks.talk_with_player(stage, key, approach),
            Turn::Arrange(other) => talks.arrange_meeting(stage, key, keys[other]),
            Turn::EndMeeting => {
                talks.end_meeting(stage, key);
                false
            }
            Turn::GoToMeeting | Turn::GoUnseen | Turn::KeepMeeting | Turn::Step(_) => unreachable!("compared apart"),
            Turn::CryOut => {
                talks.cry_out(stage, key);
                false
            }
        },
        |stage, _| {
            let game = &stage.game;
            // SAFETY: the signatures are those of the originals: `AIProcess::CheckForGreetingIdleChatter`,
            // `CheckIfThereSomeoneTalkWith`, `ComputeCanInitiateDialogueWithNPC`, `Actor::StartGreetingPlayer`,
            // `SetDialoguewithPlayer` and `AIProcess::QueueDeathDialogue`.
            unsafe {
                match turn {
                    Turn::LookForWords => {
                        game.function::<WithSomebody>(0x1_40e4_ac30)(it.process, it.actor);
                        false
                    }
                    Turn::WantPartner => {
                        game.function::<WithSomebody>(0x1_40e3_9e10)(it.process, it.actor);
                        false
                    }
                    Turn::CanChat(other, must_notice) => {
                        type CanChat = unsafe extern "win64" fn(usize, usize, usize, bool) -> bool;
                        let other = original::body(other).actor;
                        game.function::<CanChat>(0x1_40e3_99a0)(it.process, it.actor, other, must_notice)
                    }
                    Turn::Speak(answer, is_activated) => {
                        type Speak = unsafe extern "win64" fn(usize, usize, bool) -> bool;
                        game.function::<Speak>(0x1_40d7_e0e0)(it.actor, address(stage, answer), is_activated)
                    }
                    Turn::Talk(approach) => {
                        type Talk = unsafe extern "win64" fn(usize, bool, bool, usize) -> bool;
                        let (begins, is_forced, answer) = match approach {
                            Approach::Forced(answer) => (true, true, answer),
                            Approach::Chosen(answer) => (true, false, answer),
                            Approach::Ended => (false, false, None),
                        };
                        game.function::<Talk>(0x1_40d7_0ba0)(it.actor, begins, is_forced, address(stage, answer))
                    }
                    Turn::Arrange(other) => {
                        type Arrange = unsafe extern "win64" fn(usize, usize, usize, usize) -> bool;
                        game.function::<Arrange>(0x1_40d9_4180)(it.actor, original::body(other).actor, 0, 0)
                    }
                    Turn::EndMeeting => {
                        game.function::<Simple>(0x1_40d9_46a0)(it.actor);
                        false
                    }
                    Turn::GoToMeeting | Turn::GoUnseen | Turn::KeepMeeting | Turn::Step(_) => unreachable!(),
                    Turn::CryOut => {
                        game.function::<WithSomebody>(0x1_40e3_a750)(it.process, it.actor);
                        false
                    }
                }
            }
        },
    );
}

/// Lets the player do something.
fn react(both: &mut Both<'_, '_>, random: &mut Random, seed: u32) {
    if !once_in(random, 3) {
        return;
    }
    let keys = both.ours.keys;
    let number = random.below(13) as usize;
    let somebody = |random: &mut Random| once_in(random, 2).then(|| 1 + random.below(CROWD as u32 - 1) as usize);
    let object = somebody(random);
    let aimed_at = if once_in(random, 2) { object } else { somebody(random) };
    let mut near: Vec<_> = (1..CROWD).map(|who| (who, both.ours.distances[who][0])).collect();
    near.sort_by(|one, other| one.1.total_cmp(&other.1));
    both.theirs.show_surroundings(aimed_at, &near);
    let near: Vec<_> = near.into_iter().map(|(who, distance)| (keys[who], distance)).collect();
    let incident = Incident {
        action: PlayerAction::ALL[number],
        object: object.map(|who| keys[who]),
        aimed_at: aimed_at.map(|who| keys[who]),
    };
    let pause = pick(random, &[0.0, 0.0, -0.5, 1.0]);
    both.talks.pauses().for_property = pause;
    both.compare(
        format_args!("{incident:?}"),
        seed,
        |talks, stage| talks.react(stage, &incident, &near),
        |stage, original| {
            type Comment = unsafe extern "win64" fn(u32, usize, usize, f32);
            let object = object.map_or(0, |who| original::body(who).actor);
            // SAFETY: the signature is that of `CommentOnPlayerAction`.
            unsafe {
                stage.game.function::<Comment>(0x1_40f1_1a30)(number as u32 + 1, object, original.lists + 0x200, pause);
            }
        },
    );
}

/// Lets time pass for what the game counts in its large functions for a frame, which are read and not run.
fn pass_time(both: &mut Both<'_, '_>, random: &mut Random, seed: u32) {
    let seconds = both.around.seconds;
    let player = original::body(0).actor;
    if once_in(random, 12) {
        both.talks.note_greeting();
        original::write(player + 0xdfd, original::read::<u8>(player + 0xdfd) | 0x10);
    }
    both.talks.pauses().pass(seconds);
    let pause: f32 = original::read(both.theirs.lists + 0x200);
    if pause >= 0.0 {
        original::write(both.theirs.lists + 0x200, pause - seconds);
    }
    for who in 1..CROWD {
        let it = original::body(who);
        let near = both.talks.get_mut(both.ours.keys[who]).unwrap().near.as_mut().unwrap();
        near.until_greeting -= seconds;
        near.until_search -= seconds;
        near.minds_player = (near.minds_player - 10.0 * seconds).max(-1.0);
        original::write(it.near + 0x3dc, near.until_greeting);
        original::write(it.near + 0x384, near.until_search);
        original::write(it.near + 0x3f8, near.minds_player);
        if once_in(random, 6) {
            near.intent = None;
            original::write(it.near + 0x583, false);
            original::write(it.near + 0x340, 0u32);
        }
        if once_in(random, 6) {
            both.talks.get_mut(both.ours.keys[who]).unwrap().greets_player = false;
            original::set_bits(it.actor + 0x440, 1u32, false);
        }
    }
    both.compare(
        "time",
        seed,
        |talks, _| talks.pass_greeting_time(seconds),
        |stage, _| {
            if original::read::<u8>(player + 0xdfd) & 0x10 != 0 {
                original::write(player + 0xb94, original::read::<f32>(player + 0xb94) + seconds);
            }
            // SAFETY: the signature is that of `PlayerCharacter::CheckPlayerGreetFlag`.
            unsafe { stage.game.function::<Simple>(0x1_40ea_6990)(player) };
        },
    );
    if once_in(random, 20) {
        both.compare(
            "the end of a greeting",
            seed,
            |talks, _| talks.forget_greeting(),
            // SAFETY: the signature is that of `PlayerCharacter::ResetPlayerGreetFlag`.
            |stage, _| unsafe { stage.game.function::<Simple>(0x1_40ea_6970)(player) },
        );
    }
}
