//! What a tree is made of.

use bitflags::bitflags;
use f4_core::name::Name;

/// A place in a tree, with everything below it.
///
/// `T` says what a node does that the tree itself does not know how to do, such as to throw a grenade: a *task*. `Q` is
/// something that the tree wants to know, such as how likely it is: a *question*. Both mean nothing to the tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Node<T, Q> {
    /// What saves call it. Nodes with the same parent have different names, or the first one is meant.
    pub name: Name,
    /// What the node above may ask it before it chooses one.
    pub value: Option<Value<Q>>,
    /// What happens there.
    pub kind: Kind<T, Q>,
    /// The nodes directly below, in order.
    pub children: Vec<Self>,
}

/// What happens at a node.
///
/// Everything in a tree ends well or [fails](super::Status::Failed), and the node above decides what follows from that.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind<T, Q> {
    /// The top of a tree. It goes back to where the tree was called from.
    Root,
    /// Calls another tree.
    Link(Name),
    /// One child after the other, until one fails.
    Sequence,
    /// As [`Sequence`](Self::Sequence), but it begins again after the last one.
    Loop,
    /// One child of several.
    Choose {
        /// Which one.
        by: By,
        /// What follows when it has ended.
        then: Then,
    },
    /// The first child whose [value](Node::value) is not 0. Asks again after each of these many seconds, and breaks the
    /// child off if another one is the first then. Goes on with the next one only after such a break.
    Watch(f32),
    /// Its child, for as long as its own [value](Node::value) is not 0. Otherwise it fails.
    While,
    /// Its child, if something is true at the start.
    If {
        /// What has to be true.
        test: Test<Q>,
        /// Whether it fails if that is not true.
        or_fail: bool,
    },
    /// All children at the same time.
    Parallel(Together),
    /// All children at the same time, several times over.
    Spawn {
        /// How many times.
        count: Number<Q, u32>,
        /// When it ends.
        together: Together,
    },
    /// Its child, again and again.
    Repeat {
        /// After what it does so. It ends as its child did after anything else.
        after: After,
        /// Seconds between the end of the child and its next start.
        pause: f32,
    },
    /// Waits until its own [value](Node::value) is not 0.
    Wait,
    /// Waits for some seconds.
    Idle(Number<Q, f32>),
    /// Waits until somebody [wakes](super::Here::resume) its thread.
    Pause,
    /// Waits for an event, then its child, and again from the start. The task says which event.
    Await(T),
    /// Its child, once the thread has something that only one thread can have, such as the legs.
    Claim {
        /// What it needs.
        resource: Name,
        /// Who of several gets it.
        priority: Priority,
        /// How it gets it.
        manner: Claiming,
    },
    /// Breaks off whoever has a resource, and everybody who was interrupted, and ends when all have ended.
    Reset(Name),
    /// Its child, while the thread has a resource with another priority. Fails if the thread does not have it.
    Reprioritize {
        /// The resource that it has.
        resource: Name,
        /// How important it is now.
        priority: Priority,
    },
    /// Fails if something is not true.
    Check(Test<Q>),
    /// Asks something only for what that does, and never fails.
    Tell(Q),
    /// Waits for as long as something is true. Asks in each frame.
    WaitWhile(Test<Q>),
    /// Its child, with something in mind that all tasks below it share. It fails as soon as
    /// [that no longer holds](super::Mind::update_context).
    Context(T),
    /// A task.
    Do(T),
}

/// How one child of several is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// The next one. At first, that is the first one.
    Order,
    /// The next one whose [value](Node::value) is not 0.
    Condition,
    /// The next one whose [value](Node::value) is the same as that of the node itself.
    Match,
    /// The one whose place, counted from 0, is the value of the node itself.
    Place,
    /// The second of two if a roll of the dice is within the value of the node itself, which is the chance from 0 to 1.
    Coin,
    /// Each child has a chance from 0 to 1, its value. One of those that are lucky, whichever. Never the same one
    /// twice.
    Chance,
    /// One whichever, but those with a higher value more often. Never the same one twice.
    Weight,
}

/// What a node does when the child that it has chosen has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    /// It ends in the same way.
    End,
    /// It chooses another one if that failed, and fails if there is none left.
    TryOthers,
    /// As [`TryOthers`](Self::TryOthers), but only if the child failed in the moment in which the node began.
    TryOthersAtOnce,
    /// As [`TryOthers`](Self::TryOthers), but it begins again after a child that did not fail.
    TryOthersAndRepeat,
}

/// A number that a node needs: known from the start, or asked for.
#[derive(Clone, Debug, PartialEq)]
pub enum Number<Q, N> {
    /// Always the same.
    Fixed(N),
    /// The answer to a question.
    Asked(Q),
}

