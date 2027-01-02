//! What is said in scenes, what it brings about, and the files with its sound.

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    env,
    ffi::{CStr, c_char, c_void},
};

use f4_core::random::Random;
use f4_formats::{plugin::Tag, reader};
use f4_forms::{
    Form, FormId, Link,
    answer::Answer,
    dialogue::Topic,
    keyword::Keyword,
    quest::Quest,
    scene::{Action, ActionKind, Line as SceneLine, Scene},
};
use f4_gameplay::{
    dialogue::{Chooser, Date, Effect, Labels, Line, Memory, Moment, Quests, Talk, Topics, VoiceFile},
    scenes::{Choice, Speaks},
};
use f4_oracle::records::GameForm;

use crate::stage::{
    Plugins, Stage, World, chance, changed_plugins, is_running, link_of, plugins, put, somebody, with_stage,
};

/// Where actions have their topics and labels: what the player can say or an actor answers, and the replies to the
/// player in the same action.
const FIRST_LINES: [usize; 2] = [0x20, 0x40];
const REPLIES: [usize; 2] = [0x98, 0xb8];

/// The lines of an action that depend on what the player chooses, with their places in the game.
fn lines(kind: &ActionKind) -> Vec<([SceneLine; 4], [usize; 2])> {
    match kind {
        ActionKind::PlayerChoice { player, replies, .. } => vec![(player.lines, FIRST_LINES), (*replies, REPLIES)],
        ActionKind::Replies(conversation) => vec![(conversation.lines, FIRST_LINES)],
        _ => Vec::new(),
    }
}

/// The quests that have something for the occasion with a label, or rumors for none.
type QuestsFor = BTreeMap<Option<Link<Keyword>>, BTreeSet<Link<Quest>>>;

/// Lets the game read a scene with these links.
fn load_scene(stage: &mut Stage, plugins: &Plugins, scene: &Form<Scene>) -> GameForm {
    const QUEST: usize = 0xa8;

    let raw = &plugins.records[&scene.id];
    let form = stage.game_forms.load(&stage.game, raw, scene.id, &raw.data);
    let quest = stage.game_forms.address(&stage.game, scene.data.quest);
    // SAFETY: the place and type are those of `BGSScene`.
    unsafe { put(&form, QUEST, quest) };
    for (action, theirs) in scene.data.actions.iter().zip(actions(&form)) {
        for (lines, [topics, labels]) in lines(&action.kind) {
            for (place, line) in lines.iter().enumerate() {
                let topic = line.topic.filter(|topic| plugins.forms.get(*topic).is_some());
                // SAFETY: the actions have four pointers to topics and four to labels there.
                unsafe {
                    put(&theirs, topics + 8 * place, stage.game_forms.address(&stage.game, topic));
                    put(&theirs, labels + 8 * place, stage.game_forms.address(&stage.game, line.occasion));
                }
            }
        }
    }
    form
}

/// The actions of a scene in the game.
fn actions(scene: &GameForm) -> Vec<GameForm> {
    // SAFETY: the place and type are those of `BGSScene`.
    unsafe { scene.array::<usize>(0x90) }.into_iter().map(|address| GameForm { address }).collect()
}

/// Tells the game which quests are asked, in an object of its kind for that, and which of them run.
fn set_quests(stage: &Stage, teller: &GameForm, asked: &[Link<Quest>], others: Option<Link<Quest>>, seed: u32) {
    const ASKED: usize = 0x58;
    const COUNT: usize = 0x68;
    const FLAGS: usize = 0xf4;

    // SAFETY: the places and types are those of the original, and the signature is that of `BSTArray::AddUnique`.
    unsafe {
        put(teller, COUNT, 0_u32);
        for &quest in asked {
            let add = stage.game.function::<unsafe extern "win64" fn(usize, &usize)>(0x1_407f_ba40);
            add(teller.address + ASKED, &stage.game_forms.get(Some(quest)).unwrap().address);
        }
        for quest in asked.iter().copied().chain(others) {
            let form = stage.game_forms.get(Some(quest)).unwrap();
            put(&form, FLAGS, form.get::<u16>(FLAGS) & !1 | u16::from(is_running(seed, quest.id)));
        }
    }
}

