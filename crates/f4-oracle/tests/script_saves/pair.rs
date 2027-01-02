//! The game's own machine and the port, both of which save and load.

use std::{
    collections::BTreeSet,
    ffi::{CString, c_char},
    mem,
    time::Duration,
};

use f4_core::name::Name;
use f4_forms::FormId;
use f4_oracle::game::Game;
use f4_script::{Handle, Loaded, Machine, Natives, Run, StackId, Ticket, Time, Value};

pub use super::both::{Twin, files_by_name};
use super::{
    both::{Both, World, describe},
    deeds::{self, OURS, THEIRS},
    original::{self, Files, Object, Original, Variable},
    saver::{Saver, Tickets, prepare, read_scripts, write_scripts},
};

/// Both machines, which know the same scripts.
pub struct Pair<'a> {
    original: Original<'a>,
    pub machine: Machine,
    pub world: World,
    pub natives: Natives<World>,
    keeper: Tickets,
    saver: Saver,
}

impl<'a> Pair<'a> {
    /// New machines without objects. `kinds` are the classes of the game.
    pub fn new(game: &'a mut Game, files: &Files, kinds: &[&str]) -> Self {
        prepare(game);
        let mut both = Both::with_files(game, Files::clone(files), kinds);
        both.add_deeds();
        Self::around(both, false)
    }

    /// New machines without objects, for the scripts of the game. They know who listens to events that scripts make up.
    pub fn listening(game: &'a mut Game, files: &Files) -> Self {
        prepare(game);
        let mut both = Both::with_files(game, Files::clone(files), &[]);
        both.add_listening();
        Self::around(both, true)
    }

    fn around(both: Both<'a>, has_custom_events: bool) -> Self {
        let saver = Saver::new(&both.original, has_custom_events);
        saver.make_binder();
        let keeper = Tickets { class: both.world.kinds.first().copied(), ..Tickets::default() };
        let Both { original, machine, world, natives } = both;
        Self { original, machine, world, natives, keeper, saver }
    }

    /// Makes an object with both, and puts it on a form.
    pub fn object(&mut self, class: &str, form: u32) -> Twin {
        let theirs = self.original.object(class).unwrap_or_else(|| panic!("{class}: {:?}", self.original.log()));
        let ours = self.machine.create(&mut self.world, Name::new(class)).unwrap();
        let handle = Handle::Form(FormId(form));
        self.original.bind(theirs, handle.bits());
        self.machine.bind(ours, handle);
        Twin { theirs, ours }
    }

    /// Takes an object off its thing.
    pub fn unbind(&mut self, object: Twin) {
        self.original.unbind(object.theirs);
        self.machine.unbind(object.ours);
        self.original.let_go(object.theirs);
    }

    /// The object of this class on a form in both, if they have it.
    pub fn find(&self, class: &str, handle: Handle) -> Option<Twin> {
        /// `VirtualMachine::FindBoundObject`.
        const FIND: usize = 0x1_4273_4060;
        let (name, mut theirs) = (CString::new(class).unwrap(), 0_usize);
        // SAFETY: the function has these arguments. It counts us among those that have the object, which is right.
        let is_found = unsafe {
            let find: unsafe extern "win64" fn(usize, u64, *const c_char, bool, *mut usize, bool) -> bool =
                mem::transmute(FIND);
            find(self.original.machine, handle.bits(), name.as_ptr(), true, &raw mut theirs, true)
        };
        let ours = self.machine.objects_on(handle).iter().copied();
        let ours = ours.clone().find(|&object| self.machine.class_of(object) == Some(Name::new(class)));
        assert_eq!(is_found, ours.is_some(), "{class} on {handle:?}");
        ours.map(|ours| Twin { theirs: Object(theirs), ours })
    }

    /// Puts one object into a property of another.
    pub fn give(&mut self, object: Twin, name: &str, other: Twin) {
        let theirs = Variable { kind: original::get(other.theirs.0, 8), value: other.theirs.0 };
        assert!(self.original.set_property(object.theirs, name, &theirs));
        let class = self.machine.class_of(other.ours).unwrap();
        let ours = Value::Object { handle: self.machine.handle(other.ours).unwrap(), class };
        self.machine.set_property(&self.natives, &mut self.world, object.ours, Name::new(name), ours).unwrap();
    }

    /// Lets both machines call a function with a text and a number in the next update. The result gets this number.
    pub fn start(&mut self, number: u32, class: &str, object: Option<Twin>, function: &str, (who, with): (&str, i32)) {
        let given =
            [Variable { kind: 2, value: original::make_text(who) }, Variable { kind: 3, value: with as u32 as usize }];
        self.original.start(number, class, object.map(|object| object.theirs), function, &given);
        let run = Run {
            target: object.map(|object| self.machine.handle(object.ours).unwrap()),
            class: Name::new(class),
            function: Name::new(function),
            arguments: vec![Value::Text(who.into()), Value::Integer(with)],
            ticket: Some(Ticket(number)),
        };
        assert!(self.machine.run(&mut self.world, run), "{class} has no {function}");
    }

