//! Expressions in graphs, such as `bIsMoving = Speed > 5.0` and `stumbleStop if ( Speed < 20 )`.

pub(super) mod angle;

use super::{
    names::LocalVariable,
    random::Dice,
    variables::{Kind, is_yes, limit, whole},
};

/// An expression, ready to be worked out.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Expression(Box<[Step]>);

/// What an expression reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Source {
    Variable(LocalVariable, Kind),
    /// A property of the character, by its number among those of the family.
    Property(u32, Kind),
}

/// Values come before what is done with them.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Number(f32),
    Read(Source),
    Unary(Unary),
    Binary(Binary),
    Call(Function),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unary {
    Not,
    Minus,
    Plus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Binary {
    Times,
    Over,
    Remainder,
    Plus,
    Minus,
    Or,
    And,
    Equal,
    Different,
    Less,
    More,
    AtMost,
    AtLeast,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Function {
    Random,
    Sine,
    SineOfDegrees,
    Cosine,
    CosineOfDegrees,
    ArcSine,
    ArcSineInDegrees,
    ArcCosine,
    ArcCosineInDegrees,
    Root,
    Absolute,
    Ceiling,
    Floor,
    InverseRoot,
    ToRadians,
    ToDegrees,
    Sign,
    Power,
    Maximum,
    Minimum,
    RandomBetween,
    ArcTangent,
    ArcTangentInDegrees,
    Clamp,
    Blend,
    BlendAround,
    Choose,
}

/// The functions with the number of their arguments.
const FUNCTIONS: [(&str, Function, usize); 27] = [
    ("rand01", Function::Random, 0),
    ("sind", Function::SineOfDegrees, 1),
    ("sin", Function::Sine, 1),
    ("cosd", Function::CosineOfDegrees, 1),
    ("cos", Function::Cosine, 1),
    ("asind", Function::ArcSineInDegrees, 1),
    ("asin", Function::ArcSine, 1),
    ("acosd", Function::ArcCosineInDegrees, 1),
    ("acos", Function::ArcCosine, 1),
    ("sqrt", Function::Root, 1),
    ("fabs", Function::Absolute, 1),
    ("ceil", Function::Ceiling, 1),
    ("floor", Function::Floor, 1),
    ("sqrtInverse", Function::InverseRoot, 1),
    ("pow", Function::Power, 2),
    ("max", Function::Maximum, 2),
    ("min", Function::Minimum, 2),
    ("randRange", Function::RandomBetween, 2),
    ("atan2d", Function::ArcTangentInDegrees, 2),
    ("atan2", Function::ArcTangent, 2),
    ("deg2rad", Function::ToRadians, 1),
    ("rad2deg", Function::ToDegrees, 1),
    ("clamp", Function::Clamp, 3),
    ("sign", Function::Sign, 1),
    ("lerp", Function::Blend, 3),
    ("clerp", Function::BlendAround, 5),
    ("cond", Function::Choose, 3),
];

/// Characters that belong to an operator.
const OPERATORS: &[u8] = b"!*/%+-|&=<>";

impl Binary {
    /// How closely it binds. Comparisons bind least, also less than `&&`, which is not as in most languages:
    /// `a == 0 && b` means `a == (0 && b)`.
    fn precedence(self) -> u8 {
        match self {
            Self::Times | Self::Over | Self::Remainder => 4,
            Self::Plus | Self::Minus => 3,
            Self::Or | Self::And => 2,
            Self::Equal | Self::Different | Self::Less | Self::More | Self::AtMost | Self::AtLeast => 1,
        }
    }

    fn apply(self, left: f32, right: f32) -> f32 {
        match self {
            Self::Times => left * right,
            Self::Over => left / right,
            Self::Remainder => whole(left).checked_rem(whole(right)).unwrap_or_default() as f32,
            Self::Plus => left + right,
            Self::Minus => left - right,
            Self::Or => f32::from(is_yes(left) || is_yes(right)),
            Self::And => f32::from(is_yes(left) && is_yes(right)),
            // What is no number is equal to everything here.
            Self::Equal => f32::from(!is_different(left, right)),
            Self::Different => f32::from(is_different(left, right)),
            Self::Less => f32::from(left < right),
            Self::More => f32::from(left > right),
            Self::AtMost => f32::from(left <= right),
            Self::AtLeast => f32::from(left >= right),
        }
    }
}

/// Whether two numbers are less or more than each other. What is no number is neither.
fn is_different(left: f32, right: f32) -> bool {
    left != right && !left.is_nan() && !right.is_nan()
}

impl Unary {
    fn apply(self, value: f32) -> f32 {
        match self {
            Self::Not => f32::from(!is_yes(value)),
            Self::Minus => -value,
            Self::Plus => value,
        }
    }
}

impl Function {
    /// How many of the values before it are its arguments.
    fn arguments(self) -> usize {
        FUNCTIONS.iter().find(|(_, function, _)| *function == self).map_or(0, |&(_, _, count)| count)
    }

    fn call(self, arguments: &[f32], dice: &mut Dice) -> f32 {
        match (self, arguments) {
            (Self::Random, _) => dice.part(),
            (Self::Sine, &[angle]) => angle::sine(angle),
            (Self::SineOfDegrees, &[angle]) => angle::sine(angle.to_radians()),
            (Self::Cosine, &[angle]) => angle::cosine(angle),
            (Self::CosineOfDegrees, &[angle]) => angle::cosine(angle.to_radians()),
            (Self::ArcSine, &[sine]) => angle::arc_sine(sine),
            (Self::ArcSineInDegrees, &[sine]) => angle::arc_sine(sine).to_degrees(),
            (Self::ArcCosine, &[cosine]) => angle::arc_cosine(cosine),
            (Self::ArcCosineInDegrees, &[cosine]) => angle::arc_cosine(cosine).to_degrees(),
            (Self::Root, &[square]) => square.sqrt(),
            (Self::Absolute, &[number]) => number.abs(),
            // A whole number becomes the next one.
            (Self::Ceiling, &[number]) => number.floor() + 1.0,
            // The sum makes 0 of -0.
            (Self::Floor, &[number]) => number.floor() + 0.0,
            (Self::InverseRoot, &[square]) => square.sqrt().recip(),
            (Self::ToRadians, &[angle]) => angle.to_radians(),
            (Self::ToDegrees, &[angle]) => angle.to_degrees(),
            (Self::Sign, &[number]) => match number {
                number if !is_yes(number) => 0.0,
                number if number < 0.0 => -1.0,
                _ => 1.0,
            },
            (Self::Power, &[base, exponent]) => base.powf(exponent),
            (Self::Maximum, &[first, second]) => {
                if first > second {
                    first
                } else {
                    second
                }
            }
            (Self::Minimum, &[first, second]) => {
                if first < second {
                    first
                } else {
                    second
                }
            }
            (Self::RandomBetween, &[low, high]) => dice.between(low, high),
            (Self::ArcTangent, &[y, x]) => y.atan2(x),
            (Self::ArcTangentInDegrees, &[y, x]) => y.atan2(x).to_degrees(),
            (Self::Clamp, &[number, low, high]) => limit(number, low, high),
            (Self::Blend, &[from, to, part]) => (to - from) * part + from,
            (Self::BlendAround, &[from, to, part, low, high]) => blend_around(from, to, part, low, high),
            (Self::Choose, &[condition, yes, no]) => {
                if is_yes(condition) {
                    yes
                } else {
                    no
                }
            }
            // Reading an expression checks the number of arguments.
            _ => 0.0,
        }
    }
}

/// Goes from one number to another on a circle from `low` to `high`, the shorter way.
fn blend_around(from: f32, to: f32, part: f32, low: f32, high: f32) -> f32 {
    let distance = (from - to).abs();
    if distance > (high - low) - distance {
        let (lower, upper, part) = if to < from { (to, from, 1.0 - part) } else { (from, to, part) };
        let place = lower - ((lower - low) + (high - upper)) * part;
        if place < low { high - (low - place) } else { place }
    } else {
        (to - from) * part + from
    }
}

/// Reads the text of an expression.
struct Parser<'a, F> {
    text: &'a [u8],
    position: usize,
    steps: Vec<Step>,
    /// Finds what a name in the expression means.
    find: F,
    /// How many parentheses and operators are open. Texts with too many are refused, as each needs space on the stack.
    depth: usize,
    /// For each open parenthesis, whether an operator waits for what is in it.
    ///
    /// The original keeps such a list, and puts something on it for a `rand01()` without an operator before it, but takes
    /// nothing off. So parentheses that close later find the entry of another one, and if an operator still waits at the
    /// end, the expression is refused, such as `1 + (rand01() * 2)`.
    waits: Vec<bool>,
}

impl Expression {
    /// Reads an expression. `find` says what a name means.
    ///
    /// There is none if the text makes no sense. Such expressions exist in the game's files, and have no value.
    pub fn parse(text: &str, find: impl Fn(&str) -> Option<Source>) -> Option<Self> {
        let mut parser =
            Parser { text: text.as_bytes(), position: 0, steps: Vec::new(), find, depth: 0, waits: Vec::new() };
        parser.expression(0, false)?;
        (parser.peek().is_none() && !parser.waits.contains(&true)).then(|| Self(parser.steps.into()))
    }

    /// Its value now.
    pub fn value(&self, read: impl Fn(Source) -> f32, dice: &mut Dice) -> f32 {
        let mut stack = Vec::with_capacity(self.0.len());
        for step in &self.0 {
            let value = match *step {
                Step::Number(number) => number,
                Step::Read(source) => read(source),
                Step::Unary(operator) => operator.apply(stack.pop().unwrap_or_default()),
                Step::Binary(operator) => {
                    let right = stack.pop().unwrap_or_default();
                    operator.apply(stack.pop().unwrap_or_default(), right)
                }
                Step::Call(function) => {
                    let arguments = stack.split_off(stack.len().saturating_sub(function.arguments()));
                    function.call(&arguments, dice)
                }
            };
            stack.push(value);
        }
        stack.pop().unwrap_or_default()
    }
}

impl<F: Fn(&str) -> Option<Source>> Parser<'_, F> {
    /// The next character that is no space.
    fn peek(&mut self) -> Option<u8> {
        while self.text.get(self.position) == Some(&b' ') {
            self.position += 1;
        }
        self.text.get(self.position).copied()
    }

    fn expect(&mut self, character: u8) -> Option<()> {
        (self.peek()? == character).then(|| self.position += 1)
    }

    /// Reads operands and the operators between them that bind closer than `least`.
    fn expression(&mut self, least: u8, follows_operator: bool) -> Option<()> {
        const MOST: usize = 64;
        self.depth += 1;
        if self.depth > MOST {
            return None;
        }
        self.operand(follows_operator)?;
        while let Some((operator, length)) = self.operator()?
            && operator.precedence() > least
        {
            self.position += length;
            self.expression(operator.precedence(), true)?;
            self.steps.push(Step::Binary(operator));
        }
        self.depth -= 1;
        Some(())
    }

    /// The operator that comes next, with its length. The outer one is nothing if there is something else that cannot stand
    /// here, and the inner one if the expression ends here.
    fn operator(&mut self) -> Option<Option<(Binary, usize)>> {
        let first = self.peek();
        let second = self.text.get(self.position + 1).copied();
        Some(Some(match (first, second) {
            (None | Some(b')' | b','), _) => return Some(None),
            (Some(b'!'), Some(b'=')) => (Binary::Different, 2),
            (Some(b'='), Some(b'=')) => (Binary::Equal, 2),
            (Some(b'<'), Some(b'=')) => (Binary::AtMost, 2),
            (Some(b'>'), Some(b'=')) => (Binary::AtLeast, 2),
            (Some(b'|'), Some(b'|')) => (Binary::Or, 2),
            (Some(b'&'), Some(b'&')) => (Binary::And, 2),
            (Some(b'<'), _) => (Binary::Less, 1),
            (Some(b'>'), _) => (Binary::More, 1),
            (Some(b'*'), _) => (Binary::Times, 1),
            (Some(b'/'), _) => (Binary::Over, 1),
            (Some(b'%'), _) => (Binary::Remainder, 1),
            (Some(b'+'), _) => (Binary::Plus, 1),
            (Some(b'-'), _) => (Binary::Minus, 1),
            _ => return None,
        }))
    }

    /// Reads what is in parentheses, or the arguments of a function.
    fn parentheses(&mut self, count: usize, follows_operator: bool) -> Option<()> {
        self.waits.push(follows_operator);
        for argument in 0..count {
            self.expect(if argument == 0 { b'(' } else { b',' })?;
            self.expression(0, false)?;
        }
        self.waits.pop();
        self.expect(b')')
    }

    fn operand(&mut self, follows_operator: bool) -> Option<()> {
        let mut signs = Vec::new();
        loop {
            signs.push(match self.peek()? {
                b'!' => Unary::Not,
                b'-' => Unary::Minus,
                b'+' => Unary::Plus,
                _ => break,
            });
            self.position += 1;
        }
        let follows_operator = follows_operator || !signs.is_empty();
        match self.peek()? {
            b'(' => self.parentheses(1, follows_operator)?,
            b'0'..=b'9' | b'.' => self.number()?,
            _ => self.name(follows_operator)?,
        }
        self.steps.extend(signs.into_iter().rev().map(Step::Unary));
        Some(())
    }

    /// Reads a number, which ends before a second point. A point alone is 0.
    fn number(&mut self) -> Option<()> {
        let rest = &self.text[self.position..];
        let length = rest.iter().take_while(|byte| matches!(byte, b'0'..=b'9' | b'.')).count();
        let digits = str::from_utf8(&rest[..length]).ok()?;
        let end = digits.match_indices('.').nth(1).map_or(length, |(second, _)| second);
        // The original rounds twice.
        let number = digits[..end].parse::<f64>().unwrap_or_default() as f32;
        self.position += length;
        // Something like `5m` is neither a number nor a name.
        let goes_on =
            self.text.get(self.position).is_some_and(|&next| !matches!(next, b' ' | b'(') && is_in_name(next));
        self.steps.push(Step::Number(number));
        (!goes_on).then_some(())
    }

    /// Reads a function with its arguments, or a name, which can have spaces inside.
    fn name(&mut self, follows_operator: bool) -> Option<()> {
        let rest = &self.text[self.position..];
        let length = rest.iter().take_while(|&&byte| is_in_name(byte)).count();
        let name = str::from_utf8(&rest[..length]).ok()?.trim_end_matches(' ');
        self.position += length;
        let Some(&(_, function, count)) = FUNCTIONS.iter().find(|(known, ..)| *known == name) else {
            self.steps.push(Step::Read((self.find)(name)?));
            return Some(());
        };
        if count > 0 {
            self.parentheses(count, follows_operator)?;
        } else {
            if !follows_operator {
                self.waits.push(false);
            }
            if self.peek() == Some(b'(') {
                self.position += 1;
                self.expect(b')')?;
            }
        }
        self.steps.push(Step::Call(function));
        Some(())
    }
}

