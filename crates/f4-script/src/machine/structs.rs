//! Steps with structs.

use f4_core::name::Name;

use super::{
    Execution,
    variables::{Goal, Misfit},
};
use crate::{
    Surroundings,
    class::{Operand, Place, Type},
    heap::{Location, Variable},
    report::StructProblem,
};

impl<E: Surroundings> Execution<'_, E> {
    /// Gives a variable a new struct of its type.
    pub(super) fn create_struct(&mut self, to: Place) {
        let location = match self.goal(to) {
            Some(Goal::Variable(location)) => location,
            Some(Goal::Receiver) => return self.complain(StructProblem::CreatedElsewhere),
            Some(Goal::State(_)) => return self.assign(to, Variable::None),
            None => return,
        };
        let Some(Type::Struct(id)) = self.at(location).map(Variable::kind) else {
            return self.complain(StructProblem::CreatedElsewhere);
        };
        let machine = &mut *self.machine;
        if machine.classes.is_struct_linked(id) {
            let record = machine.heap.add_record(&machine.classes, id);
            self.assign(to, Variable::Struct(id, Some(record)));
        }
    }

    /// Changes a member into the type of a variable, and puts it there.
    pub(super) fn get_member(&mut self, to: Place, from: Place, member: Name) {
        let Some(source) = self.source(from) else { return };
        if !matches!(source, Variable::Struct(..)) {
            return self.complain(StructProblem::NoMembers);
        }
        if let Some(location) = self.member(&source, member)
            && let Some(value) = self.at(location).cloned()
        {
            self.cast_into(to, &value);
        }
    }

    pub(super) fn set_member(&mut self, to: Place, member: Name, value: &Operand) {
        let Some(value) = self.value(value) else { return };
        match self.goal(to) {
            Some(Goal::Variable(location)) => {
                let Some(source) = self.at(location).cloned() else { return };
                if let Some(location) = self.member(&source, member) {
                    self.store(to, location, value, Misfit::Refused);
                }
            }
            Some(goal) => {
                if let Goal::Receiver = goal {
                    self.complain(StructProblem::NoMembersToSet);
                }
                self.assign(to, value);
            }
            None => {}
        }
    }

    /// Where a struct has a member.
    fn member(&mut self, source: &Variable, member: Name) -> Option<Location> {
        let &Variable::Struct(id, record) = source else {
            self.complain(StructProblem::NoMembersToSet);
            return None;
        };
        let structure = self.machine.classes.structure(id);
        let Some(index) = structure.members.iter().position(|field| field.name == member) else {
            let structure = structure.name;
            self.complain(StructProblem::NoMember { structure, member });
            return None;
        };
        if record.is_none() {
            self.complain(StructProblem::None);
        }
        Some(Location::Field(record?, index))
    }
}
