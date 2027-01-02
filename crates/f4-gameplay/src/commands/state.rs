//! Commands that show or change what the game knows.
//!
//! | Module | Commands |
//! |---|---|
//! | [`search`] | Look for commands, global variables and forms |
//! | [`quests`] | Show quests, their aliases, entries and targets |
//! | [`controls`] | Give the player back what scripts forbid |
//!
//! Some of them need a part of the game that is not in [`Engine`](crate::Engine). Whoever has it lends it as [`Lent`].
//! Without it, the command says that it is not there yet.

pub mod controls;
pub mod quests;
pub mod search;

use f4_core::random::Random;
use f4_forms::{FormId, Link};
use f4_script::console::{Argument, Call, Commands, World as _};
use f4_world::places::LocationLinks;

use super::{Running, scripts::ScriptHost};
use crate::quests::{Quests, World};
use controls::Controls;

/// Parts of the game that [`Engine`](crate::Engine) does not have, for the commands that need them.
#[derive(Default)]
pub struct Lent<'g> {
    /// All commands, which `help` lists.
    pub commands: Option<&'g Commands>,
    /// The quests.
    pub quests: Option<LentQuests<'g>>,
    /// The scripts.
    pub scripts: Option<&'g mut dyn ScriptHost>,
    /// The quest whose aliases one can name without it. It has to be kept from one line to the next.
    pub scope_quest: Option<&'g mut Option<FormId>>,
    /// Which locations scripts have linked.
    pub location_links: Option<&'g LocationLinks>,
    /// What scripts forbid the player to do.
    pub controls: Option<&'g mut dyn Controls>,
}

/// The quests, with what they ask the rest of the game.
pub struct LentQuests<'g> {
    /// How they are.
    pub quests: &'g mut Quests,
    /// What they ask.
    pub world: &'g mut dyn World,
    /// Dice.
    pub random: &'g mut Random,
}

/// Carries out a command, and gives back the value that it has in an expression, or nothing if it fails.
pub fn carry_out(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let is_known = match &*call.command.name {
        "Help" => search::help(game, call),
        "FindForm" => search::find_form(game, call),
        "ShowGlobalVars" => search::show_globals(game),
        "DumpFormList" => search::show_form_list(game, call),
        "ShowQuests" => quests::show_all(game),
        "ShowQuestVars" => quests::show_state(game, call),
        "ShowQuestAliases" => quests::show_aliases(game, call),
        "ClearQuestAliases" => quests::clear_aliases(game, call),
        "ShowQuestLog" => quests::show_log(game, call),
        "ShowFullQuestLog" => quests::show_full_log(game, call),
        "ShowQuestTargets" => quests::show_targets(game),
        "SendDialogueEvent" => quests::tell_of_dialogue(game, call),
        "SetConsoleScopeQuest" => set_scope_quest(game, call),
        "ShowLinkedLocations" => show_linked_locations(game, call),
        "ForceEnablePlayerControls" => controls::force(game, call),
        "ResetForceEnabledPlayerControls" => controls::end_force(game),
        "ResetInputEnableLayer" => controls::reset_layer(game, call),
        "SetSSRBlendingPower" => set_reflections(game, call, "fSSLRBlendingPower", "Blending", 4),
        "SetSSRVerticalAlignmentPower" => {
            set_reflections(game, call, "fSSLRVerticalAlignmentPower", "Vertical Alignment", 4)
        }
        // The original shows more digits of this one.
        "SetSSRVerticalBlurPower" => set_reflections(game, call, "fSSLRVerticalBlurPower", "Vertical Blur", 6),
        "SetSSRVerticalStretchingPower" => {
            set_reflections(game, call, "fSSLRVerticalStretchingPower", "Vertical Stretching", 4)
        }
        "RefreshINI" => refresh_settings(game),
        "SaveIniFiles" => save_settings(game),
        "SetConsoleOuputFile" => {
            say_output_file(game, call);
            Some(())
        }
        "ToggleCombatStats" => say(game, "Command removed. Use TDT and switch to COMBAT INFO page."),
        "SetTargetDOF" => say(game, "This function is no longer supported"),
        "SetTargetFalloff" if call.about.is_none() => say(game, "No Reference Selected"),
        "SetTargetFalloff"
        | "PrintQuestSceneInfo"
        | "SetDebugQuest"
        | "SetQuestAliasLogging"
        | "SetSceneForDebug"
        | "DebugCombat"
        | "ToggleCombatDebug" => say(game, &format!("{} does nothing in the released game.", call.command.name)),
        "UpdateGodraySettings" => {
            say(game, "There are no such settings here: they are for a library by NVIDIA that draws god rays.")
        }
        _ => None,
    };
    match is_known {
        Some(()) => Some(0.0),
        None => game.not_there_yet(call),
    }
}

