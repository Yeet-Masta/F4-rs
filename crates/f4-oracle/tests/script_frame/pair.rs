//! The game's own machine in its frame, and the port in its own.

use std::mem;

use f4_core::name::Name;
use f4_forms::FormId;
use f4_gameplay::scripts::{
    debug::Logging,
    frame::{Host as _, Loading, Scripts},
    later::Line,
};
use f4_oracle::game::Game;
use f4_script::{Handle, Limits, Natives, ObjectId, Request, Run, StackId, Ticket, Value};

use super::{
    compiled::Class,
    deeds::{self, OURS, THEIRS},
    game::{self, Budgets, Keeper},
    kitchen::{Chore, Kitchen, now},
    original::{Files, Object, Original, Variable, make_text},
};

/// Both at once.
pub struct Pair<'a> {
    pub original: Original<'a>,
    pub keeper: Keeper,
    pub scripts: Scripts<Kitchen>,
    pub kitchen: Kitchen,
    /// The log of the original since the start.
    log: String,
}

/// The same object in both.
#[derive(Clone, Copy)]
pub struct Twin {
    pub theirs: Object,
    pub ours: ObjectId,
    pub handle: Handle,
}

/// How a frame goes.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Running,
    Menu,
    /// A game is being saved.
    Frozen,
}

/// The files of classes.
pub fn files(classes: impl IntoIterator<Item = Class>) -> Files {
    let base = Class { name: "ScriptObject", ..Class::default() };
    let classes = classes.into_iter().chain([base]);
    Files::new(classes.map(|class| (class.name.to_lowercase(), class.file())).collect())
}

impl<'a> Pair<'a> {
    pub fn new(game: &'a mut Game, files: &Files, budgets: Budgets, logging: Logging) -> Self {
        OURS.take();
        game::prepare(game);
        game::set(budgets, &logging);
        let original = Original::new(game, Files::clone(files));
        original.register(0, "Pawn");
        let keeper = Keeper::new(&original);
        original.add_deeds();

        let limits = Limits { update_budget: budgets.update, script_budget: budgets.scripts, ..Limits::default() };
        let loading = Loading { budget: budgets.loading };
        let kitchen = Kitchen::new(Files::clone(files), logging);
        let scripts = Scripts::new(limits, &loading, deeds::natives());
        Self { original, keeper, scripts, kitchen, log: String::new() }
    }

    /// Adds functions for the port. The original has to have them already.
    pub fn add(&mut self, add: impl FnOnce(&mut Natives<Kitchen>)) {
        add(&mut self.scripts.natives);
    }

    pub fn object(&mut self, class: &str, form: u32) -> Twin {
        let handle = Handle::Form(FormId(form));
        let theirs = self.original.object(class).unwrap_or_else(|| panic!("{class}: {:?}", self.original.log()));
        self.original.bind(theirs, handle.bits());
        let ours = self.scripts.machine.create(&mut self.kitchen, Name::new(class)).unwrap();
        self.scripts.machine.bind(ours, handle);
        Twin { theirs, ours, handle }
    }

    /// Puts one object into a property of another.
    pub fn give(&mut self, object: Twin, property: &str, other: Twin) {
        let theirs = Variable { kind: super::original::get(other.theirs.0, 8), value: other.theirs.0 };
        assert!(self.original.set_property(object.theirs, property, &theirs));
        let class = self.scripts.machine.class_of(other.ours).unwrap();
        let ours = Value::Object { handle: other.handle, class };
        let Scripts { machine, natives, .. } = &mut self.scripts;
        machine.set_property(natives, &mut self.kitchen, object.ours, Name::new(property), ours).unwrap();
    }

    /// Asks for a function, at any moment of the frame.
    pub fn start(&mut self, number: u32, class: &str, object: Option<Twin>, function: &str, arguments: &[Value]) {
        let theirs: Vec<_> = arguments.iter().map(their_value).collect();
        self.original.start(number, class, object.map(|object| object.theirs), function, &theirs);
        self.kitchen.requests().push(Request::Run(Run {
            target: object.map(|object| object.handle),
            class: Name::new(class),
            function: Name::new(function),
            arguments: arguments.to_vec(),
            ticket: Some(Ticket(number)),
        }));
    }

    /// Puts something off for both. Returns whether there was room.
    pub fn put_off(&mut self, line: Line, stack: u32, chore: &Chore) -> bool {
        let has_room = game::put_off(line, stack, chore.clone());
        assert_eq!(self.kitchen.later.put_off(line, StackId(stack), chore.clone()).is_ok(), has_room);
        has_room
    }

    /// Takes a stack that waits from the timers, for something else that ends its wait.
    pub fn take_waiting(&self, choose: impl FnOnce(&[u32]) -> Option<u32>) -> Option<u32> {
        let stack = OURS.with_borrow(|diary| choose(&diary.waiting))?;
        for diary in [&OURS, &THEIRS] {
            diary.with_borrow_mut(|diary| diary.waiting.retain(|&other| other != stack));
        }
        Some(stack)
    }

