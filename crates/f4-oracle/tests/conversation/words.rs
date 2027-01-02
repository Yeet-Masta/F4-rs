//! What people can say: the topics of the owner for the occasions of talks, with the same conditions on both sides.

use std::collections::BTreeMap;

use f4_ai::conversation::{Subject, occasions, remarks::PlayerAction};
use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{Form, Forms, Link, answer::Answer, condition::Condition, dialogue::Topic, quest::Quest, scene::Scene};
use f4_gameplay::dialogue::{Chooser, Circumstances, Date, Memory, Occasion, Quests, Talk, Topics};
use f4_oracle::records::GameForm;
use f4_world::ReferenceKey;

use crate::stage::{Plugins, Stage, World, is_running, put};

/// Quests have their flags there, and the one for running.
const QUEST_FLAGS: usize = 0xf4;
const IS_RUNNING: u16 = 1;
/// Where the object that asks running quests has the list of them.
const LIST: usize = 0x58;
/// The day and hour at which all of it is said. Another test lets time pass for lines.
pub const NOW: Date = Date { year: 2287, month: 9, day: 23, hour: 7.5 };

/// The quests with something to say about talks, by the occasion.
pub struct Library {
    pub quests: BTreeMap<Tag, Vec<Link<Quest>>>,
    pub topics: Vec<Link<Topic>>,
}

pub fn all_occasions() -> Vec<Tag> {
    let of_talks = [
        occasions::HELLO,
        occasions::GREETING,
        occasions::IDLE,
        occasions::CORPSE,
        occasions::DEATH,
        occasions::SENT_TO_PLAYER,
        occasions::NO_ANSWER,
    ];
    of_talks.into_iter().chain(PlayerAction::ALL.map(PlayerAction::occasion)).collect()
}

/// The scenes in which the player takes part, as they or their templates say.
pub fn talks(forms: &Forms) -> Vec<Link<Scene>> {
    const WITH_PLAYER: u32 = 0x20;

    let is_talk = |scene: &&Form<Scene>| {
        let template = scene.data.template.and_then(|template| forms.get(template));
        template.unwrap_or(scene).data.flags & WITH_PLAYER != 0
    };
    forms.scenes.iter().filter(is_talk).map(|scene| Link::new(scene.id)).collect()
}

impl Library {
    /// Lets the game read what the owner's quests have for talks.
    pub fn new(stage: &mut Stage, plugins: &Plugins, world: &mut World) -> Self {
        /// How many topics of each occasion are read at most.
        const MOST: usize = 120;

        let wanted = all_occasions();
        let mut library = Self { quests: BTreeMap::new(), topics: Vec::new() };
        for quest in &plugins.forms.quests {
            stage.load_quest(plugins, world, quest);
        }
        for topic in &plugins.forms.topics {
            let quests = library.quests.entry(topic.data.occasion).or_default();
            let Some(quest) = topic.data.quest.filter(|_| wanted.contains(&topic.data.occasion)) else { continue };
            if quests.contains(&quest) || quests.len() == MOST {
                continue;
            }
            quests.push(quest);
        }
        let used: Vec<_> = library.quests.values().flatten().copied().collect();
        // All that these have, as the game asks a quest for all its topics for an occasion.
        for topic in &plugins.forms.topics {
            if wanted.contains(&topic.data.occasion) && topic.data.quest.is_some_and(|quest| used.contains(&quest)) {
                stage.load_topic(plugins, world, topic);
                stage.know_forms_of(&topic.data.answers);
                library.topics.push(Link::new(topic.id));
            }
        }
        library
    }

    /// Everything that can be said about the topics.
    pub fn answers(&self, forms: &Forms) -> Vec<Link<Answer>> {
        let answers = self.topics.iter().flat_map(|topic| &forms.get(*topic).unwrap().data.answers);
        answers.copied().filter(|answer| forms.get(*answer).is_some()).collect()
    }

