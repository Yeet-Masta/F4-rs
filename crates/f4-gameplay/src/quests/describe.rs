//! Quests as text: who is in their aliases, for the console, and why the story began a quest or did not, for a log.
//!
//! The texts are those of the original. Names of forms are those that the editor shows. Whoever shows the text knows them.

use f4_core::settings::settings;
use f4_forms::{FormId, Forms, alias::AliasKind, quest::Quest};

use super::{
    Quests, State,
    event::{Event, KINDS},
};

/// Who knows the names of forms, and what events are about.
pub trait Names {
    /// The name of a form or a reference in the editor, which can be empty, or nothing if it is not there any more.
    fn form(&self, form: FormId) -> Option<String>;

    /// What a kind of event is called, such as `Kill Actor Event`.
    fn kind(&self, letters: [u8; 4]) -> String;

    /// What an event says, in one line.
    fn event(&self, event: &Event) -> String;
}

impl Quests {
    /// The aliases of a quest and who or what is in them, a line for each. Nothing if there is no such quest.
    pub fn describe_aliases(&self, quest: FormId, forms: &Forms, names: &impl Names) -> Option<Vec<String>> {
        let (state, record) = (self.get(quest)?, &forms.quests.get(quest)?.data);
        let mut lines = vec![format!(
            "- {} Aliases for quest '{}' ({:08X})-",
            record.aliases.len(),
            name_of(quest, names),
            quest.0
        )];
        for alias in &record.aliases {
            let name = alias.name.as_deref().unwrap_or_default();
            lines.extend(describe_alias(name, alias.kind, alias.number, state, record, names));
        }
        Some(lines)
    }
}

fn describe_alias(
    name: &str,
    kind: AliasKind,
    number: u32,
    state: &State,
    record: &Quest,
    names: &impl Names,
) -> Vec<String> {
    let text = |form: Option<FormId>| {
        let found = form.and_then(|form| Some((names.form(form)?, form)));
        found.map_or_else(|| "NONE".into(), |(name, FormId(number))| format!("'{name}' ({number:08X})"))
    };
    let one = |what: &str, form| format!("{what} '{name}'-> {}", text(form));
    match kind {
        AliasKind::Reference => vec![one("REF", state.reference(record, number))],
        AliasKind::Location => vec![one("LOC", state.place(number))],
        AliasKind::References(_) => match state.references(record, number) {
            [] => vec![format!("REF COLL '{name}' -> NONE")],
            references => {
                let line =
                    |(place, &form): (usize, &FormId)| format!("REF COLL '{name}' {place} -> {}", text(Some(form)));
                references.iter().enumerate().map(line).collect()
            }
        },
    }
}

fn name_of(form: FormId, names: &impl Names) -> String {
    names.form(form).unwrap_or_default()
}

settings! {
    /// Which events the log of the story is about.
    pub struct StoryLogging {
        /// Whether there is one.
        is_on: bool = Preferences("bEnableStoryManagerLogging:General", false),
        /// The only kind of event that is written down, by its place in [`KINDS`], or -1 for all.
        only: i32 = Preferences("iStoryManagerLoggingEvent:General", -1),
    }
}

/// Why the story began quests, and why it did not begin others.
#[derive(Clone, Debug, Default)]
pub struct StoryLog {
    /// What is written down.
    pub settings: StoryLogging,
    /// What happened since somebody last took it.
    pub notes: Vec<StoryNote>,
}

impl StoryLog {
    /// Whether an event is to be written down.
    pub(super) fn is_about(&self, event: &Event) -> bool {
        let StoryLogging { is_on, only } = self.settings;
        let place = || KINDS.iter().position(|kind| kind == event.kind);
        is_on && (only == -1 || place().is_some_and(|place| usize::try_from(only) == Ok(place)))
    }
}

/// Something that happened while the story looked for quests.
#[derive(Clone, Debug, PartialEq)]
pub enum StoryNote {
    /// It begins to look for quests for an event.
    Begins {
        /// The number that [`Quests::tell`] gave it.
        number: u32,
        /// The event.
        event: Event,
    },
    /// All nodes had their turn, or enough quests were found.
    Ends,
    /// Something about a node.
    Node {
        /// The node.
        node: FormId,
        /// How many nodes are above it.
        depth: usize,
        /// What came out.
        outcome: NodeOutcome,
    },
    /// Something about a quest.
    Quest {
        /// The quest.
        quest: FormId,
        /// The node with the list that it is in.
        list: FormId,
        /// How many nodes are above it, with that one.
        depth: usize,
        /// What came out.
        outcome: QuestOutcome,
    },
}

/// What came out of a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeOutcome {
    /// What is below it has its turn.
    Passed,
    /// Its conditions do not hold. For a node with other nodes below it, that also means that it has enough quests.
    Failed,
    /// It has enough quests that go on.
    Full,
    /// All its quests had their turn, so they can have another one.
    Reset,
}

/// What came out of a quest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum QuestOutcome {
    /// It goes on already.
    Runs,
    /// It can only begin again after some time.
    Waits {
        /// How many days ago it began.
        passed: f32,
        /// How many days it has to wait.
        needed: f32,
    },
    /// It runs only once.
    RanOnce,
    /// The others of the list have their turn first.
    HadItsTurn,
    /// It begins.
    Passed {
        /// Whether no other node gets the event.
        ends_event: bool,
    },
    /// Its conditions do not hold.
    Failed,
    /// An alias stays empty that must not.
    EmptyAlias,
}

impl StoryNote {
    /// The line for the log.
    pub fn text(&self, names: &impl Names) -> String {
        const HOURS_PER_DAY: f32 = 24.0;

        match self {
            Self::Begins { number, event } => {
                let (kind, about) = (names.kind(event.kind.letters), names.event(event));
                format!("Started processing event {number:08X}: {kind} - {about}\r\n")
            }
            Self::Ends => "Finished process event.\r\n".into(),
            &Self::Node { node, depth, outcome } => {
                let what = match outcome {
                    NodeOutcome::Passed => "passed",
                    NodeOutcome::Failed => "failed conditions",
                    NodeOutcome::Full => "has reached its maximum number of running quests",
                    NodeOutcome::Reset => {
                        "is flagged as do all before repeating and is resetting after failing to pick a quest."
                    }
                };
                format!("{}Node '{}' {what}\r\n", "-".repeat(depth), name_of(node, names))
            }
            &Self::Quest { quest, list, depth, outcome } => {
                let under = || format!("under Node '{}'", name_of(list, names));
                let what = match outcome {
                    QuestOutcome::Runs => format!("{} is already running", under()),
                    QuestOutcome::Waits { passed, needed } => {
                        let [passed, needed] = [passed, needed].map(|days| days * HOURS_PER_DAY);
                        format!("{} waiting for reset ({passed:4.2}/{needed:4.2} hours)", under())
                    }
                    QuestOutcome::RanOnce => format!("{} has already been run and cannot be run again.", under()),
                    QuestOutcome::HadItsTurn => format!(
                        "{} has already been run and cannot be run again because it is under a do all before repeating \
                         node.",
                        under()
                    ),
                    QuestOutcome::Passed { ends_event: true } => "passed (ate event)".into(),
                    QuestOutcome::Passed { ends_event: false } => "passed (shared event)".into(),
                    QuestOutcome::Failed => "failed conditions".into(),
                    QuestOutcome::EmptyAlias => "failed to fill aliases".into(),
                };
                format!("{}Quest '{}' {what}\r\n", "-".repeat(depth), name_of(quest, names))
            }
        }
    }
}
