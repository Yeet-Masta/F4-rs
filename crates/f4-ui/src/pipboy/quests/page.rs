//! Shows quests in the movie, and lets the player follow them.

use f4_core::name::Name;
use f4_forms::{FormId, Forms};

use super::{Follow, SMALL, source::names};
use crate::{
    menu::Reach,
    movie::{Movie, Nobody, Object, Value},
    pipboy::{
        data::{self, Entry, Group, Tree},
        menu::{Host, Part},
        rows,
    },
};

/// What the movie calls the values of a quest.
const OF_QUEST: [(&str, &str); 9] = [
    ("text", names::TEXT),
    ("swfFile", names::MOVIE),
    ("formID", names::QUEST),
    ("instance", names::INSTANCE),
    ("active", names::IS_ACTIVE),
    ("enabled", names::IS_ENABLED),
    ("type", names::KIND),
    ("sortval", names::RANK),
    ("description", names::STORY),
];
/// The same for an objective. The text is not among them, as it is put together from several.
const OF_OBJECTIVE: [(&str, &str); 3] =
    [("enabled", names::IS_ENABLED), ("completed", names::IS_DONE), ("failed", names::IS_FAILED)];
/// What an objective of a small quest has beyond that, as it can be followed.
const OF_SMALL_OBJECTIVE: [(&str, &str); 3] =
    [("active", names::IS_ACTIVE), ("formID", names::QUEST), ("instance", names::INSTANCE)];

/// Words in the texts of objectives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Words {
    /// What stands between objectives of which it is enough to do one: `sOr`.
    pub or: String,
    /// What stands in front of one that has failed: `sHUDFailed_UpperCase`.
    pub failed: String,
}

impl Words {
    /// The words in the language of the game.
    pub fn new(forms: &Forms) -> Self {
        let word = |setting, default: &str| forms.settings.text(Name::new(setting)).unwrap_or(default).to_owned();
        Self { or: word("sOr", "OR"), failed: word("sHUDFailed_UpperCase", "FAILED") }
    }
}

/// Shows [`Group::Quests`].
#[derive(Clone, Copy, Debug, Default)]
pub struct QuestsPage;

impl QuestsPage {
    /// Fills the list `QuestsList` of `info`. The movie asks for the objectives when the player looks at a quest.
    pub fn write(tree: &Tree, info: &Object, movie: &mut dyn Movie) {
        let Value::Object(list) = movie.member(info, "QuestsList") else { return };
        let quests = tree.items(tree.group(Group::Quests)).iter();
        let members = |quest: &Entry| OF_QUEST.map(|(member, name)| (member, rows::shown(tree, *quest, name)));
        let quests: Vec<_> = quests.map(|quest| rows::create(movie, members(quest))).collect();
        rows::replace(movie, &list, quests);
    }

    /// Fills `list` with the objectives of a quest, which is an object that the movie got by [`write`](Self::write). The
    /// newest one comes first, and those of which it is enough to do one are a single line.
    pub fn write_objectives(tree: &Tree, quest: &Object, list: &Object, words: &Words, movie: &mut dyn Movie) {
        let [id, instance, kind] = ["formID", "instance", "type"].map(|name| movie.member(quest, name).unsigned());
        let is = |quest, name, number| rows::value(tree, quest, name) == Some(&data::Value::Unsigned(number));
        let mut quests = tree.items(tree.group(Group::Quests)).iter();
        let quest = quests.find(|quest| is(**quest, names::QUEST, id) && is(**quest, names::INSTANCE, instance));
        let objectives = quest.map_or(&[][..], |quest| rows::items(tree, *quest, names::OBJECTIVES));
        let mut lines = Vec::new();
        let mut alternatives = String::new();
        for &objective in objectives.iter().rev() {
            let shown = |name| rows::shown(tree, objective, name);
            let text = shown(names::TEXT).text();
            if shown(names::IS_ALTERNATIVE).is_true() {
                alternatives = format!(" {} {text}{alternatives}", words.or);
                continue;
            }
            let mut text = format!("{text}{alternatives}");
            alternatives.clear();
            if shown(names::IS_FAILED).is_true() {
                text = format!("{}: {text}", words.failed);
            }
            let mut members = vec![("text", text.as_str().into())];
            members.extend(OF_OBJECTIVE.map(|(member, name)| (member, shown(name))));
            if kind == u32::from(SMALL) {
                members.extend(OF_SMALL_OBJECTIVE.map(|(member, name)| (member, shown(name))));
            }
            let target = shown(names::TARGET);
            if target != Value::Undefined {
                members.push(("questTargetID", target));
            }
            lines.push(rows::create(movie, members));
        }
        rows::replace(movie, list, lines);
    }
}

/// Follows a quest, or ceases to, if it still goes on as the movie knows it.
fn toggle(quest: FormId, instance: u32, journal: &mut impl Follow) {
    if journal.forms().quests.get(quest).is_none() {
        return;
    }
    let course = journal.course(quest);
    if course.instance == instance && course.is_running && !course.is_completed {
        journal.follow(quest, !course.is_followed);
    }
}

impl<E: Host + Follow> Part<E> for QuestsPage {
    fn group(&self) -> Group {
        Group::Quests
    }

    fn show(&mut self, info: &Object, reach: &mut Reach<'_, E>) {
        Self::write(&reach.engine.pipboy().tree, info, reach.movie);
    }

    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        match (function, arguments) {
            ("onQuestSelection", [Value::Object(list), Value::Object(quest), menu]) => {
                let words = Words::new(reach.engine.forms());
                Self::write_objectives(&reach.engine.pipboy().tree, quest, list, &words, reach.movie);
                if let Value::Object(menu) = menu {
                    // The menu waits for this answer, so nobody hears what the movie asks meanwhile.
                    reach.movie.invoke(menu, "onObjectivesReady", &[], &mut Nobody);
                }
            }
            ("SetQuestActive", [Value::Object(quest)]) => {
                let [id, instance] = ["formID", "instance"].map(|name| reach.movie.member(quest, name).unsigned());
                toggle(FormId(id), instance, reach.engine);
            }
            _ => {}
        }
        Value::Undefined
    }
}
