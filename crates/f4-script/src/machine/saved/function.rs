//! Functions as saves have them: with names again in the place of numbers.

use f4_core::name::Name;
use f4_formats::script::{self, FunctionKind, Operation};
use f4_save::scripts::{self, Argument, TextId, Texts};

use crate::class::{
    Arithmetic, ArrayStep, Body, Calculation, Callee, Classes, Comparison, Function, Operand, Place, Search, Step,
};

/// The function with all that it does, as the original would write it.
pub(super) fn to_saved(classes: &Classes, texts: &mut Texts, function: &Function) -> scripts::Function {
    let mut local = |&(name, kind): &(Name, _)| {
        let kind = classes.type_name(kind);
        scripts::Local { name: texts.add(&name), kind: texts.add(&kind) }
    };
    let parameters = match function.body {
        // Functions of the game do not know what scripts call their parameters.
        Body::Native => {
            let numbered = (1..).zip(&function.parameters);
            numbered.map(|(number, &(_, kind))| local(&(Name::new(&format!("param{number}")), kind))).collect()
        }
        Body::Script(_) | Body::Get(_) | Body::Set(_) => function.parameters.iter().map(&mut local).collect(),
    };
    let locals = function.locals().iter().map(&mut local).collect();
    let steps = if let Body::Script(code) = &function.body { code.steps.as_slice() } else { &[] };
    let code = steps.iter().enumerate();
    let code = code.map(|(index, step)| Writer { classes, texts, function, index }.step(step)).collect();
    scripts::Function {
        returns: texts.add(&classes.type_name(function.returns)),
        documentation: TextId::default(),
        user_flags: 0,
        is_global: function.is_global,
        // Also what the original does itself for properties that are variables.
        is_native: !matches!(function.body, Body::Script(_)),
        parameters,
        locals,
        code,
    }
}

/// Turns steps back into instructions.
struct Writer<'a> {
    classes: &'a Classes,
    texts: &'a mut Texts,
    function: &'a Function,
    /// The number of the step.
    index: usize,
}

