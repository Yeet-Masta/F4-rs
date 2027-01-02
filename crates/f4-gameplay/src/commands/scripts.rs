//! Commands that show or change scripts.
//!
//! | Module | Commands |
//! |---|---|
//! | [`calls`] | Run a function, or put a script on something |
//! | [`words`] | What the words behind a function mean for its parameters, and values as text |
//! | [`printing`] | Variables and properties, for commands that show them |

pub mod calls;
pub mod printing;
pub mod words;

use f4_core::name::Name;
use f4_script::{
    Handle, Machine, ObjectId, Run, Value, ValueType,
    console::{Call, World as _},
};

use super::{
    Running,
    state::{form, text},
};
use crate::scripts::frame::{Host, Scripts};

/// The scripts of the running game, as commands see them. [`Together`] is the usual one.
pub trait ScriptHost {
    /// What runs them.
    fn machine(&self) -> &Machine;

    /// Gets the script of a class. Returns whether there is one that can be used.
    fn link(&mut self, class: Name) -> bool;

    /// What a class extends.
    fn parent(&mut self, class: Name) -> Option<Name>;

    /// What scripts call something.
    fn describe(&self, handle: Handle) -> String;

    /// Whether something is of a class of the game, or nothing if the class is one of a script.
    fn is_kind(&self, handle: Handle, class: Name) -> Option<bool>;

    /// Puts a new script on something. Returns whether there is such a script.
    fn attach(&mut self, class: Name, handle: Handle) -> bool;

    /// Begins to run a function. Returns whether there is one.
    fn run(&mut self, run: Run) -> bool;

    /// Changes a property, if others can change it.
    fn set_property(&mut self, object: ObjectId, property: Name, value: Value);

    /// Writes into the log of scripts what all of them do.
    fn describe_stacks(&mut self);
}

/// The scripts, and the game that they work on.
pub struct Together<'a, E> {
    /// The scripts.
    pub scripts: &'a mut Scripts<E>,
    /// The game.
    pub engine: &'a mut E,
}

impl<E: Host> ScriptHost for Together<'_, E> {
    fn machine(&self) -> &Machine {
        &self.scripts.machine
    }

    fn link(&mut self, class: Name) -> bool {
        self.scripts.machine.link(self.engine, class)
    }

    fn parent(&mut self, class: Name) -> Option<Name> {
        let script = self.engine.script(class).ok()?;
        let object = script.objects.iter().find(|object| object.name == class)?;
        Some(object.parent).filter(|parent| !parent.is_empty())
    }

    fn describe(&self, handle: Handle) -> String {
        self.engine.describe(Some(handle))
    }

    fn is_kind(&self, handle: Handle, class: Name) -> Option<bool> {
        self.engine.is_kind(handle, class)
    }

    fn attach(&mut self, class: Name, handle: Handle) -> bool {
        let machine = &mut self.scripts.machine;
        let Some(object) = machine.create(self.engine, class) else { return false };
        machine.bind(object, handle);
        true
    }

    fn run(&mut self, run: Run) -> bool {
        self.scripts.machine.run(self.engine, run)
    }

    fn set_property(&mut self, object: ObjectId, property: Name, value: Value) {
        let Scripts { machine, natives, .. } = &mut *self.scripts;
        // The original does not say either that others cannot change it.
        _ = machine.set_property(natives, self.engine, object, property, value);
    }

    fn describe_stacks(&mut self) {
        self.scripts.machine.describe_stacks(self.engine);
    }
}

/// A class and all that it extends, which begins with the class itself.
fn family(scripts: &mut dyn ScriptHost, class: Name) -> Vec<Name> {
    let mut family = vec![class];
    while let Some(parent) = family.last().and_then(|&class| scripts.parent(class))
        && !family.contains(&parent)
    {
        family.push(parent);
    }
    family
}

/// What became of a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Done,
    /// It did not work, and the lines behind it do not run.
    Failed,
}

impl From<bool> for Outcome {
    fn from(is_done: bool) -> Self {
        if is_done { Self::Done } else { Self::Failed }
    }
}

/// Carries out a command, and gives back the value that it has in an expression, or nothing if it fails.
pub fn carry_out(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let outcome = match &*call.command.name {
        "CallFunction" => calls::on_reference(game, call),
        "CallQuestFunction" => calls::on_quest(game, call),
        "CallGlobalFunction" => calls::global(game, call),
        "AttachPapyrusScript" => calls::attach(game, call),
        "SetPapyrusVar" => {
            let changed = call.about.map_or(Some(()), |about| set_property(game, call, Handle::Form(about), 0));
            changed.map(|()| Outcome::Done)
        }
        "SetPapyrusQuestVar" => {
            let changed = form(call, 0).map_or(Some(()), |quest| set_property(game, call, Handle::Form(quest), 1));
            changed.map(|()| Outcome::Done)
        }
        "DumpPapyrusStacks" => game.lent.scripts.as_deref_mut().map(|scripts| {
            scripts.describe_stacks();
            Outcome::Done
        }),
        "StartPapyrusFormProfile" | "StopPapyrusFormProfile" if form(call, 0).is_none() => {
            game.print("Can't profile a nullptr object");
            Some(Outcome::Done)
        }
        "StartPapyrusScriptProfile"
        | "StopPapyrusScriptProfile"
        | "StartPapyrusFormProfile"
        | "StopPapyrusFormProfile"
        | "StartPapyrusStackRootProfile"
        | "StopPapyrusStackRootProfile"
        | "TogglePapyrusGlobalProfiler" => {
            game.print("Papyrus profiling is disabled - profile request ignored");
            Some(Outcome::Done)
        }
        _ => None,
    };
    match outcome {
        Some(Outcome::Done) => Some(0.0),
        Some(Outcome::Failed) => None,
        None => game.not_there_yet(call),
    }
}

/// Changes a property of the first script on something that has one with this name. `place` is where the name stands
/// among the arguments, and the value is behind it.
///
/// Properties that are things of the game, lists or structs stay as they are.
fn set_property(game: &mut Running<'_>, call: &Call<'_>, handle: Handle, place: usize) -> Option<()> {
    /// From here on, a name is not looked at. The variables of older scripts ended like this.
    const ENDING: &str = "_var";

    let scripts = game.lent.scripts.as_deref_mut()?;
    let (name, value) = (text(call, place), text(call, place + 1));
    if name.is_empty() || value.is_empty() {
        return Some(());
    }
    let name = Name::new(name.split(ENDING).next().unwrap_or_default());
    for object in scripts.machine().objects_on(handle).to_vec() {
        let Some(class) = scripts.machine().class_of(object) else { continue };
        let family = family(scripts, class);
        let machine = scripts.machine();
        let mut properties = family.into_iter().filter_map(|class| machine.about(class)?.property(name));
        let Some(kind) = properties.next().map(|property| property.kind) else { continue };
        let value = match kind {
            ValueType::Text => Value::Text(value.into()),
            ValueType::Integer => Value::Integer(words::whole_number(value)),
            ValueType::Number => Value::Number(words::number(value)),
            ValueType::Bool => Value::Bool(!value.eq_ignore_ascii_case("false")),
            ValueType::None | ValueType::Object(_) | ValueType::Any | ValueType::Struct(_) | ValueType::List(_) => {
                break;
            }
        };
        scripts.set_property(object, name, value);
        break;
    }
    Some(())
}
