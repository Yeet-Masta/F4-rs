//! Made-up trees, and what everybody answers who is asked while they are walked.

use f4_ai::combat::tree::{After, By, Claiming, Kind, Next, Node, Number, Priority, Test, Then, Together, Value};
use f4_core::{name::Name, random::Random};

/// Says who is asked. Every task and every question in the trees of a case has another number.
pub type Mark = u32;

pub type MadeNode = Node<Task, Mark>;

/// What a node does that the tree does not know how to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Task {
    Act(Mark),
    Around(Mark),
    Await(Event),
    /// Takes the resource away from everybody for as long as it goes on. Otherwise as [`Act`](Self::Act).
    Seize(Mark),
}

/// Something that happens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    NewThreat,
    UnreachableTarget,
}

/// What somebody sees who is part of a tree. Both machines have to show the same, in the same order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seen {
    /// A task is started.
    Enter(Mark),
    /// A task goes on: whether that is right after its start, and whether its child has ended.
    Update(Mark, [bool; 2]),
    /// A task is broken off.
    Abort(Mark),
    Exit(Mark),
    /// How important it was to somebody to have the resource, and whether that could be taken away.
    Seized(u32, bool),
    /// A question, with the answer as bits.
    Asked(Mark, u32),
    /// Somebody changes what a context remembers.
    Told(Mark, u32),
    EnterContext(Mark),
    /// A context is brought up to date, and what it remembers.
    UpdateContext(Mark, u32),
    ExitContext(Mark, u32),
}

/// The answers of a case, which depend on who is asked and how often that happened before. So both machines get the
/// same ones for as long as they ask the same.
#[derive(Clone, Debug)]
pub struct Answers {
    seed: u32,
    asked: Vec<u32>,
    pub seen: Vec<Seen>,
    /// Whether everything ends, so that no task may stay. The game frees a thread then whether it has ended or not, and
    /// would go on with it in the next frame.
    pub is_stopping: bool,
}

impl Answers {
    pub fn new(seed: u32) -> Self {
        Self { seed, asked: Vec::new(), seen: Vec::new(), is_stopping: false }
    }

    /// Anything.
    fn bits(&mut self, mark: Mark) -> u32 {
        let place = mark as usize;
        if self.asked.len() <= place {
            self.asked.resize(place + 1, 0);
        }
        self.asked[place] += 1;
        let mixed = (u64::from(self.seed) << 32 | u64::from(mark) << 16 | u64::from(self.asked[place]))
            .wrapping_mul(0x9e37_79b9_7f4a_7c15);
        ((mixed ^ mixed >> 29).wrapping_mul(0xbf58_476d_1ce4_e5b9) >> 33) as u32
    }

    /// Yes, most of the time.
    pub fn test(&mut self, mark: Mark) -> bool {
        let answer = self.bits(mark) % 4 != 0;
        self.seen.push(Seen::Asked(mark, answer.into()));
        answer
    }

    /// A small number.
    pub fn choice(&mut self, mark: Mark) -> u32 {
        let answer = self.bits(mark) % 4;
        self.seen.push(Seen::Asked(mark, answer));
        answer
    }

    /// A chance, a weight or some seconds.
    pub fn amount(&mut self, mark: Mark) -> f32 {
        let answer: f32 = [0.0, 0.3, 0.7, 1.0, 2.5, -1.0][(self.bits(mark) % 6) as usize];
        self.seen.push(Seen::Asked(mark, answer.to_bits()));
        answer
    }

    /// What a task does next. Only those with a child can go down.
    pub fn next(&mut self, seen: Seen, mark: Mark, has_child: bool) -> Next {
        self.seen.push(seen);
        match self.bits(mark) % 16 {
            0..6 => Next::Stay,
            6..9 => Next::Ascend,
            9..11 => Next::Fail,
            11 => Next::Succeed,
            12 => Next::Restart,
            13 => Next::Pause,
            _ if has_child => Next::Descend,
            _ => Next::Stay,
        }
    }

    /// What a task does next that is broken off.
    pub fn after_abort(&mut self, mark: Mark) -> Next {
        self.seen.push(Seen::Abort(mark));
        if self.bits(mark) % 3 == 0 && !self.is_stopping { Next::Stay } else { Next::Ascend }
    }

    /// Whether a context still holds.
    pub fn holds(&mut self, mark: Mark, memory: u32) -> bool {
        self.seen.push(Seen::UpdateContext(mark, memory));
        self.bits(mark) % 12 != 0
    }
}

/// The names of the trees of a case. Each only calls later ones.
pub const TREES: [&str; 3] = ["Made First", "Made Second", "Made Third"];

/// What only one thread can have.
pub const RESOURCE: &str = "Movement";

/// Makes up the trees of a case.
pub struct Maker {
    seed: u32,
    random: Random,
    /// How many marks were given away.
    marks: Mark,
    /// How many nodes there are.
    nodes: u32,
}

/// Where a node is made.
#[derive(Clone, Copy)]
struct Place {
    tree: usize,
    depth: u32,
    in_context: bool,
    in_claim: bool,
}

