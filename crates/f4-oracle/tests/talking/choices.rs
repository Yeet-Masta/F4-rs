//! Which answers are chosen, also when they are asked for again and after hours.

use std::collections::BTreeMap;

use f4_core::random::Random;
use f4_forms::{Link, dialogue::Topic};
use f4_gameplay::dialogue::{Chooser, Date, Memory, Topics};

use crate::stage::{World, chance, is_running, later, link_of, plugins, put, value_of, with_stage};

/// Quests have their flags there, and the one for running.
const QUEST_FLAGS: usize = 0xf4;
const IS_RUNNING: u16 = 1;

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_answers_are_given() {
    /// How often each topic is asked for something.
    const ROUNDS: u32 = 12;
    type Choose = unsafe extern "win64" fn(usize, &mut bool, usize, usize, bool, usize, usize, usize) -> usize;

    let plugins = plugins();
    let forms = &plugins.forms;
    let topics = Topics::new(forms);
    with_stage(|stage| {
        let mut world = World::new();
        let mut quests = BTreeMap::new();
        for quest in &forms.quests {
            quests.insert(quest.id, stage.load_quest(&plugins, &mut world, quest));
        }
        let (mut given, mut by_dice, mut groups) = (0, 0, 0);
        for (place, topic) in forms.topics.iter().enumerate() {
            let form = stage.load_topic(&plugins, &mut world, topic);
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
                stage.check_memory(&memory, &topic.data.answers);
            }
        }
        println!("{given} answers, {groups} of them in groups, {by_dice} times with dice");
        assert!(given > 100_000 && groups > 10_000 && by_dice > 10_000);
    });
}
