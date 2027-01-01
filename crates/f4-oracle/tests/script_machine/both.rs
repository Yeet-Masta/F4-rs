//! The two machines side by side.

use std::{mem, time::Duration};

use f4_core::name::Name;
use f4_formats::script::Script;
use f4_oracle::game::Game;
use f4_script::{
    Handle, Machine, Natives, ObjectId, PropertyError, Report, Run, StackId, Surroundings, Ticket, Time, Value,
    native::Severity,
};

use super::{
    deeds::{self, OURS, THEIRS},
    original::{Files, Object, Original, Variable},
};

/// The files of scripts, and what the things are that they are on: each class of the game has a bit in the number of a
/// form.
#[derive(Default)]
pub struct World {
    files: Files,
    pub kinds: Vec<Name>,
}

impl Surroundings for World {
    fn script(&mut self, class: Name) -> Option<Script> {
        Some(Script::read(self.files.get(&class.to_lowercase())?).unwrap())
    }

    fn describe(&self, handle: Option<Handle>) -> String {
        describe(handle)
    }

    fn is_kind(&self, handle: Handle, class: Name) -> Option<bool> {
        let bit = self.kinds.iter().position(|&kind| kind == class)?;
        Some(handle.bits() >> bit & 1 == 1)
    }

    /// The last one of its classes says most.
    fn kind(&self, handle: Handle) -> Option<Name> {
        let bits = (0..self.kinds.len()).rev().find(|bit| handle.bits() >> bit & 1 == 1);
        bits.map(|bit| self.kinds[bit])
    }
}

fn describe(handle: Option<Handle>) -> String {
    format!("{:08X}", handle.map_or(Handle::NONE, Handle::bits))
}

/// The same object in both machines.
#[derive(Clone, Copy)]
pub struct Twin {
    pub theirs: Object,
    pub ours: ObjectId,
}

/// Both machines, which know the same scripts.
pub struct Both<'a> {
    pub original: Original<'a>,
    pub machine: Machine,
    pub world: World,
    natives: Natives<World>,
}

/// What happened in both machines.
#[derive(Debug, Default)]
pub struct Progress {
    /// What the functions of the game did.
    pub events: Vec<String>,
    /// The numbers and results of stacks that ended.
    pub ended: Vec<(u32, Value)>,
    pub log: Vec<String>,
}

/// Files of classes, by name in small letters.
pub fn files_by_name(files: impl IntoIterator<Item = (String, Vec<u8>)>) -> Files {
    Files::new(files.into_iter().map(|(name, data)| (name.to_lowercase(), data)).collect())
}

/// What a call did.
#[derive(Debug, PartialEq)]
pub struct Seen {
    pub result: Value,
    /// Without what was wrong with classes, which has no fixed order.
    pub log: Vec<String>,
}

impl<'a> Both<'a> {
    /// New machines. `kinds` are the classes of the game.
    pub fn new(game: &'a mut Game, files: impl IntoIterator<Item = (String, Vec<u8>)>, kinds: &[&str]) -> Self {
        Self::with_files(game, files_by_name(files), kinds)
    }

    /// As [`new`](Self::new), for files that several machines read one after the other.
    pub fn with_files(game: &'a mut Game, files: Files, kinds: &[&str]) -> Self {
        OURS.take();
        let original = Original::new(game, Files::clone(&files));
        for (number, kind) in kinds.iter().enumerate() {
            original.register(number as u32, kind);
        }
        let world = World { files, kinds: kinds.iter().map(|kind| Name::new(kind)).collect() };
        Self { original, machine: Machine::default(), world, natives: Natives::default() }
    }

    /// Adds the functions of the [made-up game](super::deeds). This has to be done before classes are linked.
    pub fn add_deeds(&mut self) {
        self.original.add_deeds();
        self.natives = deeds::natives();
    }

