//! What an event of an animation says beside its name.

use f4_ai::combat::attacks::EquipIndex;
use f4_core::text::extra::leading_number;

use super::AwakeSound;

/// Whether a state of the behavior graph begins or ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Change {
    /// It begins.
    Enter,
    /// It ends.
    Exit,
}

impl Change {
    /// What the payload says. Anything else means that nothing happens.
    pub fn of(payload: &str) -> Option<Self> {
        if payload.eq_ignore_ascii_case("Enter") {
            Some(Self::Enter)
        } else if payload.eq_ignore_ascii_case("Exit") {
            Some(Self::Exit)
        } else {
            None
        }
    }

    /// Whether it begins.
    pub fn begins(self) -> bool {
        self == Self::Enter
    }
}

/// A slot that the payload names.
pub(super) fn slot(payload: &str) -> Option<EquipIndex> {
    (!payload.is_empty()).then(|| EquipIndex(integer(payload).cast_unsigned()))
}

/// The whole number that a text begins with, or 0. It stops at the largest and smallest ones, as in the original.
pub(super) fn integer(text: &str) -> i32 {
    let text = text.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let (is_negative, digits) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    digits.bytes().take_while(u8::is_ascii_digit).fold(0_i32, |number, digit| {
        let digit = i32::from(digit - b'0');
        let number = number.saturating_mul(10);
        if is_negative { number.saturating_sub(digit) } else { number.saturating_add(digit) }
    })
}

/// The number that a text begins with, or 0.
fn number(text: &str) -> f32 {
    leading_number(text).unwrap_or(0.0)
}

/// How strongly the camera shakes, for how many seconds and how often. Only the first number has to be there.
pub(super) fn shake(payload: &str) -> [f32; 3] {
    let mut numbers = payload.split(',').map(number);
    let strength = numbers.next().unwrap_or(0.0);
    [strength, numbers.next().unwrap_or(0.0), numbers.next().unwrap_or(1.0)]
}

/// How a sound fades: how loud it becomes, and within how many milliseconds, with one space between. Without the second
/// number, it changes at once.
pub(super) fn fade(payload: &str) -> Option<AwakeSound> {
    if payload.is_empty() {
        return None;
    }
    let (volume, rest) = payload.split_once(' ').unwrap_or((payload, ""));
    // The original keeps 16 bits of the number.
    Some(AwakeSound::Fade { volume: number(volume), milliseconds: integer(rest) as u16 })
}

#[cfg(test)]
mod tests {
    use f4_ai::combat::attacks::EquipIndex;

    use super::{AwakeSound, Change, fade, integer, shake, slot};

    #[test]
    fn payloads_are_read() {
        assert_eq!(
            [Change::of("enter"), Change::of("Exit"), Change::of("")],
            [Some(Change::Enter), Some(Change::Exit), None]
        );
        assert_eq!(
            [slot(""), slot("2"), slot("x"), slot("-1")],
            [None, Some(2), Some(0), Some(u32::MAX)].map(|slot| slot.map(EquipIndex))
        );
        assert_eq!([" +12x", "-7", "-", "99999999999", "-99999999999"].map(integer), [12, -7, 0, i32::MAX, i32::MIN]);
        assert_eq!(shake("0.5,2"), [0.5, 2.0, 1.0]);
        assert_eq!(shake("0.5,,3,4"), [0.5, 0.0, 3.0]);
        assert_eq!(fade("0.25 300 x"), Some(AwakeSound::Fade { volume: 0.25, milliseconds: 300 }));
        assert_eq!(fade("0.25"), Some(AwakeSound::Fade { volume: 0.25, milliseconds: 0 }));
        assert_eq!(fade(""), None);
    }
}
