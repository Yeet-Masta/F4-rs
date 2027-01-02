//! How long scripts take: when each function was asked for, when it began, and when it ended.
//!
//! What is measured goes into files that tools for the original can read. A line has the time in microseconds, what
//! happened, the number of the stack, how many functions are below this one, what it runs on, and its name:
//!
//! ```text
//! 1523^PUSH^42^0^[Form (000D74B7)]^workshopscript..OnInit
//! ```
//!
//! | Word | Means |
//! |---|---|
//! | `QUEUE_PUSH` | It was asked for, and begins in an update of the machine |
//! | `PUSH` | It begins |
//! | `QUEUE_POP` | The innermost function is over, or what it called never began. Going back waits for an update |
//! | `POP` | It is over |
//! | `START`, `DONE` | Somebody began or ended measuring a stack. Only its own file has these |
//! | `VM_PAUSE`, `VM_RESUME` | Everything stands still while the player travels |
//!
//! A machine without a [`Profiler`] measures nothing, and only finds that out at each of these places.

use std::{collections::HashMap, fmt, mem, time::Duration};

use f4_core::name::Name;

use crate::{Handle, StackId};

/// What is measured. Each has a file of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Watched {
    /// All functions.
    Everything,
    /// All that one stack does until it is over.
    Stack(StackId),
    /// Stacks that begin with a function of a class. `on` is what the script has to be on, if that matters. Each of these
    /// stacks gets a file of its own.
    Begun {
        /// The class of the first function.
        class: Name,
        /// The only thing whose scripts count, or nothing for all of them.
        on: Option<Handle>,
    },
    /// Functions of a class.
    Class(Name),
    /// Functions that run on a thing of the game.
    Thing(Handle),
}

/// Begins or ends measuring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Begins to measure this, if nobody does.
    Begin(Watched),
    /// Ends it, and closes its file.
    End(Watched),
}

/// A file that the measuring writes. It gets another number each time that it is opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct File(u32);

/// What is to be done with a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    /// Make one with this name, which only has letters and digits of English and `_`.
    Open(File, String),
    /// Write a line.
    Line(File, String),
    /// Nothing more comes.
    Close(File),
}

/// Something that happens to a function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// It has to wait for an update to begin.
    Asked,
    Begun,
    /// It has to wait for an update to go back.
    Ending,
    Ended,
}

impl Step {
    fn word(self) -> &'static str {
        match self {
            Self::Asked => "QUEUE_PUSH",
            Self::Begun => "PUSH",
            Self::Ending => "QUEUE_POP",
            Self::Ended => "POP",
        }
    }
}

/// A function that something happens to.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Subject {
    pub stack: StackId,
    /// How many functions are below it on the stack.
    pub depth: usize,
    /// What it runs on. Inside, nothing means that the object is on nothing.
    pub target: Option<Option<Handle>>,
    pub class: Name,
    pub state: Name,
    pub function: Name,
}

/// What a line says behind its time.
#[derive(Clone, Copy, Debug)]
enum Event {
    Start(StackId),
    Done(StackId),
    /// Everything stands still, or goes on.
    Pause(bool),
    Step(Step, Subject),
}

impl Event {
    fn text(self, describe: impl FnOnce(Option<Handle>) -> String) -> String {
        match self {
            Self::Start(stack) => format!("START^{stack}"),
            Self::Done(stack) => format!("DONE^{stack}"),
            Self::Pause(true) => "VM_PAUSE".into(),
            Self::Pause(false) => "VM_RESUME".into(),
            Self::Step(step, Subject { stack, depth, target, class, state, function }) => {
                let target = target.map_or_else(|| "None".into(), describe);
                format!("{}^{stack}^{depth}^{target}^{class}.{state}.{function}", step.word())
            }
        }
    }
}

/// An [`Entry`] before things have names.
#[derive(Clone, Copy, Debug)]
enum Note {
    Open(File, Watched),
    /// With the time in microseconds.
    Line(File, u128, Event),
    Close(File),
}

type Clock = dyn FnMut() -> Duration + Send + Sync;

/// Measures scripts.
pub struct Profiler {
    /// How much time has passed since it was made.
    clock: Box<Clock>,
    /// The file of each thing that is measured.
    files: HashMap<Watched, File>,
    /// The first functions whose stacks are measured.
    begun: Vec<(Name, Option<Handle>)>,
    next: u32,
    notes: Vec<Note>,
}

impl fmt::Debug for Profiler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { clock: _, files, begun, next, notes } = self;
        f.debug_struct("Profiler")
            .field("files", files)
            .field("begun", begun)
            .field("next", next)
            .field("notes", notes)
            .finish_non_exhaustive()
    }
}

