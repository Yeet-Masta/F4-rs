//! Reads and changes variables.

use std::sync::Arc;

use f4_core::name::Name;

use super::{Execution, Frame};
use crate::{
    Surroundings,
    class::{Operand, Place, Type},
    heap::{Location, ObjectId, Variable},
    native::Severity,
    report::Problem,
};

/// What a [`Place`] is for somebody who wants to change it.
#[derive(Clone, Copy, Debug)]
pub(super) enum Goal {
    Variable(Location),
    /// The object itself, which cannot be changed.
    Receiver,
    /// The state of this object.
    State(ObjectId),
}

/// What happens to a value that does not fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Misfit {
    /// It goes nowhere.
    Refused,
    /// Nothing takes its place.
    Nothing,
}

impl Frame {
    fn object(&self) -> Option<ObjectId> {
        if let Variable::Object(_, object) = self.receiver { object } else { None }
    }
}

impl<E: Surroundings> Execution<'_, E> {
    /// What an operand has now, or nothing if it is a variable that is not there.
    pub(super) fn value(&mut self, operand: &Operand) -> Option<Variable> {
        Some(match operand {
            Operand::None => Variable::None,
            Operand::Text(text) => Variable::Text(Arc::clone(text)),
            &Operand::Integer(number) => Variable::Integer(number),
            &Operand::Number(number) => Variable::Number(number),
            &Operand::Bool(yes) => Variable::Bool(yes),
            &Operand::Variable(place) => return self.value_at(place),
        })
    }

    fn value_at(&mut self, place: Place) -> Option<Variable> {
        let frame = self.frames.last()?;
        match place {
            Place::Local(index) => self.variables.get(frame.first + index).cloned(),
            Place::Member(index) => self.at(Location::Member(frame.object()?, index)).cloned(),
            Place::Receiver => Some(frame.receiver.clone()),
            Place::State => {
                let object = frame.object().and_then(|object| self.machine.heap.objects.get(object));
                let state = object.map(|object| Variable::Text(Arc::from(&*object.state)));
                if state.is_none() {
                    self.complain(Problem::NoStateToGet);
                }
                state
            }
            Place::Unknown(name) => {
                self.complain(Problem::NoVariable(name));
                None
            }
        }
    }

    /// The variable at a location, if it is still there.
    pub(super) fn at(&self, location: Location) -> Option<&Variable> {
        let heap = &self.machine.heap;
        match location {
            Location::Local(index) => self.variables.get(index),
            Location::Member(object, index) => heap.objects.get(object)?.variables.get(index),
            Location::Item(array, index) => heap.arrays.get(array)?.items.get(index),
            Location::Field(record, index) => heap.records.get(record)?.get(index),
        }
    }

    pub(super) fn at_mut(&mut self, location: Location) -> Option<&mut Variable> {
        let heap = &mut self.machine.heap;
        match location {
            Location::Local(index) => self.variables.get_mut(index),
            Location::Member(object, index) => heap.objects.get_mut(object)?.variables.get_mut(index),
            Location::Item(array, index) => heap.arrays.get_mut(array)?.items.get_mut(index),
            Location::Field(record, index) => heap.records.get_mut(record)?.get_mut(index),
        }
    }

    /// Finds what a place is, to change it.
    pub(super) fn goal(&mut self, place: Place) -> Option<Goal> {
        let frame = self.frames.last()?;
        let object = frame.object();
        let problem = match (place, object) {
            (Place::Local(index), _) => return Some(Goal::Variable(Location::Local(frame.first + index))),
            (Place::Member(index), Some(object)) => return Some(Goal::Variable(Location::Member(object, index))),
            (Place::Receiver, _) => return Some(Goal::Receiver),
            (Place::State, Some(object)) => return Some(Goal::State(object)),
            (Place::Member(_), None) => Problem::NoMemberToSet,
            (Place::State, None) => Problem::NoStateToSet,
            (Place::Unknown(name), _) => Problem::NoVariableToSet(name),
        };
        self.complain(problem);
        None
    }

    /// What an array or a struct is taken from: the variable itself, as others may have the same.
    pub(super) fn source(&mut self, place: Place) -> Option<Variable> {
        Some(match self.goal(place)? {
            Goal::Variable(location) => self.at(location)?.clone(),
            Goal::Receiver => self.frames.last()?.receiver.clone(),
            // This is neither an array nor a struct, and whoever asks says so.
            Goal::State(_) => Variable::None,
        })
    }

    /// Gives a variable a value of its own type, or nothing. Another value goes nowhere.
    pub(super) fn assign(&mut self, to: Place, value: Variable) {
        self.assign_or(Misfit::Refused, to, value);
    }

    pub(super) fn assign_or(&mut self, misfit: Misfit, to: Place, value: Variable) {
        match self.goal(to) {
            Some(Goal::Variable(location)) => self.store(to, location, value, misfit),
            Some(Goal::Receiver) => self.complain(Problem::ReceiverIsReadOnly),
            Some(Goal::State(object)) => self.set_state(object, &value),
            None => {}
        }
    }

    fn set_state(&mut self, object: ObjectId, value: &Variable) {
        if let Variable::Text(state) = value {
            if let Some(object) = self.machine.heap.objects.get_mut(object) {
                object.state = Name::new(state);
            }
        } else {
            self.complain(Problem::StateIsNoText);
        }
    }

    /// Gives the variable at a location a value of its own type, or nothing. Messages name `place`, in which it is.
    pub(super) fn store(&mut self, place: Place, location: Location, value: Variable, misfit: Misfit) {
        let Some(kind) = self.at(location).map(Variable::kind) else { return };
        if let Some(value) = self.fit(place, kind, value, misfit)
            && let Some(variable) = self.at_mut(location)
        {
            *variable = if value.is_none() { Variable::empty(kind) } else { value };
        }
    }

    /// What goes into a variable of a type when it is given this value. `None` is still that and has no type yet.
    pub(super) fn fit(&mut self, place: Place, kind: Type, value: Variable, misfit: Misfit) -> Option<Variable> {
        let fits = value.kind() == kind;
        if !fits && value == Variable::None {
            if !kind.can_be_none() {
                let name = self.name_of(place);
                self.report(Severity::Warning, Problem::AssignedNone(name));
            }
        } else if !fits && misfit == Misfit::Refused {
            let name = self.name_of(place);
            self.complain(Problem::AssignedType(name));
            return None;
        } else if !fits {
            let name = self.name_of(place);
            self.report(Severity::Warning, Problem::AssignedTypeAsNone(name));
            return Some(Variable::empty(kind));
        }
        Some(value)
    }

    /// What messages call a place.
    fn name_of(&self, place: Place) -> Name {
        let frame = self.frames.last();
        let found = match place {
            Place::Local(index) => frame.and_then(|frame| frame.function.variable_name(index)),
            Place::Member(index) => {
                let object = frame.and_then(|frame| self.machine.heap.objects.get(frame.object()?));
                let field = object.and_then(|object| self.machine.classes.variable_at(object.class, index));
                field.map(|field| field.name)
            }
            Place::Receiver => Some(Name::new("self")),
            Place::State => Some(Name::new("::State")),
            Place::Unknown(name) => Some(name),
        };
        found.unwrap_or_else(|| Name::new(""))
    }

    /// Changes a value into the type of a variable, and puts it there. If that is impossible, the variable has nothing
    /// afterwards, and can even lose its type.
    pub(super) fn cast_into(&mut self, to: Place, value: &Variable) {
        match self.goal(to) {
            Some(Goal::Variable(location)) => {
                let Some(kind) = self.at(location).map(Variable::kind) else { return };
                let value = self.cast(value, kind);
                if let Some(variable) = self.at_mut(location) {
                    *variable = value;
                }
            }
            Some(Goal::Receiver) => self.complain(Problem::ReceiverIsReadOnly),
            Some(Goal::State(object)) => {
                let state = self.cast(value, Type::Text);
                self.set_state(object, &state);
            }
            None => {}
        }
    }
}