    /// Lets both machines call a function in the next update. The result gets this number.
    pub fn start(&mut self, number: u32, class: &str, object: Option<Twin>, function: &str, arguments: &[Argument]) {
        let given: Vec<_> = arguments.iter().map(Argument::theirs).collect();
        self.original.start(number, class, object.map(|object| object.theirs), function, &given);
        let target = object.map(|object| match self.machine.handle(object.ours) {
            Some(handle) => handle,
            None => panic!("the object is on nothing"),
        });
        let run = Run {
            target,
            class: Name::new(class),
            function: Name::new(function),
            arguments: arguments.iter().map(Argument::ours).collect(),
            ticket: Some(Ticket(number)),
        };
        assert!(self.machine.run(&mut self.world, run), "{class} has no {function}");
    }

    /// Lets this many milliseconds go by each time that a machine looks at the clock.
    pub fn set_tick(&mut self, milliseconds: u64) {
        [&OURS, &THEIRS].into_iter().for_each(|diary| diary.with_borrow_mut(|diary| diary.tick = milliseconds));
    }

    /// Takes an object off its thing.
    pub fn unbind(&mut self, object: Twin) {
        self.original.unbind(object.theirs);
        self.machine.unbind(object.ours);
    }

    /// Forgets an object, so that both machines may free it.
    pub fn let_go(&self, object: Twin) {
        self.original.let_go(object.theirs);
    }

    /// Whether a form has a script of a class.
    pub fn has_script(&self, form: u32, class: &str) -> bool {
        let handle = Handle::Form(f4_forms::FormId(form));
        let objects = self.machine.objects_on(handle);
        let ours = objects.iter().any(|&object| self.machine.class_of(object) == Some(Name::new(class)));
        assert_eq!(ours, self.original.has_script(handle.bits(), class), "{class} on {form:x}");
        ours
    }

    /// Ends the wait of a stack.
    pub fn end_wait(&mut self, stack: u32, result: Argument) {
        for diary in [&OURS, &THEIRS] {
            diary.with_borrow_mut(|diary| diary.waiting.retain(|&other| other != stack));
        }
        self.original.end_wait(stack, &result.theirs());
        self.machine.resume(&self.natives, &mut self.world, StackId(stack), result.ours());
        self.compare_progress(&format!("the wait of {stack}")).unwrap();
    }

    /// Lets scripts run, and then updates, in this many milliseconds each. Returns what happened.
    pub fn frame(&mut self, scripts: f32, update: f32) -> Progress {
        self.try_frame(scripts, update).unwrap_or_else(|difference| panic!("{difference}"))
    }

    /// As [`frame`](Self::frame), for frames in which the original has no order that it always keeps: what happens need not
    /// be in the same order, or by stacks with the same numbers. Returns that without these numbers.
    pub fn frame_in_any_order(&mut self, scripts: f32, update: f32) -> Vec<String> {
        let length = |milliseconds: f32| Duration::from_secs_f32(milliseconds / 1000.0);
        let mut clock = deeds::clock(&OURS);
        self.original.run_scripts(scripts);
        self.machine.run_scripts(&self.natives, &mut self.world, Time::new(length(scripts), &mut clock));
        self.original.update(update);
        self.machine.update(&self.natives, &mut self.world, Time::new(length(update), &mut clock));
        for diary in [&OURS, &THEIRS] {
            diary.with_borrow_mut(|diary| {
                for event in &mut diary.events {
                    *event = event.split_once(": ").unwrap().1.to_owned();
                }
                diary.events.sort();
            });
        }
        self.compare_progress("frames without an order").unwrap().events
    }

    fn try_frame(&mut self, scripts: f32, update: f32) -> Result<Progress, String> {
        let length = |milliseconds: f32| Duration::from_secs_f32(milliseconds / 1000.0);
        let mut clock = deeds::clock(&OURS);
        self.original.run_scripts(scripts);
        self.machine.run_scripts(&self.natives, &mut self.world, Time::new(length(scripts), &mut clock));
        let mut progress = self.compare_progress("running scripts")?;
        self.original.update(update);
        self.machine.update(&self.natives, &mut self.world, Time::new(length(update), &mut clock));
        let Progress { events, ended, log } = self.compare_progress("the update")?;
        progress.events.extend(events);
        progress.ended.extend(ended);
        progress.log.extend(log);
        Ok(progress)
    }

