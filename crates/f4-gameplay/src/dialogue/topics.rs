//! Topics in the order in which they are tried.

use std::collections::HashMap;

use f4_formats::plugin::Tag;
use f4_forms::{Forms, Link, answer::Answer, dialogue::Topic, keyword::Keyword, quest::Quest};

/// When people talk about a topic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Occasion {
    /// One that the game knows, by its four letters.
    Known(Tag),
    /// One that a plugin made up.
    Label(Link<Keyword>),
}

impl Occasion {
    /// Somebody meets someone.
    pub const HELLO: Self = Self::Known(Tag(*b"HELO"));
    /// Somebody begins a conversation.
    pub const GREETING: Self = Self::Known(Tag(*b"GREE"));
    /// Somebody has nothing to do.
    pub const IDLE: Self = Self::Known(Tag(*b"IDLE"));
    /// A part of a scene.
    pub const SCENE: Self = Self::Known(Tag(*b"SCEN"));
    /// Somebody tells the player what they heard.
    pub const RUMOR: Self = Self::Known(Tag(*b"RUMO"));

    fn of(topic: &Topic) -> Self {
        match topic.occasion_label {
            Some(label) if topic.occasion == Topic::CUSTOM => Self::Label(label),
            _ => Self::Known(topic.occasion),
        }
    }

    /// Whether the original only knows topics for this if they belong to a branch.
    ///
    /// These are what the player can say, and what was meant for favors of companions.
    fn needs_branch(self) -> bool {
        const PLAYER: [&[u8; 4]; 3] = [b"CUST", b"PFGT", b"RUMO"];
        const FAVORS: [&[u8; 4]; 14] = [
            b"FVDL", b"INTI", b"FLAT", b"BRIB", b"ASKG", b"GIFF", b"ASKF", b"STAY", b"RELE", b"SHRE", b"FRJT", b"HEAL",
            b"ASSI", b"ENTE",
        ];
        match self {
            Self::Known(letters) => PLAYER.iter().chain(&FAVORS).any(|&other| *other == letters.0),
            Self::Label(_) => true,
        }
    }
}

/// Labels that stand for occasions which the game knows. They are default objects.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Labels {
    /// The one for [`Occasion::HELLO`].
    pub hello: Option<Link<Keyword>>,
    /// The one for [`Occasion::IDLE`].
    pub idle: Option<Link<Keyword>>,
}

impl Labels {
    /// The occasion that a label means.
    pub fn occasion(&self, label: Link<Keyword>) -> Occasion {
        if self.hello == Some(label) {
            Occasion::HELLO
        } else if self.idle == Some(label) {
            Occasion::IDLE
        } else {
            Occasion::Label(label)
        }
    }
}

/// All topics, by the quest and the occasion that they are for, and their answers in groups.
#[derive(Clone, Debug, Default)]
pub struct Topics {
    /// The answers and groups of each topic that are in no group.
    of_topic: HashMap<Link<Topic>, Vec<Link<Answer>>>,
    /// The answers and groups in each group.
    of_group: HashMap<Link<Answer>, Vec<Link<Answer>>>,
    of_quest: HashMap<(Link<Quest>, Occasion), Vec<Placed>>,
}

/// A topic, and its place among all in the order of the plugins.
#[derive(Clone, Copy, Debug)]
struct Placed {
    place: usize,
    topic: Link<Topic>,
}

impl Topics {
    /// Sorts the topics of all plugins.
    ///
    /// An answer whose group is not in its own topic is left out, as the original cannot find it either.
    pub fn new(forms: &Forms) -> Self {
        let mut topics = Self::default();
        for (place, form) in forms.topics.iter().enumerate() {
            let link = Link::new(form.id);
            let topic = &form.data;
            for &answer in &topic.answers {
                let Some(answer_form) = forms.get(answer) else { continue };
                match answer_form.data.group {
                    None => topics.of_topic.entry(link).or_default().push(answer),
                    Some(group) if topic.answers.contains(&group) => {
                        topics.of_group.entry(group).or_default().push(answer);
                    }
                    Some(_) => {}
                }
            }
            if let Some(quest) = quest_of(topic) {
                topics.of_quest.entry((quest, Occasion::of(topic))).or_default().push(Placed { place, topic: link });
            }
        }
        topics
    }

    /// What can be said about a topic, or what is in one of its groups.
    pub(super) fn answers(&self, topic: Link<Topic>, group: Option<Link<Answer>>) -> &[Link<Answer>] {
        let answers = group.map_or_else(|| self.of_topic.get(&topic), |group| self.of_group.get(&group));
        answers.map_or(&[], Vec::as_slice)
    }

    /// The topics that a quest has for an occasion.
    pub fn of_quest(&self, quest: Link<Quest>, occasion: Occasion) -> impl Iterator<Item = Link<Topic>> {
        self.with_places(quest, occasion).iter().map(|placed| placed.topic)
    }

    /// The topics for hellos and for having nothing to do of a quest that has both of these for a hello. The one that
    /// comes first is tried first.
    pub(super) fn hello_and_idle(&self, forms: &Forms, quest: Link<Quest>) -> [Option<Link<Topic>>; 2] {
        let [hellos, idles] = [Occasion::HELLO, Occasion::IDLE].map(|occasion| self.with_places(quest, occasion));
        // The original goes through the list until it has one of each, and keeps the last one that it saw.
        let last_before = |topics: &[Placed], others: &[Placed]| {
            let end = others.first().map_or(usize::MAX, |other| other.place);
            let seen = topics.iter().take_while(|topic| topic.place < end).last();
            seen.or(topics.first()).map(|placed| placed.topic)
        };
        let [hello, idle] = [last_before(hellos, idles), last_before(idles, hellos)];
        let priority = |topic: Option<Link<Topic>>| topic.and_then(|topic| Some(forms.get(topic)?.data.priority));
        // Without one of them, the other one is the greater here.
        if priority(idle) > priority(hello) { [idle, hello] } else { [hello, idle] }
    }

    fn with_places(&self, quest: Link<Quest>, occasion: Occasion) -> &[Placed] {
        self.of_quest.get(&(quest, occasion)).map_or(&[], Vec::as_slice)
    }
}

/// The quest that a topic is used for.
pub(super) fn quest_of(topic: &Topic) -> Option<Link<Quest>> {
    topic.quest.filter(|_| topic.branch.is_some() || !Occasion::of(topic).needs_branch())
}