impl Maker {
    pub fn new(seed: u32) -> Self {
        Self { seed, random: Random::new(seed), marks: 0, nodes: 0 }
    }

    pub fn trees(&mut self) -> Vec<(Name, MadeNode)> {
        let seed = self.seed;
        let make = |(tree, name): (usize, &&str)| {
            let place = Place { tree, depth: 0, in_context: false, in_claim: false };
            // In every third case, several want the same resource.
            let top = if tree == 0 && seed % 3 == 0 { self.contest(place) } else { self.node(place) };
            (
                Name::new(name),
                Node { name: Name::new(&root_name(name)), value: None, kind: Kind::Root, children: vec![top] },
            )
        };
        TREES.iter().enumerate().map(make).collect()
    }

    fn mark(&mut self) -> Mark {
        self.marks += 1;
        self.marks
    }

    fn below(&mut self, count: u32) -> u32 {
        self.random.below(count)
    }

    fn one_of<T: Copy>(&mut self, several: &[T]) -> T {
        several[self.below(several.len() as u32) as usize]
    }

    fn named(&mut self, kind: Kind<Task, Mark>, children: Vec<MadeNode>) -> MadeNode {
        self.nodes += 1;
        Node { name: Name::new(&format!("made {}", self.nodes)), value: None, kind, children }
    }

    fn act(&mut self, children: Vec<MadeNode>) -> MadeNode {
        let mark = self.mark();
        self.named(Kind::Do(Task::Act(mark)), children)
    }

    /// Several nodes. The last one is a task, so that nothing goes round for ever: tasks do not always end at once.
    fn several(&mut self, place: Place) -> Vec<MadeNode> {
        let count = self.below(3);
        let mut children: Vec<_> = (0..count).map(|_| self.node(place)).collect();
        children.push(self.act(Vec::new()));
        children
    }

    fn valued(&mut self, value: impl Fn(Mark) -> Value<Mark>, mut node: MadeNode) -> MadeNode {
        if node.value.is_some() || matches!(node.kind, Kind::Context(_)) {
            // One value is for the node itself, and not for the one above. The game has no context with a value, and
            // would ask that for its value instead of bringing it up to date.
            node = self.named(Kind::Sequence, vec![node]);
        }
        node.value = Some(value(self.mark()));
        node
    }

    /// Several nodes, each with a value.
    fn several_valued(&mut self, place: Place, value: impl Fn(Mark) -> Value<Mark>) -> Vec<MadeNode> {
        self.several(place).into_iter().map(|child| self.valued(&value, child)).collect()
    }

    fn node(&mut self, above: Place) -> MadeNode {
        let place = Place { depth: above.depth + 1, ..above };
        if place.depth > 4 || self.nodes > 60 {
            return self.leaf(place);
        }
        match self.below(20) {
            0 | 1 => self.leaf(place),
            2 => {
                let children = self.several(place);
                self.named(Kind::Sequence, children)
            }
            3 => {
                let children = self.several(place);
                self.named(Kind::Loop, children)
            }
            4 | 5 => self.choose(place),
            6 => {
                let children = self.several_valued(place, |mark| Value::Test(Test::Yes(mark)));
                let interval = self.one_of(&[0.0, 0.25, 1.0]);
                self.named(Kind::Watch(interval), children)
            }
            7 => {
                let child = self.node(place);
                let node = self.named(Kind::While, vec![child]);
                self.valued(|mark| Value::Test(Test::Yes(mark)), node)
            }
            8 => {
                let child = self.node(place);
                let or_fail = self.below(2) == 0;
                let mark = self.mark();
                let test = if self.below(2) == 0 { Test::Yes(mark) } else { Test::Chance(Number::Asked(mark)) };
                self.named(Kind::If { test, or_fail }, vec![child])
            }
            9 | 10 => {
                let children = self.several(place);
                self.named(Kind::Parallel(Together::empty()), children)
            }
            11 => {
                let child = self.node(place);
                let count = Number::Asked(self.mark());
                let together = self.one_of(&[Together::empty(), Together::WAIT_FOR_ALL]);
                self.named(Kind::Spawn { count, together }, vec![child])
            }
            12 => {
                let child = self.act(Vec::new());
                self.named(Kind::Repeat { after: After::all(), pause: 0.0 }, vec![child])
            }
            13 => {
                let child = self.node(place);
                let (after, pause) = self.one_of(&[
                    (After::all(), 0.001),
                    (After::SUCCESS, 0.001),
                    (After::FAILURE, 0.001),
                    (After::all(), 0.5),
                ]);
                self.named(Kind::Repeat { after, pause }, vec![child])
            }
            14 => {
                let child = self.node(place);
                let event = self.one_of(&[Event::NewThreat, Event::UnreachableTarget]);
                self.named(Kind::Await(Task::Await(event)), vec![child])
            }
            15 | 16 => self.claim(place),
            17 => {
                let child = self.node(Place { in_context: true, ..place });
                let mark = self.mark();
                self.named(Kind::Context(Task::Around(mark)), vec![child])
            }
            18 if place.in_claim => {
                let child = self.node(place);
                let (resource, priority) = (Name::new(RESOURCE), self.priority());
                self.named(Kind::Reprioritize { resource, priority }, vec![child])
            }
            _ => {
                let child = self.node(place);
                self.act(vec![child])
            }
        }
    }