    /// Lets both look at whether there are too many stacks. If the log says that there are, the port describes them, which
    /// the original does on its own way. Returns what the log says, without that.
    pub fn watch(&mut self, now: u32) -> Vec<(u32, String)> {
        self.original.watch(now);
        self.machine.watch_crowd(&self.world, Duration::from_millis(now.into()));
        let theirs = self.original.log();
        let ours: Vec<_> = self.machine.take_log().into_iter().filter(|one| !matches!(one, Report::Stack(_))).collect();
        let ours: Vec<_> = ours.iter().map(|report| report.text(describe)).collect();
        assert_eq!(ours, theirs.iter().map(|(_, text)| &**text).collect::<Vec<_>>());
        theirs
    }

    /// Lets both describe all stacks, and compares that. The original says more: whether stacks are frozen, which those of
    /// the port never are, and where its packed instructions are. Returns what both say.
    pub fn describe_stacks(&mut self) -> Vec<String> {
        self.original.describe_stacks();
        self.machine.describe_stacks(&self.world);
        let mut theirs = Vec::<String>::new();
        for (severity, line) in self.original.log() {
            assert_eq!(severity, 0);
            let line = line.replace(" (Freeze state: Unfrozen)", "");
            if line == "\tHas unbind object: No" {
                continue;
            }
            let line = match line.split_once("IP: ") {
                Some((start, end)) => match end.split_once('\t') {
                    Some((_, rest)) => format!("{start}{rest}"),
                    None => continue,
                },
                None => line,
            };
            match theirs.last_mut() {
                Some(stack) if !line.starts_with("Dumping") => *stack += &format!("\n{line}"),
                _ => theirs.push(line),
            }
        }
        let mut ours: Vec<_> = self.machine.take_log().iter().map(|report| report.text(describe)).collect();
        // Behind those that have not begun, the order is that of a hash table.
        let has_begun = |stack: &String| !stack.contains("Frame count: 0 ");
        for stacks in [&mut ours, &mut theirs] {
            let first = stacks.iter().position(has_begun).unwrap_or(stacks.len());
            stacks[first..].sort();
        }
        // The original spells names as it saw them first, also in other tests.
        let small = |stacks: &[String]| stacks.iter().map(|stack| stack.to_lowercase()).collect::<Vec<_>>();
        assert_eq!(small(&ours), small(&theirs));
        ours
    }

    /// Compares what both did since the last time.
    pub fn compare_progress(&mut self, what: &str) -> Result<Progress, String> {
        let [ours, theirs] = [&OURS, &THEIRS].map(|diary| diary.with_borrow_mut(|diary| mem::take(&mut diary.events)));
        if ours != theirs {
            return Err(format!("what the game did in {what}: ours {ours:#?}, theirs {theirs:#?}"));
        }
        let plain = |(number, value)| (number, plain(value));
        let theirs: Vec<_> = self.original.ended().into_iter().map(plain).collect();
        let ended = self.machine.take_finished();
        let ended: Vec<_> = ended.into_iter().map(|one| (one.ticket.0, one.value)).map(plain).collect();
        if ended != theirs {
            return Err(format!("what ended in {what}: ours {ended:?}, theirs {theirs:?}"));
        }
        let (log, same) = self.logs(what);
        same.map_err(|difference| format!("the log of {what}: {difference}"))?;
        Ok(Progress { events: ours, ended, log })
    }

    /// Links a class with both and compares what they say about it. Returns whether it can be used.
    pub fn link(&mut self, class: &str) -> Result<bool, String> {
        let theirs = self.original.class(class).is_some();
        let ours = self.machine.link(&mut self.world, Name::new(class));
        self.logs(class).1?;
        if ours == theirs { Ok(ours) } else { Err(format!("{class} can be used: ours {ours}, theirs {theirs}")) }
    }

