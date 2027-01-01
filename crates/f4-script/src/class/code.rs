//! What functions of scripts do, in a form that runs quickly: variables have places instead of names, and each step
//! has exactly what it needs.

use std::sync::Arc;

use f4_core::name::Name;
use f4_formats::script::{Instruction, Operation, Value};

/// Where a variable is that a function uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// In the function, parameters first.
    Local(usize),
    /// In the object that the function runs on.
    Member(usize),
    /// The object itself, which scripts call `self`.
    Receiver,
    /// The name of the object's state.
    State,
    /// Nowhere: there is no variable of this name.
    Unknown(Name),
}

/// What a step works with.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Operand {
    None,
    Text(Arc<str>),
    Integer(i32),
    Number(f32),
    Bool(bool),
    /// What this variable has.
    Variable(Place),
}

/// Arithmetic with two numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Arithmetic {
    Add,
    Subtract,
    Multiply,
    Divide,
}

/// A question about two values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Comparison {
    Equal,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

/// What a step calls.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Callee {
    /// A function of an object.
    Method { name: Name, receiver: Operand },
    /// The function that the class of the running one extends.
    Parent { name: Name },
    /// A function of a class.
    Global { class: Name, name: Name },
    /// What gives a property of an object.
    Get { property: Name, receiver: Operand },
    /// What changes a property of an object.
    Set { property: Name, receiver: Operand },
}

/// One step of a function. Results go to the variable `to`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Step {
    Nothing,
    Integers {
        arithmetic: Arithmetic,
        to: Place,
        left: Operand,
        right: Operand,
    },
    Remainder {
        to: Place,
        left: Operand,
        right: Operand,
    },
    Numbers {
        arithmetic: Arithmetic,
        to: Place,
        left: Operand,
        right: Operand,
    },
    Not {
        to: Place,
        value: Operand,
    },
    NegateInteger {
        to: Place,
        value: Operand,
    },
    NegateNumber {
        to: Place,
        value: Operand,
    },
    Assign {
        to: Place,
        value: Operand,
    },
    /// Turns the value into the type of `to`.
    Cast {
        to: Place,
        value: Operand,
    },
    Compare {
        comparison: Comparison,
        to: Place,
        left: Operand,
        right: Operand,
    },
    Jump {
        target: usize,
    },
    JumpIf {
        condition: Operand,
        expected: bool,
        target: usize,
    },
    Call {
        callee: Callee,
        to: Option<Place>,
        arguments: Box<[Operand]>,
    },
    Return(Operand),
    JoinTexts {
        to: Place,
        left: Operand,
        right: Operand,
    },
    Is {
        to: Place,
        value: Operand,
        kind: Name,
    },
    /// The type of `to` says what the array is of.
    ArrayCreate {
        to: Place,
        length: Operand,
    },
    ArrayLength {
        to: Place,
        array: Operand,
    },
    ArrayGet {
        to: Place,
        array: Place,
        index: Operand,
    },
    ArraySet {
        array: Place,
        index: Operand,
        value: Operand,
    },
    /// Looks for a value, or for an item whose member has it.
    ArrayFind {
        array: Place,
        to: Place,
        member: Option<Operand>,
        value: Operand,
        start: Operand,
        backwards: bool,
    },
    ArrayAdd {
        array: Place,
        value: Operand,
        count: Operand,
    },
    ArrayInsert {
        array: Place,
        value: Operand,
        index: Operand,
    },
    ArrayRemoveLast {
        array: Place,
    },
    ArrayRemove {
        array: Place,
        index: Operand,
        count: Operand,
    },
    ArrayClear {
        array: Place,
    },
    /// The type of `to` says which struct.
    StructCreate {
        to: Place,
    },
    StructGet {
        to: Place,
        from: Place,
        member: Name,
    },
    StructSet {
        to: Place,
        member: Name,
        value: Operand,
    },
}

/// Turns the instructions of a function into steps. `find` says where a variable is.
pub(super) fn steps(code: &[Instruction], find: &mut impl FnMut(Name) -> Place) -> Vec<Step> {
    let count = code.len();
    let steps = code.iter().enumerate().map(|(index, instruction)| {
        let mut arguments = Arguments { values: instruction.arguments.iter(), find };
        arguments.step(instruction.operation, index, count)
    });
    steps.collect()
}

/// The arguments of an instruction, which are taken one after the other.
///
/// The reader of files has made sure that their number and kinds fit the operation. So what is said here for others
/// never happens.
struct Arguments<'a, F> {
    values: std::slice::Iter<'a, Value>,
    find: &'a mut F,
}

