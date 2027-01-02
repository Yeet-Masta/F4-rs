//! Shows variables and properties of scripts.

use std::collections::BTreeMap;

use f4_core::{name::Name, wildcard};
use f4_script::{Handle, ObjectId, Value, class::Parents};

use super::{ScriptHost, family, words};

/// What somebody wants to see: scripts and variables with names like these, or all where there is none.
struct Wanted {
    scripts: Option<String>,
    variables: Option<String>,
}

impl Wanted {
    /// Takes `script.variable` or only `variable` apart. Each part is looked for anywhere in a name.
    fn new(text: &str) -> Self {
        let (scripts, variables) = text.split_once('.').unwrap_or(("", text));
        Self { scripts: anywhere(scripts), variables: anywhere(variables) }
    }
}

/// A pattern for names that have a text in them. A text that begins or ends with `*` or `?` stays so there.
fn anywhere(text: &str) -> Option<String> {
    let is_open = |letter: Option<char>| matches!(letter, Some('*' | '?'));
    let star = |is_there: bool| if is_there { "" } else { "*" };
    let (first, last) = (is_open(text.chars().next()), is_open(text.chars().next_back()));
    (!text.is_empty()).then(|| format!("{}{text}{}", star(first), star(last)))
}

fn fits(name: &str, pattern: Option<&String>) -> bool {
    pattern.is_none_or(|pattern| wildcard::matches(name, pattern))
}

/// The lines about the scripts on something, below a `heading`. `wanted` can be `script.variable`, with `*` and `?`, or
/// only the variable.
pub fn variables_on(scripts: &mut dyn ScriptHost, handle: Handle, wanted: &str, heading: &[&str]) -> Vec<String> {
    let wanted = Wanted::new(wanted);
    let mut lines: Vec<String> = Vec::new();
    let mut has_found = false;
    for object in scripts.machine().objects_on(handle).to_vec() {
        let Some(class) = scripts.machine().class_of(object) else { continue };
        if fits(&class, wanted.scripts.as_ref()) {
            let (found, about) = object_lines(scripts, object, class, wanted.variables.as_ref());
            lines.extend(about);
            has_found |= found;
        }
    }
    if !has_found {
        let is_filtered = wanted.scripts.is_some() || wanted.variables.is_some();
        lines.push(if is_filtered { "No matches found" } else { "No papyrus scripts attached" }.to_owned());
    }
    heading.iter().map(|&line| line.to_owned()).chain(lines).collect()
}

/// A variable with its type and whether it ever changes.
struct Shown {
    text: String,
    is_list: bool,
    is_const: bool,
}

/// All variables of an object by their names, in the order of the alphabet.
fn variables_of(scripts: &dyn ScriptHost, object: ObjectId, family: &[Name]) -> BTreeMap<String, (Name, Shown)> {
    let machine = scripts.machine();
    let shown = |(name, value): (Name, Value)| {
        let about = family.iter().find_map(|&class| machine.about(class)?.variable(name));
        let kind = about.as_ref().map(|about| &about.kind);
        let shown = Shown {
            text: words::shown(scripts, &value, kind),
            is_list: matches!(kind, Some(f4_script::ValueType::List(_))),
            is_const: about.as_ref().is_some_and(|about| about.is_const),
        };
        (name.to_lowercase(), (name, shown))
    };
    machine.variables(object).into_iter().map(shown).collect()
}

fn variable_line(name: Name, variable: &Shown) -> String {
    let (list, constant) = (if variable.is_list { "[]" } else { "" }, if variable.is_const { " const" } else { "" });
    format!("\t\t{name}{list}{constant} = {}", variable.text)
}

/// The lines about a script, and whether there was anything to show.
fn object_lines(
    scripts: &mut dyn ScriptHost,
    object: ObjectId,
    class: Name,
    wanted: Option<&String>,
) -> (bool, Vec<String>) {
    let family = family(scripts, class);
    let scripts = &*scripts;
    let mut variables = variables_of(scripts, object, &family);
    let machine = scripts.machine();
    let state = machine.state(object).map_or_else(String::new, |state| state.to_string());

    let properties = property_lines(scripts, &family, wanted, &mut variables);
    let others: Vec<_> = variables.values().filter(|(name, _)| fits(name, wanted)).collect();
    let others: Vec<_> = others.into_iter().map(|(name, variable)| variable_line(*name, variable)).collect();
    let has_found = !properties.is_empty() || !others.is_empty();

    let mut lines = Vec::new();
    if wanted.is_some() && !has_found {
        return (false, lines);
    }
    lines.push(format!("{class}:"));
    if wanted.is_none() {
        // The timers of a script are not listed, as nobody can ask for them yet.
        lines.push(format!("\tScript state = \"{state}\""));
    }
    if properties.is_empty() && wanted.is_none() {
        lines.push("\tNo auto properties".to_owned());
    }
    lines.extend(properties);
    if wanted.is_none() || !others.is_empty() {
        lines.push("\tVariables:".to_owned());
    }
    if wanted.is_none() && others.is_empty() {
        lines.push("\t\tNo variables".to_owned());
    }
    lines.extend(others);
    (has_found, lines)
}

/// The properties that are nothing but a variable, by their groups. Those in no group come last. Their variables are
/// taken away from the others.
fn property_lines(
    scripts: &dyn ScriptHost,
    family: &[Name],
    wanted: Option<&String>,
    variables: &mut BTreeMap<String, (Name, Shown)>,
) -> Vec<String> {
    let machine = scripts.machine();
    let Some(about) = family.first().and_then(|&class| machine.about(class)) else { return Vec::new() };
    let mut groups = about.property_groups(Parents::First);
    groups.sort_by_key(|group| group.name.is_empty());
    let mut lines = Vec::new();
    for group in groups {
        let mut found = Vec::new();
        for name in group.properties.into_iter().filter(|name| fits(name, wanted)) {
            // The compiler gives the variable of such a property this name, and no other variable one like it.
            if let Some((_, variable)) = variables.remove(&format!("::{}_var", name.to_lowercase())) {
                found.push(variable_line(name, &variable));
            }
        }
        if !found.is_empty() {
            let name = if group.name.is_empty() { "Ungrouped Auto Properties" } else { &group.name };
            lines.push(format!("\t{name}:"));
            lines.extend(found);
        }
    }
    lines
}