    /// Makes an object with both, and puts it on a form if it gets a number.
    pub fn object(&mut self, class: &str, form: Option<u32>) -> Twin {
        let theirs = self.original.object(class).unwrap_or_else(|| panic!("{class}: {:?}", self.original.log()));
        let ours = self.machine.create(&mut self.world, Name::new(class)).unwrap();
        if let Some(form) = form {
            let handle = Handle::Form(f4_forms::FormId(form));
            self.original.bind(theirs, handle.bits());
            self.machine.bind(ours, handle);
        }
        self.logs(class).1.unwrap();
        let object = Twin { theirs, ours };
        self.compare_object(object, "the start").unwrap();
        object
    }

    /// Calls a function with both, and compares the result, the log, and the object afterwards.
    pub fn call(&mut self, class: &str, object: Option<Twin>, function: &str, arguments: &[Argument]) -> Seen {
        self.try_call(class, object, function, arguments).unwrap_or_else(|difference| panic!("{difference}"))
    }

    /// As [`call`](Self::call), but says what differs instead of panicking.
    pub fn try_call(
        &mut self,
        class: &str,
        object: Option<Twin>,
        function: &str,
        arguments: &[Argument],
    ) -> Result<Seen, String> {
        let what = format!("{class}.{function}({arguments:?})");
        let given: Vec<_> = arguments.iter().map(Argument::theirs).collect();
        let result = self.original.call(class, object.map(|object| object.theirs), function, &given);
        let theirs = plain(self.original.value(&result));

        let given = arguments.iter().map(Argument::ours).collect();
        let (class, function) = (Name::new(class), Name::new(function));
        let (machine, natives, world) = (&mut self.machine, &self.natives, &mut self.world);
        let result = match object {
            Some(object) => machine.call_method(natives, world, object.ours, function, given),
            None => machine.call_global(natives, world, class, function, given),
        };
        let ours = plain(result);

        let (log, same_log) = self.logs(&what);
        same_log.map_err(|difference| format!("the log of {what}: {difference}"))?;
        if ours != theirs {
            return Err(format!("the result of {what}: ours {ours:?}, theirs {theirs:?}, with {log:#?}"));
        }
        object.map_or(Ok(()), |object| self.compare_object(object, &what))?;
        Ok(Seen { result: ours, log })
    }

    /// Puts one object into a property of another.
    pub fn give(&mut self, object: Twin, name: &str, other: Twin) {
        let theirs = Variable { kind: super::original::get(other.theirs.0, 8), value: other.theirs.0 };
        assert!(self.original.set_property(object.theirs, name, &theirs));
        let class = self.machine.class_of(other.ours).unwrap();
        let ours = Value::Object { handle: self.machine.handle(other.ours).unwrap(), class };
        let (machine, natives, world) = (&mut self.machine, &self.natives, &mut self.world);
        machine.set_property(natives, world, object.ours, Name::new(name), ours).unwrap();
        self.compare_progress("giving an object").unwrap();
    }

    /// Calls a function with both and runs it for some frames, in which each stack has one turn and the machines do one
    /// thing that it asked for. Returns whether it ended, or what differs.
    pub fn try_frames(
        &mut self,
        class: &str,
        object: Option<Twin>,
        function: &str,
        arguments: &[Argument],
        frames: u32,
    ) -> Result<bool, String> {
        let what = format!("{class}.{function}({arguments:?})");
        self.start(0, class, object, function, arguments);
        let mut has_ended = false;
        for frame in 0..frames {
            let what = format!("{what} in frame {frame}");
            let progress = self.try_frame(0.0, 0.0).map_err(|difference| format!("{what}: {difference}"))?;
            object.map_or(Ok(()), |object| self.compare_object(object, &what))?;
            has_ended = !progress.ended.is_empty();
            if has_ended {
                break;
            }
        }
        Ok(has_ended)
    }

