//! What a machine does in small trees, worked out by hand. The comparison with the game is a test of `f4-oracle`.

use f4_core::{name::Name, random::Random};
use f4_formats::Result;
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::time::Clock;

use super::{
    After, By, Claiming, Forest, Here, Holds, Kind, Machine, Mind, Mistake, Moment, Next, Node, NodeId, Number,
    Priority, Test, Then, Together, Value,
    outline::{self, Outline},
};

/// What a task does, and a question answers, is part of the tree here.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Task {
    /// Ends well, or fails, after some updates.
    Work {
        updates: u32,
        fails: bool,
    },
    /// Starts again each time, for ever.
    Restart,
    /// Takes the legs for as long as it goes on.
    Seize,
    /// Is over as soon as [`Fighter::is_over`] says so.
    Around,
    Alarm,
}

/// Says what happens, in the order in which it does.
#[derive(Default)]
struct Fighter {
    diary: Vec<String>,
    /// The answer to all questions.
    answer: bool,
    is_over: bool,
    /// Whether tasks that are broken off want to finish something first.
    lingers: bool,
    own_tree: Option<NodeId>,
}

type Tree = Node<Task, ()>;

fn node(name: &str, kind: Kind<Task, ()>, children: Vec<Tree>) -> Tree {
    Node { name: Name::new(name), value: None, kind, children }
}

fn work(name: &str, updates: u32) -> Tree {
    node(name, Kind::Do(Task::Work { updates, fails: false }), Vec::new())
}

fn fail(name: &str, updates: u32) -> Tree {
    node(name, Kind::Do(Task::Work { updates, fails: true }), Vec::new())
}

fn try_each(name: &str, children: Vec<Tree>) -> Tree {
    node(name, Kind::Choose { by: By::Order, then: Then::TryOthers }, children)
}

fn claim(name: &str, priority: Priority, manner: Claiming, child: Tree) -> Tree {
    node(name, Kind::Claim { resource: legs(), priority, manner }, vec![child])
}

fn all_of(name: &str, children: Vec<Tree>) -> Tree {
    node(name, Kind::Parallel(Together::WAIT_FOR_ALL), children)
}

fn legs() -> Name {
    Name::new("legs")
}

impl Fighter {
    fn note(&mut self, what: &str, here: &Here<'_, Self>) {
        let name = here.node().map_or("nowhere", |node| &node.name);
        self.diary.push(format!("{what} {name}"));
    }
}

impl Mind for Fighter {
    type Task = Task;
    type Question = ();
    /// How often a task or a context was brought up to date.
    type Memory = u32;
    type Event = &'static str;

    fn test(&mut self, (): &(), here: &mut Here<'_, Self>) -> bool {
        self.note("ask", here);
        if let Some(child) = here.running_child() {
            self.diary.push(format!("while {}", child.name));
        }
        self.answer
    }

    fn choice(&mut self, (): &(), _: &mut Here<'_, Self>) -> u32 {
        2
    }

    fn amount(&mut self, (): &(), _: &mut Here<'_, Self>) -> f32 {
        1.5
    }

    fn enter(&mut self, task: &Task, here: &mut Here<'_, Self>) -> (u32, Next) {
        self.note("enter", here);
        if *task == Task::Seize {
            let is_seized = here.seize(legs());
            self.diary.push(format!("seized: {is_seized}"));
        }
        (0, Next::Stay)
    }

    fn update(&mut self, task: &Task, memory: &mut u32, here: &mut Here<'_, Self>) -> Next {
        *memory += 1;
        match *task {
            Task::Work { updates, .. } if *memory < updates => Next::Stay,
            Task::Work { fails: true, .. } => Next::Fail,
            Task::Work { .. } => Next::Ascend,
            Task::Restart => Next::Restart,
            Task::Seize if here.place().is_some() => Next::Stay,
            Task::Seize | Task::Around | Task::Alarm => Next::Ascend,
        }
    }

    fn abort(&mut self, _: &Task, _: &mut u32, _: &mut Here<'_, Self>) -> Next {
        if self.lingers { Next::Stay } else { Next::Ascend }
    }