impl Writer<'_> {
    fn place(&mut self, place: Place) -> Argument {
        let name = match place {
            Place::Local(index) => self.function.variable_name(index),
            Place::Member(index) => self.classes.variable_at(self.function.class, index).map(|field| field.name),
            Place::Receiver => Some(Name::new("self")),
            Place::State => Some(Name::new("::State")),
            Place::Unknown(name) => Some(name),
        };
        Argument::Name(self.texts.add(name.as_deref().unwrap_or_default()))
    }

    fn operand(&mut self, operand: &Operand) -> Argument {
        match *operand {
            Operand::None => Argument::None,
            Operand::Text(ref text) => Argument::Text(self.texts.add(text)),
            Operand::Integer(number) => Argument::Integer(number),
            Operand::Number(number) => Argument::Number(number),
            Operand::Bool(yes) => Argument::Bool(yes),
            Operand::Variable(place) => self.place(place),
        }
    }

    fn name(&mut self, name: Name) -> Argument {
        Argument::Text(self.texts.add(&name))
    }

    fn distance(&self, target: usize) -> Argument {
        // Files have at most 65,535 instructions in a function.
        Argument::Integer(target as i32 - self.index as i32)
    }

    fn step(&mut self, step: &Step) -> scripts::Instruction {
        use Operation as O;
        let (operation, arguments) = match step {
            Step::Nothing => (O::Nothing, vec![]),
            Step::Calculate { to, calculation } => self.calculation(*to, calculation),
            Step::Assign { to, value } => (O::Assign, vec![self.place(*to), self.operand(value)]),
            Step::Cast { to, value } => (O::Cast, vec![self.place(*to), self.operand(value)]),
            Step::Is { to, value, kind } => {
                (O::Is, vec![self.place(*to), self.operand(value), Argument::Type(self.texts.add(kind))])
            }
            Step::Jump { target } => (O::Jump, vec![self.distance(*target)]),
            Step::JumpIf { condition, expected, target } => {
                let operation = if *expected { O::JumpIf } else { O::JumpUnless };
                (operation, vec![self.operand(condition), self.distance(*target)])
            }
            Step::Call { callee, to, arguments } => self.call(callee, *to, arguments),
            Step::Return(value) => (O::Return, vec![self.operand(value)]),
            Step::Array(step) => self.array(step),
            Step::StructCreate { to } => (O::StructCreate, vec![self.place(*to)]),
            Step::StructGet { to, from, member } => {
                (O::StructGet, vec![self.place(*to), self.place(*from), self.name(*member)])
            }
            Step::StructSet { to, member, value } => {
                (O::StructSet, vec![self.place(*to), self.name(*member), self.operand(value)])
            }
        };
        scripts::Instruction { operation, arguments }
    }

    fn calculation(&mut self, to: Place, calculation: &Calculation) -> (Operation, Vec<Argument>) {
        use Operation as O;
        let (operation, operands) = match calculation {
            Calculation::Integers { arithmetic, left, right } => {
                let operation = match arithmetic {
                    Arithmetic::Add => O::AddInts,
                    Arithmetic::Subtract => O::SubtractInts,
                    Arithmetic::Multiply => O::MultiplyInts,
                    Arithmetic::Divide => O::DivideInts,
                };
                (operation, vec![left, right])
            }
            Calculation::Numbers { arithmetic, left, right } => {
                let operation = match arithmetic {
                    Arithmetic::Add => O::AddFloats,
                    Arithmetic::Subtract => O::SubtractFloats,
                    Arithmetic::Multiply => O::MultiplyFloats,
                    Arithmetic::Divide => O::DivideFloats,
                };
                (operation, vec![left, right])
            }
            Calculation::Remainder { left, right } => (O::Remainder, vec![left, right]),
            Calculation::Not(value) => (O::Not, vec![value]),
            Calculation::NegateInteger(value) => (O::NegateInt, vec![value]),
            Calculation::NegateNumber(value) => (O::NegateFloat, vec![value]),
            Calculation::Compare { comparison, left, right } => {
                let operation = match comparison {
                    Comparison::Equal => O::Equal,
                    Comparison::Less => O::Less,
                    Comparison::LessOrEqual => O::LessOrEqual,
                    Comparison::Greater => O::Greater,
                    Comparison::GreaterOrEqual => O::GreaterOrEqual,
                };
                (operation, vec![left, right])
            }
            Calculation::JoinTexts { left, right } => (O::JoinTexts, vec![left, right]),
        };
        let mut arguments = vec![self.place(to)];
        arguments.extend(operands.into_iter().map(|operand| self.operand(operand)));
        (operation, arguments)
    }

    fn call(&mut self, callee: &Callee, to: Option<Place>, given: &[Operand]) -> (Operation, Vec<Argument>) {
        let (operation, mut arguments) = match callee {
            Callee::Method { name, receiver } => {
                (Operation::CallMethod, vec![self.name(*name), self.operand(receiver)])
            }
            Callee::Parent { name } => (Operation::CallParent, vec![self.name(*name)]),
            Callee::Global { class, name } => (Operation::CallStatic, vec![self.name(*class), self.name(*name)]),
            Callee::Get { property, receiver } => {
                (Operation::GetProperty, vec![self.name(*property), self.operand(receiver)])
            }
            Callee::Set { property, receiver } => {
                (Operation::SetProperty, vec![self.name(*property), self.operand(receiver)])
            }
        };
        arguments.extend(to.map(|to| self.place(to)));
        arguments.extend(given.iter().map(|operand| self.operand(operand)));
        (operation, arguments)
    }

    fn array(&mut self, step: &ArrayStep) -> (Operation, Vec<Argument>) {
        use Operation as O;
        match step {
            ArrayStep::Create { to, length } => (O::ArrayCreate, vec![self.place(*to), self.operand(length)]),
            ArrayStep::Length { to, array } => (O::ArrayLength, vec![self.place(*to), self.operand(array)]),
            ArrayStep::Get { to, array, index } => {
                (O::ArrayGet, vec![self.place(*to), self.place(*array), self.operand(index)])
            }
            ArrayStep::Set { array, index, value } => {
                (O::ArraySet, vec![self.place(*array), self.operand(index), self.operand(value)])
            }
            ArrayStep::Find(Search { array, to, member, value, start, backwards }) => {
                let operation = match (member, backwards) {
                    (None, false) => O::ArrayFind,
                    (None, true) => O::ArrayFindLast,
                    (Some(_), false) => O::ArrayFindStruct,
                    (Some(_), true) => O::ArrayFindLastStruct,
                };
                let mut arguments = vec![self.place(*array), self.place(*to)];
                let operands = member.iter().chain([value, start]);
                arguments.extend(operands.map(|operand| self.operand(operand)));
                (operation, arguments)
            }
            ArrayStep::Add { array, value, count } => {
                (O::ArrayAdd, vec![self.place(*array), self.operand(value), self.operand(count)])
            }
            ArrayStep::Insert { array, value, index } => {
                (O::ArrayInsert, vec![self.place(*array), self.operand(value), self.operand(index)])
            }
            ArrayStep::RemoveLast { array } => (O::ArrayRemoveLast, vec![self.place(*array)]),
            ArrayStep::Remove { array, index, count } => {
                (O::ArrayRemove, vec![self.place(*array), self.operand(index), self.operand(count)])
            }
            ArrayStep::Clear { array } => (O::ArrayClear, vec![self.place(*array)]),
        }
    }
}

