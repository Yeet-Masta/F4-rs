//! What happens when there are too many stacks: they get more time and memory, and after a while the log says so.

use std::time::Duration;

use super::{
    Machine,
    calls::Arguments,
    calls::Called,
    memory::Memory,
    schedule::does_nothing,
    stack::{Errand, Purpose, Request, State},
    text::logged_text_of_value,
};
use crate::{
    StackId, Surroundings,
    class::Body,
    report::{CrowdProblem, Report},
};

/// Whether there are too many stacks, and since when.
#[derive(Debug, Default)]
pub(super) struct Crowd {
    /// More stacks wait for each other than is good.
    waiting: Overload,
    /// There are more stacks than is good.
    stacks: Overload,
    /// There is no memory for more functions.
    memory: Overload,
    /// Whether stacks that wait get more time than there is.
    is_hurrying: bool,
    /// When the log was told last.
    told: Option<Duration>,
}

/// Something of which there is too much.
#[derive(Debug, Default)]
struct Overload {
    is_now: bool,
    since: Option<Duration>,
}

impl Overload {
    /// Whether it lasts for so long that somebody should know.
    fn lasts(&mut self, now: Duration) -> bool {
        const PATIENCE: Duration = Duration::from_secs(5);

        if !self.is_now {
            self.since = None;
            return false;
        }
        *self.since.get_or_insert(now) + PATIENCE < now
    }
}

impl Crowd {
    /// Whether stacks that wait get more time than there is.
    pub fn is_hurrying(&self) -> bool {
        self.is_hurrying
    }

    pub fn count_stacks(&mut self, count: usize) {
        const MANY: usize = 200;
        self.stacks.is_now = count > MANY;
    }

    pub fn count_waiting(&mut self, count: usize) {
        const MANY: usize = 100;
        self.waiting.is_now = count > MANY;
    }

    pub fn look_at_memory(&mut self, memory: &Memory) {
        self.memory.is_now = memory.is_out;
    }

    /// What the log should be told now, if anything.
    fn problem(&mut self, now: Duration) -> Option<CrowdProblem> {
        /// The log is not told more often than this.
        const PAUSE: Duration = Duration::from_secs(60);

        let lasting = [&mut self.waiting, &mut self.stacks, &mut self.memory].map(|overload| overload.lasts(now));
        if !lasting.contains(&true) || self.told.is_some_and(|told| told + PAUSE >= now) {
            return None;
        }
        self.told = Some(now);
        Some(match (self.stacks.is_now, self.waiting.is_now) {
            (true, true) => CrowdProblem::Both,
            (true, false) => CrowdProblem::Running,
            (false, true) => CrowdProblem::Suspended,
            (false, false) => CrowdProblem::Memory,
        })
    }
}

impl Machine {
    /// Looks at whether there are too many stacks, after each [`update`](Self::update). Then those that wait for each other
    /// get as much time as they need, and all get as much memory as they want. If that does not help for a while, the log
    /// says so, with what all of them do.
    ///
    /// `now` is the time that was played, with that in menus.
    pub fn watch_crowd(&mut self, surroundings: &impl Surroundings, now: Duration) {
        let Crowd { waiting, stacks, memory, .. } = &self.crowd;
        let is_crowded = waiting.is_now || stacks.is_now || memory.is_now;
        self.crowd.is_hurrying = is_crowded;
        self.memory.is_unlimited = is_crowded;
        if let Some(problem) = self.crowd.problem(now) {
            self.log.push(Report::Crowd(problem));
            self.describe_stacks(surroundings);
        }
    }