fn is_in_name(byte: u8) -> bool {
    !matches!(byte, b'(' | b')' | b',') && !OPERATORS.contains(&byte)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The value of an expression in which `Speed` is 20, and `a name` is 3.
    fn value(text: &str) -> Option<f32> {
        let find = |name: &str| match name {
            "Speed" => Some(Source::Variable(LocalVariable(0), Kind::Real)),
            "a name" => Some(Source::Property(0, Kind::Real)),
            _ => None,
        };
        let read = |source| if matches!(source, Source::Variable(..)) { 20.0 } else { 3.0 };
        Some(Expression::parse(text, find)?.value(read, &mut Dice::new(1)))
    }

    #[test]
    fn operators_bind_as_in_the_original() {
        for (text, expected) in [
            ("1 + 2 * 3", 7.0),
            ("10 - 4 - 3", 3.0),
            ("-2 * 3", -6.0),
            ("2 - -3", 5.0),
            ("!Speed == 0", 1.0),
            ("Speed > 5.0", 1.0),
            ("( -1.0 ) * ( Speed / 4 )", -5.0),
            ("7 % 4", 3.0),
            ("7 % 0", 0.0),
            // That is 1 == (1 && 0).
            ("1 == 1 && 0", 0.0),
            ("2 == 1 && 3", 0.0),
            ("0 == 0 && 0", 1.0),
            ("(2 == 2) && 3", 1.0),
            ("a name + 1", 4.0),
            (" (1) ", 1.0),
            // Numbers end before their second point.
            ("2.5.5 + .", 2.5),
        ] {
            assert_eq!(value(text), Some(expected), "{text}");
        }
    }

    #[test]
    fn functions_take_their_arguments() {
        for (text, expected) in [
            ("clamp(Speed * 20, -5, 5 )", 5.0),
            ("clamp(3, 10, 5)", 5.0),
            ("cond(Speed < 1, 0, cond(Speed < 30, 7, 1))", 7.0),
            ("fabs ( 1 - Speed )", 19.0),
            ("max(1, 2) - min(1, 2)", 1.0),
            ("lerp(10, 20, 0.25)", 12.5),
            ("sign(0 - 4)", -1.0),
            ("clerp(350, 10, 0.25, 0, 360)", 355.0),
            ("clerp(100, 140, 0.25, 0, 360)", 110.0),
            ("pow(2, 3)", 8.0),
            ("sqrtInverse(4)", 0.5),
            ("ceil(2) + ceil(2.5) + floor(-2.5)", 3.0),
            ("rand01() * 0 + 1", 1.0),
        ] {
            assert_eq!(value(text), Some(expected), "{text}");
        }
        assert!((0.0..1.0).contains(&value("rand01()").unwrap()));
        assert!((2.0..3.0).contains(&value("randRange(2, 3)").unwrap()));
    }

    /// 0 / 0 stands for what is no number.
    #[test]
    fn what_is_no_number_is_equal_to_everything_and_not_true() {
        for (text, expected) in [
            ("0 / 0 == 7", 1.0),
            ("0 / 0 != 7", 0.0),
            ("0 / 0 < 7", 0.0),
            ("0 / 0 >= 7", 0.0),
            ("!(0 / 0)", 1.0),
            ("0 / 0 || 0", 0.0),
            ("cond(0 / 0, 1, 2)", 2.0),
            ("sign(0 / 0)", 0.0),
            ("clerp(350, 10, 0.25, 0, 0 / 0)", 265.0),
        ] {
            assert_eq!(value(text), Some(expected), "{text}");
        }
    }

    #[test]
    fn dice_at_the_start_of_parentheses_confuse_the_original() {
        for text in ["1 + (rand01() * 2)", "!(rand01())", "-sin(rand01())"] {
            assert_eq!(value(text), None, "{text}");
        }
        for text in ["(rand01() * 2) + 1", "1 + (2 * rand01())", "sin(rand01())", "1 + (-rand01())"] {
            assert!(value(text).is_some(), "{text}");
        }
    }

    #[test]
    fn nonsense_has_no_value() {
        let nonsense = [
            "",
            "Speed=18",
            "1 +",
            "* 2",
            "(1",
            "1)",
            "1 2",
            "clamp(1, 2)",
            "clamp(1, 2, 3, 4)",
            "other",
            "5m",
            "1 & 2",
            "()",
            "fabs 1",
            ",",
        ];
        for text in nonsense {
            assert_eq!(value(text), None, "{text}");
        }
        assert_eq!(value(&"(".repeat(100_000)), None);
        assert_eq!(value(&("(".repeat(50) + "1" + &")".repeat(50))), Some(1.0));
    }
}
