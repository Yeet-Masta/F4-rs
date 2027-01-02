//! What can be new about quests and places.

use std::{collections::VecDeque, sync::Arc};

use f4_forms::FormId;

use super::experience::Gain;
use crate::{hud::markers::Kind, names::News};

/// The words for news, from the game's settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Texts {
    /// `sHUDStarted`
    pub started: Arc<str>,
    /// `sHUDCompleted`
    pub completed: Arc<str>,
    /// `sHUDFailed`
    pub failed: Arc<str>,
    /// `sDiscoveredText`
    pub discovered: Arc<str>,
    /// `sOr`, before an objective that can be done instead of the one before.
    pub or: Arc<str>,
}

/// What news say about a quest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quest {
    /// Which one.
    pub form: FormId,
    /// Its name. What stands in it for names of people and places is filled in already.
    pub name: Arc<str>,
    /// The file of the Vault Boy that is shown beside it. It can be empty.
    pub picture: Arc<str>,
}

/// What happened to an objective.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Progress {
    /// It is there now.
    Added {
        /// Whether it can be done instead of the one before.
        is_alternative: bool,
    },
    /// The player has done it.
    Completed,
    /// It cannot be done any more.
    Failed,
}

/// An objective as the movie shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Objective {
    /// What one reads.
    pub text: Arc<str>,
    /// Whether it is over, and has a mark in its box.
    pub is_over: bool,
    /// Whether it can be done instead of the one before.
    pub is_alternative: bool,
}

/// The large text about a quest or a place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Headline {
    /// What happened, such as "Completed".
    pub heading: Arc<str>,
    /// The name of the quest or place.
    pub name: Arc<str>,
}

/// Something new about a quest or a place. There is none for what has no name.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub(super) news: News,
    pub(super) headline: Headline,
    /// The quest that it is about, with its picture.
    pub(super) quest: Option<(FormId, Arc<str>)>,
    /// Objectives that are shown with it, and were not yet.
    pub(super) objectives: VecDeque<Objective>,
    /// Experience that is counted while it is shown.
    pub(super) gain: Option<Gain>,
}

impl Notice {
    /// A quest began.
    pub fn quest_started(quest: &Quest, texts: &Texts) -> Option<Self> {
        Self::about_quest(News::QuestStarted, &texts.started, quest, None)
    }

    /// A quest failed.
    pub fn quest_failed(quest: &Quest, texts: &Texts) -> Option<Self> {
        Self::about_quest(News::QuestFailed, &texts.failed, quest, None)
    }

    /// A quest was completed. Its record has the number of the `group` that it belongs to.
    ///
    /// It waits until just this `gain` is the next to be [counted](super::Notifications::gain).
    pub fn quest_completed(quest: &Quest, group: u8, gain: Gain, texts: &Texts) -> Option<Self> {
        Self::about_quest(News::QuestCompleted(group), &texts.completed, quest, Some(gain))
    }

    fn about_quest(news: News, heading: &Arc<str>, quest: &Quest, gain: Option<Gain>) -> Option<Self> {
        let headline = Headline { heading: Arc::clone(heading), name: Arc::clone(&quest.name) };
        let quest = Some((quest.form, Arc::clone(&quest.picture)));
        let has_name = !headline.name.is_empty();
        has_name.then_some(Self { news, headline, quest, objectives: VecDeque::new(), gain })
    }

    /// The player found a place. Its marker can be of a kind that the game does not know.
    ///
    /// It waits for its `gain`, as a [completed quest](Self::quest_completed) does.
    pub fn place_found(kind: Option<Kind>, name: Arc<str>, gain: Gain, texts: &Texts) -> Option<Self> {
        let has_name = !name.is_empty();
        has_name.then(|| Self {
            news: News::PlaceFound(kind),
            headline: Headline { heading: Arc::clone(&texts.discovered), name },
            quest: None,
            objectives: VecDeque::new(),
            gain: Some(gain),
        })
    }

    /// Something happened to an objective of a quest. What stands in its `text` for names is filled in already.
    pub fn objective(quest: FormId, text: &Arc<str>, progress: Progress, texts: &Texts) -> Option<Self> {
        if text.is_empty() {
            return None;
        }
        let objective = match progress {
            Progress::Added { is_alternative: false } => {
                Objective { text: Arc::clone(text), is_over: false, is_alternative: false }
            }
            Progress::Added { is_alternative: true } => {
                Objective { text: format!("{} {text}", texts.or).into(), is_over: false, is_alternative: true }
            }
            Progress::Completed | Progress::Failed => {
                let what = if progress == Progress::Completed { &texts.completed } else { &texts.failed };
                Objective { text: format!("{what}: {text}").into(), is_over: true, is_alternative: false }
            }
        };
        Some(Self {
            news: News::Objective,
            headline: Headline { heading: Arc::default(), name: Arc::clone(&objective.text) },
            quest: Some((quest, Arc::default())),
            objectives: [objective].into(),
            gain: None,
        })
    }

    /// Whether it is about the same quest as another one.
    pub(super) fn has_quest_of(&self, other: &Self) -> bool {
        let form = |notice: &Self| notice.quest.as_ref().map(|(form, _)| *form);
        form(self) == form(other)
    }

    /// Whether it says that a quest began or ended.
    pub(super) fn is_about_quest(&self) -> bool {
        matches!(self.news, News::QuestStarted | News::QuestCompleted(_) | News::QuestFailed)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use f4_forms::FormId;

    use super::{Notice, Progress, Quest, Texts};

    fn texts() -> Texts {
        let [started, completed, failed, discovered, or] =
            ["Started", "Completed", "Failed", "Discovered", "OR"].map(Arc::from);
        Texts { started, completed, failed, discovered, or }
    }

    #[test]
    fn objectives_say_what_happened() {
        let show = |progress| {
            let notice = Notice::objective(FormId(1), &"Find Nick".into(), progress, &texts()).unwrap();
            let objective = notice.objectives.front().unwrap().clone();
            (objective.text.to_string(), objective.is_over, objective.is_alternative)
        };
        assert_eq!(show(Progress::Added { is_alternative: false }), ("Find Nick".into(), false, false));
        assert_eq!(show(Progress::Added { is_alternative: true }), ("OR Find Nick".into(), false, true));
        assert_eq!(show(Progress::Completed), ("Completed: Find Nick".into(), true, false));
        assert_eq!(show(Progress::Failed), ("Failed: Find Nick".into(), true, false));
    }

    #[test]
    fn what_has_no_name_is_no_news() {
        let quest = Quest { form: FormId(1), name: "".into(), picture: "".into() };
        assert_eq!(Notice::quest_started(&quest, &texts()), None);
        assert_eq!(Notice::objective(FormId(1), &"".into(), Progress::Failed, &texts()), None);
    }
}