impl<F: FnMut(Name) -> Place> Arguments<'_, F> {
    fn operand(&mut self) -> Operand {
        match self.values.next() {
            Some(&Value::Variable(name)) => Operand::Variable((self.find)(name)),
            Some(Value::Text(text) | Value::Type(text)) => Operand::Text(Arc::from(&**text)),
            Some(&Value::Int(number)) => Operand::Integer(number),
            Some(&Value::Float(number)) => Operand::Number(number),
            Some(&Value::Bool(yes)) => Operand::Bool(yes),
            Some(Value::None) | None => Operand::None,
        }
    }

    fn place(&mut self) -> Place {
        let name = self.name();
        (self.find)(name)
    }

    fn name(&mut self) -> Name {
        match self.values.next() {
            Some(&(Value::Variable(name) | Value::Text(name) | Value::Type(name))) => name,
            _ => Name::new(""),
        }
    }

    /// The step that a jump goes to. What is outside of the function is its end.
    fn target(&mut self, index: usize, count: usize) -> usize {
        let Some(&Value::Int(distance)) = self.values.next() else { return count };
        // Files have at most 65,535 instructions in a function.
        let target = index as i64 + i64::from(distance);
        usize::try_from(target).map_or(count, |target| target.min(count))
    }

    fn rest(&mut self) -> Box<[Operand]> {
        let mut operands = Vec::with_capacity(self.values.len());
        while self.values.len() > 0 {
            operands.push(self.operand());
        }
        operands.into()
    }

    /// Fields are read in the order in which they are written here, which is that of the file.
    fn step(&mut self, operation: Operation, index: usize, count: usize) -> Step {
        use Operation as O;
        match operation {
            O::Nothing => Step::Nothing,
            O::AddInts => self.integers(Arithmetic::Add),
            O::SubtractInts => self.integers(Arithmetic::Subtract),
            O::MultiplyInts => self.integers(Arithmetic::Multiply),
            O::DivideInts => self.integers(Arithmetic::Divide),
            O::Remainder => Step::Remainder { to: self.place(), left: self.operand(), right: self.operand() },
            O::AddFloats => self.numbers(Arithmetic::Add),
            O::SubtractFloats => self.numbers(Arithmetic::Subtract),
            O::MultiplyFloats => self.numbers(Arithmetic::Multiply),
            O::DivideFloats => self.numbers(Arithmetic::Divide),
            O::Not => Step::Not { to: self.place(), value: self.operand() },
            O::NegateInt => Step::NegateInteger { to: self.place(), value: self.operand() },
            O::NegateFloat => Step::NegateNumber { to: self.place(), value: self.operand() },
            O::Assign => Step::Assign { to: self.place(), value: self.operand() },
            O::Cast => Step::Cast { to: self.place(), value: self.operand() },
            O::Equal => self.compare(Comparison::Equal),
            O::Less => self.compare(Comparison::Less),
            O::LessOrEqual => self.compare(Comparison::LessOrEqual),
            O::Greater => self.compare(Comparison::Greater),
            O::GreaterOrEqual => self.compare(Comparison::GreaterOrEqual),
            O::Jump => Step::Jump { target: self.target(index, count) },
            O::JumpIf => Step::JumpIf { condition: self.operand(), expected: true, target: self.target(index, count) },
            O::JumpUnless => {
                Step::JumpIf { condition: self.operand(), expected: false, target: self.target(index, count) }
            }
            O::CallMethod | O::CallParent | O::CallStatic | O::GetProperty | O::SetProperty => self.call(operation),
            O::Return => Step::Return(self.operand()),
            O::JoinTexts => Step::JoinTexts { to: self.place(), left: self.operand(), right: self.operand() },
            O::Is => Step::Is { to: self.place(), value: self.operand(), kind: self.name() },
            O::ArrayCreate => Step::ArrayCreate { to: self.place(), length: self.operand() },
            O::ArrayLength => Step::ArrayLength { to: self.place(), array: self.operand() },
            O::ArrayGet => Step::ArrayGet { to: self.place(), array: self.place(), index: self.operand() },
            O::ArraySet => Step::ArraySet { array: self.place(), index: self.operand(), value: self.operand() },
            O::ArrayFind => self.find(false, false),
            O::ArrayFindLast => self.find(false, true),
            O::ArrayFindStruct => self.find(true, false),
            O::ArrayFindLastStruct => self.find(true, true),
            O::ArrayAdd => Step::ArrayAdd { array: self.place(), value: self.operand(), count: self.operand() },
            O::ArrayInsert => Step::ArrayInsert { array: self.place(), value: self.operand(), index: self.operand() },
            O::ArrayRemoveLast => Step::ArrayRemoveLast { array: self.place() },
            O::ArrayRemove => Step::ArrayRemove { array: self.place(), index: self.operand(), count: self.operand() },
            O::ArrayClear => Step::ArrayClear { array: self.place() },
            O::StructCreate => Step::StructCreate { to: self.place() },
            O::StructGet => Step::StructGet { to: self.place(), from: self.place(), member: self.name() },
            O::StructSet => Step::StructSet { to: self.place(), member: self.name(), value: self.operand() },
        }
    }

    fn integers(&mut self, arithmetic: Arithmetic) -> Step {
        Step::Integers { arithmetic, to: self.place(), left: self.operand(), right: self.operand() }
    }

    fn numbers(&mut self, arithmetic: Arithmetic) -> Step {
        Step::Numbers { arithmetic, to: self.place(), left: self.operand(), right: self.operand() }
    }

    fn compare(&mut self, comparison: Comparison) -> Step {
        Step::Compare { comparison, to: self.place(), left: self.operand(), right: self.operand() }
    }

    fn find(&mut self, in_member: bool, backwards: bool) -> Step {
        Step::ArrayFind {
            array: self.place(),
            to: self.place(),
            member: in_member.then(|| self.operand()),
            value: self.operand(),
            start: self.operand(),
            backwards,
        }
    }

    fn call(&mut self, operation: Operation) -> Step {
        let name = self.name();
        let callee = match operation {
            Operation::CallParent => Callee::Parent { name },
            Operation::CallStatic => Callee::Global { class: name, name: self.name() },
            Operation::GetProperty => Callee::Get { property: name, receiver: self.operand() },
            Operation::SetProperty => Callee::Set { property: name, receiver: self.operand() },
            _ => Callee::Method { name, receiver: self.operand() },
        };
        let to = (operation != Operation::SetProperty).then(|| self.place());
        Step::Call { callee, to, arguments: self.rest() }
    }
}
