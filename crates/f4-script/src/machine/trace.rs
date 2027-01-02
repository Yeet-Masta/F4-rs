//! What functions of the game write into the log for a script.

use super::stack::Execution;
use crate::{
    Surroundings,
    class::Body,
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
        let count = frame.function.parameters.len() + frame.function.locals().len();
        let is_from_script = matches!(frame.function.body, Body::Script(_));
        for (index, variable) in self.stack.variables.iter().skip(frame.first).take(count).enumerate() {
            let value = self.machine.logged_text_of(self.engine, variable);
            let name = frame.function.variable_name(index).filter(|_| is_from_script);
            if name.is_some_and(|name| name.starts_with("::") && value.len() > 2) {
                // The compiler made it, and not who wrote the script.
                continue;
            }
            /// Longer names are cut off.
            const LONGEST: usize = 29;
            let name = match name {
                Some(name) => name.chars().take(LONGEST).collect(),
                None => format!("index {index}"),
            };
            lines.push(format!("\t[{name}]: {value}"));
        }
        lines
    }
}
