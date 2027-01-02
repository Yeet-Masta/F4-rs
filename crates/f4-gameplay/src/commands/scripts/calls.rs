//! Commands that run functions of scripts.

use f4_core::name::Name;
use f4_script::{
    Handle, Run, Value, ValueType,
    console::{Call, World as _},
};

use super::{
    Outcome, ScriptHost, family,
    words::{self, Scope},
};
use crate::commands::{
    Running,
    state::{form, text},
};

/// A function that somebody named.
struct Found {
    /// The class of the script on the thing, or the one that a global function belongs to.
    class: Name,
    /// What it takes.
    parameters: Vec<ValueType>,
}

/// `CallFunction`: runs a function of a script on a reference.
pub(super) fn on_reference(game: &mut Running<'_>, call: &Call<'_>) -> Option<Outcome> {
    match call.about.filter(|_| !text(call, 0).is_empty()) {
        Some(about) => run(game, call, Some(Handle::Form(about)), 0),
        None => refuse(game, "No reference selected or no function given"),
    }
}

/// `CallQuestFunction`: runs a function of a script on a quest.
pub(super) fn on_quest(game: &mut Running<'_>, call: &Call<'_>) -> Option<Outcome> {
    match form(call, 0).filter(|_| !text(call, 1).is_empty()) {
        Some(quest) => run(game, call, Some(Handle::Form(quest)), 1),
        None => refuse(game, "No quest or function given"),
    }
}

/// `CallGlobalFunction`: runs a function that needs no object.
pub(super) fn global(game: &mut Running<'_>, call: &Call<'_>) -> Option<Outcome> {
    if text(call, 0).is_empty() { refuse(game, "No function given") } else { run(game, call, None, 0) }
}

/// `AttachPapyrusScript`: puts a script on a reference, and can run a function of it.
pub(super) fn attach(game: &mut Running<'_>, call: &Call<'_>) -> Option<Outcome> {
    let (script, function) = (text(call, 0), text(call, 1));
    let Some(about) = call.about.filter(|_| !script.is_empty()) else { return refuse(game, "No reference selected") };
    let scripts = game.lent.scripts.as_deref_mut()?;
    let (class, handle) = (Name::new(script), Handle::Form(about));
    if !scripts.attach(class, handle) {
        return refuse(game, "Could not create papyrus object");
    }
    let wanted = |function| Run { target: Some(handle), class, function, arguments: Vec::new(), ticket: None };
    if function.is_empty() || scripts.run(wanted(Name::new(function))) {
        Some(Outcome::Done)
    } else {
        refuse(game, "Could not make function call")
    }
}

/// Says why a command fails.
fn refuse(game: &mut Running<'_>, line: &str) -> Option<Outcome> {
    game.print(line);
    Some(Outcome::Failed)
}

/// Runs the function that stands at a `place` among the arguments, with those behind it.
fn run(game: &mut Running<'_>, call: &Call<'_>, target: Option<Handle>, place: usize) -> Option<Outcome> {
    let scope = Scope {
        selected: call.about,
        quest: game.lent.scope_quest.as_deref().copied().flatten(),
        references: &game.engine.references,
        forms: &game.engine.forms,
    };
    let scripts = game.lent.scripts.as_deref_mut()?;
    // What stands before the last point would be the class. Classes of mods have no points in their names.
    let (script, function) = text(call, place).split_once('.').unwrap_or(("", text(call, place)));
    let function = Name::new(function);
    let found = match target {
        Some(handle) => find_on(scripts, handle, script, function),
        None => find_global(scripts, script, function),
    };
    let found = match found {
        Ok(found) => found,
        Err(line) => return refuse(game, &line),
    };
    let (mut arguments, mut problems) = (Vec::with_capacity(found.parameters.len()), Vec::new());
    let mut is_called = true;
    for (index, kind) in found.parameters.iter().enumerate() {
        let value = words::value(scripts, text(call, place + 1 + index), kind, &scope);
        // As in the original, only the last argument decides whether the function runs. It gets nothing for the others
        // that are wrong.
        is_called = value.is_ok();
        arguments.push(value.unwrap_or_else(|problem| {
            problems.push(format!("Function {function} parameter {} failed conversion - {problem}", index + 1));
            Value::None
        }));
    }
    if is_called && !scripts.run(Run { target, class: found.class, function, arguments, ticket: None }) {
        problems.push(format!("Failed calling function {function} for unknown reasons"));
    }
    game.lines.extend(problems);
    Some(is_called.into())
}

/// Finds a function of a script on something, by the name of the script or among all of them.
fn find_on(scripts: &mut dyn ScriptHost, handle: Handle, script: &str, function: Name) -> Result<Found, String> {
    let mut classes: Vec<_> =
        scripts.machine().objects_on(handle).iter().filter_map(|&object| scripts.machine().class_of(object)).collect();
    if script.is_empty() {
        let mut found = classes.into_iter().filter_map(|class| method(scripts, class, function));
        let first =
            found.next().ok_or_else(|| format!("No script attached to object contains a function {function}"))?;
        return match found.next() {
            None => Ok(first),
            Some(_) => Err(format!(
                "Found multiple scripts containing function {function}, please disambiguate using \"script.function\" \
                 syntax"
            )),
        };
    }
    let wanted = Name::new(script);
    classes.retain(|&class| family(scripts, class).contains(&wanted));
    let class = classes.first().ok_or_else(|| format!("No script named {script} is attached to the object"))?;
    method(scripts, *class, function)
        .ok_or_else(|| format!("Function {function} not found on script {script} attached to object"))
}

/// A function of a class or of one that it extends. What it does only in some state does not count.
fn method(scripts: &mut dyn ScriptHost, class: Name, function: Name) -> Option<Found> {
    let family = family(scripts, class);
    let machine = scripts.machine();
    let about = family.into_iter().find_map(|class| machine.about(class)?.method(Name::new(""), function))?;
    Some(Found { class, parameters: about.parameters.into_iter().map(|(_, kind)| kind).collect() })
}

fn find_global(scripts: &mut dyn ScriptHost, script: &str, function: Name) -> Result<Found, String> {
    if script.is_empty() {
        let line = "Global function call must have a script name in front of it using \"script.function\" syntax";
        return Err(line.to_owned());
    }
    let class = Name::new(script);
    if !scripts.link(class) {
        return Err(format!("Unknown script {script}"));
    }
    let about = scripts.machine().about(class).and_then(|about| about.global(function));
    let about = about.ok_or_else(|| format!("Script {script} does not contain a global function {function} "))?;
    Ok(Found { class, parameters: about.parameters.into_iter().map(|(_, kind)| kind).collect() })
}
