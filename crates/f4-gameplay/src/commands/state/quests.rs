//! Commands about quests.

use f4_forms::{
    FormId, Forms,
    alias::{Alias, AliasKind},
    quest::Quest,
};
use f4_script::{
    Handle,
    console::{Call, World as _},
};

use super::{form, named, say, search::name_of, text, whole};
use crate::{
    commands::{Running, answers::Knowledge, scripts::printing},
    quests::{
        Quests, Start, State, Surroundings,
        event::{Event, EventKind, Told},
        flags::QuestFlags,
    },
};

/// How far a quest is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Progress {
    /// It does not go on.
    Stopped,
    /// It waits for the scripts of its first or last stages.
    WaitsForStage,
    /// What its aliases stand for is being loaded.
    Loads,
    /// It goes on.
    Runs,
}

impl Progress {
    fn of(quest: FormId, quests: &mut Quests) -> Self {
        let Some(state) = quests.get(quest) else { return Self::Stopped };
        if state.flags.contains(QuestFlags::WAITS_FOR_STAGE) {
            Self::WaitsForStage
        } else if !state.is_enabled() {
            Self::Stopped
        } else if quests.start(quest) == Start::Begins {
            // Wanting a quest to begin that is enabled changes nothing, and tells how far it is.
            Self::Loads
        } else {
            Self::Runs
        }
    }

    /// What the console calls it.
    fn name(self) -> &'static str {
        match self {
            Self::Stopped => "Stopped",
            Self::WaitsForStage => "Waiting For Stage",
            Self::Loads => "Waiting For Promotion",
            Self::Runs => "Running",
        }
    }
}

/// The name of a quest for the player.
fn title(quest: &Quest) -> &str {
    quest.title.as_deref().unwrap_or_default()
}

/// Lists all quests, whether they go on, and their stages.
pub(super) fn show_all(game: &mut Running<'_>) -> Option<()> {
    let quests = &mut *game.lent.quests.as_mut()?.quests;
    let mut lines = Vec::new();
    for quest in &game.engine.forms.quests {
        let stage = quests.get(quest.id).map_or(0, State::stage);
        let is_on = Progress::of(quest.id, quests) == Progress::Runs;
        let name = name_of(quest.name);
        lines.push(format!("{name} ({}) -- Stage {stage}", if is_on { "On" } else { "Off" }));
    }
    game.lines.extend(lines);
    Some(())
}

/// Shows the variables of a quest's scripts. If one does not ask for certain ones, also its aliases and how far it is.
pub(super) fn show_state(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    const HEADING: &str = "--- Papyrus ---------------------------------";

    let Some(quest) = form(call, 0) else { return Some(()) };
    let wanted = text(call, 1);
    if !wanted.is_empty() && game.lent.scripts.is_none() {
        return None;
    }
    let (priority, quests) = {
        let record = game.engine.forms.quests.get(quest)?;
        (record.data.priority, &mut *game.lent.quests.as_mut()?.quests)
    };
    let (progress, state) = (Progress::of(quest, quests), quests.get(quest)?);
    let (flags, stage) = (state.flags, state.stage());

    match game.lent.scripts.as_deref_mut() {
        Some(scripts) => game.lines.extend(printing::variables_on(scripts, Handle::Form(quest), wanted, &[HEADING])),
        None => say(game, "Scripts are not there yet.")?,
    }
    if !wanted.is_empty() {
        return Some(());
    }
    print_aliases(game, quest)?;
    let is_enabled = if flags.contains(QuestFlags::ENABLED) { "Yes" } else { "No" };
    let is_dormant = if flags.contains(QuestFlags::DORMANT) { " (Dormant)" } else { "" };
    for line in [
        "--- Quest state -----------------------------".to_owned(),
        format!("Enabled?\t\t\t{is_enabled}{is_dormant}"),
        format!("State:\t\t\t{}", progress.name()),
        format!("Current stage:\t{stage}"),
        format!("Priority:\t\t{priority}"),
    ] {
        game.print(&line);
    }
    Some(())
}

/// Shows what the aliases of a quest stand for.
pub(super) fn show_aliases(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    match form(call, 0) {
        Some(quest) => print_aliases(game, quest),
        None => Some(()),
    }
}

fn print_aliases(game: &mut Running<'_>, quest: FormId) -> Option<()> {
    let state = game.lent.quests.as_ref()?.quests.get(quest)?;
    let form = game.engine.forms.quests.get(quest)?;
    let (name, record) = (name_of(form.name), &form.data);
    let mut lines = vec![format!("- {} Aliases for quest '{name}' ({quest})-", record.aliases.len())];
    for alias in &record.aliases {
        lines.extend(alias_lines(game, state, record, alias));
    }
    game.lines.extend(lines);
    Some(())
}

/// A form in a line: its name in quotes, and its number in brackets.
fn quoted(game: &Running<'_>, form: FormId) -> String {
    format!("'{}' ({form})", Knowledge::name(game, form))
}

