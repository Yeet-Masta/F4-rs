//! What functions of the game write into the log for a script.

use super::stack::Execution;
use crate::{
    Surroundings,
    native::{Complaint, Severity, Trace},
    report::{Problem, Report},
};

impl<E: Surroundings> Execution<'_, E> {
    /// Writes what a function of the game had to say into the log.
    pub(super) fn write_down(&mut self, complaint: Complaint) {
        let Complaint { severity, text, trace, .. } = complaint;
        match trace {
            Trace::Stack => self.report(severity, Problem::Native(text)),
            Trace::Caller => {
                let caller = self.describe_caller();
                self.machine.log.push(Report::Said { severity, text });
                let lines = caller.into_iter().map(|text| Report::Said { severity: Severity::Info, text });
                self.machine.log.extend(lines);
            }
            Trace::Nothing => self.machine.log.push(Report::Said { severity, text }),
        }
    }

    /// What the function does that called the innermost one, and its variables, each in a line of its own.
    fn describe_caller(&self) -> Vec<String> {
        /// Where the caller is among the functions, from the innermost one.
        const CALLER: usize = 1;

        let Some(frame) = self.stack.frames.iter().rev().nth(CALLER) else {
            return vec![format!("\tFrame {CALLER} does not exist on stack {}", self.id)];
        };
        let running = self.machine.running(frame);
        let mut lines = vec![running.short_text(|handle| self.engine.describe(handle))];
        let names = frame.function.parameters.iter().chain(frame.function.locals()).map(|(name, _)| name);
        for (name, variable) in names.zip(self.stack.variables.iter().skip(frame.first)) {
            /// Longer names are cut off.
            const LONGEST: usize = 29;

            let value = self.machine.logged_text_of(self.engine, variable);
            // The compiler made those that begin like this, and not who wrote the script. Short ones are shown anyway.
            if !name.starts_with("::") || value.len() <= 2 {
                let name: String = name.chars().take(LONGEST).collect();
                lines.push(format!("\t[{name}]: {value}"));
            }
        }
        lines
    }
}