/// Prints a line, which is all that some commands do.
fn say(game: &mut Running<'_>, line: &str) -> Option<()> {
    game.print(line);
    Some(())
}

/// The number of the form that somebody typed in this place, if they typed one.
pub(super) fn form(call: &Call<'_>, place: usize) -> Option<FormId> {
    match call.arguments.get(place)? {
        Argument::Form(found) => Some(found.id),
        _ => None,
    }
}

/// The text in this place, or an empty one.
pub(super) fn text<'a>(call: &Call<'a>, place: usize) -> &'a str {
    match call.arguments.get(place) {
        Some(Argument::Text(text)) => text,
        _ => "",
    }
}

/// The whole number in this place, if somebody typed one.
fn whole(call: &Call<'_>, place: usize) -> Option<i32> {
    match call.arguments.get(place)? {
        Argument::Whole(number) => Some(*number),
        _ => None,
    }
}

/// A form in a line: its name, and its number in brackets.
pub(super) fn named(game: &Running<'_>, form: FormId) -> String {
    format!("{} ({form})", super::answers::Knowledge::name(game, form))
}

/// Chooses the quest whose aliases one can name without it, or none.
fn set_scope_quest(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    let quest = form(call, 0);
    **game.lent.scope_quest.as_mut()? = quest;
    let chosen = quest.map_or_else(|| "EMPTY".to_owned(), |quest| named(game, quest));
    say(game, &format!("Console Scope Quest >> {chosen}"))
}

/// Lists the locations that one gets to from a location by links with a keyword.
fn show_linked_locations(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    let links = game.lent.location_links?;
    let (Some(location), Some(keyword)) = (form(call, 0), form(call, 1)) else { return Some(()) };
    let keyword_name = super::answers::Knowledge::name(game, keyword);
    say(game, &format!("{} under {keyword_name}:", named(game, location)));
    let linked = links.reachable(Link::new(location), Link::new(keyword));
    if linked.is_empty() {
        return say(game, "NONE");
    }
    for location in linked {
        say(game, &format!("-{}", named(game, location.id)));
    }
    Some(())
}

/// Changes a setting for how things are reflected by what is on the screen, and shows it with so many digits.
fn set_reflections(game: &mut Running<'_>, call: &Call<'_>, setting: &str, what: &str, digits: usize) -> Option<()> {
    let Some(&Argument::Number(power)) = call.arguments.first() else { return Some(()) };
    let answer = game.files.set_ini_setting(&format!("{setting}:SSLR"), &power.to_string());
    if answer.iter().any(|line| line.ends_with("NOT FOUND")) {
        return None;
    }
    say(game, &format!("Setting SSR {what} Power to {power:.digits$}"))
}

/// Reads the files with settings again.
fn refresh_settings(game: &mut Running<'_>) -> Option<()> {
    match game.files.refresh_settings()? {
        Ok(()) => say(game, "The in-game settings have been refreshed from the Fallout4.ini file."),
        Err(problem) => say(game, &format!("The settings could not be read: {problem}")),
    }
}

/// Writes the settings into their files. As in the original, it says nothing if that works.
fn save_settings(game: &mut Running<'_>) -> Option<()> {
    match game.files.save_settings()? {
        Ok(()) => Some(()),
        Err(problem) => say(game, &format!("The settings could not be saved: {problem}")),
    }
}

/// Says to which file the console writes. The released game does not write one.
fn say_output_file(game: &mut Running<'_>, call: &Call<'_>) {
    let file = text(call, 0);
    let is_on = !file.is_empty() && !file.starts_with('0');
    let goal = if is_on { format!("'{file}'") } else { "OUTPUT_DISABLED".to_owned() };
    game.print(&format!("SetConsoleOutputFilename >> {goal}"));
}