    /// Changes a property from outside with both, and compares what they say and the object afterwards.
    pub fn set_property(&mut self, object: Twin, name: &str, value: &Argument) -> Result<(), PropertyError> {
        let what = format!("setting {name} to {value:?}");
        let theirs = self.original.set_property(object.theirs, name, &value.theirs());
        let (machine, natives, world) = (&mut self.machine, &self.natives, &mut self.world);
        let ours = machine.set_property(natives, world, object.ours, Name::new(name), value.ours());
        self.compare_refusal(&what, &ours, theirs);
        self.compare_object(object, &what).unwrap();
        ours
    }

    /// Reads a property from outside with the port, and compares whether the original can do it.
    pub fn property(&mut self, object: Twin, name: &str) -> Result<Value, PropertyError> {
        let theirs = self.original.can_read_property(object.theirs, name);
        let (machine, natives, world) = (&mut self.machine, &self.natives, &mut self.world);
        let ours = machine.property(natives, world, object.ours, Name::new(name));
        self.compare_refusal(&format!("reading {name}"), &ours, theirs);
        ours
    }

    /// The port gives an error back where the original writes into the log.
    fn compare_refusal<T>(&mut self, what: &str, ours: &Result<T, PropertyError>, theirs: bool) {
        let log: Vec<_> = self.original.log().into_iter().map(|(_, text)| text.to_lowercase()).collect();
        let our_log: Vec<_> =
            self.machine.take_log().into_iter().map(|report| report.text(describe).to_lowercase()).collect();
        let error = ours.as_ref().err().map(|error| error.to_string().to_lowercase());
        assert_eq!(ours.is_ok(), theirs, "{what}: {log:?}");
        assert_eq!(our_log.into_iter().chain(error).collect::<Vec<_>>(), log, "{what}");
    }

    /// How many items a function of the game gets if a script gives it this for a `Var[]`.
    pub fn count_items(&self, given: &Variable) -> u32 {
        self.original.count_items(given)
    }

    pub fn compare_object(&self, object: Twin, what: &str) -> Result<(), String> {
        let ours = self.machine.state(object.ours).unwrap().to_lowercase();
        let theirs = self.original.state(object.theirs).to_lowercase();
        if ours != theirs {
            return Err(format!("the state after {what}: ours {ours}, theirs {theirs}"));
        }
        let theirs: Vec<_> = self.original.variables(object.theirs).into_iter().map(plain).collect();
        let ours: Vec<_> = self.machine.variables(object.ours).into_iter().map(|(_, value)| plain(value)).collect();
        // The original sorts the variables of each class by name, and the port leaves them as they are in the file.
        let sorted = |mut values: Vec<Value>| {
            values.sort_by_cached_key(|value| format!("{value:?}"));
            values
        };
        let (ours, theirs) = (sorted(ours), sorted(theirs));
        if ours == theirs {
            Ok(())
        } else {
            Err(format!("the variables after {what}: ours {ours:?}, theirs {theirs:?}"))
        }
    }

