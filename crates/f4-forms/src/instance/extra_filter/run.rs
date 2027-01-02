//! Running the code of a filter for an object.

use f4_core::name::Name;

use super::{Filter, code::Reader, operation};

/// The value of a property.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    /// A number.
    Number(f32),
    /// A whole number.
    Whole(i32),
    /// A name.
    Text(Name),
}

/// An object that a filter can be asked about.
pub trait Filtered {
    /// The number of the property with this name.
    fn property_named(&self, name: &str) -> Option<u16>;

    /// The value of a property, if it is one that can be compared.
    fn value(&self, property: u16) -> Option<Value>;
}

/// How a property is compared with what a filter says.
///
/// In the original, all but [`Equal`](Self::Equal), [`NotEqual`](Self::NotEqual) and [`Within`](Self::Within) are the
/// wrong way round: `Damage < 20` means that 20 is less than the damage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comparison {
    /// `=`
    Equal,
    /// `<>`
    NotEqual,
    /// `<`
    Less,
    /// `<=`
    LessOrEqual,
    /// `>`
    Greater,
    /// `>=`
    GreaterOrEqual,
    /// `><` with the two ends of a range, which belong to it.
    Within,
}

impl Comparison {
    const ALL: [Self; 7] =
        [Self::Equal, Self::NotEqual, Self::Less, Self::LessOrEqual, Self::Greater, Self::GreaterOrEqual, Self::Within];
    /// The number of the first one in code.
    const FIRST: u16 = 128;

    /// The comparison that a word stands for. What is behind its second letter does not count.
    pub(super) fn of(word: &[u8]) -> Option<Self> {
        Some(match word {
            b"=" => Self::Equal,
            b"<" => Self::Less,
            b">" => Self::Greater,
            [b'<', b'>', ..] => Self::NotEqual,
            [b'<', b'=', ..] => Self::LessOrEqual,
            [b'>', b'=', ..] => Self::GreaterOrEqual,
            [b'>', b'<', ..] => Self::Within,
            _ => return None,
        })
    }

    /// The number for it in code.
    pub(super) fn operation(self) -> u16 {
        Self::FIRST + self as u16
    }

    fn from_operation(operation: u16) -> Option<Self> {
        Self::ALL.get(usize::from(operation.checked_sub(Self::FIRST)?)).copied()
    }

    /// Whether a number is as the filter says. Only a range has an `end`.
    ///
    /// What is no number is equal to everything and less and greater than it, but in no range.
    pub fn holds_for_number(self, value: f32, filter: f32, end: f32) -> bool {
        let is_unordered = value.is_nan() || filter.is_nan();
        match self {
            Self::Equal => value == filter || is_unordered,
            Self::NotEqual => value != filter && !is_unordered,
            Self::Less => filter < value || is_unordered,
            Self::LessOrEqual => filter <= value || is_unordered,
            Self::Greater => value < filter || is_unordered,
            Self::GreaterOrEqual => value <= filter || is_unordered,
            Self::Within => value >= filter && (value <= end || end.is_nan()),
        }
    }

    /// Whether a whole number is as the filter says. Only a range has an `end`.
    pub fn holds_for_whole(self, value: i32, filter: i32, end: i32) -> bool {
        match self {
            Self::Equal => value == filter,
            Self::NotEqual => value != filter,
            Self::Less => filter < value,
            Self::LessOrEqual => filter <= value,
            Self::Greater => value < filter,
            Self::GreaterOrEqual => value <= filter,
            Self::Within => value >= filter && value <= end,
        }
    }

    /// Whether a name is as the filter says. Names have no order, so these only ask whether they are the same.
    pub fn holds_for_name(self, is_same: bool) -> bool {
        match self {
            Self::Equal | Self::LessOrEqual | Self::GreaterOrEqual | Self::Within => is_same,
            Self::NotEqual | Self::Less | Self::Greater => !is_same,
        }
    }

    /// Whether the value of a property is as the filter says. It has to be of the same kind.
    fn holds(self, value: Value, [filter, end]: [Operand<'_>; 2]) -> bool {
        match (value, filter) {
            (Value::Number(value), Operand::Number(filter)) => {
                // The end of a range can be of another kind, and its bits count all the same.
                self.holds_for_number(value, filter, f32::from_bits(end.bits()))
            }
            (Value::Whole(value), Operand::Whole(filter)) => {
                self.holds_for_whole(value, filter, end.bits().cast_signed())
            }
            // The original asks whether both are at the same place in memory, and the filter has its own.
            (Value::Text(_), Operand::Text(_)) => self.holds_for_name(false),
            _ => false,
        }
    }
}

/// What code has put aside for the next comparison.
#[derive(Clone, Copy, Debug)]
enum Operand<'a> {
    Nothing,
    Number(f32),
    Whole(i32),
    Text(&'a [u8]),
    Property(Option<u16>),
}

impl Operand<'_> {
    fn bits(self) -> u32 {
        match self {
            Self::Number(number) => number.to_bits(),
            Self::Whole(number) => number.cast_unsigned(),
            Self::Property(property) => property.map_or(u32::MAX, u32::from),
            // The original has the place of a text in memory.
            Self::Nothing | Self::Text(_) => 0,
        }
    }
}

/// The number of the property with a name that code has.
fn find(object: &impl Filtered, name: &[u8]) -> Option<u16> {
    object.property_named(str::from_utf8(name).ok()?)
}

impl Filter {
    /// Whether an object is one that the filter means. Code that the original does not know ends it with no.
    pub fn accepts(&self, object: &impl Filtered) -> bool {
        const HUNDREDTH: f32 = 0.01;
        /// The end, which the code need not have.
        const END: u16 = 255;

        let mut code = Reader::new(&self.code);
        let (mut operands, mut results) = (Vec::new(), Vec::new());
        while code.has_more() {
            match code.word() {
                operation::NUMBER => {
                    operands.push(Operand::Number(f32::from(code.word().cast_signed()) * HUNDREDTH));
                }
                operation::WHOLE => operands.push(Operand::Whole(code.word().cast_signed().into())),
                operation::TEXT => operands.push(Operand::Text(code.text())),
                operation::PROPERTY_NAME => {
                    operands.push(Operand::Property(code.named_property(|name| find(object, name))));
                    // The original goes on as if a number followed the name.
                    operands.push(Operand::Property(code.property()));
                }
                operation::PROPERTY => operands.push(Operand::Property(code.property())),
                operation::AND => {
                    let [right, left] = [(); 2].map(|()| results.pop().unwrap_or(false));
                    results.push(left && right);
                }
                operation::OR => {
                    let [right, left] = [(); 2].map(|()| results.pop().unwrap_or(false));
                    results.push(left || right);
                }
                operation::NOT => {
                    let result = results.pop().unwrap_or(false);
                    results.push(!result);
                }
                END => break,
                other => {
                    let Some(comparison) = Comparison::from_operation(other) else { return false };
                    let mut pop = || operands.pop().unwrap_or(Operand::Nothing);
                    let end = if comparison == Comparison::Within { pop() } else { Operand::Nothing };
                    let (filter, property) = (pop(), pop());
                    let property = match property {
                        Operand::Property(property) => property,
                        Operand::Text(name) => match find(object, name) {
                            Some(property) => Some(property),
                            None => return false,
                        },
                        Operand::Nothing | Operand::Number(_) | Operand::Whole(_) => return false,
                    };
                    let value = property.and_then(|property| object.value(property));
                    results.push(value.is_some_and(|value| comparison.holds(value, [filter, end])));
                }
            }
        }
        results.pop().unwrap_or(false)
    }
}