impl Profiler {
    /// Measures nothing until it gets an [`Order`]. `clock` tells how much time has passed since now.
    pub fn new(clock: impl FnMut() -> Duration + Send + Sync + 'static) -> Self {
        Self { clock: Box::new(clock), files: HashMap::new(), begun: Vec::new(), next: 0, notes: Vec::new() }
    }

    /// Whether this is measured now.
    pub fn watches(&self, watched: Watched) -> bool {
        match watched {
            Watched::Begun { class, on } => self.begun.contains(&(class, on)),
            Watched::Everything | Watched::Stack(_) | Watched::Class(_) | Watched::Thing(_) => {
                self.files.contains_key(&watched)
            }
        }
    }

    /// What is to be written since the last time. `describe` gives the text of a thing, and of nothing.
    pub fn take_entries(&mut self, mut describe: impl FnMut(Option<Handle>) -> String) -> Vec<Entry> {
        let notes = mem::take(&mut self.notes).into_iter();
        let entry = |note| match note {
            Note::Open(file, watched) => Entry::Open(file, name_of(watched, &mut describe)),
            Note::Line(file, time, event) => Entry::Line(file, format!("{time}^{}", event.text(&mut describe))),
            Note::Close(file) => Entry::Close(file),
        };
        notes.map(entry).collect()
    }

    /// Ends all that is measured, as another game begins. The time goes on.
    pub(crate) fn end_all(&mut self) {
        self.begun.clear();
        let files = self.all_files();
        self.files.clear();
        self.notes.extend(files.into_iter().map(Note::Close));
    }

    /// Does what an order says.
    pub(crate) fn obey(&mut self, order: Order) {
        match order {
            Order::Begin(Watched::Begun { class, on }) => {
                if !self.begun.contains(&(class, on)) {
                    self.begun.push((class, on));
                }
            }
            Order::End(Watched::Begun { class, on }) => self.begun.retain(|&one| one != (class, on)),
            Order::Begin(Watched::Stack(stack)) => self.begin_stack(stack),
            Order::End(watched @ Watched::Stack(stack)) => {
                if let Some(&file) = self.files.get(&watched) {
                    self.write(&[file], Event::Done(stack));
                }
                self.close(watched);
            }
            Order::Begin(watched @ (Watched::Everything | Watched::Class(_) | Watched::Thing(_))) => {
                self.open(watched);
            }
            Order::End(watched @ (Watched::Everything | Watched::Class(_) | Watched::Thing(_))) => self.close(watched),
        }
    }

    /// A thing has another number now.
    pub(crate) fn follow(&mut self, from: Handle, to: Handle) {
        if let Some(file) = self.files.remove(&Watched::Thing(from)) {
            self.close(Watched::Thing(to));
            self.files.insert(Watched::Thing(to), file);
        }
    }

    /// Says in all files that everything stands still, or goes on.
    pub(crate) fn note_pause(&mut self, is_paused: bool) {
        self.write(&self.all_files(), Event::Pause(is_paused));
    }

    /// Writes what happens to a function into the files of all that it belongs to.
    pub(crate) fn note(&mut self, step: Step, subject: Subject) {
        let Subject { stack, depth, target, class, .. } = subject;
        let is_outermost = depth == 0;
        let handle = target.flatten();
        if let Step::Asked | Step::Begun = step
            && is_outermost
            && self.begun.iter().any(|&(first, on)| first == class && (on.is_none() || on == handle))
        {
            self.begin_stack(stack);
        }
        let thing = handle.map(Watched::Thing);
        let watched = [Some(Watched::Everything), Some(Watched::Stack(stack)), Some(Watched::Class(class)), thing];
        let files: Vec<_> = watched.iter().flatten().filter_map(|watched| self.files.get(watched).copied()).collect();
        self.write(&files, Event::Step(step, subject));
        if step == Step::Ended && is_outermost {
            self.close(Watched::Stack(stack));
        }
    }

    fn begin_stack(&mut self, stack: StackId) {
        if let Some(file) = self.open(Watched::Stack(stack)) {
            self.write(&[file], Event::Start(stack));
        }
    }

    /// Opens a file, unless there is one.
    fn open(&mut self, watched: Watched) -> Option<File> {
        if self.files.contains_key(&watched) {
            return None;
        }
        let file = File(self.next);
        self.next = self.next.wrapping_add(1);
        self.files.insert(watched, file);
        self.notes.push(Note::Open(file, watched));
        Some(file)
    }

    fn close(&mut self, watched: Watched) {
        self.notes.extend(self.files.remove(&watched).map(Note::Close));
    }

    /// Writes the same line into files, with one time.
    fn write(&mut self, files: &[File], event: Event) {
        if !files.is_empty() {
            let time = (self.clock)().as_micros();
            self.notes.extend(files.iter().map(|&file| Note::Line(file, time, event)));
        }
    }

