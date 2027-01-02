//! Packages with steps that the game makes itself, when it has to send somebody away or lets them flee.

use f4_forms::{
    FormId, Link,
    condition::CountedConditions,
    package::{
        PackagePlace, PackageTarget, PlaceChoice, Procedure, ProcedureName, Step, StepKind, StepOrder, Steps,
        TargetChoice,
    },
};

use super::{Inputs, Value};
use crate::packages::places::Area;

/// What somebody does in a package that no plugin has.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    /// What they do.
    pub step: Step,
    /// What they do it with.
    pub inputs: Inputs,
}

/// How somebody runs away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    /// From whom or what.
    pub from: FormId,
    /// How far.
    pub distance: f32,
    /// How near to the end of the way is enough.
    pub goal_radius: f32,
    /// How far to keep away from where they run from, on the way.
    pub avoided_radius: f32,
    /// Whether they do it without a word.
    pub is_quiet: bool,
    /// Whether they look at what they run from.
    pub faces_danger: bool,
}

/// How somebody follows a leader who escorts them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Following {
    /// Whom they follow.
    pub leader: FormId,
    /// Where the leader goes, if the leader has a package with steps and that says so. It is as
    /// [`kept`](super::kept) gives it.
    pub destination: Option<Area>,
    /// How near they come.
    pub min_radius: f32,
    /// How far behind they stay at most.
    pub max_radius: f32,
    /// Whether they ride.
    pub rides: bool,
}

/// To keep an eye on somebody who is where they should not be, as long as they are in the first place, or until they
/// are in the second one.
pub fn keep_an_eye_on(person: FormId, while_in: Value, until_in: Value) -> Made {
    let inputs = [Value::Reference(reference(person)), while_in, until_in, Value::Bool(false)];
    alone(ProcedureName::Pursue, [Some(0), Some(1), Some(2), Some(3)], inputs)
}

/// To tell somebody to leave, as long as they are in a place.
pub fn warn_to_leave(person: FormId, while_in: Value) -> Made {
    let inputs = [Value::Reference(reference(person)), while_in, Value::Bool(true)];
    alone(ProcedureName::Pursue, [Some(0), Some(1), None, Some(2)], inputs)
}

/// To stand and wait until somebody talks to them, and to go back to where they were then.
pub fn wait_for_dialogue() -> Made {
    let here = PackagePlace { at: PlaceChoice::Here, ..PackagePlace::default() };
    let steps = vec![
        // To wait for 0 seconds never ends.
        procedure(ProcedureName::Wait, [Some(0), Some(1)], 0),
        procedure(ProcedureName::Travel, [Some(2)], ENDS_PACKAGE),
    ];
    let steps = Steps { order: StepOrder::Sequence, flags: 0, steps, changes: None };
    Made {
        step: step(StepKind::Steps(steps)),
        inputs: numbered([Value::Float(0.0), Value::Bool(true), Value::Place(here)]),
    }
}

/// To run away.
pub fn flee(flight: &Flight) -> Made {
    let inputs = [
        Value::Reference(reference(flight.from)),
        Value::Float(flight.goal_radius),
        Value::Float(flight.avoided_radius),
        Value::Float(flight.distance),
        Value::Bool(flight.is_quiet),
        Value::Bool(flight.faces_danger),
    ];
    let places = [Some(0), None, None, Some(1), Some(2), Some(3), None, None, Some(4), None, Some(5)];
    alone(ProcedureName::Flee, places, inputs)
}

/// To follow somebody who escorts them.
pub fn follow_escort(following: &Following) -> Made {
    let Following { leader, destination, min_radius, max_radius, rides } = *following;
    let values = [
        Some(Value::Reference(reference(leader))),
        destination.map(Value::Area),
        Some(Value::Float(min_radius)),
        Some(Value::Float(max_radius)),
        Some(Value::Bool(false)),
        Some(Value::Bool(rides)),
        Some(Value::Bool(false)),
    ];
    let mut inputs = Inputs::default();
    let numbers = values.map(|value| inputs.add(value?));
    Made { step: procedure(ProcedureName::FollowTo, numbers, ENDS_PACKAGE), inputs }
}

/// The bit of [`Procedure::flags`] that ends the package if the procedure succeeds.
const ENDS_PACKAGE: u32 = 1 << 0;

/// A package with a single step, which ends it. The inputs count from 0, and `numbers` says which of them each place
/// of the procedure gets. The places behind those have none.
fn alone<const PLACES: usize, const INPUTS: usize>(
    name: ProcedureName,
    numbers: [Option<u8>; PLACES],
    inputs: [Value; INPUTS],
) -> Made {
    Made { step: procedure(name, numbers, ENDS_PACKAGE), inputs: numbered(inputs) }
}

fn numbered<const INPUTS: usize>(values: [Value; INPUTS]) -> Inputs {
    let mut inputs = Inputs::default();
    for (number, value) in (0..).zip(values) {
        inputs.set(number, value);
    }
    inputs
}

fn procedure<const PLACES: usize>(name: ProcedureName, numbers: [Option<u8>; PLACES], flags: u32) -> Step {
    let mut procedure = Procedure::default();
    (procedure.name, procedure.flags, procedure.inputs) = (Some(name), flags, numbers.into());
    procedure.inputs.resize(name.inputs(), None);
    step(StepKind::Procedure(procedure))
}

fn step(what: StepKind) -> Step {
    Step { conditions: CountedConditions::default(), what }
}

fn reference(id: FormId) -> PackageTarget {
    PackageTarget { who: TargetChoice::Reference(Some(Link::new(id))), value: 0 }
}
