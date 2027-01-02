//! Expressions: what one writes behind `if` and `set ... to`.
//!
//! In the code of a script, operators stand behind what they work on: `1 + 2 * 3` is ` 1 2 3 * +`. Numbers stay text,
//! and everything with a name has become a few [bytes](letter). Both forms are read by the same function.

use super::{number, script::letter, table::is_command};

/// Why an expression has no value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ExpressionError {
    /// It is too long.
    #[error("Expression Error: OUTOFMEMORY")]
    TooLong,
    /// Too much has to be remembered until the end.
    #[error("Expression Error: STACKOVERFLOW")]
    TooDeep,
    /// An operator has nothing to work on.
    #[error("Expression Error: STACKUNDERFLOW")]
    MissingOperand,
    /// Something is divided by zero.
    #[error("Expression Error: DIVIDEBYZERO")]
    DivisionByZero,
    /// There is a sign or a value that means nothing, or a command that failed.
    #[error("Expression Error: SYNTAX")]
    Meaningless,
}

/// The longest expression.
const MOST_BYTES: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operator {
    Open,
    Close,
    And,
    Or,
    LessOrEqual,
    Less,
    GreaterOrEqual,
    Greater,
    Equal,
    NotEqual,
    Subtract,
    Add,
    Multiply,
    Divide,
    Remainder,
    Negate,
}

/// The operators, how they are written, and how strongly they bind. The first that fits counts.
const OPERATORS: [(Operator, &str, u8); 16] = [
    (Operator::Open, "(", 0),
    (Operator::Close, ")", 0),
    (Operator::And, "&&", 1),
    (Operator::Or, "||", 2),
    (Operator::LessOrEqual, "<=", 3),
    (Operator::Less, "<", 3),
    (Operator::GreaterOrEqual, ">=", 3),
    (Operator::Greater, ">", 3),
    (Operator::Equal, "==", 3),
    (Operator::NotEqual, "!=", 3),
    (Operator::Subtract, "-", 4),
    (Operator::Add, "+", 4),
    (Operator::Multiply, "*", 5),
    (Operator::Divide, "/", 5),
    (Operator::Remainder, "%", 5),
    (Operator::Negate, "~", 6),
];

impl Operator {
    fn written(self) -> &'static str {
        OPERATORS[self as usize].1
    }

    fn strength(self) -> u8 {
        OPERATORS[self as usize].2
    }
}

/// A part of an expression.
#[derive(Clone, Copy, Debug)]
struct Token<'a> {
    bytes: &'a [u8],
    /// Nothing for a value.
    operator: Option<Operator>,
}

/// Reads an expression part by part.
struct Tokens<'a> {
    rest: &'a [u8],
    /// Whether there was a sign that only looks like an operator, such as a single `=`.
    has_bad_sign: bool,
}

impl<'a> Tokens<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { rest: bytes, has_bad_sign: false }
    }

    /// How many bytes a value with a name has that begins here, or 0 if none does.
    fn named_value(&self, from: usize) -> usize {
        const NUMBER: usize = 3;
        let bytes = &self.rest[from..];
        let number = |at: usize| Some(i16::from_le_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]));
        let size = match bytes[0] {
            letter::COMMAND if number(1).is_some_and(|id| is_command(id.cast_unsigned())) => {
                NUMBER + 2 + usize::try_from(number(3).unwrap_or_default()).unwrap_or_default()
            }
            letter::GLOBAL
            | letter::FORM
            | letter::REFERENCE
            | letter::VARIABLE
            | letter::WHOLE_VARIABLE
            | letter::LONG_VARIABLE => NUMBER,
            letter::WHOLE => 5,
            letter::NUMBER => 9,
            _ => 0,
        };
        size.min(bytes.len())
    }

    /// The operator that begins here.
    fn operator(&mut self, from: usize) -> Option<Operator> {
        let bytes = &self.rest[from..];
        if let Some((operator, ..)) = OPERATORS.iter().find(|(_, written, _)| bytes.starts_with(written.as_bytes())) {
            return Some(*operator);
        }
        self.has_bad_sign |= OPERATORS.iter().any(|(_, written, _)| written.as_bytes()[0] == bytes[0]);
        None
    }
}

