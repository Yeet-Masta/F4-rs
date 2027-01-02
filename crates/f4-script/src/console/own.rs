//! Commands that are about the console itself.

use std::collections::VecDeque;

use f4_forms::FormId;

use super::{
    compile::Origin,
    world::{Argument, Call, World},
};

/// What the console remembers from one line to the next.
#[derive(Clone, Debug, Default)]
pub struct Session {
    /// The reference that commands are about if they do not name one. A click or `prid` selects it.
    pub selected: Option<FormId>,
    /// Batch files that are still to run.
    pub(super) batches: VecDeque<String>,
    /// Whether what the console shows has to go.
    pub(super) is_cleared: bool,
}

impl Session {
    /// Does a command if it is about the console, and gives back its value.
    pub(super) fn carry_out(
        &mut self,
        call: &Call<'_>,
        origin: Origin,
        world: &mut (impl World + ?Sized),
    ) -> Option<f32> {
        match (&*call.command.name, call.arguments) {
            ("Show", [Argument::Number(value), ..]) => world.print(&format!("Value = {value:.4}")),
            ("PickRefByID", arguments) => {
                self.selected = match arguments {
                    [Argument::Form(form), ..] => Some(form.id),
                    _ => None,
                };
                return Some(as_value(self.selected));
            }
            ("GetSelectedRef", _) => {
                if origin == Origin::Console {
                    let name = call.about.map_or_else(|| "None".to_owned(), |form| world.name_of(form));
                    world.print(&format!("GetSelectedRef: {name} ({})", call.about.unwrap_or_default()));
                }
                return Some(as_value(call.about));
            }
            ("RunConsoleBatch", arguments) => match arguments {
                [Argument::Text(name), ..] if !name.is_empty() && !name.starts_with('*') => {
                    match batch_files(name).iter().find_map(|file| world.batch_file(file)) {
                        Some(text) => self.batches.push_back(text),
                        None => world.print("Batch file could not be found/opened."),
                    }
                }
                _ => world.print("You must enter a filename."),
            },
            ("ClearConsole", _) => self.is_cleared = true,
            _ => return None,
        }
        Some(0.0)
    }
}

/// The names that all commands of this file have.
pub(super) fn is_own(command: &str) -> bool {
    matches!(command, "Show" | "PickRefByID" | "GetSelectedRef" | "RunConsoleBatch" | "ClearConsole")
}

/// The number of a form in the only kind of value that scripts have. Its bits stay the same.
fn as_value(form: Option<FormId>) -> f32 {
    f32::from_bits(form.unwrap_or_default().0)
}

/// Where a batch file can be, in this order.
fn batch_files(name: &str) -> Vec<String> {
    const ENDING: &str = ".txt";

    let start = name.len().checked_sub(ENDING.len()).filter(|start| *start > 0);
    let has_ending =
        start.and_then(|start| name.get(start..)).is_some_and(|ending| ending.eq_ignore_ascii_case(ENDING));
    if has_ending {
        return vec![name.to_owned(), format!("BatchFiles\\{name}")];
    }
    vec![name.to_owned(), format!("{name}{ENDING}"), format!("BatchFiles\\{name}{ENDING}")]
}