    fn exit(&mut self, task: &Task, memory: u32, here: &mut Here<'_, Self>) {
        self.diary.push(format!("exit after {memory}"));
        if *task == Task::Seize {
            here.give_back(legs());
        }
    }

    fn enter_context(&mut self, _: &Task, here: &mut Here<'_, Self>) -> (u32, Holds) {
        self.note("enter", here);
        (0, Holds::Still)
    }

    fn update_context(&mut self, _: &Task, memory: &mut u32, _: &mut Here<'_, Self>) -> Holds {
        *memory += 1;
        if self.is_over { Holds::NoLonger } else { Holds::Still }
    }

    fn hear(&mut self, _: &Task, _: &mut u32, event: &Self::Event, here: &mut Here<'_, Self>) {
        self.diary.push(format!("hear {event}"));
        here.abort();
    }

    fn is_awaited(&mut self, _: &Task, event: &Self::Event, _: &mut Here<'_, Self>) -> bool {
        *event == "alarm"
    }

    fn own_tree(&self, name: Name) -> Option<NodeId> {
        self.own_tree.filter(|_| name == Name::new("called"))
    }

    fn save(&self, _: &Task, memory: &u32, _: Clock, writer: &mut Writer<'_>) {
        writer.bytes(memory.to_le_bytes());
    }

    fn load(&mut self, _: &Task, reader: &mut Reader<'_>, _: &mut Here<'_, Self>) -> Result<u32> {
        reader.read()
    }
}

/// A fighter in a tree.
struct Case {
    machine: Machine<Fighter>,
    forest: Forest<Task, ()>,
    clock: Clock,
    random: Random,
    fighter: Fighter,
}

impl Case {
    /// Starts at the top of the first tree.
    fn new(trees: Vec<(&str, Tree)>) -> Self {
        let first = Name::new(trees[0].0);
        let planted = trees
            .into_iter()
            .map(|(name, tree)| (Name::new(name), node(&format!("Root - {name}"), Kind::Root, vec![tree])));
        let forest = Forest::new(planted).unwrap();
        let (random, fighter) = (Random::new(1), Fighter { answer: true, ..Fighter::default() });
        let mut case = Self { machine: Machine::default(), forest, clock: Clock::default(), random, fighter };
        let root = case.forest.root(first).unwrap();
        case.with(|machine, moment| machine.start(root, moment));
        case
    }

    fn one(tree: Tree) -> Self {
        Self::new(vec![("tree", tree)])
    }

