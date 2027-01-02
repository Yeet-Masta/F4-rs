//! Questions about variables of scripts.

use f4_ai::conditions::{
    ParameterKind::{Form, Text},
    Question,
};
use f4_forms::{Any, Link, quest::Quest};
use f4_script::Value;
use f4_world::ReferenceKey;

use super::{Function, Player, form, one, text, truth, two};

/// What these questions have to know.
pub trait Scripts: Player {
    /// For what a script is, if it exists and is for something that conditions can ask about.
    fn owner_of_script(&self, script: &str) -> Option<ScriptOwner>;

    /// Whether something has a script, or one that is based on it.
    fn has_script(&self, holder: Holder, script: &str) -> bool;

    /// Whether a script has a variable with this name. The name of a property is not that of its variable, which begins
    /// with `::`.
    fn has_variable(&self, script: &str, variable: &str) -> bool;

    /// What is in a variable of a script that something has. Nothing if it does not have the script.
    fn variable(&self, holder: Holder, script: &str, variable: &str) -> Option<Value>;

    /// The scripts that a form has and that conditions may look into, as their flag `Conditional` says. In the order
    /// in which the game finds them.
    fn conditional_scripts(&self, form: Link<Any>) -> Vec<String>;

    /// The aliases of a quest that a reference fills.
    fn aliases_of(&self, reference: ReferenceKey, quest: Link<Quest>) -> Vec<u32>;
}

/// For what a script is, by the type from which it is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScriptOwner {
    /// Something in the world: `ObjectReference`.
    Reference,
    /// An alias of a quest: `ReferenceAlias`.
    Alias,
}

/// What has a script.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Holder {
    /// Something in the world.
    Reference(ReferenceKey),
    /// An alias of a quest, with its number.
    Alias(Link<Quest>, u32),
    /// A form, such as a quest.
    Form(Link<Any>),
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Scripts>(id: u16) -> Option<Function<W>> {
    Some(match id {
        629 => Function::<W>::asked("GetVMQuestVariable", |world, question| {
            form(question, 0)
                .zip(text(question, 1))
                .and_then(|(quest, variable)| variable_of_form(world, quest, variable))
                .unwrap_or(0.0)
        })
        .with(two(Form, Text))
        .without_subject(),
        659 => Function::<W>::whether_asked("HasVMScript", |world, question| {
            let asked = question.subject.zip(text(question, 0));
            asked.is_some_and(|(whose, script)| {
                find(world, question, whose, script, |holder| world.has_script(holder, script).then_some(())).is_some()
            })
        })
        .with(one(Text)),
        660 => Function::<W>::asked("GetVMScriptVariable", |world, question| {
            variable_of_reference(world, question).unwrap_or(0.0)
        })
        .with(two(Text, Text))
        .without_subject(),
        _ => return None,
    })
}

/// A value as a number. What is none counts as 0.
fn as_number(value: &Value) -> f32 {
    match *value {
        Value::Integer(value) => value as f32,
        Value::Number(value) => value,
        Value::Bool(value) => truth(value),
        Value::None | Value::Object { .. } | Value::Text(_) | Value::Struct { .. } | Value::List(_) => 0.0,
    }
}

/// What is in a variable, as a number, if the script has one with this name.
///
/// As in the original, 0 is also the answer if only the script is missing. Whoever looks further does not do it then:
/// of something in two aliases, the script of the second one is not found.
fn look_into(world: &impl Scripts, holder: Holder, script: &str, variable: &str) -> Option<f32> {
    world
        .has_variable(script, variable)
        .then(|| world.variable(holder, script, variable).as_ref().map_or(0.0, as_number))
}

/// What is in a variable of the first script of a form that has one with this name.
fn variable_of_form(world: &impl Scripts, whose: Link<Any>, variable: &str) -> Option<f32> {
    let scripts = world.conditional_scripts(whose);
    scripts.iter().find_map(|script| look_into(world, Holder::Form(whose), script, variable))
}

fn variable_of_reference(world: &impl Scripts, question: &Question<'_>) -> Option<f32> {
    let (script, variable) = (text(question, 0)?, text(question, 1)?);
    find(world, question, question.subject?, script, |holder| {
        // Without a name, the original only looks whether the script is there.
        if variable.is_empty() {
            world.has_script(holder, script).then_some(0.0)
        } else {
            look_into(world, holder, script, variable)
        }
    })
}

/// Looks where the script of a reference can be: at itself, or at one of its aliases in the quest of the conditions.
fn find<T>(
    world: &impl Scripts,
    question: &Question<'_>,
    whose: ReferenceKey,
    script: &str,
    look: impl Fn(Holder) -> Option<T>,
) -> Option<T> {
    match world.owner_of_script(script)? {
        ScriptOwner::Reference => look(Holder::Reference(whose)),
        ScriptOwner::Alias => {
            let quest = question.scope.quest?;
            world.aliases_of(whose, quest).into_iter().find_map(|alias| look(Holder::Alias(quest, alias)))
        }
    }
}
