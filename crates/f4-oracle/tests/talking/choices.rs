//! Which answers are chosen, also when they are asked for again and after hours.

use std::collections::BTreeMap;

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{FormId, Link, dialogue::Topic, keyword::Keyword, quest::Quest};
use f4_gameplay::dialogue::{Chooser, Date, Labels, Memory, Occasion, Quests, Topics};
use f4_oracle::records::GameForm;

use crate::stage::{
    Plugins, Stage, World, chance, changed_plugins, is_running, later, link_of, plugins, put, value_of, with_stage,
};

/// Quests have their flags there, and the one for running.
const QUEST_FLAGS: usize = 0xf4;
const IS_RUNNING: u16 = 1;

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_answers_are_given() {
    answers_are_the_same(&plugins(), 1);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_answers_are_given_with_other_flags() {
    answers_are_the_same(&changed_plugins(), 4);
}

/// Asks for something about one of every `step` topics.
fn answers_are_the_same(plugins: &Plugins, step: usize) {
    /// How often each topic is asked for something.
    const ROUNDS: u32 = 7;
    type Choose = unsafe extern "win64" fn(usize, &mut bool, usize, usize, bool, usize, usize, usize) -> usize;

    let forms = &plugins.forms;
    let topics = Topics::new(forms);
    with_stage(|stage| {
        let mut world = World::new();
        let mut quests = BTreeMap::new();
        for quest in &forms.quests {
            quests.insert(quest.id, stage.load_quest(plugins, &mut world, quest));
        }
        let (mut given, mut by_dice, mut groups, mut released) = (0, 0, 0, 0_u32);
        for (place, topic) in forms.topics.iter().enumerate().step_by(step) {
            let form = stage.load_topic(plugins, &mut world, topic);
            stage.know_forms_of(&topic.data.answers);
            let link = Link::<Topic>::new(topic.id);
            let quest = topic.data.quest.and_then(|quest| Some((quest, quests.get(&quest.id)?)));
            let mut memory = Memory::default();
            let mut now = Date { year: 2287, month: 9, day: 23, hour: 7.5 };
            for round in 0..ROUNDS {
                let seed = place as u32 * ROUNDS + round;
                world.begin(seed);
                stage.set_talkers(&mut world, Some(usize::from(seed % 5 == 0)));
                if let Some((quest, quest_form)) = quest {
                    let flags = if is_running(seed, quest.id) { IS_RUNNING } else { 0 };
                    // SAFETY: the place and type are those of `TESQuest`.
                    unsafe { put(quest_form, QUEST_FLAGS, flags) };
                }
                stage.set_date(now);
                stage.seed(seed);
                let mut dice = Random::new(seed);
                let talk = world.talk;
                let mut chooser =
                    Chooser { forms, topics: &topics, memory: &mut memory, dice: &mut dice, circumstances: &mut world };
                let ours = chooser.answer(link, talk);
                let [speaker, listener] = stage.talkers();
                // SAFETY: the signature is that of `TESTopic::GetMatchingInfo`. The last three are always 0 in the
                // original.
                let theirs = unsafe {
                    let choose = stage.game.function::<Choose>(0x1_4061_a820);
                    choose(form.address, &mut false, speaker, listener, false, 0, 0, 0)
                };
                assert_eq!(ours, link_of(theirs), "{}, round {round}", topic.id);
                world.check_asked();
                let before = dice.clone().number();
                stage.check_dice(&mut dice);
                by_dice += u32::from(before != Random::new(seed).number());
                let Some(ours) = ours else { continue };
                given += 1;
                groups += u32::from(forms.get(ours).unwrap().data.group.is_some());
                // Now and then, nobody says it to its end.
                if chance(seed, 1) % 4 != 0 {
                    memory.finish(forms, ours, now);
                    // SAFETY: the signature is that of `TESTopicInfo::SetAllSaidTrackingData`.
                    unsafe { stage.game.function::<unsafe extern "win64" fn(usize)>(0x1_4062_3580)(theirs) };
                }
                now = later(now, [0.01, 0.5, 3.0, 9.0, 30.0, 800.0][chance(seed, 2) as usize % 6]);
                stage.set_date(now);
                memory.wake(forms, now, |global| value_of(forms, global));
                let player = stage.player.address;
                // SAFETY: the signature is that of `PlayerCharacter::UpdateTopicInfoSayOnce`.
                unsafe { stage.game.function::<unsafe extern "win64" fn(usize)>(0x1_40eb_82a0)(player) };
                if chance(seed, 3) % 4 == 0 {
                    released += u32::from(memory.is_resting(ours));
                    memory.stop_resting(ours);
                    // SAFETY: the signature is that of `PlayerCharacter::RemoveSayOnceTopicInfo`.
                    unsafe {
                        stage.game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_40eb_8090)(player, theirs);
                    };
                }
                stage.check_memory(&memory, &topic.data.answers);
            }
            memory.forget_topic(forms, link);
            // SAFETY: the signature is that of `TESTopic::ClearSaidOnceInfos`.
            unsafe { stage.game.function::<unsafe extern "win64" fn(usize)>(0x1_4061_97a0)(form.address) };
            stage.check_memory(&memory, &topic.data.answers);
        }
        println!("{given} answers, {groups} of them in groups, {by_dice} times with dice, {released} need not wait");
        assert!(released > 50 && given > 50_000 && groups > 2_000 && by_dice > 2_000);
    });
}