/// The function as a compiled script would have it, from which it can be linked again.
pub(super) fn from_saved(texts: &Texts, function: &scripts::Function) -> script::Function {
    let name = |id| Name::new(&texts.get(id));
    let locals = |locals: &[scripts::Local]| {
        locals.iter().map(|local| script::Local { name: name(local.name), kind: name(local.kind) }).collect()
    };
    let code = function.code.iter().map(|instruction| {
        let kinds = instruction.operation.arguments().chars().chain(std::iter::repeat('A'));
        let arguments = instruction.arguments.iter().zip(kinds).map(|(argument, kind)| match (*argument, kind) {
            (Argument::Name(id) | Argument::Text(id) | Argument::Type(id), 'N') => script::Value::Text(name(id)),
            (Argument::Name(id) | Argument::Text(id), 'T') | (Argument::Type(id), _) => script::Value::Type(name(id)),
            (Argument::Name(id), _) => script::Value::Variable(name(id)),
            (Argument::Text(id), _) => script::Value::Text(name(id)),
            (Argument::None, _) => script::Value::None,
            (Argument::Integer(number), _) => script::Value::Int(number),
            (Argument::Number(number), _) => script::Value::Float(number),
            (Argument::Bool(yes), _) => script::Value::Bool(yes),
        });
        script::Instruction { operation: instruction.operation, arguments: arguments.collect() }
    });
    script::Function {
        returns: name(function.returns),
        documentation: name(function.documentation),
        user_flags: function.user_flags,
        is_global: function.is_global,
        is_native: function.is_native,
        parameters: locals(&function.parameters),
        locals: locals(&function.locals),
        code: code.collect(),
    }
}

/// What a function is for, in both directions.
pub(super) fn kind_to_saved(kind: FunctionKind) -> scripts::FunctionKind {
    match kind {
        FunctionKind::Normal => scripts::FunctionKind::Normal,
        FunctionKind::Getter => scripts::FunctionKind::Getter,
        FunctionKind::Setter => scripts::FunctionKind::Setter,
    }
}

pub(super) fn kind_from_saved(kind: scripts::FunctionKind) -> FunctionKind {
    match kind {
        scripts::FunctionKind::Normal => FunctionKind::Normal,
        scripts::FunctionKind::Getter => FunctionKind::Getter,
        scripts::FunctionKind::Setter => FunctionKind::Setter,
    }
}
