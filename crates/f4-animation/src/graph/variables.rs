//! Variables, and how their values get into nodes and back.

use std::sync::Arc;

use glam::Vec4;

use super::feet::Grip;

/// What a file says that a variable holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Bool,
    Byte,
    Short,
    Integer,
    Real,
    /// A place, a direction or a rotation. The bits are its number in a list beside the other values.
    Vector,
    /// An object, which only hands use that hold something. The bits are the number of a [`Grip`] in another list.
    Other,
}

/// The values of the variables of a character, as 32 bits each.
///
/// Every file has its own opinion about what a variable holds, and reads the bits like that.
#[derive(Clone, Debug, Default)]
pub(super) struct Values {
    bits: Vec<i32>,
    vectors: Vec<Vec4>,
    grips: Vec<Grip>,
}

/// A number in a node that a variable can be bound to.
#[derive(Debug)]
pub(super) enum Slot<'a> {
    Bool(&'a mut bool),
    Byte(&'a mut i8),
    Short(&'a mut i16),
    Integer(&'a mut i32),
    Real(&'a mut f32),
    /// Four numbers, which [`Values::vector`] gives.
    Vector(&'a mut Vec4),
    /// The numbers of bones, which a property of the character stands for.
    Bones(&'a mut Arc<[i16]>),
    /// What a hand can hold, which [`Values::grip`] gives.
    Grip(&'a mut Grip),
}

/// The whole number that an x86 processor makes of a number with a fraction. All that do not fit become the lowest one.
pub(super) fn whole(number: f32) -> i32 {
    const LIMIT: f32 = 2_147_483_648.0;
    if number.abs() < LIMIT { number as i32 } else { i32::MIN }
}

/// Whether a number stands for yes. What is no number does not, as little as 0.
pub(super) fn is_yes(number: f32) -> bool {
    number != 0.0 && !number.is_nan()
}

/// Keeps a number between two others. If they are the wrong way round, `high` counts.
pub(super) fn limit(number: f32, low: f32, high: f32) -> f32 {
    let raised = if number > low { number } else { low };
    if raised < high { raised } else { high }
}

impl Kind {
    /// What the bits of a variable mean as a number with a fraction, as expressions see all of them.
    pub fn real(self, bits: i32) -> f32 {
        match self {
            Self::Bool => f32::from(bits != 0),
            Self::Byte => f32::from(bits as i8),
            Self::Short => f32::from(bits as i16),
            Self::Integer => bits as f32,
            Self::Real => f32::from_bits(bits.cast_unsigned()),
            Self::Vector | Self::Other => 0.0,
        }
    }

    /// The bits for a number that an expression gives.
    pub fn bits(self, number: f32) -> Option<i32> {
        match self {
            Self::Bool => Some(i32::from(is_yes(number))),
            Self::Byte => Some(i32::from(whole(number) as i8)),
            Self::Short => Some(i32::from(whole(number) as i16)),
            Self::Integer => Some(whole(number)),
            Self::Real => Some(number.to_bits().cast_signed()),
            Self::Vector | Self::Other => None,
        }
    }

    fn whole(self, bits: i32) -> i32 {
        match self {
            Self::Bool => i32::from(bits != 0),
            Self::Byte => i32::from(bits as i8),
            Self::Short => i32::from(bits as i16),
            Self::Integer | Self::Vector | Self::Other => bits,
            Self::Real => whole(self.real(bits)),
        }
    }
}

impl Slot<'_> {
    /// Takes the value of a variable. Says whether a yes became a no or the other way round.
    pub fn take(self, bits: i32, kind: Kind) -> bool {
        match self {
            Self::Bool(slot) => {
                let value = is_yes(kind.real(bits));
                return std::mem::replace(slot, value) != value;
            }
            Self::Byte(slot) => *slot = kind.whole(bits) as i8,
            Self::Short(slot) => *slot = kind.whole(bits) as i16,
            Self::Integer(slot) => *slot = kind.whole(bits),
            Self::Real(slot) => *slot = kind.real(bits),
            Self::Vector(_) | Self::Bones(_) | Self::Grip(_) => {}
        }
        false
    }

    /// The bits that a variable gets from this, if it can hold it.
    pub fn give(self, kind: Kind) -> Option<i32> {
        let number = match self {
            Self::Bool(slot) => return kind.bits(f32::from(*slot)),
            Self::Real(slot) => *slot,
            Self::Byte(slot) => return give_whole(i32::from(*slot), kind),
            Self::Short(slot) => return give_whole(i32::from(*slot), kind),
            Self::Integer(slot) => return give_whole(*slot, kind),
            Self::Vector(_) | Self::Bones(_) | Self::Grip(_) => return None,
        };
        if kind == Kind::Real && !number.is_finite() { None } else { kind.bits(number) }
    }
}

fn give_whole(number: i32, kind: Kind) -> Option<i32> {
    match kind {
        Kind::Bool => Some(i32::from(number != 0)),
        Kind::Byte => Some(i32::from(number as i8)),
        Kind::Short => Some(i32::from(number as i16)),
        Kind::Integer => Some(number),
        Kind::Real => Some((number as f32).to_bits().cast_signed()),
        Kind::Vector | Kind::Other => None,
    }
}

impl Values {
    /// The values by the bits of each variable, the vectors that some of them stand for, and how many stand for what hands
    /// hold.
    pub fn new(bits: impl Iterator<Item = i32>, vectors: &[Vec4], grips: usize) -> Self {
        Self { bits: bits.collect(), vectors: vectors.to_vec(), grips: vec![Grip::default(); grips] }
    }

    /// What a hand can hold by a variable.
    pub fn grip(&self, index: usize) -> Option<Grip> {
        self.grips.get(usize::try_from(*self.bits.get(index)?).ok()?).copied()
    }

    pub fn grip_mut(&mut self, index: usize) -> Option<&mut Grip> {
        self.grips.get_mut(usize::try_from(*self.bits.get(index)?).ok()?)
    }

    /// The vector that a variable stands for.
    pub fn vector(&self, index: usize) -> Option<Vec4> {
        self.vectors.get(usize::try_from(*self.bits.get(index)?).ok()?).copied()
    }

    pub fn vector_mut(&mut self, index: usize) -> Option<&mut Vec4> {
        self.vectors.get_mut(usize::try_from(*self.bits.get(index)?).ok()?)
    }

    pub fn get(&self, index: usize) -> i32 {
        self.bits.get(index).copied().unwrap_or_default()
    }

    pub fn set(&mut self, index: usize, bits: i32) {
        if let Some(value) = self.bits.get_mut(index) {
            *value = bits;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bits(number: f32) -> i32 {
        number.to_bits().cast_signed()
    }

    #[test]
    fn whole_numbers_are_those_of_the_processor() {
        assert_eq!([1.9, -1.9, 3e9, -3e9, f32::NAN].map(whole), [1, -1, i32::MIN, i32::MIN, i32::MIN]);
        assert_eq!(whole(2_147_483_520.0), 2_147_483_520);
    }

    #[test]
    fn slots_take_what_fits() {
        let mut byte = 0_i8;
        Slot::Byte(&mut byte).take(300, Kind::Integer);
        assert_eq!(byte, 44);
        Slot::Byte(&mut byte).take(bits(-2.7), Kind::Real);
        assert_eq!(byte, -2);
        let mut real = 0.0;
        Slot::Real(&mut real).take(0xff, Kind::Byte);
        assert_eq!(real, -1.0);
        Slot::Real(&mut real).take(7, Kind::Bool);
        assert_eq!(real, 1.0);
        let mut flag = false;
        assert!(Slot::Bool(&mut flag).take(bits(0.25), Kind::Real));
        assert!(!Slot::Bool(&mut flag).take(5, Kind::Integer));
        assert!(flag);
    }

    #[test]
    fn slots_give_what_the_variable_holds() {
        assert_eq!(Slot::Bool(&mut true).give(Kind::Real), Some(bits(1.0)));
        assert_eq!(Slot::Real(&mut 2.9).give(Kind::Integer), Some(2));
        assert_eq!(Slot::Integer(&mut 70_000).give(Kind::Short), Some(4464));
        let mut nothing = f32::NAN;
        assert_eq!(Slot::Real(&mut nothing).give(Kind::Real), None);
        assert_eq!(Slot::Real(&mut 1.0).give(Kind::Other), None);
    }

    #[test]
    fn limits_may_be_the_wrong_way_round() {
        assert_eq!(limit(5.0, 0.0, 1.0), 1.0);
        assert_eq!(limit(-5.0, 0.0, 1.0), 0.0);
        assert_eq!(limit(0.5, 1.0, 0.0), 0.0);
    }
}
