//! Steps with numbers, text and answers.

use std::cmp::Ordering;

use super::{Execution, Machine, cast::ALMOST_ZERO};
use crate::{
    Surroundings,
    class::{Arithmetic, Comparison, Operand, Step},
    heap::Variable,
    report::Problem,
};

impl<E: Surroundings> Execution<'_, E> {
    /// Does a step that works with values alone. If something is wrong with them, the variable for the result stays as it
    /// was.
    pub(super) fn calculate(&mut self, step: &Step) {
        let (to, result) = match step {
            &Step::Integers { arithmetic, to, ref left, ref right } => (to, self.integers(arithmetic, left, right)),
            &Step::Numbers { arithmetic, to, ref left, ref right } => (to, self.numbers(arithmetic, left, right)),
            &Step::Remainder { to, ref left, ref right } => (to, self.remainder(left, right)),
            &Step::Not { to, ref value } => (to, self.not(value)),
            &Step::NegateInteger { to, ref value } => (to, self.negate_integer(value)),
            &Step::NegateNumber { to, ref value } => (to, self.negate_number(value)),
            &Step::Compare { comparison, to, ref left, ref right } => (to, self.compare(comparison, left, right)),
            &Step::JoinTexts { to, ref left, ref right } => (to, self.join(left, right)),
            _ => return,
        };
        match result {
            Ok(Some(result)) => self.assign(to, result),
            Ok(None) => {}
            Err(problem) => self.complain(problem),
        }
    }

    fn both(&mut self, left: &Operand, right: &Operand) -> Option<(Variable, Variable)> {
        let left = self.value(left)?;
        Some((left, self.value(right)?))
    }

    /// Numbers that are too large wrap around.
    fn integers(&mut self, arithmetic: Arithmetic, left: &Operand, right: &Operand) -> Calculated {
        let Some(values) = self.both(left, right) else { return Ok(None) };
        let (Variable::Integer(left), Variable::Integer(right)) = values else {
            return Err(Problem::Arithmetic(match arithmetic {
                Arithmetic::Add => "integer addition on non-integers",
                Arithmetic::Subtract => "integer subtraction on non-integers",
                Arithmetic::Multiply => "integer multiplication on non-integers",
                Arithmetic::Divide => "integer division on non-integers",
            }));
        };
        Ok(Some(Variable::Integer(match arithmetic {
            Arithmetic::Add => left.wrapping_add(right),
            Arithmetic::Subtract => left.wrapping_sub(right),
            Arithmetic::Multiply => left.wrapping_mul(right),
            Arithmetic::Divide if right == 0 => return Err(Problem::DivisionByZero),
            // The original crashes if the lowest number is divided by -1.
            Arithmetic::Divide => left.wrapping_div(right),
        })))
    }

    fn remainder(&mut self, left: &Operand, right: &Operand) -> Calculated {
        match self.both(left, right) {
            None => Ok(None),
            Some((Variable::Integer(_), Variable::Integer(0))) => Err(Problem::DivisionByZero),
            // As for division.
            Some((Variable::Integer(left), Variable::Integer(right))) => {
                Ok(Some(Variable::Integer(left.wrapping_rem(right))))
            }
            Some(_) => Err(Problem::Arithmetic("integer division on non-integers")),
        }
    }

    fn numbers(&mut self, arithmetic: Arithmetic, left: &Operand, right: &Operand) -> Calculated {
        let Some(values) = self.both(left, right) else { return Ok(None) };
        let (Variable::Number(left), Variable::Number(right)) = values else {
            return Err(Problem::Arithmetic(match arithmetic {
                Arithmetic::Add => "float addition on non-floats",
                Arithmetic::Subtract => "float subtraction on non-floats",
                Arithmetic::Multiply => "float multiplication on non-floats",
                Arithmetic::Divide => "float division on non-floats",
            }));
        };
        Ok(Some(Variable::Number(match arithmetic {
            Arithmetic::Add => left + right,
            Arithmetic::Subtract => left - right,
            Arithmetic::Multiply => left * right,
            Arithmetic::Divide if right.abs() >= ALMOST_ZERO => left / right,
            Arithmetic::Divide => return Err(Problem::DivisionByZero),
        })))
    }

    fn not(&mut self, value: &Operand) -> Calculated {
        let Some(value) = self.value(value) else { return Ok(None) };
        Ok(Some(Variable::Bool(!self.is_true(&value))))
    }

    fn negate_integer(&mut self, value: &Operand) -> Calculated {
        match self.value(value) {
            None => Ok(None),
            Some(Variable::Integer(number)) => Ok(Some(Variable::Integer(number.wrapping_neg()))),
            Some(_) => Err(Problem::Arithmetic("integer negation on a non-integer")),
        }
    }

    fn negate_number(&mut self, value: &Operand) -> Calculated {
        match self.value(value) {
            None => Ok(None),
            Some(Variable::Number(number)) => Ok(Some(Variable::Number(-number))),
            Some(_) => Err(Problem::Arithmetic("float negation on a non-float")),
        }
    }

    fn join(&mut self, left: &Operand, right: &Operand) -> Calculated {
        match self.both(left, right) {
            None => Ok(None),
            Some((Variable::Text(left), Variable::Text(right))) => {
                Ok(Some(Variable::Text([left, right].concat().into())))
            }
            Some(_) => Err(Problem::JoinedNoTexts),
        }
    }

    fn compare(&mut self, comparison: Comparison, left: &Operand, right: &Operand) -> Calculated {
        let Some((left, right)) = self.both(left, right) else { return Ok(None) };
        if left.kind() != right.kind() {
            if left != Variable::None && right != Variable::None {
                return Err(Problem::ComparedTypes);
            }
            let is_equal = comparison == Comparison::Equal && left.is_none() && right.is_none();
            return Ok(Some(Variable::Bool(is_equal)));
        }
        if comparison != Comparison::Equal {
            let what = match left {
                Variable::Array(..) => Some("Arrays"),
                Variable::Bool(_) => Some("Boolean values"),
                Variable::Object(..) => Some("Object values"),
                Variable::Struct(..) => Some("Struct values"),
                // `Var`s are less than anything.
                Variable::None | Variable::Text(_) | Variable::Integer(_) | Variable::Number(_) | Variable::Any(_) => {
                    None
                }
            };
            if let Some(what) = what {
                return Err(Problem::NoOrder { what, less: comparison.asks_for_less() });
            }
        }
        let order = self.machine.order(&left, &right);
        Ok(Some(Variable::Bool(match comparison {
            Comparison::Equal => order.is_eq(),
            Comparison::Less => order.is_lt(),
            Comparison::LessOrEqual => order.is_le(),
            Comparison::Greater => order.is_gt(),
            Comparison::GreaterOrEqual => order.is_ge(),
        })))
    }
}