    /// One frame, of which each part is compared. Returns how much happened.
    pub fn frame(&mut self, kind: Kind, seconds: f32, days: f32) -> Happened {
        let mut clock = now;
        let mut happened = Happened::default();
        let is_in_menu = matches!(kind, Kind::Menu);
        self.keeper.tick(seconds, is_in_menu, days);
        self.scripts.tick(seconds, is_in_menu, days);
        assert_eq!(*self.scripts.clocks(), self.keeper.clocks());
        let Self { keeper, scripts, kitchen, .. } = self;
        match kind {
            Kind::Running => {
                let jobs = keeper.update();
                scripts.update(kitchen, &mut clock);
                happened += self.compare("the update");
                self.keeper.take_turns(jobs);
                self.scripts.take_turns(&mut self.kitchen);
                happened += self.compare("the first turn");
                let jobs = self.keeper.do_deeds();
                self.scripts.do_deeds(&mut self.kitchen, &mut clock);
                happened += self.compare("what was put off");
                self.keeper.take_turns(jobs);
                self.scripts.take_turns(&mut self.kitchen);
                happened += self.compare("the second turn");
            }
            Kind::Menu => {
                keeper.run_in_menu();
                scripts.update(kitchen, &mut clock);
                scripts.run(kitchen, &mut clock);
                happened += self.compare("a menu");
                self.keeper.do_few_deeds();
                self.scripts.do_few_deeds(&mut self.kitchen, &mut clock);
                happened += self.compare("what was put off in a menu");
            }
            Kind::Frozen => {
                keeper.freeze(true);
                scripts.freeze();
                let before = keeper.clocks();
                keeper.tick(seconds, false, days + 1.0);
                scripts.tick(seconds, false, days + 1.0);
                assert_eq!(before.played, keeper.clocks().played);
                assert_eq!(*scripts.clocks(), keeper.clocks());
                keeper.swap_queues();
                scripts.update(kitchen, &mut clock);
                scripts.take_turns(kitchen);
                scripts.do_deeds(kitchen, &mut clock);
                keeper.freeze(false);
                scripts.thaw();
                let still = self.compare("standing still");
                assert_eq!((still.events, still.ended), (0, 0));
            }
        }
        happened
    }

    /// The player has travelled.
    pub fn catch_up(&mut self, days: f32) -> Happened {
        self.keeper.tick(0.0, false, days);
        self.keeper.catch_up();
        self.scripts.catch_up(&mut self.kitchen, days, &mut now);
        assert_eq!(*self.scripts.clocks(), self.keeper.clocks());
        self.compare("catching up")
    }

    /// Compares what both did since the last time.
    pub fn compare(&mut self, what: &str) -> Happened {
        let [ours, theirs] = [&OURS, &THEIRS].map(|diary| diary.with_borrow_mut(|diary| mem::take(&mut diary.events)));
        assert!(ours == theirs, "what the game did in {what}: ours {ours:#?}, theirs {theirs:#?}");
        let [our_wait, their_wait] = [&OURS, &THEIRS].map(|diary| diary.with_borrow(|diary| diary.waiting.clone()));
        assert_eq!(our_wait, their_wait, "who waits after {what}");
        let ended = mem::take(&mut self.kitchen.finished);
        let theirs = self.original.ended();
        assert!(ended.len() == theirs.len(), "what ended in {what}: ours {ended:?}, theirs {theirs:?}");
        for (ours, theirs) in ended.iter().zip(theirs) {
            let is_same = match (&ours.1, &theirs.1) {
                // Only times are numbers here. The original makes seconds of ticks by two factors that are not exact.
                (&Value::Number(ours), &Value::Number(theirs)) => (ours - theirs).abs() <= theirs * 1e-6,
                (ours, theirs) => ours == theirs,
            };
            assert!(is_same && ours.0 == theirs.0, "what ended in {what}: ours {ours:?}, theirs {theirs:?}");
        }
        for (_, text) in self.original.log() {
            self.log += text.trim_end_matches('\n');
            self.log += "\n";
        }
        Happened { events: ours.len(), ended: ended.len(), texts: ours }
    }

    /// Compares all that the log says since the start, and returns it.
    pub fn compare_logs(&mut self) -> String {
        let ours = self.kitchen.log("Papyrus.0.log");
        // The original spells names as it saw them first, also in other tests.
        let small = |log: &str| log.to_lowercase();
        assert!(small(&ours) == small(&self.log), "ours:\n{ours}\ntheirs:\n{}", self.log);
        ours
    }
}

/// How much happened in a part of a frame.
#[derive(Debug, Default)]
pub struct Happened {
    pub events: usize,
    pub ended: usize,
    pub texts: Vec<String>,
}

impl std::ops::AddAssign for Happened {
    fn add_assign(&mut self, other: Self) {
        self.events += other.events;
        self.ended += other.ended;
        self.texts.extend(other.texts);
    }
}

fn their_value(value: &Value) -> Variable {
    match value {
        Value::None => Variable::default(),
        Value::Text(text) => Variable { kind: 2, value: make_text(text) },
        &Value::Integer(number) => Variable { kind: 3, value: number as u32 as usize },
        Value::Number(number) => Variable { kind: 4, value: number.to_bits() as usize },
        &Value::Bool(yes) => Variable { kind: 5, value: yes.into() },
        other => panic!("{other:?} is not made here"),
    }
}