impl<'a> Iterator for Tokens<'a> {
    type Item = Token<'a>;

    fn next(&mut self) -> Option<Token<'a>> {
        // Letters beyond ASCII count as space here, but not inside of a value.
        let is_space = |byte: &u8| (1..b'!').contains(byte) || *byte >= 0x80;
        let start = self.rest.iter().position(|byte| !is_space(byte))?;
        self.rest = &self.rest[start..];
        let mut end = 0;
        let mut operator = None;
        while let Some(&byte) = self.rest.get(end).filter(|byte| **byte != 0) {
            let size = self.named_value(end);
            if size > 0 {
                end += size;
                if byte == letter::REFERENCE {
                    continue;
                }
                break;
            }
            match byte {
                b'"' => {
                    let inside = self.rest[end + 1..].iter().position(|byte| matches!(byte, b'"' | 0));
                    let close = inside.map_or(self.rest.len(), |inside| end + 1 + inside);
                    end = if self.rest.get(close) == Some(&b'"') { close + 1 } else { close };
                    break;
                }
                b' ' | b'\t' => break,
                _ => {}
            }
            if let Some(found) = self.operator(end) {
                // Behind a value without a space, it only ends that.
                if end == 0 {
                    operator = Some(found);
                    end = found.written().len();
                }
                break;
            }
            end += 1;
        }
        let (bytes, rest) = self.rest.split_at(end);
        self.rest = rest;
        (end > 0).then_some(Token { bytes, operator })
    }
}

/// Puts the operators behind what they work on.
pub(super) fn to_postfix(infix: &[u8]) -> Result<Vec<u8>, ExpressionError> {
    /// How many operators can wait for their second value.
    const MOST_WAITING: usize = 64;

    let enclosed = [b"(", infix, b")"].concat();
    let mut tokens = Tokens::new(&enclosed);
    let mut waiting: Vec<Operator> = Vec::new();
    let mut postfix = Vec::new();
    let mut is_behind_value = false;
    for Token { bytes, operator } in tokens.by_ref() {
        let Some(operator) = operator else {
            postfix.push(b' ');
            postfix.extend(bytes);
            is_behind_value = true;
            continue;
        };
        let mut write = |operator: Operator| {
            postfix.push(b' ');
            postfix.extend(operator.written().bytes());
        };
        if operator == Operator::Close {
            loop {
                match waiting.pop().ok_or(ExpressionError::Meaningless)? {
                    Operator::Open => break,
                    before => write(before),
                }
            }
            continue;
        }
        let operator = match operator {
            Operator::Subtract if !is_behind_value => Operator::Negate,
            operator => operator,
        };
        if operator != Operator::Open {
            is_behind_value = false;
            while let Some(before) = waiting.pop_if(|before| before.strength() >= operator.strength()) {
                write(before);
            }
        }
        if waiting.len() == MOST_WAITING {
            return Err(ExpressionError::TooDeep);
        }
        waiting.push(operator);
    }
    if !waiting.is_empty() || tokens.has_bad_sign {
        return Err(ExpressionError::Meaningless);
    }
    if postfix.len() > MOST_BYTES {
        return Err(ExpressionError::TooLong);
    }
    Ok(postfix)
}

/// A value while an expression is worked out.
#[derive(Clone, Copy, Debug)]
enum Number {
    Whole(i32),
    Real(f32),
}

impl Number {
    fn real(self) -> f32 {
        match self {
            Self::Whole(number) => number as f32,
            Self::Real(number) => number,
        }
    }

    fn is_true(self) -> bool {
        match self {
            Self::Whole(number) => number != 0,
            Self::Real(number) => number != 0.0,
        }
    }

    fn negated(self) -> Self {
        match self {
            Self::Whole(number) => Self::Whole(number.wrapping_neg()),
            Self::Real(number) => Self::Real(-number),
        }
    }
}

