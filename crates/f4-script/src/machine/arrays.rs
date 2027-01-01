//! Steps with arrays.

use f4_core::name::Name;

use super::{
    Execution,
    variables::{Goal, Misfit},
};
use crate::{
    Surroundings,
    class::{Element, Operand, Place, Step, Type},
    heap::{Array, ArrayId, Location, Variable},
    report::{ArrayProblem, Problem, StructProblem},
};

/// What a search looks for.
struct Wanted {
    value: Variable,
    /// The place of the member that has the value, if the items are structs.
    member: Option<usize>,
}

impl<E: Surroundings> Execution<'_, E> {
    pub(super) fn use_array(&mut self, step: &Step) {
        // Nothing means that the log already has what was wrong, or that there was nothing to do.
        let _done = match *step {
            Step::ArrayCreate { to, ref length } => self.create_array(to, length),
            Step::ArrayLength { to, ref array } => self.array_length(to, array),
            Step::ArrayGet { to, array, ref index } => self.get_item(to, array, index),
            Step::ArraySet { array, ref index, ref value } => self.set_item(array, index, value),
            Step::ArrayFind { .. } => self.find_item(step),
            Step::ArrayAdd { array, ref value, ref count } => self.add_items(array, value, count),
            Step::ArrayInsert { array, ref value, ref index } => self.insert_item(array, value, index),
            Step::ArrayRemoveLast { array } => self.remove_last_item(array),
            Step::ArrayRemove { array, ref index, ref count } => self.remove_items(array, index, count),
            Step::ArrayClear { array } => self.clear_array(array),
            _ => None,
        };
    }

    fn wrong<T>(&mut self, problem: ArrayProblem) -> Option<T> {
        self.complain(problem);
        None
    }

    fn integer(&mut self, value: &Variable, problem: ArrayProblem) -> Option<i32> {
        if let &Variable::Integer(number) = value { Some(number) } else { self.wrong(problem) }
    }

    /// The array that a variable has, which others may have too.
    fn array(&mut self, place: Place, other: ArrayProblem, none: ArrayProblem) -> Option<ArrayId> {
        let Variable::Array(_, array) = self.source(place)? else { return self.wrong(other) };
        if array.is_none() { self.wrong(none) } else { array }
    }

    fn items(&self, array: ArrayId) -> &[Variable] {
        self.machine.heap.arrays.get(array).map_or(&[], |array| &array.items)
    }

    fn items_mut(&mut self, array: ArrayId) -> Option<&mut Vec<Variable>> {
        self.machine.heap.arrays.get_mut(array).map(|array| &mut array.items)
    }

    fn create_array(&mut self, to: Place, length: &Operand) -> Option<()> {
        let length = self.value(length)?;
        let given = self.integer(&length, ArrayProblem::SizeType)?;
        let Ok(length) = usize::try_from(given) else { return self.wrong(ArrayProblem::TooSmall(given)) };
        if length > ArrayProblem::MOST {
            return self.wrong(ArrayProblem::TooLarge(given));
        }
        let location = match self.goal(to)? {
            Goal::Variable(location) => location,
            Goal::Receiver => return self.wrong(ArrayProblem::CreatedElsewhere),
            Goal::State(_) => {
                self.assign(to, Variable::None);
                return None;
            }
        };
        let Type::Array(element) = self.at(location)?.kind() else {
            return self.wrong(ArrayProblem::CreatedElsewhere);
        };
        let items = vec![Variable::empty(element.into()); length];
        let array = self.machine.heap.arrays.insert(Array { element, items });
        self.assign(to, Variable::Array(element, Some(array)));
        Some(())
    }

    fn array_length(&mut self, to: Place, array: &Operand) -> Option<()> {
        let Variable::Array(_, array) = self.value(array)? else { return self.wrong(ArrayProblem::NoLength) };
        let length = array.map_or(0, |array| self.items(array).len());
        // Even the game cannot have more than this.
        self.assign(to, Variable::Integer(i32::try_from(length).unwrap_or(i32::MAX)));
        Some(())
    }

    fn get_item(&mut self, to: Place, array: Place, index: &Operand) -> Option<()> {
        let index = self.value(index)?;
        let index = self.integer(&index, ArrayProblem::IndexType)?;
        let array = self.array(array, ArrayProblem::NotIndexed, ArrayProblem::NoneIndexed)?;
        let index = self.index(array, index)?;
        let value = self.items(array).get(index)?.clone();
        self.cast_into(to, &value);
        Some(())
    }

    /// The place of an item, if there is one with this index.
    fn index(&mut self, array: ArrayId, index: i32) -> Option<usize> {
        let length = self.items(array).len();
        let found = usize::try_from(index).ok().filter(|&index| index < length);
        if found.is_none() {
            self.complain(ArrayProblem::OutOfRange { index, last: length.saturating_sub(1) });
        }
        found
    }

    fn set_item(&mut self, array: Place, index: &Operand, value: &Operand) -> Option<()> {
        let (index, value) = (self.value(index)?, self.value(value)?);
        let index = self.integer(&index, ArrayProblem::IndexType)?;
        let location = match self.goal(array)? {
            Goal::Variable(location) => location,
            goal => {
                if let Goal::Receiver = goal {
                    self.complain(ArrayProblem::NoItems);
                }
                self.assign(array, value);
                return None;
            }
        };
        let Variable::Array(_, found) = *self.at(location)? else { return self.wrong(ArrayProblem::NoItems) };
        let Some(found) = found else { return self.wrong(ArrayProblem::NoneIndexed) };
        let index = self.index(found, index)?;
        self.store(array, Location::Item(found, index), value, Misfit::Refused);
        Some(())
    }

    /// Looks for an item that is equal to a value, or that has a member which is.
    fn find_item(&mut self, step: &Step) -> Option<()> {
        let &Step::ArrayFind { array, to, ref member, ref value, ref start, backwards } = step else { return None };
        let member = match member {
            Some(member) => Some(self.value(member)?),
            None => None,
        };
        let (value, start) = (self.value(value)?, self.value(start)?);
        if member.as_ref().is_some_and(|member| !matches!(member, Variable::Text(_))) {
            self.complain(StructProblem::MemberType);
            return None;
        }
        let start = self.integer(&start, ArrayProblem::StartType)?;
        let source = self.source(array)?;
        let (wanted, array) = self.search(&source, member, value)?;
        let found = array.and_then(|array| self.search_array(array, &wanted, start, backwards));
        self.assign(to, Variable::Integer(found.and_then(|index| i32::try_from(index).ok()).unwrap_or(-1)));
        Some(())
    }

    /// Checks whether an array can be searched for a value.
    fn search(
        &mut self,
        source: &Variable,
        member: Option<Variable>,
        value: Variable,
    ) -> Option<(Wanted, Option<ArrayId>)> {
        let (kind, member, wrong_type) = if let Some(Variable::Text(name)) = member {
            let &Variable::Array(Element::Struct(id), _) = source else {
                self.complain(StructProblem::NotSearched);
                return None;
            };
            let members = &self.machine.classes.structure(id).members;
            let found = members.iter().enumerate().find(|(_, member)| member.name.eq_ignore_ascii_case(&name));
            let Some((index, member)) = found else {
                self.complain(StructProblem::NoSearchedMember(Name::new(&name)));
                return None;
            };
            (member.kind, Some(index), StructProblem::SearchedType.into())
        } else {
            let &Variable::Array(element, _) = source else { return self.wrong(ArrayProblem::NotSearched) };
            (Type::from(element), None, Problem::from(ArrayProblem::SearchedType))
        };
        if value != Variable::None && value.kind() != kind {
            self.complain(wrong_type);
            return None;
        }
        let array = if let &Variable::Array(_, array) = source { array } else { None };
        Some((Wanted { value, member }, array))
    }

    fn search_array(&mut self, array: ArrayId, wanted: &Wanted, start: i32, backwards: bool) -> Option<usize> {
        let items = self.items(array);
        let last = items.len().checked_sub(1)?;
        // Backwards, -1 is the last one.
        let first = if backwards && start == -1 { Some(last) } else { usize::try_from(start).ok() };
        let Some(first) = first.filter(|&first| first <= last) else {
            let first = if backwards { -1 } else { 0 };
            return self.wrong(ArrayProblem::StartOutOfRange { start, first, last });
        };
        let is_wanted = |&index: &usize| {
            let item = &self.items(array)[index];
            let item = match (wanted.member, item) {
                (None, _) => Some(item),
                (Some(member), &Variable::Struct(_, Some(record))) => self.at(Location::Field(record, member)),
                (Some(_), _) => None,
            };
            item.is_some_and(|item| {
                let is_nothing = wanted.value == Variable::None && item.is_none();
                is_nothing || self.machine.order(item, &wanted.value).is_eq()
            })
        };
        if backwards { (0..=first).rev().find(is_wanted) } else { (first..=last).find(is_wanted) }
    }

    /// What a new item becomes in an array. `None` loses its type there, so that even an array of numbers can have it.
    fn fit_item(&mut self, place: Place, array: ArrayId, value: Variable) -> Option<Variable> {
        let element = self.machine.heap.arrays.get(array)?.element.into();
        self.fit(place, element, value, Misfit::Nothing)
    }

    fn add_items(&mut self, place: Place, value: &Operand, count: &Operand) -> Option<()> {
        let (value, count) = (self.value(value)?, self.value(count)?);
        let count = self.integer(&count, ArrayProblem::AddType)?;
        let Variable::Array(_, array) = self.source(place)? else { return self.wrong(ArrayProblem::NotAdded) };
        let Some(count) = usize::try_from(count).ok().filter(|&count| count > 0) else {
            return self.wrong(ArrayProblem::AddedNone);
        };
        let Some(array) = array else { return self.wrong(ArrayProblem::NoneAdded) };
        let length = self.items(array).len();
        if length + count > ArrayProblem::MOST {
            return self.wrong(ArrayProblem::Full { length, count });
        }
        let value = self.fit_item(place, array, value)?;
        self.items_mut(array)?.resize(length + count, value);
        Some(())
    }

    fn insert_item(&mut self, place: Place, value: &Operand, index: &Operand) -> Option<()> {
        // The index comes first here, which matters for the log.
        let index = self.value(index)?;
        let value = self.value(value)?;
        let index = self.integer(&index, ArrayProblem::InsertType)?;
        let Variable::Array(_, array) = self.source(place)? else { return self.wrong(ArrayProblem::NotInserted) };
        let Ok(index) = usize::try_from(index) else { return self.wrong(ArrayProblem::InsertedBefore) };
        let Some(array) = array else { return self.wrong(ArrayProblem::NoneInserted) };
        let length = self.items(array).len();
        if length >= ArrayProblem::MOST {
            return self.wrong(ArrayProblem::InsertedFull(length));
        }
        if index > length {
            return self.wrong(ArrayProblem::InsertedBehind { index, last: length.saturating_sub(1) });
        }
        let value = self.fit_item(place, array, value)?;
        self.items_mut(array)?.insert(index, value);
        Some(())
    }

    fn remove_last_item(&mut self, place: Place) -> Option<()> {
        let array = self.array(place, ArrayProblem::NotRemoved, ArrayProblem::NoneRemoved)?;
        self.items_mut(array)?.pop().map(drop)
    }

    fn remove_items(&mut self, place: Place, index: &Operand, count: &Operand) -> Option<()> {
        let (index, count) = (self.value(index)?, self.value(count)?);
        let index = self.integer(&index, ArrayProblem::RemoveType)?;
        let count = self.integer(&count, ArrayProblem::RemoveCountType)?;
        let Variable::Array(_, array) = self.source(place)? else { return self.wrong(ArrayProblem::NotRemoved) };
        let Ok(index) = usize::try_from(index) else { return self.wrong(ArrayProblem::RemovedBefore) };
        let Some(count) = usize::try_from(count).ok().filter(|&count| count > 0) else {
            return self.wrong(ArrayProblem::RemovedNone);
        };
        let Some(array) = array else { return self.wrong(ArrayProblem::NoneRemoved) };
        let length = self.items(array).len();
        if index >= length {
            return self.wrong(ArrayProblem::RemovedBehind { index, last: length.saturating_sub(1) });
        }
        self.items_mut(array)?.drain(index..length.min(index.saturating_add(count)));
        Some(())
    }

    fn clear_array(&mut self, place: Place) -> Option<()> {
        let array = self.array(place, ArrayProblem::NotCleared, ArrayProblem::NoneCleared)?;
        self.items_mut(array)?.clear();
        Some(())
    }
}
