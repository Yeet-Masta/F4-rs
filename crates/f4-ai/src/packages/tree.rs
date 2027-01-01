//! The steps of a package, and how people go through them.
//!
//! A template has a tree of [`Step`]s: [procedures](Procedure), such as to travel somewhere, and groups of steps that
//! people do one after the other, by chance, all at once, or only the first that fits. [`go_on`] does the steps of one
//! frame. What it has to remember until the next one is the [`Progress`] of that person.
//!
//! This module only decides which step is next. Whether conditions are true, what a procedure does and what it
//! remembers, all of that is up to a [`Performer`].

pub mod behavior;
mod groups;
mod needs;
pub mod saves;
pub mod simple;

use f4_core::random::Random;
use f4_forms::{
    Link,
    condition::Conditions,
    package::{Package, Procedure, Step, StepKind, StepOrder, Steps},
};

use self::{behavior::Person, groups::Frame};
use super::rules::flags::Manner;

/// Who does the steps of a package.
pub trait Performer: Person {
    /// What is remembered of a procedure while the person does it.
    type State;

    /// Whether all conditions of a step are true. They are about the person, who is also their target, in the scope of
    /// the package.
    fn hold(&mut self, conditions: &Conditions) -> bool;

    /// Whether an input of the package is there and stands for something now.
    fn has_input(&mut self, input: u8) -> bool;

    /// Starts to remember something of a procedure. The person does not do anything yet.
    fn begin(&mut self, procedure: &Procedure) -> Self::State;

    /// Does a procedure for a frame.
    fn go_on(&mut self, procedure: &Procedure, state: &mut Self::State, turn: &mut Turn) -> Outcome;

    /// Ends a procedure, whether it was finished or not.
    fn stop(&mut self, state: Self::State);

    /// Forgets the place where the person spends time. A group does this after each of its steps.
    fn forget_sandbox_place(&mut self);

    /// Chooses the order of steps that people do by chance.
    fn random(&mut self) -> &mut Random;
}

/// How a step went in a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Outcome {
    /// It is not finished.
    Continues,
    /// It is finished.
    Succeeded,
    /// It cannot be done. For groups this is the same as if it was finished.
    Failed,
    /// The person has another package now, so this one does not go on.
    Left,
}

/// What procedures of a package share for a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Turn {
    /// Whether conditions are looked at again, also of steps that go on.
    pub rechecks: bool,
    /// Whether the package is done.
    pub is_done: bool,
    /// Whether the next procedure follows at once, and not in the next frame.
    pub goes_on_at_once: bool,
    /// Whether a procedure decides by itself how fast the person is at the end of their way.
    pub controls_speed_at_goal: bool,
    /// Whether the person does not slow down at the end of their way.
    pub keeps_speed_at_goal: bool,
}

/// How far somebody is with a step.
#[derive(Clone, Debug, PartialEq)]
pub enum Progress<S> {
    /// They do a procedure.
    Procedure(S),
    /// They do steps one after the other.
    Sequence(Current<S>),
    /// They do the first step that fits.
    Stacked(Current<S>),
    /// They do steps in an order that chance decided.
    Random {
        /// Which step they do. Its place is one in `order`.
        current: Current<S>,
        /// The places of all steps.
        order: Vec<u32>,
    },
    /// They do several steps at once: those with these places, which go up.
    Simultaneous(Vec<(u32, Self)>),
}

/// Which step of a group somebody does.
#[derive(Clone, Debug, PartialEq)]
pub struct Current<S> {
    /// Its place. If they do none, they look for one from here.
    pub place: u32,
    /// How far they are with it. Nothing if they do none.
    pub progress: Option<Box<Progress<S>>>,
}

/// The steps of a package. Those of most are in the template that it is based on, which `find` looks up.
pub fn steps<'a>(package: &'a Package, find: impl Fn(Link<Package>) -> Option<&'a Package>) -> Option<&'a Step> {
    /// The original has no limit, and ends in an endless loop if packages are based on each other.
    const MOST_TEMPLATES: usize = 64;

    let mut package = package;
    for _ in 0..MOST_TEMPLATES {
        let Some(template) = package.based_on else { return package.procedures.as_ref() };
        package = find(template)?;
    }
    None
}

/// Does the steps of a package for a frame, and gives what the procedures said at the end.
///
/// `step` holds all [steps](steps) of the package, and `progress` is nothing when somebody begins with it. The package
/// is done if [`Turn::is_done`] says so afterwards, and can be so from the start, if `turn` says it.
pub fn go_on<P: Performer>(
    package: &Package,
    step: &Step,
    progress: &mut Option<Progress<P::State>>,
    performer: &mut P,
    turn: Turn,
) -> Turn {
    /// How many procedures can follow each other in one frame.
    const MOST_ROUNDS: usize = 20;

    let progress = progress.get_or_insert_with(|| Progress::new(step, performer));
    if turn.rechecks {
        *performer.manner() = Manner::from(package);
    }
    let mut frame = Frame { interrupt: package.interrupt, performer, turn };
    for _ in 0..MOST_ROUNDS {
        frame.turn.goes_on_at_once = false;
        if frame.go_on(step, progress) == Outcome::Left {
            frame.turn.is_done = false;
            break;
        }
        if !frame.turn.goes_on_at_once {
            break;
        }
    }
    frame.turn
}

impl<S> Progress<S> {
    /// Nothing of the step is done yet.
    fn new<P: Performer<State = S>>(step: &Step, performer: &mut P) -> Self {
        match &step.what {
            StepKind::Procedure(procedure) => Self::Procedure(performer.begin(procedure)),
            StepKind::Steps(steps) => match steps.order {
                StepOrder::Sequence => Self::Sequence(Current::default()),
                StepOrder::Stacked => Self::Stacked(Current::default()),
                StepOrder::Random => {
                    let order = shuffled(steps.steps.len(), performer.random());
                    Self::Random { current: Current::default(), order }
                }
                StepOrder::Simultaneous => Self::Simultaneous(Vec::new()),
            },
        }
    }

    fn stop<P: Performer<State = S>>(self, performer: &mut P) {
        match self {
            Self::Procedure(state) => performer.stop(state),
            Self::Sequence(mut current) | Self::Stacked(mut current) | Self::Random { mut current, .. } => {
                current.stop(performer);
            }
            Self::Simultaneous(running) => running.into_iter().for_each(|(_, progress)| progress.stop(performer)),
        }
    }
}

impl<S> Current<S> {
    fn stop<P: Performer<State = S>>(&mut self, performer: &mut P) {
        if let Some(progress) = self.progress.take() {
            progress.stop(performer);
        }
    }
}

impl<S> Default for Current<S> {
    fn default() -> Self {
        Self { place: 0, progress: None }
    }
}

/// An order of so many steps.
///
/// Each one changes places with one before it, and never with itself. So no step has the place that it has in the
/// record if there are several, and two always come in the other order. This is so in the original.
fn shuffled(count: usize, random: &mut Random) -> Vec<u32> {
    let mut order: Vec<u32> = (0..count as u32).collect();
    for last in (1..count).rev() {
        order.swap(last, random.integer_between(0, last as i32) as usize);
    }
    order
}