/// The result of a step. Nothing means that an operand was missing, which the log already has.
type Calculated = Result<Option<Variable>, Problem>;

impl Machine {
    /// Compares two values of one type. Those that have no order are less than all that differ from them.
    pub(super) fn order(&self, left: &Variable, right: &Variable) -> Ordering {
        let equal_if = |is_equal| if is_equal { Ordering::Equal } else { Ordering::Less };
        match (left, right) {
            (Variable::None, _) => Ordering::Equal,
            (&Variable::Object(_, left), &Variable::Object(_, right)) => {
                let handle = |id| self.heap.objects.get(id)?.handle;
                // All scripts on one thing are equal.
                let same_thing = || left.and_then(handle).is_some() && left.and_then(handle) == right.and_then(handle);
                equal_if(left == right || same_thing())
            }
            (Variable::Text(left), Variable::Text(right)) => {
                let small = |text: &str| text.chars().map(|letter| letter.to_ascii_lowercase()).collect::<String>();
                small(left).cmp(&small(right))
            }
            // The original takes the sign of the difference, which can be too large and wrap around.
            (&Variable::Integer(left), &Variable::Integer(right)) => left.wrapping_sub(right).cmp(&0),
            (&Variable::Number(left), &Variable::Number(right)) => {
                let difference = left - right;
                if difference.abs() > ALMOST_ZERO {
                    if difference < 0.0 { Ordering::Less } else { Ordering::Greater }
                } else {
                    Ordering::Equal
                }
            }
            (Variable::Bool(left), Variable::Bool(right)) => equal_if(left == right),
            (Variable::Struct(_, left), Variable::Struct(_, right)) => equal_if(left == right),
            (&Variable::Array(_, left), &Variable::Array(_, right)) => {
                let items =
                    |id: Option<_>| id.and_then(|id| self.heap.arrays.get(id)).map_or(&[][..], |array| &array.items);
                let (left, right) = (items(left), items(right));
                if left.len() != right.len() {
                    return Ordering::Less;
                }
                let orders = left.iter().zip(right).map(|(left, right)| self.order(left, right));
                orders.into_iter().find(|order| order.is_ne()).unwrap_or(Ordering::Equal)
            }
            // These differ even from themselves.
            (Variable::Any(_), _) => Ordering::Less,
            // A search for nothing gets here. It finds 0, `false` and no text too.
            (left, _) => self.order(left, &Variable::empty(left.kind())),
        }
    }
}