    /// Writes into the log what all stacks do.
    pub fn describe_stacks(&mut self, surroundings: &impl Surroundings) {
        // First those whose function has not begun, in the order in which the machine wants to call it.
        let queues = [&self.queue, &self.left_over, &self.waiting];
        let first = queues.into_iter().flat_map(|queue| queue.iter()).map(|&(id, _)| id);
        let is_requested = |id: &StackId| self.stacks.get(id).is_some_and(|stack| stack.frames.is_empty());
        let first: Vec<_> = first.filter(is_requested).collect();
        let rest = self.stacks.keys().filter(|id| !first.contains(id));
        let texts = first.iter().chain(rest).filter_map(|&id| self.describe_stack(surroundings, id));
        let reports: Vec<_> = texts.map(Report::Stack).collect();
        self.log.extend(reports);
    }

    /// What a stack does, with all variables of its functions.
    fn describe_stack(&self, surroundings: &impl Surroundings, id: StackId) -> Option<String> {
        let stack = self.stacks.get(&id)?;
        let describe = |handle| surroundings.describe(handle);
        let mut lines = vec![
            format!("Dumping stack {id}:"),
            format!("\tFrame count: {} (Page count: {})", stack.frames.len(), stack.pages.count()),
            format!("\tState: {}", stack.state.name()),
            format!("\tType: {}", stack.purpose.name()),
            format!("\tReturn register: {}", self.logged_text_of(surroundings, &stack.returned)),
            format!("\tHas stack callback: {}", if stack.asker.is_some() { "Yes" } else { "No" }),
            "\tStack trace:".into(),
        ];
        for frame in stack.frames.iter().rev() {
            let running = self.running(frame);
            lines.push(format!("\t\t{}", running.text(describe)));
            let is_native = matches!(frame.function.body, Body::Native);
            if !is_native && !does_nothing(&frame.function) {
                let line = running.line.map(|line| format!("\tLine: {line}")).unwrap_or_default();
                lines.push(format!("\t\t\tInstruction: {}{line}", frame.step));
            }
            let count = frame.function.parameters.len() + frame.function.locals().len();
            let variables = stack.variables.iter().skip(frame.first).take(count);
            for (index, variable) in variables.enumerate() {
                /// Longer names are cut off.
                const LONGEST: usize = 29;
                let name = match frame.function.variable_name(index) {
                    Some(name) if !is_native => name.chars().take(LONGEST).collect(),
                    _ => format!("param{}", index + 1),
                };
                lines.push(format!("\t\t\t[{name}]: {}", self.logged_text_of(surroundings, variable)));
            }
        }
        if let Some(Request { called, arguments }) = &stack.request {
            let object = called.object().and_then(|object| self.heap.objects.get(object));
            let target =
                object.map_or_else(|| "<unknown self>".into(), |object| format!("[{}]", describe(object.handle)));
            let class = match (called, object) {
                (&Called::Global { class, .. }, _) => class.to_string(),
                (_, Some(object)) => self.classes.class(object.class).name.to_string(),
                (_, None) => "<unknown object>".into(),
            };
            lines.push(format!("\t\t{target}.{class}.{}() - (requested call)", called.name()));
            let values: Vec<_> = match arguments {
                Arguments::Inside(variables) => {
                    variables.iter().map(|variable| self.logged_text_of(surroundings, variable)).collect()
                }
                Arguments::Outside(values) => {
                    values.iter().map(|value| logged_text_of_value(surroundings, value)).collect()
                }
            };
            let values = values.iter().enumerate();
            lines.extend(values.map(|(index, value)| format!("\t\t\t[param {index}]: {value}")));
        }
        Some(lines.join("\n"))
    }
}

impl Purpose {
    /// What the log calls it.
    fn name(self) -> &'static str {
        match self {
            Self::Ordinary => "Normal",
            Self::Property => "Property Initialization",
            Self::Init => "Initialization Event",
        }
    }
}

impl State {
    /// What the log calls it.
    fn name(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Finished => "Finished",
            Self::Memory => "Waiting on memory",
            Self::Latent => "Waiting on latent function",
            Self::Shut(Errand::Call) => "Waiting on other stack for call",
            Self::Shut(Errand::Return) => "Waiting on other stack for return",
            Self::Shut(Errand::GiveUp) => "Waiting on other stack for return - no pop",
        }
    }
}