    /// Ends the wait of a stack.
    pub fn end_wait(&mut self, stack: u32, result: i32) {
        for diary in [&OURS, &THEIRS] {
            diary.with_borrow_mut(|diary| diary.waiting.retain(|&other| other != stack));
        }
        self.original.end_wait(stack, &Variable { kind: 3, value: result as u32 as usize });
        self.machine.resume(&self.natives, &mut self.world, StackId(stack), Value::Integer(result));
    }

    /// Lets scripts run, and then updates, in this many milliseconds each. Returns what happened, which has to be the same.
    pub fn frame(&mut self, scripts: f32, update: f32, what: &str) -> Vec<String> {
        let length = |milliseconds: f32| Duration::from_secs_f32(milliseconds / 1000.0);
        let mut clock = deeds::clock(&OURS);
        self.original.run_scripts(scripts);
        self.machine.run_scripts(&self.natives, &mut self.world, Time::new(length(scripts), &mut clock));
        self.original.update(update);
        self.machine.update(&self.natives, &mut self.world, Time::new(length(update), &mut clock));

        let [mut ours, mut theirs] =
            [&OURS, &THEIRS].map(|diary| diary.with_borrow_mut(|diary| mem::take(&mut diary.events)));
        ours.extend(self.machine.take_finished().iter().map(|one| format!("{} gave {:?}", one.ticket.0, one.value)));
        theirs.extend(self.original.ended().iter().map(|(number, value)| format!("{number} gave {value:?}")));
        assert_eq!(ours, theirs, "{what}");
        let log = self.take_logs();
        assert_eq!(log[0], log[1], "the log of {what}");
        ours
    }

    /// What both logs say, without what the original only says for information.
    pub fn take_logs(&mut self) -> [Vec<String>; 2] {
        let ours = self.machine.take_log().into_iter().map(|report| report.text(describe).to_lowercase()).collect();
        let theirs = self.original.log().into_iter().filter(|&(severity, _)| severity > 0);
        let theirs = theirs.map(|(_, text)| text.to_lowercase());
        // The port says this once somebody calls the function.
        [ours, theirs.filter(|text| !text.contains("could find no matching static function")).collect()]
    }

    /// Compares the state and the variables of an object.
    pub fn compare_object(&self, object: Twin, what: &str) {
        let ours = self.machine.state(object.ours).unwrap().to_lowercase();
        assert_eq!(ours, self.original.state(object.theirs).to_lowercase(), "the state after {what}");
        // The original sorts the variables of each class by name.
        let sorted = |values: Vec<Value>| {
            let mut values: Vec<_> = values.iter().map(|value| format!("{value:?}").to_lowercase()).collect();
            values.sort();
            values
        };
        let ours = self.machine.variables(object.ours).into_iter().map(|(_, value)| value).collect();
        let theirs = self.original.variables(object.theirs);
        assert_eq!(sorted(ours), sorted(theirs), "the variables after {what}");
    }

    /// Loads the same bytes into both machines, which have to say the same about it. Returns how many problems there are.
    pub fn load_with_log(&mut self, data: &[u8], what: &str) -> usize {
        self.take_logs();
        let loaded = self.load(data);
        let [mut ours, mut theirs] = self.take_logs();
        ours.extend(loaded.problems.iter().map(|problem| problem.to_string().to_lowercase()));
        // The original says everything as often as it finds it, and this twice in other words.
        theirs.retain(|text| !text.starts_with("error: failed to read stack frame"));
        // The game's own functions do not know the names of their parameters. This one is not there in the test, so that the
        // original takes that in the script, which does.
        theirs.retain(|text| !(text.contains("function utility..wait in") && text.contains(" differs from ")));
        // The original always says this, and forgets the result. The port only does if the result is of no use.
        for texts in [&mut ours, &mut theirs] {
            texts.retain(|text| !text.starts_with("error: failed to load return value"));
        }
        let count = ours.len();
        let [ours, theirs] = [ours, theirs].map(BTreeSet::from_iter);
        let differences = [&ours - &theirs, &theirs - &ours];
        assert!(differences.iter().all(BTreeSet::is_empty), "only ours and only theirs for {what}: {differences:#?}");
        count
    }

    /// Saves both machines. Gives the bytes of the original, and then those of the port.
    pub fn save(&mut self) -> [Vec<u8>; 2] {
        self.try_save().unwrap_or_else(|| panic!("{:?}", self.original.log()))
    }

    /// As [`save`](Self::save), but gives nothing if the original cannot save.
    pub fn try_save(&mut self) -> Option<[Vec<u8>; 2]> {
        let theirs = self.saver.save(&self.original);
        let ours = self.machine.save(&self.natives, &mut self.world, &self.keeper);
        theirs.map(|theirs| [theirs, write_scripts(&ours)])
    }

    /// Loads the same bytes into both machines. Returns what became of them in the port.
    pub fn load(&mut self, data: &[u8]) -> Loaded {
        let is_valid = self.saver.load(&self.original, data);
        let saved = read_scripts(data);
        let loaded = self.machine.load(&self.natives, &mut self.world, &mut self.keeper, &saved);
        // The original only says so for some of the problems, and for all results. The texts are in its log.
        let is_explained = !loaded.problems.is_empty() || !saved.machine.returns.0.is_empty();
        assert!(is_valid || is_explained, "{:?}", self.original.log());
        loaded
    }
}