/// Lets the game read all quests and the topics that these scenes can come to.
fn load_topics(stage: &mut Stage, plugins: &Plugins, world: &mut World, scenes: &[&Form<Scene>]) -> QuestsFor {
    for quest in &plugins.forms.quests {
        stage.load_quest(plugins, world, quest);
    }
    let of_scenes = scenes.iter().flat_map(|scene| &scene.data.actions).flat_map(|action| lines(&action.kind));
    let of_scenes = of_scenes.flat_map(|(lines, _)| lines).filter_map(|line| line.topic);
    let of_scenes: BTreeSet<Link<Topic>> = of_scenes.collect();
    let mut quests_for = QuestsFor::new();
    for topic in &plugins.forms.topics {
        let is_found = topic.data.occasion == Topic::CUSTOM || topic.data.occasion == Tag(*b"RUMO");
        if is_found || of_scenes.contains(&Link::new(topic.id)) {
            stage.load_topic(plugins, world, topic);
        }
        if is_found {
            quests_for.entry(topic.data.occasion_label).or_default().extend(topic.data.quest);
        }
    }
    quests_for
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_lines_are_chosen_in_scenes() {
    lines_are_the_same(&plugins());
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_lines_are_chosen_with_other_flags() {
    lines_are_the_same(&changed_plugins());
}

fn lines_are_the_same(plugins: &Plugins) {
    /// One of this many scenes is looked at, unless the variable `F4_ALL_SCENES` is set.
    const SAMPLE: usize = 4;
    const ROUNDS: u32 = 4;
    /// Where the player has the last choice, and where the game has the object that asks quests.
    const LAST_CHOICE: usize = 0xd3c;
    const TELLER: usize = 0x1_458d_0778;
    /// `TESQuest::GetAliasedRef`.
    const ACTOR: usize = 0x1_405d_cf60;
    type Choose = unsafe extern "win64" fn(usize, usize, usize, u32) -> usize;
    type ChooseReply = unsafe extern "win64" fn(usize, usize) -> usize;

    /// The first of the two who talk.
    extern "win64" fn actor(_: usize, out: &mut u32, _: u32) -> &mut u32 {
        *out = 1;
        out
    }

    let forms = &plugins.forms;
    let topics = Topics::new(forms);
    let sample = if env::var_os("F4_ALL_SCENES").is_some() { 1 } else { SAMPLE };
    let asks_quests =
        |action: &Action| lines(&action.kind).iter().flat_map(|(lines, _)| lines).any(|line| line.topic.is_none());
    let scenes = forms.scenes.iter().enumerate().filter(|(place, scene)| {
        let mut with_choice = scene.data.actions.iter().filter(|action| !lines(&action.kind).is_empty()).peekable();
        with_choice.peek().is_some() && (place % sample == 0 || with_choice.any(asks_quests))
    });
    let scenes: Vec<_> = scenes.map(|(_, scene)| scene).collect();
    with_stage(|stage| {
        let mut world = World::new();
        let quests_for = load_topics(stage, plugins, &mut world, &scenes);
        let teller = GameForm { address: vec![0_usize; 0x40].leak().as_ptr().expose_provenance() };
        // SAFETY: the game has a pointer there.
        unsafe { *stage.game.global::<usize>(TELLER) = teller.address };
        let [someone, player] = [stage.references[0].address, stage.player.address];
        stage.set_pair([someone, player]);
        let [someone_key, player_key] = [Some(somebody()), Some(world.player)];
        let (mut given, mut by_occasion, mut seed) = (0, 0, 0);
        stage.with_all_replaced(&[(ACTOR, actor as *const c_void)], |stage| {
            let mut memory = Memory::default();
            for scene in &scenes {
                let form = load_scene(stage, plugins, scene);
                for (action, theirs) in scene.data.actions.iter().zip(actions(&form)) {
                    let is_choice = matches!(action.kind, ActionKind::PlayerChoice { .. });
                    for (part, (lines, _)) in lines(&action.kind).into_iter().enumerate() {
                        let player_speaks = is_choice && part == 0;
                        for (place, round) in (0..4).flat_map(|place| (0..ROUNDS).map(move |round| (place, round))) {
                            seed += 1;
                            let (choice, line) = (Choice::ALL[place], lines[place]);
                            let speaks = if player_speaks { Speaks::player } else { Speaks::reply };
                            let speaks = speaks(action, choice).unwrap();
                            world.begin(seed);
                            world.speaker_is_actor = !player_speaks;
                            world.talk = if player_speaks {
                                Talk { speaker: player_key, listener: someone_key }
                            } else {
                                Talk { speaker: someone_key, listener: player_key }
                            };
                            let asked = quests_for.get(&line.occasion).into_iter().flatten().copied();
                            let asked: Vec<_> = asked.filter(|quest| chance(seed, quest.id.0) % 4 != 0).collect();
                            let own = line.topic.and_then(|topic| forms.get(topic)?.data.quest);
                            set_quests(stage, &teller, &asked, own.filter(|quest| forms.get(*quest).is_some()), seed);
                            stage.seed(seed);
                            let (mut dice, talk) = (Random::new(seed), world.talk);
                            let mut chooser = Chooser {
                                forms,
                                topics: &topics,
                                memory: &mut memory,
                                dice: &mut dice,
                                circumstances: &mut world,
                            };
                            let asked = Quests::Running(&asked);
                            let ours = speaks.answer(&mut chooser, &Labels::default(), asked, talk);
                            // SAFETY: the signatures are those of `GetCurrentTopicInfo` of both kinds of actions.
                            let theirs = unsafe {
                                if is_choice {
                                    let target = if player_speaks { someone } else { player };
                                    let choose = stage.game.function::<Choose>(0x1_402c_6170);
                                    choose(theirs.address, form.address, target, place as u32)
                                } else {
                                    put(&stage.player, LAST_CHOICE, place as u32);
                                    let choose = stage.game.function::<ChooseReply>(0x1_402c_3880);
                                    choose(theirs.address, form.address)
                                }
                            };
                            assert_eq!(ours, link_of(theirs), "{} {} {choice:?} {round}", scene.id, action.number);
                            world.check_asked();
                            stage.check_dice(&mut dice);
                            let Some(ours) = ours else { continue };
                            given += 1;
                            by_occasion += u32::from(line.topic.is_none());
                            if line.occasion.is_none() {
                                memory.add_rumor(ours);
                                stage.add_rumor(theirs);
                            }
                        }
                    }
                }
            }
        });
        // SAFETY: as above. Other tests do not know of this object.
        unsafe { *stage.game.global::<usize>(TELLER) = 0 };
        println!("{given} lines in {} scenes, {by_occasion} of them for an occasion", scenes.len());
        assert!(given > 10_000 && by_occasion > 20);
    });
}

/// What the game did instead of telling scripts or starting a scene.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Done {
    Result(FormId, Moment, Option<u16>),
    /// The scene of this answer starts, if it has one.
    Scene(FormId),
}

thread_local! {
    static DONE: RefCell<Vec<Done>> = const { RefCell::new(Vec::new()) };
}

extern "win64" fn tell_scripts(answer: u32, _: usize, is_end: u32, stage: u16, _: usize) {
    let moment = if is_end == 0 { Moment::Begin } else { Moment::End };
    let stage = (stage != u16::MAX).then_some(stage);
    DONE.with_borrow_mut(|done| done.push(Done::Result(FormId(answer), moment, stage)));
}

extern "win64" fn start_scene(answer: usize, _: usize) {
    // SAFETY: the number of a form.
    let id = unsafe { GameForm { address: answer }.get(0x14) };
    DONE.with_borrow_mut(|done| done.push(Done::Scene(FormId(id))));
}

/// Lets the game read answers, and those whose responses they have. All get the same topic, which is the result.
fn load_answers(stage: &mut Stage, plugins: &Plugins, wanted: &[&Form<Answer>]) -> GameForm {
    /// Places of an answer.
    const GLOBAL: usize = 0x28;
    const SAME_AS: usize = 0x30;
    const TOPIC: usize = 0x20;

    let topic = stage.game.create_form(Tag(*b"DIAL")).unwrap();
    stage.set_waiting_room(&topic);
    // All of them, and those whose responses they have.
    let mut next: Vec<_> = wanted.iter().map(|answer| Link::<Answer>::new(answer.id)).collect();
    let mut links = Vec::new();
    while let Some(answer) = next.pop() {
        if stage.game_forms.get(Some(answer)).is_some() {
            continue;
        }
        let raw = &plugins.records[&answer.id];
        let form = stage.game_forms.load(&stage.game, raw, answer.id, &raw.data);
        stage.forget_waiting(&topic);
        let data = &plugins.forms.get(answer).unwrap().data;
        let other = data.same_as.filter(|other| plugins.forms.get(*other).is_some());
        next.extend(other);
        links.push((form.address, other));
        let global = data.reset_global.map_or(0, |_| topic.address);
        // SAFETY: the places and types are those of `TESTopicInfo`. Only whether there is a global matters here. The
        // signature is that of `TESTopicInfo::SetParentInfoGroup`. What happens to groups is in another test.
        unsafe {
            stage.game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_4062_14a0)(form.address, 0);
            put(&form, TOPIC, topic.address);
            put(&form, GLOBAL, global);
        }
    }
    for (address, other) in links {
        let other = stage.game_forms.get(other).map_or(0, |other| other.address);
        // SAFETY: as above.
        unsafe { put(&GameForm { address }, SAME_AS, other) };
    }
    topic
}