    /// Some quests: a few for each occasion.
    pub fn some(&self, random: &mut Random) -> Vec<Link<Quest>> {
        const OF_EACH: usize = 2;

        let mut some = Vec::new();
        for quests in all_occasions().iter().filter_map(|occasion| self.quests.get(occasion)) {
            for _ in 0..OF_EACH.min(quests.len()) {
                let quest = quests[random.below(quests.len() as u32) as usize];
                if !some.contains(&quest) {
                    some.push(quest);
                }
            }
        }
        some
    }
}

/// Makes an object of the game that asks these quests, and lets most of all quests run.
pub fn teller(stage: &Stage, library: &Library, running: &[Link<Quest>], seed: u32) -> usize {
    type WithForm = unsafe extern "win64" fn(usize, usize);

    let teller = GameForm { address: vec![0_usize; 0x40].leak().as_ptr().expose_provenance() };
    for quest in library.quests.values().flatten() {
        let form = stage.game_forms.get(Some(*quest)).unwrap();
        let is_running = if is_running(seed, quest.id) { IS_RUNNING } else { 0 };
        // SAFETY: the place and type are those of `TESQuest`.
        unsafe { put(&form, QUEST_FLAGS, form.get::<u16>(QUEST_FLAGS) & !IS_RUNNING | is_running) };
    }
    for quest in running {
        let form = stage.game_forms.get(Some(*quest)).unwrap();
        // SAFETY: the places and types are those of the original. The signatures are those of `BSTArray::AddUnique` for
        // quests, and `BGSStoryTeller::AddQuestToTopicArrays`.
        unsafe {
            let add = stage.game.function::<unsafe extern "win64" fn(usize, &usize)>(0x1_407f_ba40);
            add(teller.address + LIST, &form.address);
            stage.game.function::<WithForm>(0x1_407f_ad00)(teller.address, form.address);
        }
    }
    teller.address
}

/// What our side can say, and has said.
pub struct Words<'a> {
    pub forms: &'a Forms,
    pub topics: &'a Topics,
    pub running: Vec<Link<Quest>>,
    pub memory: Memory,
    pub dice: Random,
    pub world: World,
}

impl Words<'_> {
    pub fn choose(
        &mut self,
        subject: Subject,
        speaker: ReferenceKey,
        listener: ReferenceKey,
        is_activated: bool,
        is_player: bool,
    ) -> Option<Link<Answer>> {
        let player = if is_player { speaker } else { ReferenceKey::default() };
        let talk = Talk { speaker: Some(speaker), listener: Some(listener) };
        let mut hearer = Hearer { world: &mut self.world, player, is_activated, talk };
        let mut chooser = Chooser {
            forms: self.forms,
            topics: self.topics,
            memory: &mut self.memory,
            dice: &mut self.dice,
            circumstances: &mut hearer,
        };
        match subject {
            Subject::Topic(topic) => chooser.answer(topic, talk),
            Subject::Occasion(occasion) => {
                chooser.answer_on(Occasion::Known(occasion), Quests::Running(&self.running), talk)
            }
        }
    }

    pub fn finish(&mut self, answer: Link<Answer>) {
        self.memory.finish(self.forms, answer, NOW);
    }
}

/// What conditions ask about.
struct Hearer<'a> {
    world: &'a mut World,
    player: ReferenceKey,
    is_activated: bool,
    talk: Talk,
}

impl Circumstances for Hearer<'_> {
    fn is_true(&mut self, condition: &Condition, talk: Talk, _: Option<Link<Quest>>) -> bool {
        assert_eq!(talk, self.talk);
        self.world.ask(condition)
    }

    fn is_running(&self, quest: Link<Quest>) -> bool {
        is_running(self.world.seed, quest.id)
    }

    fn player(&self) -> Option<ReferenceKey> {
        Some(self.player)
    }

    fn is_activated(&self, _: ReferenceKey) -> bool {
        self.is_activated
    }
}