/// Where the game's object for running quests has the list of them.
const LIST: usize = 0x58;

/// An occasion as the game has it: two numbers, and the label.
#[derive(Clone, Copy, Debug)]
struct GameOccasion {
    kind: u32,
    number: u32,
    label: usize,
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_answers_are_found_on_occasions() {
    found_answers_are_the_same(&plugins());
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_answers_are_found_with_other_flags() {
    found_answers_are_the_same(&changed_plugins());
}

fn found_answers_are_the_same(plugins: &Plugins) {
    const ROUNDS: u32 = 250;
    /// The default objects with the labels for hellos and idle moments.
    const SPECIAL_LABELS: [usize; 2] = [0x1_459d_b010, 0x1_459d_b048];
    /// Where an actor has the only quest that it talks about.
    const ONLY_QUEST: usize = 0x610;
    type Search = unsafe extern "win64" fn(usize, u32, u32, usize, usize, usize, usize, usize) -> usize;

    let forms = &plugins.forms;
    let topics = Topics::new(forms);
    with_stage(|stage| {
        let mut world = World::new();
        let quests: BTreeMap<_, _> =
            forms.quests.iter().map(|quest| (quest.id, stage.load_quest(plugins, &mut world, quest))).collect();
        // Which quests have something for each occasion.
        let mut occasions = Occasions::new();
        for topic in forms.topics.iter().filter(|topic| topic.data.occasion != Tag(*b"SCEN")) {
            stage.load_topic(plugins, &mut world, topic);
            stage.know_forms_of(&topic.data.answers);
            let quests = occasions.entry((topic.data.occasion, topic.data.occasion_label)).or_default();
            quests.extend(topic.data.quest.filter(|quest| !quests.contains(quest)));
            // Some quests use what they have for idle moments for hellos as well.
            if topic.data.occasion == Tag(*b"IDLE") {
                let quest = topic.data.quest.filter(|quest| forms.get(*quest).unwrap().data.flags & 4 != 0);
                let quests = occasions.entry((Tag(*b"HELO"), None)).or_default();
                quests.extend(quest.filter(|quest| !quests.contains(quest)).into_iter().cycle().take(20));
            }
        }
        let all_quests: Vec<_> = forms.quests.iter().map(|quest| Link::<Quest>::new(quest.id)).collect();
        let special = [1, 2].map(|id| Link::<Keyword>::new(FormId(id)));
        for (place, label) in SPECIAL_LABELS.into_iter().zip(special) {
            let address = stage.game_forms.address(&stage.game, Some(label));
            // SAFETY: the game has pointers there.
            unsafe { *stage.game.global::<usize>(place) = address };
        }
        let labels = Labels { hello: Some(special[0]), idle: Some(special[1]) };
        let mut found = BTreeMap::new();
        let mut memory = Memory::default();
        let mut now = Date { year: 2287, month: 9, day: 23, hour: 7.5 };
        for (place, (&(letters, label), with_topics)) in occasions.iter().enumerate() {
            let mut occasion = label.map_or(Occasion::Known(letters), |label| labels.occasion(label));
            for round in 0..ROUNDS {
                let seed = place as u32 * ROUNDS + round;
                let mut dice = Random::new(seed);
                let mut in_game = game_occasion(stage, letters, label);
                // A label can stand for an occasion that the game knows.
                if letters == Tag(*b"HELO") || letters == Tag(*b"IDLE") {
                    let special = special[usize::from(letters == Tag(*b"IDLE"))];
                    if chance(seed, 3) % 2 == 0 {
                        occasion = labels.occasion(special);
                        in_game.label = stage.game_forms.address(&stage.game, Some(special));
                    }
                }
                let speaker = [Some(0), Some(0), Some(1), None][chance(seed, 4) as usize % 4];
                world.begin(seed);
                stage.set_talkers(&mut world, speaker);
                stage.set_date(now);

                // A few quests with something to say, and some others.
                let mut running: Vec<Link<Quest>> = Vec::new();
                for number in 0..5 {
                    let from = if number < 4 { with_topics } else { &all_quests };
                    let quest = from[chance(seed, 10 + number) as usize % from.len()];
                    if !running.contains(&quest) {
                        running.push(quest);
                    }
                }
                let teller = ask_quests(stage, &running, seed);
                let only = (speaker == Some(0) && chance(seed, 5) % 4 == 0).then(|| running[0]);
                // SAFETY: the place and type are those of `AIProcess`.
                unsafe { put(&stage.process, ONLY_QUEST, only.map_or(0, |quest| quests[&quest.id].address)) };

                stage.seed(seed);
                let talk = world.talk;
                let mut chooser =
                    Chooser { forms, topics: &topics, memory: &mut memory, dice: &mut dice, circumstances: &mut world };
                let asked = only.map_or(Quests::Running(&running), Quests::Only);
                let ours = chooser.answer_on(occasion, asked, talk);
                let [speaker, listener] = stage.talkers();
                let GameOccasion { kind, number, label } = in_game;
                // SAFETY: the signature is that of `BGSStoryTeller::GetRunningQuestTopicInfo`.
                let theirs = unsafe {
                    let search = stage.game.function::<Search>(0x1_407f_a8e0);
                    search(teller.address, kind, number, speaker, listener, 0, 0, label)
                };
                assert_eq!(ours, link_of(theirs), "{occasion:?}, round {round}, {running:?}");
                world.check_asked();
                stage.check_dice(&mut dice);
                let Some(ours) = ours else { continue };
                *found.entry(letters).or_insert(0) += 1;
                if letters == Tag(*b"RUMO") && round % 3 == 0 {
                    memory.add_rumor(ours);
                    stage.add_rumor(theirs);
                }
                if chance(seed, 1) % 4 != 0 {
                    memory.finish(forms, ours, now);
                    // SAFETY: the signature is that of `TESTopicInfo::SetAllSaidTrackingData`.
                    unsafe { stage.game.function::<unsafe extern "win64" fn(usize)>(0x1_4062_3580)(theirs) };
                }
                now = later(now, [0.01, 0.5, 3.0, 9.0, 30.0][chance(seed, 2) as usize % 5]);
                stage.set_date(now);
                memory.wake(forms, now, |global| value_of(forms, global));
                // SAFETY: the signature is that of `PlayerCharacter::UpdateTopicInfoSayOnce`.
                unsafe {
                    stage.game.function::<unsafe extern "win64" fn(usize)>(0x1_40eb_82a0)(stage.player.address);
                }
            }
        }
        for place in SPECIAL_LABELS {
            // SAFETY: as above. Other tests have no such labels.
            unsafe { *stage.game.global::<usize>(place) = 0 };
        }
        println!("{} occasions, {} answers: {found:?}", occasions.len(), found.values().sum::<u32>());
        assert!(found.len() > 50);
    });
}

/// Which quests have something for an occasion, by its letters and its label.
type Occasions = BTreeMap<(Tag, Option<Link<Keyword>>), Vec<Link<Quest>>>;

/// Makes an object of the game that asks these quests, and lets most of them run.
fn ask_quests(stage: &Stage, running: &[Link<Quest>], seed: u32) -> GameForm {
    type WithForm = unsafe extern "win64" fn(usize, usize);

    let teller = GameForm { address: vec![0_usize; 0x40].leak().as_ptr().expose_provenance() };
    for quest in running {
        let form = stage.game_forms.get(Some(*quest)).unwrap();
        let is_running = if is_running(seed, quest.id) { IS_RUNNING } else { 0 };
        // SAFETY: the places and types are those of the original. The signatures are those of `BSTArray::AddUnique` for
        // quests, and `BGSStoryTeller::AddQuestToTopicArrays`.
        unsafe {
            put(&form, QUEST_FLAGS, form.get::<u16>(QUEST_FLAGS) & !IS_RUNNING | is_running);
            let add = stage.game.function::<unsafe extern "win64" fn(usize, &usize)>(0x1_407f_ba40);
            add(teller.address + LIST, &form.address);
            stage.game.function::<WithForm>(0x1_407f_ad00)(teller.address, form.address);
        }
    }
    teller
}

/// Looks up an occasion in the game's own table.
fn game_occasion(stage: &mut Stage, letters: Tag, label: Option<Link<Keyword>>) -> GameOccasion {
    /// Each entry has 40 bytes: its kind, its letters, and something else.
    const TABLE: usize = 0x1_4371_6438;
    const COUNT: usize = 125;

    let entry = |place: usize| GameForm { address: TABLE + 40 * place };
    // SAFETY: the place and types are those of `TopicSubtypeData`.
    let number = (0..COUNT).find(|&place| unsafe { entry(place).get::<[u8; 4]>(4) } == letters.0).unwrap();
    // SAFETY: as above.
    let kind = unsafe { entry(number).get(0) };
    GameOccasion { kind, number: number as u32, label: stage.game_forms.address(&stage.game, label) }
}