#[test]
#[ignore = "needs the game's executable and files"]
fn lines_bring_about_the_same() {
    /// One of this many answers is looked at, and all that have a scene, a stage or the responses of another one.
    const SAMPLE: usize = 20;
    /// Where a response has the next one.
    const NEXT: usize = 0x8;
    const TELL_SCRIPTS: usize = 0x1_4043_7870;
    const START_SCENE: usize = 0x1_4062_3680;
    type Run = unsafe extern "win64" fn(usize, u32, &u32, bool) -> usize;
    type AtEnd = unsafe extern "win64" fn(usize, &u32) -> usize;
    type Responses = unsafe extern "win64" fn(usize, usize) -> usize;
    type FileName = unsafe extern "win64" fn(usize, *mut c_char, usize, usize, bool);

    let plugins = plugins();
    let forms = &plugins.forms;
    let wanted = forms.answers.iter().enumerate().filter(|(place, answer)| {
        let data = &answer.data;
        place % SAMPLE == 0 || data.scene.is_some() || data.same_as.is_some() || data.quest_stages != [u16::MAX; 2]
    });
    let wanted: Vec<_> = wanted.map(|(_, answer)| answer).collect();
    with_stage(|stage| {
        let topic = load_answers(stage, &plugins, &wanted);
        let speaker = stage.references[0].address;
        stage.set_pair([speaker, 0]);
        let stand_ins = [(TELL_SCRIPTS, tell_scripts as *const c_void), (START_SCENE, start_scene as *const c_void)];
        let (mut scenes, mut stages, mut files) = (0, 0, 0);
        stage.with_all_replaced(&stand_ins, |stage| {
            let now = Date { year: 2287, month: 9, day: 23, hour: 7.5 };
            for answer in &wanted {
                let link = Link::new(answer.id);
                let form = stage.game_forms.get(Some(link)).unwrap();
                let mut memory = Memory::default();
                let line = Line::new(link, Some(somebody()));
                let begin = line.begin(forms);
                // SAFETY: the signatures are those of `TESTopicInfo::RunResult` and `StartSceneOnEnd`.
                let (run, at_end) =
                    unsafe { (stage.game.function::<Run>(0x1_4062_3250), stage.game.function::<AtEnd>(0x1_4062_34f0)) };
                let has_scene = answer.data.scene.is_some();
                let take = || {
                    let mut done = DONE.take();
                    done.retain(|done| has_scene || !matches!(done, Done::Scene(_)));
                    done
                };
                let done = |effects: Vec<Effect>| -> Vec<Done> {
                    let done = effects.into_iter().map(|effect| match effect {
                        Effect::Result { answer, moment, stage } => Done::Result(answer.id, moment, stage),
                        Effect::StartScene { scene, phase, alias } => {
                            assert_eq!(Some(scene), answer.data.scene);
                            assert_eq!((phase, alias), (answer.data.scene_phase, answer.data.forced_alias));
                            Done::Scene(answer.id)
                        }
                    });
                    done.collect()
                };
                // SAFETY: as above.
                unsafe { run(form.address, 0, &1, false) };
                let begin = done(begin);
                assert_eq!(begin, take(), "{}", answer.id);
                let end = line.end(forms, &mut memory, now).into_iter().chain(line.scene(forms, Moment::End));
                let end = done(end.collect());
                // SAFETY: as above.
                unsafe {
                    run(form.address, 1, &1, false);
                    at_end(form.address, &1);
                }
                assert_eq!(end, take(), "{}", answer.id);
                stage.check_memory(&memory, &[link]);
                let all = [begin, end].concat();
                scenes += all.iter().filter(|done| matches!(done, Done::Scene(_))).count();
                stages += all.iter().filter(|done| matches!(done, Done::Result(_, _, Some(_)))).count();

                // SAFETY: the signature is that of `TESTopicInfo::GetResponseList`, which gives the first one.
                let mut theirs: usize = unsafe {
                    let responses = stage.game.function::<Responses>(0x1_4062_3df0)(form.address, 0);
                    GameForm { address: responses }.get(0)
                };
                for response in line.responses(forms) {
                    let mut name = [0; 260];
                    // SAFETY: the signature is that of `TESResponse::GetAudioFilename`, which writes up to 260 letters.
                    let name = unsafe {
                        let file_name = stage.game.function::<FileName>(0x1_4061_24f0);
                        file_name(theirs, name.as_mut_ptr(), topic.address, form.address, false);
                        theirs = GameForm { address: theirs }.get(NEXT);
                        reader::text(CStr::from_ptr(name.as_ptr()).to_bytes()).into_owned()
                    };
                    assert_eq!(VoiceFile::new(forms, link, response).unwrap().name, name, "{}", answer.id);
                    files += 1;
                }
                assert_eq!(theirs, 0, "{}", answer.id);
            }
        });
        println!("{} answers, {scenes} scenes, {stages} stages, {files} files", wanted.len());
        assert!(scenes > 5_000 && stages > 100 && files > 20_000);
    });
}
