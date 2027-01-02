//! The trees that the game builds when it starts, node by node against ours.

use f4_ai::combat::tree::{
    After, By, Claiming, Forest, Kind, Number, Test, Then, Together, Value,
    outline::{self, Given, Outline, Words},
};
use f4_core::name::Name;
use f4_oracle::game::{Game, game, text};

use crate::{
    functions::{function, key},
    name_classes,
};

/// `CombatBehaviorTreeManager::QInstance` and `CombatBehaviorTreeManager::InitializeTrees`.
const MANAGER: usize = 0x1_408a_95c0;
const BUILD_TREES: usize = 0x1_410c_a240;
/// `GetGameSettingValue<float>` and `RandomBoolChance`.
const SETTING: usize = 0x1_4114_2170;
const ROLL: usize = 0x1_4087_a320;
/// Where executables are mapped.
const BASE: usize = 0x1_4000_0000;

/// What every node of the game begins with.
#[repr(C)]
struct Node {
    functions: *const usize,
    name: usize,
    parent: *const Node,
    children: *const *const Node,
    count: u32,
}

impl Node {
    /// The name of its class, as the compiler wrote it.
    fn class(&self) -> String {
        // SAFETY: the compiler puts a description of the class before its table of functions.
        unsafe {
            let locator = *self.functions.sub(1) as *const u32;
            text((BASE + *locator.add(3) as usize + 0x10) as *const u8)
        }
    }

    fn children(&self) -> &[*const Node] {
        if self.count == 0 {
            return &[];
        }
        // SAFETY: the game keeps the children of a node for as long as it runs.
        unsafe { std::slice::from_raw_parts(self.children, self.count as usize) }
    }

    /// What follows after the part that all nodes have.
    fn own(&self) -> *const u8 {
        // SAFETY: nodes have an address there, also those that have nothing of their own.
        unsafe { (&raw const *self).add(1).cast() }
    }
}

/// What has to stand in memory: some bytes, and some pointers to things with a name.
#[derive(Default)]
struct Expected {
    bytes: Vec<Option<u8>>,
    names: Vec<(usize, Pointer)>,
}

/// What a pointer leads to.
#[derive(Clone, Copy, Debug)]
enum Pointer {
    /// A text of the game.
    Text(Name),
    /// A setting.
    Setting(&'static str),
}

impl Expected {
    fn align(&mut self, size: usize) {
        self.bytes.resize(self.bytes.len().next_multiple_of(size), None);
    }

    fn put<const N: usize>(&mut self, bytes: [u8; N]) -> &mut Self {
        self.align(N);
        self.bytes.extend(bytes.map(Some));
        self
    }

    fn put_address(&mut self, address: usize) -> &mut Self {
        self.put(address.to_le_bytes())
    }

    fn put_pointer(&mut self, pointer: Pointer) -> &mut Self {
        self.align(8);
        self.names.push((self.bytes.len(), pointer));
        self.bytes.extend([None; 8]);
        self
    }

    /// What a question is made of: its function, and what that is told.
    fn put_question(&mut self, question: &Words) -> &mut Self {
        self.align(8);
        match function(question.name) {
            Some(function) => {
                self.put_address(function.address);
                if function.is_wide {
                    self.put(0u32.to_le_bytes());
                    self.align(8);
                }
                self.bytes.extend(vec![None; function.people]);
                self.put_given(&question.given);
            }
            None => {
                self.put_address(SETTING).put_pointer(Pointer::Setting(question.name));
            }
        }
        self.align(8);
        self
    }

    fn put_given(&mut self, given: &[Given]) -> &mut Self {
        for &given in given {
            match given {
                Given::Number(number) => self.put(number.to_le_bytes()),
                Given::Count(number) => self.put(number.to_le_bytes()),
                Given::Flag(flag) => self.put([flag.into()]),
                Given::Nothing => self.put_address(0),
                Given::Key(name) => self.put_address(key(name)),
                Given::Asked(name) => self.put_question(&name.into()),
            };
        }
        self
    }

    fn put_test(&mut self, test: &Test<Words>) -> &mut Self {
        self.align(8);
        match test {
            Test::Yes(question) => self.put_question(question),
            // It is only part of the class.
            Test::Not(test) => self.put_test(test),
            Test::Both(tests) | Test::Either(tests) => self.put_test(&tests[0]).put_test(&tests[1]),
            Test::Is(question, number) | Test::MoreThan(question, number) => {
                self.put_question(question).put(number.to_le_bytes())
            }
            Test::Above(question, number) | Test::Below(question, number) => {
                self.put_question(question).put(number.to_le_bytes())
            }
            Test::Chance(chance) => self.put_address(ROLL).put_amount(chance),
        };
        self.align(8);
        self
    }