    /// All files that are open, in the order in which they were opened.
    fn all_files(&self) -> Vec<File> {
        let mut files: Vec<_> = self.files.values().copied().collect();
        files.sort_unstable_by_key(|file| file.0);
        files
    }
}

/// The name of the file for something.
fn name_of(watched: Watched, describe: impl FnOnce(Option<Handle>) -> String) -> String {
    match watched {
        Watched::Everything => "Global".into(),
        Watched::Stack(stack) => file_name(&format!("Stack_{stack}")),
        Watched::Begun { class, .. } | Watched::Class(class) => file_name(&format!("Script_{class}")),
        Watched::Thing(handle) => file_name(&format!("Obj_{}", describe(Some(handle)))),
    }
}

/// The name of a file, as the original makes it: short, and without signs that a system may refuse.
fn file_name(text: &str) -> String {
    const LONGEST: usize = 36;
    let allowed = |letter: char| if letter.is_ascii_alphanumeric() { letter } else { '_' };
    text.chars().take(LONGEST).map(allowed).collect()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use f4_core::name::Name;
    use f4_forms::FormId;

    use super::{Entry, Order, Profiler, Step, Subject, Watched, file_name};
    use crate::{Handle, StackId};

    const CHEST: Handle = Handle::Form(FormId(0x801));

    fn profiler() -> Profiler {
        let mut time = 0;
        Profiler::new(move || {
            time += 5;
            Duration::from_micros(time)
        })
    }

    fn subject(depth: usize) -> Subject {
        let [class, state, function] = ["Trap", "", "OnHit"].map(Name::new);
        Subject { stack: StackId(7), depth, target: Some(Some(CHEST)), class, state, function }
    }

    fn lines(profiler: &mut Profiler) -> Vec<String> {
        let entries = profiler.take_entries(|_| "a chest".into()).into_iter();
        let text = |entry| match entry {
            Entry::Open(file, name) => format!("{} opens {name}", file.0),
            Entry::Line(file, text) => format!("{} {text}", file.0),
            Entry::Close(file) => format!("{} closes", file.0),
        };
        entries.map(text).collect()
    }

    #[test]
    fn a_stack_is_measured_from_its_first_function() {
        let class = Name::new("Trap");
        let mut profiler = profiler();
        let begun = |on| Watched::Begun { class, on };
        profiler.obey(Order::Begin(begun(Some(Handle::Form(FormId(1))))));
        profiler.note(Step::Begun, subject(0));
        assert!(lines(&mut profiler).is_empty(), "it is on something else");

        profiler.obey(Order::Begin(begun(None)));
        profiler.note(Step::Begun, subject(1));
        assert!(lines(&mut profiler).is_empty(), "it is not the first function");
        profiler.note(Step::Asked, subject(0));
        profiler.note(Step::Begun, subject(0));
        profiler.note(Step::Ended, subject(0));
        let wanted = [
            "0 opens Stack_7",
            "0 5^START^7",
            "0 10^QUEUE_PUSH^7^0^a chest^Trap..OnHit",
            "0 15^PUSH^7^0^a chest^Trap..OnHit",
            "0 20^POP^7^0^a chest^Trap..OnHit",
            "0 closes",
        ];
        assert_eq!(lines(&mut profiler), wanted);
    }

    #[test]
    fn a_line_goes_into_every_file_with_one_time() {
        let mut profiler = profiler();
        for watched in [Watched::Everything, Watched::Class(Name::new("Trap")), Watched::Thing(CHEST)] {
            // Once is enough.
            (0..2).for_each(|_| profiler.obey(Order::Begin(watched)));
        }
        assert_eq!(lines(&mut profiler), ["0 opens Global", "1 opens Script_Trap", "2 opens Obj_a_chest"]);
        profiler.note(Step::Ending, Subject { target: None, ..subject(2) });
        let text = "5^QUEUE_POP^7^2^None^Trap..OnHit";
        assert_eq!(lines(&mut profiler), [format!("0 {text}"), format!("1 {text}")]);
        profiler.note_pause(true);
        assert_eq!(lines(&mut profiler), ["0 10^VM_PAUSE", "1 10^VM_PAUSE", "2 10^VM_PAUSE"]);
        profiler.end_all();
        assert_eq!(lines(&mut profiler), ["0 closes", "1 closes", "2 closes"]);
    }

    #[test]
    fn names_of_files_are_short_and_plain() {
        assert_eq!(file_name("Script_DLC01:A-b"), "Script_DLC01_A_b");
        assert_eq!(file_name(&"x".repeat(40)).len(), 36);
    }
}
