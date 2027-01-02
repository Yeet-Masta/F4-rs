//! Which quests begin when something happens. The nodes form trees, one for each kind of event.

use f4_formats::plugin::Tag;

use crate::{Any, FormType, Forms, Link, condition::CountedConditions, quest::Quest, record::Field};

/// What all nodes have.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StoryNode {
    /// The node above this one.
    pub parent: Option<Link<Any>>,
    /// The node that comes before this one, below the same parent.
    pub previous: Option<Link<Any>>,
    /// When this node can be used.
    pub conditions: CountedConditions,
    /// Bits for how the nodes or quests below this one are chosen.
    pub flags: u32,
    /// How many quests of this node can run at the same time. 0 if it does not matter.
    pub most_quests: u32,
}

impl StoryNode {
    /// Takes links away that lead to no node.
    fn link(&mut self, forms: &Forms) {
        const NODES: [Tag; 3] = [StoryBranch::TAG, StoryQuests::TAG, StoryEvent::TAG];

        forms.only(&mut self.parent, &NODES);
        forms.only(&mut self.previous, &NODES);
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"PNAM" => self.parent = field.link(),
            b"SNAM" => self.previous = field.link(),
            b"DNAM" => field.set(&mut self.flags),
            b"XNAM" => field.set(&mut self.most_quests),
            _ => self.conditions.read(field),
        }
    }
}

/// A node with other nodes below it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StoryBranch {
    /// What all nodes have.
    pub node: StoryNode,
}

impl FormType for StoryBranch {
    const TAG: Tag = Tag(*b"SMBN");

    fn read(&mut self, field: &mut Field<'_>) {
        self.node.read(field);
    }

    fn link(&mut self, forms: &Forms) {
        self.node.link(forms);
    }
}

/// The node at the top, for one kind of event.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StoryEvent {
    /// What all nodes have.
    pub node: StoryNode,
    /// The four letters of the event.
    pub event: [u8; 4],
}

impl FormType for StoryEvent {
    const TAG: Tag = Tag(*b"SMEN");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"ENAM" => field.set(&mut self.event),
            _ => self.node.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.node.link(forms);
    }
}

/// A node with quests that can begin.
#[derive(Clone, Debug, PartialEq)]
pub struct StoryQuests {
    /// What all nodes have.
    pub node: StoryNode,
    /// How many of the quests begin at once.
    pub quests_to_start: u32,
    /// After how many hours a quest can begin again, if it does not say so itself.
    pub hours_until_reset: Option<f32>,
    /// The quests.
    pub quests: Vec<StoryQuest>,
    /// How many quests there are. The original ignores all others.
    quest_count: u32,
}

/// A quest of [`StoryQuests`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StoryQuest {
    /// The quest.
    pub quest: Option<Link<Quest>>,
    /// Bits for this quest.
    pub flags: Option<u32>,
    /// After how many hours it can begin again.
    pub hours_until_reset: Option<f32>,
}

impl Default for StoryQuests {
    fn default() -> Self {
        const NEW_FLAGS: u32 = 0x2_0000;

        Self {
            node: StoryNode { flags: NEW_FLAGS, ..StoryNode::default() },
            quests_to_start: 1,
            hours_until_reset: None,
            quests: Vec::new(),
            quest_count: 0,
        }
    }
}

impl FormType for StoryQuests {
    const TAG: Tag = Tag(*b"SMQN");

    fn again(&self) -> Self {
        // A new one has a bit that others do not get again.
        Self { node: StoryNode::default(), ..Self::default() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        /// The bit of a quest that can begin again after a day.
        const RESETS_DAILY: u32 = 1;

        let has_all = self.quests.len() >= self.quest_count as usize;
        match (&field.tag.0, self.quests.last_mut()) {
            (b"MNAM", _) => field.set(&mut self.quests_to_start),
            (b"HNAM", _) => self.hours_until_reset = field.number(),
            (b"QNAM", _) => field.set(&mut self.quest_count),
            (b"NNAM", _) if !has_all => {
                self.quests.push(StoryQuest { quest: field.link(), ..StoryQuest::default() });
            }
            // This one is ignored, and so is what follows.
            (b"NNAM", _) => self.quest_count = 0,
            (b"FNAM", Some(quest)) if self.quest_count > 0 => {
                quest.flags = field.number();
                if quest.flags.is_some_and(|flags| flags & RESETS_DAILY != 0) {
                    quest.hours_until_reset = Some(24.0);
                }
            }
            (b"RNAM", Some(quest)) if self.quest_count > 0 => quest.hours_until_reset = field.number(),
            _ => self.node.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.node.link(forms);
    }
}