    /// Empties both logs. What was wrong with classes has to be the same but for the order. Returns what was wrong while
    /// functions ran, as the original says it, and whether that is the same too.
    pub fn logs(&mut self, what: &str) -> (Vec<String>, Result<(), String>) {
        let is_from_a_run = |text: &String| {
            let marks = ["\nstack:", "unbound native function", "received a latent return"];
            marks.iter().any(|mark| text.contains(mark))
        };
        // The properties of an object are set in the order of a hash table.
        let is_from_a_form = |text: &String| {
            let marks = [" attached to ", "unable to bind", "property skipped"];
            marks.iter().any(|mark| text.contains(mark)) && !is_from_a_run(text)
        };
        let theirs =
            self.original.log().into_iter().map(|(severity, text)| format!("{severity} {text}").to_lowercase());
        // Warnings about how the editor shows things are not ported.
        let theirs = theirs.filter(|text| !text.contains("order info") && !text.contains("group info"));
        let (mut their_forms, theirs): (Vec<_>, Vec<_>) = theirs.partition(is_from_a_form);
        let (theirs, mut their_links): (Vec<_>, Vec<_>) = theirs.into_iter().partition(is_from_a_run);

        let (mut ours, mut our_links, mut our_forms) = (Vec::new(), Vec::new(), Vec::new());
        for report in self.machine.take_log() {
            let text = report.text(describe).to_lowercase();
            match report {
                Report::Link(_) => our_links.push(text),
                Report::Run { severity, .. } => {
                    let severity = match severity {
                        Severity::Info => 0,
                        Severity::Warning => 1,
                        Severity::Error => 2,
                    };
                    ours.push(format!("{severity} {text}"));
                }
                Report::Gone(_) => ours.push(format!("2 {text}")),
                Report::Bind(problem) => {
                    let severity = if problem.severity() == Severity::Error { 2 } else { 1 };
                    our_forms.push(format!("{severity} {text}"));
                }
                other => panic!("{other:?}"),
            }
        }
        for text in &mut their_links {
            let message = text.split_once(' ').unwrap().1;
            // Those about a file begin with its name.
            *text = message.rsplit_once("made up : error: ").map_or(message, |(_, message)| message).to_owned();
        }
        for text in our_links.iter_mut().chain(&mut their_links) {
            // Which of two states comes first depends on where the original has their names in memory.
            if let Some((start, states)) = text.split_once(" in state \"")
                && let Some((one, other)) = states.split_once("\" does not match signature in state \"")
                && one > other.trim_end_matches('"')
            {
                let other = other.trim_end_matches('"');
                *text = format!("{start} in state \"{other}\" does not match signature in state \"{one}\"");
            }
        }
        our_forms.sort();
        their_forms.sort();
        if our_forms != their_forms {
            let difference = format!("what is wrong with forms: ours {our_forms:#?}, theirs {their_forms:#?}");
            return (theirs, Err(difference));
        }
        our_links.sort();
        their_links.sort();
        if our_links != their_links {
            let difference = format!("what is wrong with {what}: ours {our_links:#?}, theirs {their_links:#?}");
            return (theirs, Err(difference));
        }

        // The original cuts a stack off that is too long.
        let is_same = |(ours, theirs): (&String, &String)| match theirs.strip_suffix("\n\t<truncated stack>") {
            Some(start) => ours.starts_with(start),
            None => ours == theirs,
        };
        let is_same = ours.len() == theirs.len() && ours.iter().zip(&theirs).all(is_same);
        let same = if is_same { Ok(()) } else { Err(format!("ours {ours:#?}, theirs {theirs:#?}")) };
        (theirs, same)
    }
}

/// An argument for a function.
#[derive(Clone, Copy, Debug)]
pub enum Argument {
    None,
    Text(&'static str),
    Integer(i32),
    Number(f32),
    Bool(bool),
}

impl Argument {
    fn theirs(&self) -> Variable {
        match *self {
            Self::None => Variable::default(),
            Self::Text(text) => Variable { kind: 2, value: super::original::make_text(text) },
            Self::Integer(number) => Variable { kind: 3, value: number as u32 as usize },
            Self::Number(number) => Variable { kind: 4, value: number.to_bits() as usize },
            Self::Bool(yes) => Variable { kind: 5, value: yes.into() },
        }
    }

    fn ours(&self) -> Value {
        match *self {
            Self::None => Value::None,
            Self::Text(text) => Value::Text(text.into()),
            Self::Integer(number) => Value::Integer(number),
            Self::Number(number) => Value::Number(number),
            Self::Bool(yes) => Value::Bool(yes),
        }
    }
}

/// A value without what may differ: the original spells a text like an equal one that it already has, and does not
/// order the members of a struct if the file does not say how.
fn plain(value: Value) -> Value {
    match value {
        Value::Text(text) => Value::Text(text.to_lowercase().into()),
        // No number is equal to itself if it is none.
        Value::Number(number) if number.is_nan() => Value::Text("no number".into()),
        Value::Struct { name, members } => {
            let mut members: Vec<_> = members.into_iter().map(|(name, value)| (name, plain(value))).collect();
            members.sort_by_key(|(name, _)| name.to_lowercase());
            Value::Struct { name, members }
        }
        Value::List(values) => Value::List(values.into_iter().map(plain).collect()),
        value => value,
    }
}
