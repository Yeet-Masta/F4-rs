//! All trees of the game, as they are put together when it starts.
//!
//! They are [outlines](Outline): tasks and questions are only named, as nothing is known here of what they do. Whoever
//! knows that translates them with [`Node::try_map`], and plants them in a [`Forest`](super::Forest).
//!
//! **Names of nodes** are part of saves, and every letter of them is the game's, also where they look odd. Only between
//! upper and lower case there is no difference.
//!
//! **Names of tasks and questions** are those of the game's classes and functions, so that one finds them again. Only
//! `CombatBehavior`, with which most of them begin, is left out. A question with `::` in it is a function, of the
//! fighter's state, weapon or [context](Kind::Context). One without is a setting, if it begins with `f`.

mod attack;
mod charge;
mod close;
mod cover;
mod ranged;
mod search;
mod whole;

use f4_core::name::Name;

use super::{After, By, Claiming, Kind, Node, Number, Priority, Test, Then, Together, Value};

/// Kinds of things in the inventory of somebody who fights, as answers and as values of nodes.
#[expect(missing_docs, reason = "the names say it")]
pub mod item {
    /// Nothing at all.
    pub const NONE: u32 = 0;
    pub const MELEE: u32 = 1;
    pub const RANGED: u32 = 2;
    pub const SHIELD: u32 = 3;
    pub const SPELL: u32 = 4;
    pub const STAFF: u32 = 6;
    pub const POTION: u32 = 7;
    pub const SCROLL: u32 = 8;
}

/// Kinds of weapons for somebody who is not near.
#[expect(missing_docs, reason = "the names say it")]
pub mod weapon {
    pub const BOW: u32 = 1;
    pub const GUN: u32 = 2;
    pub const GRENADE: u32 = 3;
    pub const THROWN: u32 = 4;
}

/// How a spell is cast.
pub mod casting {
    /// It is cast, and then it flies or works by itself.
    pub const ONCE: u32 = 1;
    /// It works for as long as one casts it.
    pub const CONTINUOUS: u32 = 2;
}

/// What somebody who can fly does.
pub mod flying {
    /// It is on the ground.
    pub const NOT: u32 = 0;
    /// It flies around.
    pub const CRUISING: u32 = 2;
    /// It sits on something high.
    pub const PERCHED: u32 = 5;
}

/// How fast somebody moves.
#[expect(missing_docs, reason = "the names say it")]
pub mod speed {
    pub const RUN: u32 = 5;
    pub const SPRINT: u32 = 7;
}

/// Which animation a task plays.
pub mod animation {
    /// A roar or a threat.
    pub const INTIMIDATE: u32 = 25;
}

/// How important it is to search a place.
#[expect(missing_docs, reason = "the names say it")]
pub mod search_place {
    pub const STANDARD: u32 = 1;
    pub const IMPORTANT: u32 = 2;
}

/// A tree whose tasks and questions are only named.
pub type Outline = Node<Words, Words>;

/// What the game calls a task or a question, and what it is told.
#[derive(Clone, Debug, PartialEq)]
pub struct Words {
    /// The class or the function.
    pub name: &'static str,
    /// What it is told, in order. That a question is about the fighter or the target is not in here.
    pub given: Vec<Given>,
}

/// Something that a task or a question is told.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Given {
    /// A number, such as seconds or a distance.
    Number(f32),
    /// A whole number, which most often stands for one of a few things.
    Count(u32),
    /// Yes or no.
    Flag(bool),
    /// That there is none, such as no place.
    Nothing,
    /// The name of something that the fighter remembers.
    Key(&'static str),
    /// The answer to a question at the moment when the task begins.
    Asked(&'static str),
}

impl From<&'static str> for Words {
    fn from(name: &'static str) -> Self {
        Self { name, given: Vec::new() }
    }
}

/// All trees with their names.
///
/// [`start`](super::Machine::start) begins with `Combat`, which calls the others.
pub fn all() -> Vec<(Name, Outline)> {
    let trees = [
        ("Combat", whole::combat()),
        ("Action", whole::action()),
        ("ActionEquipmentSelector", whole::action_equipment_selector()),
        ("Movement", whole::movement()),
        ("Gun", attack::gun()),
        ("Bow", attack::bow()),
        ("Grenade", attack::grenade()),
        ("Throw", attack::throw()),
        ("Melee", attack::melee()),
        ("Block", attack::block()),
        ("Magic", attack::magic()),
        ("UsePotion", attack::use_potion()),
        ("CloseMovement", close::close_movement()),
        ("Flight", close::flight()),
        ("ChargingMovement", charge::charging_movement()),
        ("ChargingCloseMovement", charge::charging_close_movement()),
        ("RangedMovement", ranged::ranged_movement()),
        ("FindAttackLocation", ranged::find_attack_location()),
        ("FlankingMovement", ranged::flanking_movement()),
        ("UseCover", cover::use_cover()),
        ("MoveInCover", cover::move_in_cover()),
        ("AvoidThreat", cover::avoid_threat()),
        ("Flee", cover::flee()),
        ("Hide", cover::hide()),
        ("MovementRequest", cover::movement_request()),
        ("Search", search::search()),
        ("AcquireObject", search::acquire_object()),
        ("ReturnToCombatArea", search::return_to_combat_area()),
        ("FindValidLocation", search::find_valid_location()),
        ("CheckUnreachableTarget", search::check_unreachable_target()),
        ("LowCombat", search::low_combat()),
    ];
    trees.map(|(name, tree)| (Name::new(name), node(format!("Root - {name}"), Kind::Root, [tree]))).into()
}

