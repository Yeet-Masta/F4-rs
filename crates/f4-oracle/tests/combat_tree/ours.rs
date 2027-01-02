//! Our machine in made-up trees.

use f4_ai::combat::tree::{Forest, Here, Holds, Machine, Mind, Moment, Next};
use f4_core::{name::Name, random::Random};
use f4_formats::Result;
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::time::Clock;

use crate::made::{Answers, Event, MadeNode, Mark, RESOURCE, Seen, TREES, Task};

/// Somebody who only answers.
struct Answering(Answers);

/// Everything of a case.
pub struct Ours {
    machine: Machine<Answering>,
    forest: Forest<Task, Mark>,
    clock: Clock,
    random: Random,
    mind: Answering,
}

impl Ours {
    pub fn new(trees: Vec<(Name, MadeNode)>, answers: Answers, random: Random) -> Self {
        let forest = Forest::new(trees).unwrap();
        Self { machine: Machine::default(), forest, clock: Clock::default(), random, mind: Answering(answers) }
    }

    fn with<R>(&mut self, action: impl FnOnce(&mut Machine<Answering>, &mut Moment<'_, Answering>) -> R) -> R {
        let Self { machine, forest, clock, random, mind } = self;
        action(machine, &mut Moment { forest, clock: *clock, random, mind })
    }

    pub fn start(&mut self) {
        let root = self.forest.root(Name::new(TREES[0])).unwrap();
        self.with(|machine, moment| machine.start(root, moment));
    }

    pub fn update(&mut self, seconds: f32) {
        self.clock.advance(seconds);
        self.with(Machine::update);
    }

    pub fn stop(&mut self) {
        self.mind.0.is_stopping = true;
        self.with(Machine::stop);
        self.mind.0.is_stopping = false;
    }

    pub fn tell(&mut self, event: Event) {
        self.with(|machine, moment| machine.tell(&event, moment));
    }

    pub fn abort_at(&mut self, tree: &str) {
        let root = self.forest.root(Name::new(tree)).unwrap();
        self.machine.abort_at(root);
    }

    pub fn save(&self) -> Vec<u8> {
        let mut forms = FormNumbers::default();
        let mut writer = Writer::new(&mut forms);
        self.machine.save(&self.mind, &self.forest, self.clock, &mut writer);
        writer.finish()
    }

    pub fn load(&mut self, data: &[u8]) {
        let forms = FormNumbers::default();
        let mut reader = Reader::new(data, &forms, 68);
        self.machine = self.with(|_, moment| Machine::load(&mut reader, moment)).unwrap();
        reader.finish().unwrap();
    }

    /// What was seen since the last time.
    pub fn seen(&mut self) -> Vec<Seen> {
        std::mem::take(&mut self.mind.0.seen)
    }

    /// The nodes that each thread is in, to show where somebody is.
    pub fn place(&self) -> Vec<Vec<Name>> {
        let path = |thread: &_| f4_ai::combat::tree::Thread::path(thread).map(|id| self.forest.node(id).name).collect();
        self.machine.threads().map(path).collect()
    }
}

/// The mark of a task, and whether its node has children.
fn about(task: &Task, here: &Here<'_, Answering>) -> (Mark, bool) {
    let has_child = here.node().is_some_and(|node| !node.children.is_empty());
    match *task {
        Task::Act(mark) | Task::Around(mark) | Task::Seize(mark) => (mark, has_child),
        Task::Await(_) => unreachable!("the machine itself does that"),
    }
}

impl Mind for Answering {
    type Task = Task;
    type Question = Mark;
    /// Only contexts remember something.
    type Memory = u32;
    type Event = Event;

    fn test(&mut self, &mark: &Mark, here: &mut Here<'_, Self>) -> bool {
        let is_told = here.node().is_some_and(|node| matches!(node.kind, f4_ai::combat::tree::Kind::Tell(_)));
        if is_told {
            let memory = here.context().unwrap();
            *memory += 10;
            self.0.seen.push(Seen::Told(mark, *memory));
            return true;
        }
        self.0.test(mark)
    }

    fn choice(&mut self, &mark: &Mark, _: &mut Here<'_, Self>) -> u32 {
        self.0.choice(mark)
    }

    fn amount(&mut self, &mark: &Mark, _: &mut Here<'_, Self>) -> f32 {
        self.0.amount(mark)
    }

    fn enter(&mut self, task: &Task, here: &mut Here<'_, Self>) -> (u32, Next) {
        let (mark, has_child) = about(task, here);
        if matches!(task, Task::Seize(_)) {
            let resource = Name::new(RESOURCE);
            let priority = here.priority_of(resource);
            self.0.seen.push(Seen::Seized(priority, here.seize(resource)));
        }
        (0, self.0.next(Seen::Enter(mark), mark, has_child))
    }

    fn update(&mut self, task: &Task, _: &mut u32, here: &mut Here<'_, Self>) -> Next {
        let (mark, has_child) = about(task, here);
        self.0.next(Seen::Update(mark, [here.is_first_update(), here.is_after_child()]), mark, has_child)
    }

    fn abort(&mut self, task: &Task, _: &mut u32, here: &mut Here<'_, Self>) -> Next {
        self.0.after_abort(about(task, here).0)
    }

    fn exit(&mut self, task: &Task, memory: u32, here: &mut Here<'_, Self>) {
        if matches!(task, Task::Seize(_)) {
            here.give_back(Name::new(RESOURCE));
        }
        self.0.seen.push(match *task {
            Task::Act(mark) | Task::Seize(mark) => Seen::Exit(mark),
            Task::Around(mark) => Seen::ExitContext(mark, memory),
            Task::Await(_) => unreachable!("the machine itself does that"),
        });
    }

    fn enter_context(&mut self, task: &Task, here: &mut Here<'_, Self>) -> (u32, Holds) {
        self.0.seen.push(Seen::EnterContext(about(task, here).0));
        // The context of the game that stands for all throws the dice twice here.
        here.random.unit();
        here.random.unit();
        (0, Holds::Still)
    }

    fn update_context(&mut self, task: &Task, memory: &mut u32, here: &mut Here<'_, Self>) -> Holds {
        *memory += 1;
        if self.0.holds(about(task, here).0, *memory) { Holds::Still } else { Holds::NoLonger }
    }

    fn is_awaited(&mut self, task: &Task, event: &Event, _: &mut Here<'_, Self>) -> bool {
        *task == Task::Await(*event)
    }

    fn save(&self, task: &Task, memory: &u32, _: Clock, writer: &mut Writer<'_>) {
        if matches!(task, Task::Around(_)) {
            writer.bytes(memory.to_le_bytes());
        }
    }

    fn load(&mut self, task: &Task, reader: &mut Reader<'_>, _: &mut Here<'_, Self>) -> Result<u32> {
        if matches!(task, Task::Around(_)) { reader.read() } else { Ok(0) }
    }
}