    fn put_amount(&mut self, amount: &Number<Words, f32>) -> &mut Self {
        match amount {
            Number::Fixed(number) => self.put(number.to_le_bytes()),
            Number::Asked(question) => self.put_question(question),
        }
    }

    /// Compares with the game's memory.
    fn check(&self, game: &Game, memory: *const u8) -> Result<(), String> {
        for (offset, &expected) in self.bytes.iter().enumerate() {
            // SAFETY: the node's class says that it has as many bytes, which was compared first.
            let found = unsafe { *memory.add(offset) };
            if expected.is_some_and(|expected| expected != found) {
                return Err(format!("byte {offset} is {found:#x} and not {expected:#x?}"));
            }
        }
        for &(offset, pointer) in &self.names {
            // SAFETY: as above, and all of these are pointers to objects of the game. The name of a setting comes after
            // its functions and its value.
            let (is_right, found) = unsafe {
                let place = memory.add(offset).cast::<usize>();
                match pointer {
                    Pointer::Text(name) => {
                        let found = game.text(place.expose_provenance());
                        (name.eq_ignore_ascii_case(&found), found)
                    }
                    Pointer::Setting(name) => {
                        let found = text(*((*place + 0x10) as *const *const u8));
                        (name == found, found)
                    }
                }
            };
            if !is_right {
                return Err(format!("it has {found} and not {pointer:?}"));
            }
        }
        Ok(())
    }
}

/// What the name of a node's class begins with, and what else is in it.
fn class(kind: &Kind<Words, Words>) -> (&'static str, String) {
    let behavior = |name: &str| format!("VCombatBehavior{name}@@");
    let given = |words: &Words| match words.given.len() {
        0 => "TreeNodeObject@",
        1 => "TreeNodeObject1@",
        2 => "TreeNodeObject2@",
        _ => "TreeNodeObject3@",
    };
    match kind {
        Kind::Root => ("TreeRootNode@", String::new()),
        Kind::Link(_) => ("TreeLinkNode@", String::new()),
        Kind::Sequence => ("TreeNodeObject@", behavior("Sequence")),
        Kind::Loop => ("TreeNodeObject@", behavior("Loop")),
        Kind::Choose { by, then } => {
            let by = match by {
                By::Order => "Next",
                By::Condition => "Conditional",
                By::Match => "Value",
                By::Place => "Index",
                By::Coin => "RandomChoice",
                By::Chance => "RandomChance",
                By::Weight => "WeightedRandom",
            };
            let then = match then {
                Then::End => "Child",
                Then::TryOthers => "Fallback",
                Then::TryOthersAtOnce => "ImmediateFallback",
                Then::TryOthersAndRepeat => "LoopFallback",
            };
            ("TreeNodeObject@", format!("V?$CombatBehavior{then}Selector@V{by}ChildSelector@@@@"))
        }
        Kind::Watch(_) => {
            ("TreeNodeObject1@", "V?$CombatBehaviorDynamicSelector@VConditionalChildSelector@@@@M".to_owned())
        }
        Kind::While => ("TreeNodeObject@", behavior("DynamicConditionalNode")),
        Kind::If { .. } => ("TreeConditionalNode@", String::new()),
        Kind::Parallel(Together::WAIT_FOR_ALL) => ("TreeNodeObject1@", behavior("Parallel")),
        Kind::Parallel(_) => ("TreeNodeObject@", behavior("Parallel")),
        Kind::Spawn { .. } => ("TreeNodeObject2@", behavior("SpawnParallel")),
        Kind::Repeat { after, pause } => match (*after == After::all(), *pause == PAUSE) {
            (true, true) => ("TreeNodeObject@", behavior("Repeat")),
            (true, false) => ("TreeNodeObject1@", behavior("Repeat") + "M"),
            (false, _) => ("TreeNodeObject1@", behavior("Repeat") + "W4FLAGS@"),
        },
        Kind::Wait => ("TreeNodeObject@", behavior("WaitForCondition")),
        Kind::Idle(_) => ("TreeNodeObject1@", behavior("Idle")),
        Kind::Pause => ("TreeNodeObject@", behavior("Pause")),
        Kind::Await(event) => ("TreeNodeObject@", format!("V{}@@", event.name)),
        Kind::Claim { manner, .. } if manner.is_empty() => ("TreeNodeObject2@", behavior("AcquireResource")),
        Kind::Claim { .. } => ("TreeNodeObject3@", behavior("AcquireResource")),
        Kind::Reset(_) => ("TreeNodeObject1@", behavior("ResetResource")),
        Kind::Reprioritize { .. } => ("TreeNodeObject2@", behavior("ChangeResourcePriority")),
        // The one that looks when the node is entered is the same to everybody else.
        Kind::Check(Test::Is(..)) => ("TreeNodeCondition@", String::new()),
        Kind::Check(_) => ("TreeNodeEvaluateFunction@", String::new()),
        Kind::Tell(_) => ("TreeNodeExecuteFunction@", String::new()),
        Kind::WaitWhile(_) => ("TreeNodeUpdateFunction@", String::new()),
        Kind::Context(words) => {
            let start = match words.given.len() {
                0 => "TreeCreateContextNode@",
                1 => "TreeCreateContextNode1@",
                _ => "TreeCreateContextNode2@",
            };
            (start, behavior(words.name))
        }
        Kind::Do(words) => match words.name.split_once(" and ") {
            Some((first, second)) => {
                (given(words), format!("V?$CombatBehaviorComposite@{}{}@", behavior(first), behavior(second)))
            }
            None => (given(words), behavior(words.name)),
        },
    }
}

/// Seconds between two times of a node that repeats its child, if the tree does not say it.
const PAUSE: f32 = 0.001;

/// What a node has in memory beside its name and its children.
fn own(kind: &Kind<Words, Words>) -> Expected {
    let mut own = Expected::default();
    match kind {
        Kind::Link(tree) => own.put_pointer(Pointer::Text(*tree)),
        Kind::If { test, or_fail } => own.put_test(test).put([(*or_fail).into()]),
        Kind::Watch(interval) => own.put(interval.to_le_bytes()),
        Kind::Spawn { count: Number::Asked(count), together } => {
            own.put_question(count).put(together.bits().to_le_bytes())
        }
        Kind::Spawn { count: Number::Fixed(_), .. } => unreachable!("the game has none"),
        Kind::Repeat { after, .. } if *after != After::all() => own.put(after.bits().to_le_bytes()),
        Kind::Repeat { pause, .. } if *pause != PAUSE => own.put(pause.to_le_bytes()),
        Kind::Idle(seconds) => own.put_amount(seconds),
        Kind::Claim { resource, priority, manner } => {
            own.put_pointer(Pointer::Text(*resource)).put((*priority as u32).to_le_bytes());
            if *manner != Claiming::empty() {
                own.put(manner.bits().to_le_bytes());
            }
            &mut own
        }
        Kind::Reset(resource) => own.put_pointer(Pointer::Text(*resource)),
        Kind::Reprioritize { resource, priority } => {
            own.put_pointer(Pointer::Text(*resource)).put((*priority as u32).to_le_bytes())
        }
        Kind::Check(test) | Kind::WaitWhile(test) => own.put_test(test),
        Kind::Tell(question) => own.put_question(question),
        Kind::Context(words) | Kind::Do(words) => own.put_given(&words.given),
        Kind::Root
        | Kind::Sequence
        | Kind::Loop
        | Kind::Choose { .. }
        | Kind::While
        | Kind::Parallel(_)
        | Kind::Repeat { .. }
        | Kind::Wait
        | Kind::Pause
        | Kind::Await(_) => &mut own,
    };
    own
}

/// The operators in a test, in the order in which the compiler writes them.
fn operators(test: &Test<Words>, found: &mut Vec<&'static str>) {
    match test {
        Test::Yes(_) | Test::Chance(_) => {}
        Test::Not(test) if matches!(**test, Test::Is(..)) => found.push("OpNotEquals"),
        Test::Not(test) => {
            operators(test, found);
            found.push("OpNot");
        }
        Test::Both(tests) | Test::Either(tests) => {
            tests.iter().for_each(|test| operators(test, found));
            found.push(if matches!(test, Test::Both(_)) { "OpAnd" } else { "OpOr" });
        }
        Test::Is(..) => found.push("OpEquals"),
        Test::MoreThan(..) | Test::Above(..) => found.push("OpGreaterThan"),
        Test::Below(..) => found.push("OpLessThan"),
    }
}

/// Compares the class of a node with what its kind asks for.
fn check_class(game: &Node, start: &str, rest: &str, test: Option<&Test<Words>>) -> Result<(), String> {
    let class = game.class();
    let start_matches =
        class.trim_start_matches(".?AV").trim_start_matches("?$").starts_with(&format!("CombatBehavior{start}"));
    if !start_matches || !class.contains(rest) {
        return Err(format!("it is a {class} and not a {start} with {rest}"));
    }
    // That something is equal to true says no more than that it is true.
    let class = class.replace("_NUOpEquals@@", "");
    let found: Vec<_> = class.match_indices("UOp").map(|(at, _)| class[at + 1..].split('@').next()).collect();
    let mut expected = Vec::new();
    if let Some(test) = test {
        operators(test, &mut expected);
    }
    if found != expected.iter().copied().map(Some).collect::<Vec<_>>() {
        return Err(format!("{class} has {found:?} and not {expected:?}"));
    }
    Ok(())
}

/// Compares one node and all below it. Gives how many there are.
fn check(game: &Game, theirs: &Node, ours: &Outline) -> Result<usize, String> {
    check_node(game, theirs, ours).map_err(|problem| format!("{}: {problem}", ours.name))?;
    let mut count = 1;
    for (&child, ours) in theirs.children().iter().zip(&ours.children) {
        // SAFETY: the game keeps its nodes for as long as it runs.
        let child = unsafe { &*child };
        if !std::ptr::eq(child.parent, theirs) {
            return Err(format!("{} has another parent", ours.name));
        }
        count += check(game, child, ours)?;
    }
    Ok(count)
}

fn check_node(game: &Game, theirs: &Node, ours: &Outline) -> Result<(), String> {
    // SAFETY: the name is a `BSFixedString`.
    let name = unsafe { game.text((&raw const theirs.name).expose_provenance()) };
    if !name.eq_ignore_ascii_case(&ours.name) {
        return Err(format!("the game calls it {name}"));
    }
    if theirs.children().len() != ours.children.len() {
        return Err(format!("{} children and not {}", theirs.children().len(), ours.children.len()));
    }

    let mut inner = theirs;
    if let Some(value) = &ours.value {
        // The game puts the value into a node of its own around the other.
        let mut own = Expected::default();
        let (number, test) = match value {
            Value::Amount(amount) => {
                own.put_amount(amount);
                ("TreeValueNodeT@M", None)
            }
            Value::Choice(Number::Fixed(number)) => {
                own.put(number.to_le_bytes());
                ("TreeValueNodeT@I", None)
            }
            Value::Choice(Number::Asked(question)) => {
                own.put_question(question);
                ("TreeValueNodeT@I", None)
            }
            Value::Test(test) => {
                own.put_test(test);
                ("TreeValueNodeT@I", Some(test))
            }
        };
        check_class(theirs, number, "", test)?;
        // SAFETY: the class says that there is a pointer to the other node, and then the value.
        unsafe {
            inner = &**theirs.own().cast::<*const Node>();
            own.check(game, theirs.own().add(8))?;
        }
    }

    let (start, rest) = class(&ours.kind);
    let test = match &ours.kind {
        Kind::If { test, .. } | Kind::Check(test) | Kind::WaitWhile(test) => Some(test),
        _ => None,
    };
    check_class(inner, start, &rest, test)?;
    own(&ours.kind).check(game, inner.own())?;

    // `Validate`, the ninth function, says whether the number of children and their kinds fit.
    // SAFETY: the signature of `CombatBehaviorTreeNode::Validate`.
    let is_valid = unsafe {
        let validate = game.function::<unsafe extern "win64" fn(&Node, &Node) -> bool>(*theirs.functions.add(8));
        validate(theirs, theirs)
    };
    if !is_valid {
        return Err("the game does not like it".to_owned());
    }
    Ok(())
}

#[test]
#[ignore = "needs the game's executable"]
fn trees_are_those_that_the_game_builds() {
    let game = game();
    name_classes(&game);
    // SAFETY: the signatures of both functions. The manager has a table with an entry for each tree, of which each has
    // its name, a pointer to the tree and one to the next entry, which is null if the place is free. A tree has a table
    // of functions, its name and its top.
    let theirs: Vec<(String, &Node)> = unsafe {
        let manager = game.function::<unsafe extern "win64" fn() -> usize>(MANAGER)();
        game.function::<unsafe extern "win64" fn(usize)>(BUILD_TREES)(manager);
        let places = *((manager + 0xc) as *const u32) as usize;
        let table = *((manager + 0x28) as *const *const [usize; 3]);
        let entries = std::slice::from_raw_parts(table, places).iter().filter(|entry| entry[2] != 0);
        entries.map(|entry| (game.text(entry[1] + 8), &**((entry[1] + 0x10) as *const *const Node))).collect()
    };

    let ours = outline::all();
    let mut count = 0;
    let mut failures = Vec::new();
    for (name, tree) in &ours {
        let Some((_, root)) = theirs.iter().find(|(other, _)| other.eq_ignore_ascii_case(name)) else {
            failures.push(format!("the game has no tree {name}"));
            continue;
        };
        match check(&game, root, tree) {
            Ok(nodes) => count += nodes,
            Err(problem) => failures.push(format!("{name}: {problem}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!((ours.len(), count), (theirs.len(), 509));
    Forest::new(ours).unwrap();
}