fn node(name: impl AsRef<str>, kind: Kind<Words, Words>, children: impl IntoIterator<Item = Outline>) -> Outline {
    Node { name: Name::new(name.as_ref()), value: None, kind, children: children.into_iter().collect() }
}

/// A task or a question that is told something.
fn with(name: &'static str, given: impl IntoIterator<Item = Given>) -> Words {
    Words { name, given: given.into_iter().collect() }
}

/// Calls another tree.
fn link(name: &str, tree: &str) -> Outline {
    node(name, Kind::Link(Name::new(tree)), [])
}

/// One after the other, until one fails.
fn sequence(name: &str, children: impl IntoIterator<Item = Outline>) -> Outline {
    node(name, Kind::Sequence, children)
}

/// One after the other, again and again, until one fails.
fn endless(name: &str, children: impl IntoIterator<Item = Outline>) -> Outline {
    node(name, Kind::Loop, children)
}

/// One of them.
fn choose(name: &str, by: By, children: impl IntoIterator<Item = Outline>) -> Outline {
    node(name, Kind::Choose { by, then: Then::End }, children)
}

/// The first one that works.
fn try_each(name: &str, children: impl IntoIterator<Item = Outline>) -> Outline {
    try_by(name, By::Order, children)
}

/// One of them, and another one if it fails.
fn try_by(name: &str, by: By, children: impl IntoIterator<Item = Outline>) -> Outline {
    node(name, Kind::Choose { by, then: Then::TryOthers }, children)
}

/// The first one that does not fail at once.
fn try_at_once(name: &str, children: impl IntoIterator<Item = Outline>) -> Outline {
    node(name, Kind::Choose { by: By::Order, then: Then::TryOthersAtOnce }, children)
}

/// The first one that works, again and again, until none does.
fn try_again_and_again(name: &str, children: impl IntoIterator<Item = Outline>) -> Outline {
    node(name, Kind::Choose { by: By::Order, then: Then::TryOthersAndRepeat }, children)
}

/// The first one whose value is not 0. Looks again after each of these many seconds.
fn watch(name: &str, seconds: f32, children: impl IntoIterator<Item = Outline>) -> Outline {
    node(name, Kind::Watch(seconds), children)
}

/// The child for as long as the value of this node is not 0.
fn as_long_as(name: &str, child: Outline) -> Outline {
    node(name, Kind::While, [child])
}

/// All at the same time, until the first one ends.
fn parallel(name: &str, children: impl IntoIterator<Item = Outline>) -> Outline {
    node(name, Kind::Parallel(Together::empty()), children)
}

/// The child as many times as a question says, all at the same time.
fn spawn(name: &str, count: impl Into<Words>, child: Outline) -> Outline {
    let count = Number::Asked(count.into());
    node(name, Kind::Spawn { count, together: Together::WAIT_FOR_ALL }, [child])
}

/// Seconds between two times of something that is repeated, if nobody says otherwise.
const PAUSE: f32 = 0.001;

/// The child again and again, whether it works or not.
fn repeat(name: &str, child: Outline) -> Outline {
    repeat_after_pause(name, PAUSE, child)
}

/// The child again and again, whether it works or not, with a pause of some seconds.
fn repeat_after_pause(name: &str, pause: f32, child: Outline) -> Outline {
    node(name, Kind::Repeat { after: After::all(), pause }, [child])
}

/// The child again and again, until it works.
fn repeat_until_it_works(name: &str, child: Outline) -> Outline {
    node(name, Kind::Repeat { after: After::FAILURE, pause: PAUSE }, [child])
}

/// Waits until the value of this node is not 0.
fn wait(name: &str) -> Outline {
    node(name, Kind::Wait, [])
}

/// Waits for some seconds.
fn idle(name: &str, seconds: Number<Words, f32>) -> Outline {
    node(name, Kind::Idle(seconds), [])
}

/// Waits until it is broken off.
fn pause(name: &str) -> Outline {
    node(name, Kind::Pause, [])
}

