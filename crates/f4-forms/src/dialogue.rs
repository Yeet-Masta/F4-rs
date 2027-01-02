//! What people say.

pub mod extra;

use f4_formats::plugin::Tag;

use crate::{
    FormType, Forms, Link,
    answer::{Answer, Place},
    keyword::Keyword,
    quest::Quest,
    record::Field,
};

/// A part of a conversation.
#[derive(Clone, Debug, PartialEq)]
pub struct DialogueBranch {
    /// The quest that it belongs to.
    pub quest: Option<Link<Quest>>,
    /// What is said first.
    pub first_topic: Option<Link<Topic>>,
    /// Bits that say how it begins.
    pub flags: u32,
    /// A number for its kind.
    pub kind: u32,
}

impl Default for DialogueBranch {
    fn default() -> Self {
        Self { quest: None, first_topic: None, flags: 1, kind: 0 }
    }
}

impl FormType for DialogueBranch {
    const TAG: Tag = Tag(*b"DLBR");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"QNAM" => self.quest = field.link(),
            b"SNAM" => self.first_topic = field.link(),
            b"DNAM" => field.set(&mut self.flags),
            b"TNAM" => self.kind = field.number().unwrap_or(0),
            _ => {}
        }
    }
}

/// Something that can be talked about, with all that people say about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Topic {
    /// What the player reads.
    pub title: Option<String>,
    /// The quest that it belongs to.
    pub quest: Option<Link<Quest>>,
    /// The part of a conversation that it belongs to.
    pub branch: Option<Link<DialogueBranch>>,
    /// Bits that say how it is used.
    pub flags: u8,
    /// Which group of topics it is in, such as those for combat.
    ///
    /// The original looks this up by [`occasion`](Self::occasion). Some old topics have 0 here instead.
    pub group: u8,
    /// Four letters for when people talk about it, such as `HELO` when they meet someone.
    pub occasion: Tag,
    /// A label for an occasion that the game does not know.
    pub occasion_label: Option<Link<Keyword>>,
    /// Which topic comes first. The greatest number wins, and 255 stands for more than 100.
    pub priority: u8,
    /// Its place in the journal.
    pub journal_index: u16,
    /// What can be said about it, in the order in which the game tries them.
    pub answers: Vec<Link<Answer>>,
}

impl Topic {
    /// The occasion of topics that only their quest uses.
    pub const CUSTOM: Tag = Tag(*b"CUST");
    /// The occasions of what the player says in conversations that have branches.
    const OF_PLAYER: [Tag; 17] = [
        Self::CUSTOM,
        Tag(*b"PFGT"),
        Tag(*b"RUMO"),
        Tag(*b"FVDL"),
        Tag(*b"INTI"),
        Tag(*b"FLAT"),
        Tag(*b"BRIB"),
        Tag(*b"ASKG"),
        Tag(*b"GIFF"),
        Tag(*b"ASKF"),
        Tag(*b"STAY"),
        Tag(*b"RELE"),
        Tag(*b"SHRE"),
        Tag(*b"FRJT"),
        Tag(*b"HEAL"),
        Tag(*b"ASSI"),
        Tag(*b"ENTE"),
    ];

    /// Adds an answer, which must not be there yet.
    pub(crate) fn place(&mut self, answer: Link<Answer>, place: Place) {
        let place = match place {
            Place::Last => self.answers.len(),
            Place::First => 0,
            Place::After(previous) => {
                self.answers.iter().position(|&other| other == previous).map_or(0, |place| place + 1)
            }
        };
        self.answers.insert(place, answer);
    }
}

impl Default for Topic {
    fn default() -> Self {
        Self {
            title: None,
            quest: None,
            branch: None,
            flags: 0,
            group: 0,
            occasion: Self::CUSTOM,
            occasion_label: None,
            priority: 50,
            journal_index: 0,
            answers: Vec::new(),
        }
    }
}

impl FormType for Topic {
    const TAG: Tag = Tag(*b"DIAL");

    fn again(&self) -> Self {
        Self { title: None, ..self.clone() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"QNAM" => self.quest = field.link(),
            b"BNAM" => self.branch = field.link(),
            b"KNAM" => self.occasion_label = field.link(),
            b"DATA" => {
                field.set(&mut self.flags);
                field.set(&mut self.group);
                // A number for the occasion, which has changed since. The original does not use it either.
                field.skip();
            }
            b"SNAM" => self.occasion = Tag(field.number().unwrap_or_default()),
            b"PNAM" => {
                let priority: f32 = field.number().unwrap_or(0.0);
                self.priority = if priority > 100.0 { u8::MAX } else { priority as u8 };
            }
            b"XIDX" => self.journal_index = field.number::<u32>().unwrap_or(0) as u16,
            // How many things are said about it. The original makes room for them.
            b"TIFC" => field.skip(),
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        // A quest keeps these by their branches, and does not take one without a branch.
        if Self::OF_PLAYER.contains(&self.occasion) && !self.branch.is_some_and(|branch| forms.has(branch)) {
            self.quest = None;
        }
        // Topics for occasions that the game knows need no label.
        if self.occasion != Self::CUSTOM {
            self.occasion_label = None;
        }
    }
}