/// What a node is worth to the node above it, or what it goes by itself.
#[derive(Clone, Debug, PartialEq)]
pub enum Value<Q> {
    /// A chance or a weight.
    Amount(Number<Q, f32>),
    /// A whole number, such as the kind of a weapon.
    Choice(Number<Q, u32>),
    /// Whether something is true. It counts as 1 or 0.
    Test(Test<Q>),
}

/// Something that is true or not.
#[derive(Clone, Debug, PartialEq)]
pub enum Test<Q> {
    /// The answer is yes.
    Yes(Q),
    /// The other is not true.
    Not(Box<Self>),
    /// Both are true. The second is only asked if the first one is.
    Both(Box<[Self; 2]>),
    /// One of them is true. The second is only asked if the first one is not.
    Either(Box<[Self; 2]>),
    /// The answer is this number.
    Is(Q, u32),
    /// The answer is higher than this whole number.
    MoreThan(Q, u32),
    /// The answer is higher than this.
    Above(Q, f32),
    /// The answer is lower than this.
    Below(Q, f32),
    /// The dice say so. The number is the chance from 0 to 1.
    Chance(Number<Q, f32>),
}

impl<Q, N> Number<Q, N> {
    /// Translates the question.
    pub(super) fn try_map<Q2, E>(self, ask: &mut impl FnMut(Q) -> Result<Q2, E>) -> Result<Number<Q2, N>, E> {
        Ok(match self {
            Self::Fixed(number) => Number::Fixed(number),
            Self::Asked(question) => Number::Asked(ask(question)?),
        })
    }
}

impl<Q> Value<Q> {
    /// Translates the questions.
    pub(super) fn try_map<Q2, E>(self, ask: &mut impl FnMut(Q) -> Result<Q2, E>) -> Result<Value<Q2>, E> {
        Ok(match self {
            Self::Amount(number) => Value::Amount(number.try_map(ask)?),
            Self::Choice(number) => Value::Choice(number.try_map(ask)?),
            Self::Test(test) => Value::Test(test.try_map(ask)?),
        })
    }
}

impl<Q> Test<Q> {
    /// Translates the questions.
    pub(super) fn try_map<Q2, E>(self, ask: &mut impl FnMut(Q) -> Result<Q2, E>) -> Result<Test<Q2>, E> {
        Ok(match self {
            Self::Yes(question) => Test::Yes(ask(question)?),
            Self::Not(test) => Test::Not(Box::new(test.try_map(ask)?)),
            Self::Both(tests) => {
                let [first, second] = *tests;
                Test::Both(Box::new([first.try_map(ask)?, second.try_map(ask)?]))
            }
            Self::Either(tests) => {
                let [first, second] = *tests;
                Test::Either(Box::new([first.try_map(ask)?, second.try_map(ask)?]))
            }
            Self::Is(question, number) => Test::Is(ask(question)?, number),
            Self::MoreThan(question, number) => Test::MoreThan(ask(question)?, number),
            Self::Above(question, number) => Test::Above(ask(question)?, number),
            Self::Below(question, number) => Test::Below(ask(question)?, number),
            Self::Chance(chance) => Test::Chance(chance.try_map(ask)?),
        })
    }
}

/// How important it is to somebody to have a resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u32)]
#[expect(missing_docs, reason = "the names say it")]
pub enum Priority {
    Low = 1,
    Medium = 2,
    High = 3,
    VeryHigh = 4,
    Critical = 5,
}

bitflags! {
    /// When a node that runs several children at the same time ends. The values are those of saves.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Together: u32 {
        /// It waits for all of them. Otherwise it breaks the others off as soon as one has ended. It always does so if
        /// one fails.
        const WAIT_FOR_ALL = 1;
        /// It is breaking them off.
        const ENDING = 1 << 31;
    }

    /// After what a node repeats its child. The values are those of saves.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct After: u32 {
        /// After it ended well.
        const SUCCESS = 1;
        /// After it failed.
        const FAILURE = 2;
    }

    /// How a thread gets a resource. The values are those of saves.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Claiming: u32 {
        /// Lets whoever has it wait in the middle of what it does, and go on later. Otherwise that is broken off. Fails
        /// if somebody more important has it.
        const INTERRUPT = 1;
        /// Fails if somebody more important has it. Otherwise it waits.
        const NOW_OR_NEVER = 2;
        /// Fails when it loses the resource. Otherwise it waits to get it back, and starts its child again.
        const ONCE = 4;
        /// It has the resource.
        const ACTIVE = 1 << 31;
    }
}