/// The child each time that something happens.
fn await_event(name: &str, event: &'static str, child: Outline) -> Outline {
    node(name, Kind::Await(event.into()), [child])
}

/// The child, once there is a resource for it.
fn claim(name: &str, resource: &str, priority: Priority, manner: Claiming, child: Outline) -> Outline {
    node(name, Kind::Claim { resource: Name::new(resource), priority, manner }, [child])
}

/// Takes a resource away from everybody.
fn reset(name: &str, resource: &str) -> Outline {
    node(name, Kind::Reset(Name::new(resource)), [])
}

/// The child, while a resource has another priority.
fn reprioritize(name: &str, resource: &str, priority: Priority, child: Outline) -> Outline {
    node(name, Kind::Reprioritize { resource: Name::new(resource), priority }, [child])
}

/// Fails if something is not true.
fn check(name: &str, test: Test<Words>) -> Outline {
    node(name, Kind::Check(test), [])
}

/// Asks something only for what that does.
fn tell(name: &str, question: impl Into<Words>) -> Outline {
    node(name, Kind::Tell(question.into()), [])
}

/// Waits for as long as something is true.
fn wait_while(name: &str, test: Test<Words>) -> Outline {
    node(name, Kind::WaitWhile(test), [])
}

/// The child, with something in mind that everything below shares.
fn context(name: &str, context: impl Into<Words>, child: Outline) -> Outline {
    node(name, Kind::Context(context.into()), [child])
}

/// A task.
fn act(name: &str, task: impl Into<Words>) -> Outline {
    act_above(name, task, [])
}

/// A task that runs others below it.
fn act_above(name: &str, task: impl Into<Words>, children: impl IntoIterator<Item = Outline>) -> Outline {
    node(name, Kind::Do(task.into()), children)
}

/// The child if something is true. Otherwise it fails.
fn only_if(test: Test<Words>, child: Outline) -> Outline {
    conditional("ConditionalNode", test, true, child)
}

/// The child if something is true. Otherwise nothing happens.
fn if_so(test: Test<Words>, child: Outline) -> Outline {
    conditional("ConditionalNode", test, false, child)
}

/// The child if the dice say so. Otherwise it fails.
fn if_lucky(chance: Number<Words, f32>, child: Outline) -> Outline {
    conditional("RandomNode", Test::Chance(chance), true, child)
}

/// The child if the dice say so. Otherwise nothing happens.
fn perhaps(chance: Number<Words, f32>, child: Outline) -> Outline {
    conditional("RandomNode", Test::Chance(chance), false, child)
}

fn conditional(kind: &str, test: Test<Words>, or_fail: bool, child: Outline) -> Outline {
    node(format!("{kind} - {}", child.name), Kind::If { test, or_fail }, [child])
}

/// A node that the one above chooses if something is true, or that looks at that itself.
fn valued(test: Test<Words>, node: Outline) -> Outline {
    with_value(Value::Test(test), node)
}

/// A node with a chance or a weight.
fn worth(amount: Number<Words, f32>, node: Outline) -> Outline {
    with_value(Value::Amount(amount), node)
}

/// A node with a number that never changes.
fn numbered(number: u32, node: Outline) -> Outline {
    with_value(Value::Choice(Number::Fixed(number)), node)
}

/// A node that is chosen if none before it is.
fn always(node: Outline) -> Outline {
    numbered(1, node)
}

/// A node that chooses one of its children by the answer to a question.
fn numbered_by(question: impl Into<Words>, node: Outline) -> Outline {
    with_value(Value::Choice(Number::Asked(question.into())), node)
}

fn with_value(value: Value<Words>, node: Outline) -> Outline {
    Node { name: Name::new(&format!("ValueNode - {}", node.name)), value: Some(value), ..node }
}

fn asked(question: impl Into<Words>) -> Number<Words, f32> {
    Number::Asked(question.into())
}

fn yes(question: impl Into<Words>) -> Test<Words> {
    Test::Yes(question.into())
}

fn not(test: Test<Words>) -> Test<Words> {
    Test::Not(Box::new(test))
}

fn both(first: Test<Words>, second: Test<Words>) -> Test<Words> {
    Test::Both(Box::new([first, second]))
}

fn either(first: Test<Words>, second: Test<Words>) -> Test<Words> {
    Test::Either(Box::new([first, second]))
}

fn is(question: impl Into<Words>, number: u32) -> Test<Words> {
    Test::Is(question.into(), number)
}

fn more_than(question: impl Into<Words>, number: u32) -> Test<Words> {
    Test::MoreThan(question.into(), number)
}

fn above(question: impl Into<Words>, number: f32) -> Test<Words> {
    Test::Above(question.into(), number)
}

fn below(question: impl Into<Words>, number: f32) -> Test<Words> {
    Test::Below(question.into(), number)
}