/// What an alias stands for, in a line for each thing.
fn alias_lines(game: &Running<'_>, state: &State, record: &Quest, alias: &Alias) -> Vec<String> {
    let name = alias.name.as_deref().unwrap_or_default();
    let shown = |form: Option<FormId>| form.map_or_else(|| "NONE".to_owned(), |form| quoted(game, form));
    match alias.kind {
        AliasKind::Reference => vec![format!("REF '{name}'-> {}", shown(state.reference(record, alias.number)))],
        AliasKind::References(_) => match state.references(record, alias.number) {
            [] => vec![format!("REF COLL '{name}' -> NONE")],
            references => {
                let references = references.iter().enumerate();
                references.map(|(place, &one)| format!("REF COLL '{name}' {place} -> {}", shown(Some(one)))).collect()
            }
        },
        AliasKind::Location => vec![format!("LOC '{name}'-> {}", shown(state.place(alias.number)))],
    }
}

/// Empties all aliases of a quest.
pub(super) fn clear_aliases(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    let forms = &game.engine.forms;
    let lent = game.lent.quests.as_mut()?;
    if let Some(quest) = form(call, 0) {
        let mut with = Surroundings { forms, world: &mut *lent.world, random: &mut *lent.random };
        lent.quests.clear_aliases(quest, &mut with);
    }
    Some(())
}

/// Shows the entries of the journal about quests that are finished, or about those that are not, without the newest one
/// of each quest.
pub(super) fn show_log(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    entries_of(game, whole(call, 0).unwrap_or_default() != 0)
}

fn entries_of(game: &mut Running<'_>, wants_completed: bool) -> Option<()> {
    let quests = &*game.lent.quests.as_ref()?.quests;
    let (mut seen, mut entries) = (Vec::new(), Vec::new());
    for entry in quests.journal.entries() {
        let is_completed = quests.get(entry.quest).is_some_and(|quest| quest.flags.contains(QuestFlags::COMPLETED));
        if is_completed != wants_completed {
            continue;
        }
        // This looks as if the original wanted only the newest entry of each quest. It shows all but that one.
        if seen.contains(&entry.quest) {
            entries.push(entry);
        } else {
            seen.push(entry.quest);
        }
    }
    let lines = entry_lines(&game.engine.forms, entries.into_iter().rev());
    game.lines.extend(lines);
    Some(())
}

/// Shows all entries of the journal about a quest, or those that [`show_log`] shows if there is none.
pub(super) fn show_full_log(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    let Some(quest) = form(call, 0) else { return entries_of(game, false) };
    let quests = &*game.lent.quests.as_ref()?.quests;
    let mut entries: Vec<_> = quests.journal.entries().filter(|entry| entry.quest == quest).collect();
    entries.reverse();
    let lines = entry_lines(&game.engine.forms, entries);
    game.lines.extend(lines);
    Some(())
}

/// The quest and the text of entries. The tags in them stay as they are.
fn entry_lines(forms: &Forms, entries: impl IntoIterator<Item = crate::quests::journal::Entry>) -> Vec<String> {
    /// How many bytes of a text are shown.
    const LONGEST: usize = 259;
    const SEPARATOR: &str = "------------------------------------------------";

    let mut lines = Vec::new();
    for entry in entries {
        let Some(quest) = forms.quests.get(entry.quest) else { continue };
        let stage = quest.data.stages.iter().find(|stage| stage.number == entry.stage);
        let text = stage.and_then(|stage| stage.entries.get(usize::from(entry.number))?.text.as_deref());
        let text = text.unwrap_or_default();
        let text = &text[..text.floor_char_boundary(LONGEST)];
        lines.extend([SEPARATOR, title(&quest.data), text].map(str::to_owned));
    }
    lines
}

/// Lists to what the markers of quests lead.
pub(super) fn show_targets(game: &mut Running<'_>) -> Option<()> {
    let quests = &*game.lent.quests.as_ref()?.quests;
    let mut lines = Vec::new();
    for quest in &game.engine.forms.quests {
        let targets = quests.journal.targets(quest.id);
        if targets.is_empty() {
            continue;
        }
        let name = name_of(quest.name);
        lines.extend([format!("Current quest: {name}"), format!("{} current targets", targets.len())]);
        let led_to = targets.iter().flat_map(|place| {
            let objective = quest.data.objectives.get(place.objective);
            let targets = objective
                .zip(quests.get(quest.id))
                .map(|(objective, state)| state.targets(&quest.data, objective.number));
            targets.and_then(|targets| targets.get(place.target)).into_iter().flatten()
        });
        for (number, &reference) in (1..).zip(led_to) {
            lines.push(format!("Target {number}:  Reference: {}", named(game, reference)));
        }
    }
    game.lines.extend(lines);
    Some(())
}

/// Tells the story that somebody talks with somebody else, so that quests can begin that wait for it.
pub(super) fn tell_of_dialogue(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    let (speaker, listener) = (call.about, form(call, 0));
    let is_actor = speaker.is_some_and(|speaker| {
        let references = &game.engine.references;
        references.key(speaker).is_some_and(|speaker| references.actor(speaker).is_some())
    });
    let lent = game.lent.quests.as_mut()?;
    let Some(speaker) = speaker.filter(|_| is_actor) else { return Some(()) };
    let place = lent.world.place_of(speaker);
    let kind = EventKind::named(*b"ADIA")?;
    lent.quests.tell(Event { kind, told: [place, Some(speaker), listener].map(Told::Form).to_vec() });
    if let Some(listener) = listener {
        let place = place.map_or_else(|| "NONE".to_owned(), |place| Knowledge::name(game, place));
        let [speaker, listener] = [speaker, listener].map(|who| Knowledge::name(game, who));
        say(game, &format!("DialogueEvent in '{place}' for '{speaker}' and '{listener}'"))?;
    }
    Some(())
}
