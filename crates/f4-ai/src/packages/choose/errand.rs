//! One package that somebody does, and how far they are with it.

use f4_forms::{Forms, Link, package::Package};
use f4_world::ReferenceKey;

use super::chosen::Chosen;
use crate::packages::{
    inputs::Inputs,
    made::Duty,
    rules::{
        flags::{Flags, Manner},
        kind::{Action, Kind},
    },
    tree::Progress,
};

/// A package that somebody has.
#[derive(Clone, Debug, PartialEq)]
pub struct Errand<S> {
    /// Which one.
    pub package: Chosen,
    /// How they behave. Steps of the package change it.
    pub manner: Manner,
    /// What is kept of its steps. Packages of older kinds have none.
    pub doing: Option<Doing<S>>,
    /// What is kept of a package of an older kind, if it is one to guard, escort or shoot.
    pub duty: Option<Duty>,
    /// How many of the [steps](Action::steps) they did that the game has for packages of this kind.
    ///
    /// For packages that have steps of their own, all of these together count as one.
    pub step: u32,
    /// The hour of the day when they began.
    pub since: f32,
    /// Who or what it is about, if it is of an older kind.
    pub target: Option<ReferenceKey>,
}

/// What is kept of the steps of a package.
#[derive(Clone, Debug, PartialEq)]
pub struct Doing<S> {
    /// What they work with.
    pub inputs: Inputs,
    /// How far the person is. Nothing if they have not begun.
    pub progress: Option<Progress<S>>,
}

impl<S> Doing<S> {
    pub(super) fn new(inputs: Inputs) -> Self {
        Self { inputs, progress: None }
    }
}

impl<S> Errand<S> {
    /// Somebody begins with a package at an hour of the day.
    pub(super) fn new(package: Chosen, forms: &Forms, hour: f32, target: Option<ReferenceKey>) -> Option<Self> {
        let record = package.package(forms)?;
        let manner = Manner::from(record);
        let inputs = match &package {
            Chosen::Record(_) => Some(Inputs::from(record)),
            Chosen::Made(made) => made.inputs().cloned(),
        };
        let duty = match &package {
            Chosen::Record(_) => None,
            Chosen::Made(_) => Kind::from_number(record.kind).and_then(Duty::new),
        };
        Some(Self { doing: inputs.map(Doing::new), duty, manner, package, step: 0, since: hour, target })
    }

    /// Whether all steps are done that packages like this have.
    pub(super) fn is_done(&self) -> bool {
        self.step == steps_of(&self.package)
    }

    /// Goes on with another step, if there are so many, or else with the last one.
    pub(super) fn set_step(&mut self, step: u32) {
        self.step = step.min(last_step_of(&self.package));
    }
}

/// What the game does for a package.
fn action_of(package: &Chosen) -> Action {
    match package {
        Chosen::Record(_) => Action::Custom,
        Chosen::Made(made) => made.action,
    }
}

/// How many steps the game has for a package, without the end.
pub(super) fn steps_of(package: &Chosen) -> u32 {
    action_of(package).steps()
}

/// The highest place that a step of a package can have.
pub(super) fn last_step_of(package: &Chosen) -> u32 {
    action_of(package).last_step()
}

/// What the record of a package says that matters for when it ends.
#[derive(Clone, Copy, Debug)]
pub(super) struct Terms<'a> {
    pub(super) package: &'a Package,
    pub(super) kind: Option<Kind>,
    pub(super) flags: Flags,
}

impl<'a> Terms<'a> {
    pub(super) fn of(package: &'a Chosen, forms: &'a Forms) -> Option<Self> {
        let package = package.package(forms)?;
        let kind = Kind::from_number(package.kind);
        Some(Self { package, kind, flags: Flags::from_bits_retain(package.flags) })
    }

    pub(super) fn is_interruption(&self) -> bool {
        self.kind.is_some_and(Kind::is_interruption)
    }
}

/// The package of a plugin with this number, if it is one.
pub(super) fn record(package: &Chosen) -> Option<Link<Package>> {
    if let Chosen::Record(link) = package { Some(*link) } else { None }
}

impl Action {
    /// The highest place that a step can have. This is the end but for three actions.
    pub const fn last_step(self) -> u32 {
        match self {
            // The original has two tables, which do not say the same for these. To accompany somebody never ends, and
            // for the others there are steps behind the end.
            Self::Accompany => 1,
            Self::BumpReaction => 2,
            Self::Dialogue => 4,
            action => action.steps(),
        }
    }

    /// How many steps the game has for it, one after the other, such as to go to a bed, to sleep, and to get up.
    pub const fn steps(self) -> u32 {
        match self {
            Self::Travel
            | Self::Greet
            | Self::ObserveCombat
            | Self::ObserveDialogue
            | Self::Flee
            | Self::GetUp
            | Self::Dismount
            | Self::DoNothing
            | Self::VampireFeed
            | Self::Surface
            | Self::FleeWithoutCombat
            | Self::ClearMountPosition
            | Self::WaitForDialogue
            | Self::AvoidReference
            | Self::Patrol
            | Self::BumpReaction
            | Self::Follow
            | Self::MovementBlocked
            | Self::Cannibal
            | Self::Custom
            | Self::Land
            | Self::KeepAnEyeOn
            | Self::WarnToLeave
            | Self::CustomFlee
            | Self::ClearPowerArmorExit => 1,
            Self::Wander
            | Self::FindAndActivate
            | Self::Acquire
            | Self::FollowWithEscort
            | Self::EscortObject
            | Self::Activate
            | Self::TalkToDead
            | Self::Trespass
            | Self::Mount
            | Self::Accompany
            | Self::Ambush
            | Self::Search
            | Self::Sandbox
            | Self::GrenadeReaction
            | Self::Guard
            | Self::StealWarning
            | Self::PickpocketWarning => 2,
            Self::Sleep
            | Self::Eat
            | Self::AmbushFollow
            | Self::Dialogue
            | Self::FindPerson
            | Self::AcquireAny
            | Self::UseItemAt
            | Self::UseWeapon => 3,
            Self::EscortPerson | Self::Alarm => 4,
        }
    }
}