/// Works out an expression with the operators behind their values. `named` gives the values that have a name.
pub(super) fn evaluate(postfix: &[u8], mut named: impl FnMut(&[u8]) -> Option<f32>) -> Result<f32, ExpressionError> {
    /// How many values can wait for their operator. The original has no limit, and writes behind the end of its list.
    const MOST_WAITING: usize = 32;

    if postfix.len() > MOST_BYTES {
        return Err(ExpressionError::TooLong);
    }
    let mut waiting = Vec::new();
    for Token { bytes, operator } in Tokens::new(postfix) {
        let number = match operator {
            None | Some(Operator::Open | Operator::Close) => value(bytes, &mut named)?,
            Some(operator) => {
                let right: Number = waiting.pop().ok_or(ExpressionError::MissingOperand)?;
                if operator == Operator::Negate {
                    right.negated()
                } else {
                    combine(operator, waiting.pop().ok_or(ExpressionError::MissingOperand)?, right)?
                }
            }
        };
        if waiting.len() == MOST_WAITING {
            return Err(ExpressionError::TooDeep);
        }
        waiting.push(number);
    }
    match waiting[..] {
        [number] => Ok(number.real()),
        _ if postfix.is_empty() => Ok(0.0),
        _ => Err(ExpressionError::Meaningless),
    }
}

fn value(bytes: &[u8], named: impl FnOnce(&[u8]) -> Option<f32>) -> Result<Number, ExpressionError> {
    let text = str::from_utf8(bytes).unwrap_or_default();
    let whole = number::whole(text).map(Number::Whole);
    let number = whole.or_else(|| number::number(text).map(Number::Real));
    number.or_else(|| named(bytes).map(Number::Real)).ok_or(ExpressionError::Meaningless)
}

/// What an operator makes of two numbers. Two whole numbers stay whole, also when they are divided.
fn combine(operator: Operator, left: Number, right: Number) -> Result<Number, ExpressionError> {
    if matches!(operator, Operator::Divide | Operator::Remainder) && !right.is_true() {
        return Err(ExpressionError::DivisionByZero);
    }
    let is_true = match operator {
        Operator::And => left.is_true() && right.is_true(),
        Operator::Or => left.is_true() || right.is_true(),
        Operator::LessOrEqual => compare(left, right, i32::le, f32::le),
        Operator::Less => compare(left, right, i32::lt, f32::lt),
        Operator::GreaterOrEqual => compare(left, right, i32::ge, f32::ge),
        Operator::Greater => compare(left, right, i32::gt, f32::gt),
        Operator::Equal => compare(left, right, i32::eq, f32::eq),
        Operator::NotEqual => compare(left, right, i32::ne, f32::ne),
        Operator::Subtract => return Ok(calculate(left, right, i32::wrapping_sub, |a, b| a - b)),
        Operator::Add => return Ok(calculate(left, right, i32::wrapping_add, |a, b| a + b)),
        Operator::Multiply => return Ok(calculate(left, right, i32::wrapping_mul, |a, b| a * b)),
        Operator::Divide => return Ok(calculate(left, right, i32::wrapping_div, |a, b| a / b)),
        Operator::Remainder => return Ok(calculate(left, right, i32::wrapping_rem, |a, b| a % b)),
        // These never stand between two values.
        Operator::Open | Operator::Close | Operator::Negate => false,
    };
    Ok(Number::Whole(is_true.into()))
}

fn compare(left: Number, right: Number, whole: fn(&i32, &i32) -> bool, real: fn(&f32, &f32) -> bool) -> bool {
    match (left, right) {
        (Number::Whole(left), Number::Whole(right)) => whole(&left, &right),
        _ => real(&left.real(), &right.real()),
    }
}

fn calculate(left: Number, right: Number, whole: fn(i32, i32) -> i32, real: fn(f32, f32) -> f32) -> Number {
    match (left, right) {
        (Number::Whole(left), Number::Whole(right)) => Number::Whole(whole(left, right)),
        _ => Number::Real(real(left.real(), right.real())),
    }
}