    /// Several claims for the same resource at the same time, again and again.
    fn contest(&mut self, place: Place) -> MadeNode {
        let place = Place { depth: 1, ..place };
        let mut claims = (0..3 + self.below(2))
            .map(|_| {
                let claim = self.claim(place);
                let wait = Number::Asked(self.mark());
                let idle = self.named(Kind::Idle(wait), Vec::new());
                let children = vec![idle, claim];
                let turn = self.named(Kind::Sequence, children);
                self.named(Kind::Repeat { after: After::all(), pause: 0.001 }, vec![turn])
            })
            .collect::<Vec<_>>();
        let mark = self.mark();
        let wait = Number::Asked(self.mark());
        let turn = vec![self.named(Kind::Idle(wait), Vec::new()), self.named(Kind::Do(Task::Seize(mark)), Vec::new())];
        let turn = self.named(Kind::Sequence, turn);
        claims.push(self.named(Kind::Repeat { after: After::all(), pause: 0.001 }, vec![turn]));
        self.named(Kind::Parallel(Together::empty()), claims)
    }

    fn priority(&mut self) -> Priority {
        self.one_of(&[Priority::Low, Priority::Medium, Priority::High, Priority::VeryHigh, Priority::Critical])
    }

    fn claim(&mut self, place: Place) -> MadeNode {
        let child = self.node(Place { in_claim: true, ..place });
        let (resource, priority) = (Name::new(RESOURCE), self.priority());
        let manner = Claiming::from_bits_retain(self.below(8));
        self.named(Kind::Claim { resource, priority, manner }, vec![child])
    }

    /// Only the combinations that the game has.
    fn choose(&mut self, place: Place) -> MadeNode {
        let by = self.one_of(&[
            (By::Order, Then::TryOthers),
            (By::Order, Then::TryOthersAtOnce),
            (By::Order, Then::TryOthersAndRepeat),
            (By::Condition, Then::End),
            (By::Match, Then::End),
            (By::Place, Then::End),
            (By::Coin, Then::End),
            (By::Chance, Then::End),
            (By::Chance, Then::TryOthers),
            (By::Weight, Then::TryOthers),
        ]);
        let kind = Kind::Choose { by: by.0, then: by.1 };
        let choice = |mark| Value::Choice(Number::Asked(mark));
        let amount = |mark| Value::Amount(Number::Asked(mark));
        match by.0 {
            By::Order => {
                let children = self.several(place);
                self.named(kind, children)
            }
            By::Condition => {
                let children = self.several_valued(place, |mark| Value::Test(Test::Yes(mark)));
                self.named(kind, children)
            }
            By::Match => {
                let children = self.several_valued(place, |mark| Value::Choice(Number::Fixed(mark % 4)));
                let node = self.named(kind, children);
                self.valued(choice, node)
            }
            By::Place => {
                // The game does not look whether there are so many.
                let children = (0..4).map(|_| self.node(place)).collect();
                let node = self.named(kind, children);
                self.valued(choice, node)
            }
            By::Coin => {
                let children = vec![self.node(place), self.node(place)];
                let node = self.named(kind, children);
                self.valued(amount, node)
            }
            By::Chance | By::Weight => {
                let children = self.several_valued(place, amount);
                self.named(kind, children)
            }
        }
    }

    fn leaf(&mut self, place: Place) -> MadeNode {
        let mark = self.mark();
        let kind = match self.below(16) {
            0 if place.tree + 1 < TREES.len() => Kind::Link(Name::new(TREES[place.tree + 1])),
            1 if place.tree + 2 < TREES.len() => Kind::Link(Name::new(TREES[place.tree + 2])),
            2 => Kind::Idle(Number::Asked(mark)),
            3 => Kind::Idle(Number::Fixed(0.5)),
            4 => Kind::Pause,
            5 => Kind::Check(Test::Yes(mark)),
            6 => Kind::Check(Test::Not(Box::new(Test::Yes(mark)))),
            7 if place.in_context => Kind::Tell(mark),
            8 if place.in_context => Kind::WaitWhile(Test::Not(Box::new(Test::Yes(mark)))),
            9 => {
                let node = self.named(Kind::Wait, Vec::new());
                return self.valued(|mark| Value::Test(Test::Yes(mark)), node);
            }
            10 if place.in_claim => Kind::Reset(Name::new(RESOURCE)),
            _ => Kind::Do(Task::Act(mark)),
        };
        self.named(kind, Vec::new())
    }
}

/// What the top of a tree is called.
pub fn root_name(tree: &str) -> String {
    format!("Root - {tree}")
}