    fn with<R>(&mut self, action: impl FnOnce(&mut Machine<Fighter>, &mut Moment<'_, Fighter>) -> R) -> R {
        let Self { machine, forest, clock, random, fighter } = self;
        action(machine, &mut Moment { forest, clock: *clock, random, mind: fighter })
    }

    /// Lets a tenth of a second pass, and gives what happened.
    fn frame(&mut self) -> Vec<String> {
        self.clock.advance(0.1);
        self.with(Machine::update);
        self.news()
    }

    fn news(&mut self) -> Vec<String> {
        std::mem::take(&mut self.fighter.diary)
    }

    /// The last node of each thread, in order.
    fn places(&self) -> Vec<&str> {
        let last = |thread: &super::Thread<Fighter>| thread.path().last().map_or("", |id| &*self.forest.node(id).name);
        self.machine.threads().map(last).collect()
    }

    fn save(&self) -> Vec<u8> {
        let mut forms = FormNumbers::default();
        let mut writer = Writer::new(&mut forms);
        self.machine.save(&self.fighter, &self.forest, self.clock, &mut writer);
        writer.finish()
    }

    fn load(&mut self, data: &[u8]) -> Result<()> {
        let forms = FormNumbers::default();
        self.machine = self.with(|_, moment| Machine::load(&mut Reader::new(data, &forms, 68), moment))?;
        Ok(())
    }
}

#[test]
fn a_sequence_ends_with_the_first_failure() {
    let sequence = node("sequence", Kind::Sequence, vec![work("a", 1), fail("b", 2), work("c", 1)]);
    let mut case = Case::one(try_each("selector", vec![sequence, work("d", 5)]));
    assert_eq!(case.frame(), ["enter a", "exit after 1", "enter b"]);
    assert_eq!(case.places(), ["b"]);
    assert_eq!(case.frame(), ["exit after 2", "enter d"]);
}

#[test]
fn what_has_ended_begins_again_in_the_next_frame() {
    let mut case = Case::one(work("a", 1));
    for _ in 0..3 {
        assert_eq!(case.frame(), ["enter a", "exit after 1"]);
    }
}

#[test]
fn another_child_takes_over_when_its_turn_comes() {
    let valued = |node: Tree, value| Node { value: Some(value), ..node };
    let first = valued(work("first", 9), Value::Test(Test::Yes(())));
    let other = valued(work("ValueNode - other", 9), Value::Choice(Number::Fixed(1)));
    let mut case = Case::one(node("watch", Kind::Watch(0.15), vec![first, other]));
    case.fighter.answer = false;
    assert_eq!(case.frame(), ["ask watch", "enter ValueNode - other"]);
    case.fighter.answer = true;
    // Only a tenth of a second has passed.
    assert_eq!(case.frame(), [""; 0]);
    assert_eq!(case.frame(), ["ask watch", "while ValueNode - other", "exit after 2", "enter first"]);
}

#[test]
fn a_context_that_ends_is_a_failure_for_the_node_above() {
    let context = node("context", Kind::Context(Task::Around), vec![work("inside", 9)]);
    let mut case = Case::one(try_each("selector", vec![context, work("outside", 9)]));
    assert_eq!(case.frame(), ["enter context", "enter inside"]);
    case.fighter.is_over = true;
    // The context was brought up to date once at its start, and once now.
    assert_eq!(case.frame(), ["exit after 1", "exit after 2", "enter outside"]);
    assert_eq!(case.places(), ["outside"]);
}

/// The original leaves the task in this moment as if it had entered it, and then takes what the context remembers for
/// what the node above does.
#[test]
fn a_context_can_end_while_a_task_below_it_starts_again() {
    let restarting = node("inside", Kind::Do(Task::Restart), Vec::new());
    let context = node("context", Kind::Context(Task::Around), vec![restarting]);
    let mut case = Case::one(try_each("selector", vec![context, work("outside", 9)]));
    assert_eq!(case.frame(), ["enter context", "enter inside", "exit after 1"]);
    assert_eq!(case.places(), ["context"]);
    case.fighter.is_over = true;
    assert_eq!(case.frame(), ["exit after 2", "enter outside"]);
    assert_eq!(case.places(), ["outside"]);
}

/// Otherwise the node above the context would go on, and whoever waits for it to end would wait for ever.
#[test]
fn a_context_that_ended_does_not_hide_that_all_is_broken_off() {
    let context = node("context", Kind::Context(Task::Around), vec![work("inside", 9)]);
    let repeat = node("repeat", Kind::Repeat { after: After::all(), pause: 0.01 }, vec![context]);
    let mut case = Case::one(all_of("both", vec![repeat, work("beside", 9)]));
    assert_eq!(case.frame(), ["enter context", "enter inside", "enter beside"]);
    (case.fighter.is_over, case.fighter.lingers) = (true, true);
    assert_eq!(case.frame(), [""; 0]);
    case.machine.abort_at(case.forest.root(Name::new("tree")).unwrap());
    assert_eq!(case.frame(), [""; 0]);
    case.fighter.lingers = false;
    // All of it ends, and the next frame begins at the top.
    let ends = case.frame();
    assert_eq!(ends.iter().filter(|line| line.starts_with("exit")).count(), 3, "{ends:?}");
    case.fighter.is_over = false;
    assert_eq!(case.frame(), ["enter context", "enter inside", "enter beside"]);
}

#[test]
fn tests_are_put_together() {
    let (yes, no) = (|| Test::Yes(()), || Test::Not(Box::new(Test::Yes(()))));
    let mut case = Case::one(work("a", 9));
    case.frame();
    // Every choice is 2, and every amount 1.5.
    let expected = [
        (Test::Both(Box::new([yes(), yes()])), true, 2),
        (Test::Both(Box::new([yes(), no()])), false, 2),
        (Test::Both(Box::new([no(), yes()])), false, 1),
        (Test::Either(Box::new([no(), no()])), false, 2),
        (Test::Either(Box::new([no(), yes()])), true, 2),
        (Test::Either(Box::new([yes(), no()])), true, 1),
        (Test::Is((), 2), true, 0),
        (Test::Is((), 1), false, 0),
        (Test::MoreThan((), 1), true, 0),
        (Test::MoreThan((), 2), false, 0),
        (Test::Above((), 1.25), true, 0),
        (Test::Above((), 1.5), false, 0),
        (Test::Below((), 1.75), true, 0),
        (Test::Below((), 1.5), false, 0),
    ];
    for (test, answer, questions) in expected {
        let found = case.with(|machine, moment| machine.main.map(|main| machine.test(main, &test, moment)));
        assert_eq!((found, case.news().len()), (Some(answer), questions), "{test:?}");
    }
}

#[test]
fn who_is_more_important_breaks_others_off() {
    let weak = claim("weak claim", Priority::Low, Claiming::empty(), work("weak", 9));
    let strong = claim("strong claim", Priority::High, Claiming::empty(), work("strong", 2));
    let late = node("late", Kind::Sequence, vec![work("before", 2), strong]);
    let mut case = Case::one(all_of("both", vec![weak, late]));
    assert_eq!(case.frame(), ["enter weak", "enter before"]);
    assert_eq!(case.machine.priority_of(legs()), 1);
    assert_eq!(case.frame(), ["exit after 2", "exit after 2", "enter strong"]);
    assert_eq!(case.machine.priority_of(legs()), 3);
    // Then the other one has its turn again, from the start.
    assert_eq!(case.frame(), ["exit after 2", "enter weak"]);
    assert_eq!(case.machine.priority_of(legs()), 1);
}

#[test]
fn who_is_interrupted_goes_on_where_it_was() {
    let weak = claim("weak claim", Priority::Low, Claiming::empty(), work("weak", 4));
    let strong = claim("strong claim", Priority::High, Claiming::INTERRUPT, work("strong", 2));
    let late = node("late", Kind::Sequence, vec![work("before", 2), strong]);
    let mut case = Case::one(all_of("both", vec![weak, late]));
    assert_eq!(case.frame(), ["enter weak", "enter before"]);
    assert_eq!(case.frame(), ["exit after 2", "enter strong"]);
    assert_eq!(case.frame(), ["exit after 2"]);
    // Two updates before, one right after the other had ended, and one now.
    assert_eq!(case.frame(), ["exit after 4"]);
    assert_eq!(case.machine.priority_of(legs()), 0);
}

#[test]
fn what_is_seized_comes_back() {
    let walking = claim("claim", Priority::Critical, Claiming::empty(), work("walk", 4));
    let seizing = node("seize", Kind::Do(Task::Seize), Vec::new());
    let mut case = Case::one(all_of("both", vec![walking, seizing]));
    assert_eq!(case.frame(), ["enter walk", "enter seize", "seized: true"]);
    assert_eq!(case.machine.priority_of(legs()), u32::MAX);
    assert_eq!(case.frame(), [""; 0]);
    case.with(|machine, moment| machine.tell(&"stop", moment));
    assert_eq!(case.news(), ["hear stop", "hear stop"]);
}

#[test]
fn an_event_wakes_who_waits_for_it() {
    let mut case = Case::one(node("await", Kind::Await(Task::Alarm), vec![work("run", 1)]));
    assert_eq!(case.frame(), [""; 0]);
    case.with(|machine, moment| machine.tell(&"bird", moment));
    assert_eq!(case.frame(), [""; 0]);
    case.with(|machine, moment| machine.tell(&"alarm", moment));
    assert_eq!(case.frame(), ["enter run", "exit after 1"]);
    assert_eq!(case.frame(), [""; 0]);
}

/// The original only lets go of tasks that want to finish something, and never tells them.
#[test]
fn everything_cleans_up_when_a_fight_ends() {
    let context = node("context", Kind::Context(Task::Around), vec![all_of("both", vec![work("a", 9), work("b", 9)])]);
    let mut case = Case::one(context);
    case.frame();
    case.with(Machine::stop);
    // The context was brought up to date once more before the first of its tasks.
    assert_eq!(case.news(), ["exit after 1", "exit after 1", "exit after 2"]);
    assert!(case.places().is_empty());
    assert_eq!(case.frame(), [""; 0]);
}

/// The original never comes back from this.
#[test]
fn a_loop_without_a_rest_ends_with_the_frame() {
    let mut case = Case::one(node("loop", Kind::Loop, vec![node("ask", Kind::Tell(()), Vec::new())]));
    let asked = case.frame().len();
    assert!((10_000..100_000).contains(&asked), "{asked}");
    assert_eq!(case.frame().len(), asked);
}

#[test]
fn a_fighter_can_have_a_tree_of_its_own() {
    let call = || node("call", Kind::Link(Name::new("called")), Vec::new());
    let mut case = Case::new(vec![("tree", call()), ("called", work("usual", 1)), ("other", work("special", 1))]);
    assert_eq!(case.frame(), ["enter usual", "exit after 1"]);
    case.fighter.own_tree = case.forest.root(Name::new("other"));
    assert_eq!(case.frame(), ["enter special", "exit after 1"]);
}

#[test]
fn breaking_off_a_tree_leaves_the_others_alone() {
    let call = node("call", Kind::Link(Name::new("called")), Vec::new());
    let mut case = Case::new(vec![("tree", all_of("both", vec![call, work("a", 9)])), ("called", work("b", 9))]);
    assert_eq!(case.frame(), ["enter b", "enter a"]);
    case.machine.abort_at(case.forest.root(Name::new("called")).unwrap());
    assert_eq!(case.frame(), ["exit after 1"]);
    assert_eq!(case.places(), ["both", "a"]);
}

/// The layout follows from the original's functions for saving, such as `CombatBehaviorThread::SaveGame`.
#[test]
fn saves_have_the_layout_of_the_game() {
    let inner = node("repeat", Kind::Repeat { after: After::all(), pause: 0.5 }, vec![work("act", 9)]);
    let mut case = Case::one(claim("claim", Priority::High, Claiming::ONCE, inner));
    assert_eq!(case.frame(), ["enter act"]);

    // Number 1, normal, at a node, no marks, and two nodes. The repeat is without a timer, and the task has had one
    // update.
    let child = [
        &[1u8, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 2 << 2][..],
        b"\x06\0repeat\x03\0\0\0\0\0\0\x3f\xff\xff\x7f\xff\xff\xff\x7f\xff",
        b"\x03\0act\x01\0\0\0",
    ]
    .concat();
    // Number 0, paused. Priority 3, and the bits for `ONCE` and for having it.
    let main = [
        &[0u8, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 2 << 2][..],
        b"\x0b\0Root - tree",
        b"\x05\0claim\x04\0legs\x03\0\0\0\x04\0\0\x80",
        &[(child.len() as u8) << 2],
        &child,
    ]
    .concat();
    let length = ((main.len() as u16) << 2 | 1).to_le_bytes();
    // The next number, a main thread, both threads in order, and the legs: they belong to 1, which was started for 0.
    let expected = [
        &[2, 0, 0, 0, 1][..],
        &length,
        &main,
        &[2 << 2, 0, 0, 0, 0, 1, 0, 0, 0, 1 << 2],
        b"\x04\0legs\x01\0\0\0",
        &[0, 1 << 2, 3, 0, 0, 0, 0, 0, 0, 0],
    ]
    .concat();
    assert_eq!(case.save(), expected);

    case.load(&expected).unwrap();
    // Both threads were counted once more, as in the game. Nothing depends on that number.
    assert_eq!(case.save()[0], 4);
    assert_eq!(case.save()[1..], expected[1..]);
    assert_eq!(case.places(), ["claim", "act"]);
    assert!(case.load(&expected[..expected.len() - 1]).is_err());
}

/// The layout is that of the test above: the next number, a main thread, its length, its number and status, and then
/// the way it goes.
#[test]
fn a_thread_that_was_on_its_way_up_goes_on_there() {
    let sequence = node("a sequence with a name that is not short", Kind::Sequence, vec![work("a", 9), work("b", 9)]);
    let mut case = Case::one(sequence);
    assert_eq!(case.frame(), ["enter a"]);
    let mut data = case.save();
    let way = 4 + 1 + 2 + 4 + 4;
    assert_eq!(data[way..way + 4], [1, 0, 0, 0]);
    data[way] = 0;
    case.load(&data).unwrap();
    assert_eq!(case.places(), ["a"]);
    assert_eq!(case.frame(), ["exit after 1", "enter b"]);
}

#[test]
fn a_node_that_is_gone_counts_as_a_failure() {
    let tree = |gone: &str| try_each("selector", vec![work(gone, 9), work("other", 9)]);
    let mut before = Case::one(tree("gone"));
    before.frame();
    let data = before.save();
    let mut after = Case::one(tree("new"));
    after.load(&data).unwrap();
    assert_eq!(after.places(), ["selector"]);
    assert_eq!(after.frame(), ["enter other"]);
}

#[test]
fn trees_that_cannot_be_walked_are_refused() {
    let plant = |tree: Tree| Forest::new([(Name::new("tree"), node("root", Kind::Root, vec![tree]))]).map(|_| ());
    let name = Name::new("bad");
    let wrong = [
        (node("bad", Kind::Sequence, Vec::new()), Mistake::Children(name, 0)),
        (node("bad", Kind::Pause, vec![work("a", 1)]), Mistake::Children(name, 1)),
        (node("bad", Kind::Choose { by: By::Coin, then: Then::End }, vec![work("a", 1)]), Mistake::Children(name, 1)),
        (node("bad", Kind::Wait, Vec::new()), Mistake::Value(name)),
        (node("watch", Kind::Watch(1.0), vec![work("bad", 1)]), Mistake::Value(name)),
        (
            Node { value: Some(Value::Amount(Number::Fixed(1.0))), ..node("bad", Kind::Wait, Vec::new()) },
            Mistake::Value(name),
        ),
        (node("bad", Kind::Link(Name::new("none")), Vec::new()), Mistake::Link(name, Name::new("none"))),
        (node("bad", Kind::Root, vec![work("a", 1)]), Mistake::Root(name)),
    ];
    for (tree, mistake) in wrong {
        assert_eq!(plant(tree), Err(mistake));
    }
    assert_eq!(plant(work("good", 1)), Ok(()));
    let twice = [0, 1].map(|_| (name, node("root", Kind::Root, vec![work("a", 1)])));
    assert_eq!(Forest::new(twice).map(|_| ()), Err(Mistake::Twice(name)));
}

#[test]
fn all_trees_of_the_game_can_be_walked() {
    fn count(tree: &Outline) -> usize {
        1 + tree.children.iter().map(count).sum::<usize>()
    }

    let trees = outline::all();
    assert_eq!((trees.len(), trees.iter().map(|(_, tree)| count(tree)).sum::<usize>()), (31, 509));
    let forest = Forest::new(trees).unwrap();
    assert!(forest.root(Name::new("Combat")).is_some());
}

#[test]
fn outlines_are_translated_with_all_their_questions() {
    let mut names = Vec::new();
    let mut nodes = 0;
    for (_, tree) in outline::all() {
        let translated = tree.try_map(
            &mut |_, task| {
                nodes += 1;
                Ok::<_, &str>(task.name)
            },
            &mut |_, question| {
                names.push(question.name);
                Ok(question.name.len())
            },
        );
        assert!(translated.is_ok());
    }
    assert!(names.contains(&"CombatAIFormulas::CalcCircleChance") && names.contains(&"fCombatSearchLookTime"));
    assert_eq!((nodes, names.len()), (197, 141));

    let (_, gun) = outline::all().swap_remove(4);
    let refused = gun.try_map(&mut |name, _| Err::<(), _>(name), &mut |_, _| Ok(()));
    assert_eq!(refused, Err(Name::new("Gun Context")));
}
