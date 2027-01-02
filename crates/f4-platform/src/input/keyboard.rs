//! Keys that are down, and text that is typed.

use std::mem;

use super::{
    buttons::{Button, Device},
    event::{Press, Signal},
};

const KEYS: usize = 256;

const TAB: usize = 0x09;
const LEFT_SHIFT: i32 = 0xa0;
const RIGHT_SHIFT: i32 = 0xa1;
const LEFT_CONTROL: i32 = 0xa2;
const RIGHT_CONTROL: i32 = 0xa3;
const LEFT_ALT: i32 = 0xa4;
const RIGHT_ALT: i32 = 0xa5;

/// The state of the keyboard.
#[derive(Clone, Debug)]
pub struct Keyboard {
    down: [bool; KEYS],
    before: [bool; KEYS],
    /// For how long each key is down, in seconds.
    held: [f32; KEYS],
    typed: Vec<char>,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self { down: [false; KEYS], before: [false; KEYS], held: [0.0; KEYS], typed: Vec::new() }
    }
}

impl Keyboard {
    /// Says that `key` is down or up. Numbers that no key can have do nothing.
    pub fn set(&mut self, key: Button, is_down: bool) {
        if let Some(state) = usize::try_from(key.0).ok().and_then(|key| self.down.get_mut(key)) {
            *state = is_down;
        }
    }

    /// Says that the player typed `character`.
    pub fn type_character(&mut self, character: char) {
        self.typed.push(character);
    }

    /// Forgets which keys are down, as when the window is not in front any more. As in the original, a key that was
    /// down goes on counting from its old time when it is pressed again.
    pub fn clear(&mut self) {
        self.down = [false; KEYS];
        self.before = [false; KEYS];
    }

    /// What happened since the last call, which was `seconds` ago. Typed characters come first.
    pub(super) fn poll(&mut self, seconds: f32, signals: &mut Vec<Signal>) {
        signals.extend(mem::take(&mut self.typed).into_iter().map(Signal::Typed));
        // Together with Alt or Shift, Tab is not meant for the game.
        let ignores_tab = [LEFT_SHIFT, RIGHT_SHIFT, LEFT_ALT, RIGHT_ALT].iter().any(|&key| self.down[key as usize]);
        for key in (0..KEYS).filter(|&key| !(key == TAB && ignores_tab)) {
            let value = |is_down| if is_down { 1.0 } else { 0.0 };
            let held = &mut self.held[key];
            if let Some(held) = hold(held, value(self.before[key]), value(self.down[key]), seconds) {
                let button = Button(key as i32);
                signals.push(Signal::Button(Press {
                    device: Device::Keyboard,
                    button,
                    value: value(self.down[key]),
                    held,
                }));
            }
        }
        self.before = self.down;
    }
}

/// Counts for how long a button is down, and gives that time. Gives nothing if it is up and was up before.
pub(super) fn hold(held: &mut f32, before: f32, now: f32, seconds: f32) -> Option<f32> {
    match (before != 0.0, now != 0.0) {
        (false, false) => None,
        (false, true) => Some(0.0),
        (true, true) => {
            *held += seconds;
            Some(*held)
        }
        (true, false) => Some(mem::take(held)),
    }
}

/// The key that Windows means with the numbers of a `WM_INPUT` message, or `None` if it means no key.
///
/// Windows has one number for both keys of a pair, such as Shift. It also calls the numeric keypad's keys by what they
/// do without Num Lock, which would be the same as the arrows and the keys above them.
pub fn key_of_windows(virtual_key: u16, scan_code: u16, is_extended: bool) -> Option<Button> {
    const SCAN_CODE_OF_LEFT_SHIFT: u16 = 0x2a;
    const SCAN_CODE_OF_RIGHT_SHIFT: u16 = 0x36;

    let key = match (virtual_key, is_extended) {
        (0xff, _) => return None,
        (0x10, _) => match scan_code {
            SCAN_CODE_OF_LEFT_SHIFT => LEFT_SHIFT,
            SCAN_CODE_OF_RIGHT_SHIFT => RIGHT_SHIFT,
            _ => return None,
        },
        (0x11, false) => LEFT_CONTROL,
        (0x11, true) => RIGHT_CONTROL,
        (0x12, false) => LEFT_ALT,
        (0x12, true) => RIGHT_ALT,
        // Insert, End, Down, Page Down, Left, Clear, Right, Home, Up, Page Up and Delete are 0 to 9 and the point.
        (0x2d, false) => 0x60,
        (0x23, false) => 0x61,
        (0x28, false) => 0x62,
        (0x22, false) => 0x63,
        (0x25, false) => 0x64,
        (0x0c, false) => 0x65,
        (0x27, false) => 0x66,
        (0x24, false) => 0x67,
        (0x26, false) => 0x68,
        (0x21, false) => 0x69,
        (0x2e, false) => 0x6e,
        (key, _) => i32::from(key),
    };
    (key < KEYS as i32).then_some(Button(key))
}

#[cfg(test)]
mod tests {
    use super::{Keyboard, key_of_windows};
    use crate::input::{
        buttons::{Button, Device},
        event::{Press, Signal},
    };

    fn poll(keyboard: &mut Keyboard) -> Vec<Signal> {
        let mut signals = Vec::new();
        keyboard.poll(0.25, &mut signals);
        signals
    }

    fn key(button: i32, value: f32, held: f32) -> Signal {
        Signal::Button(Press { device: Device::Keyboard, button: Button(button), value, held })
    }

    #[test]
    fn a_key_is_held_until_it_is_let_go() {
        let mut keyboard = Keyboard::default();
        keyboard.set(Button(0x45), true);
        assert_eq!(poll(&mut keyboard), [key(0x45, 1.0, 0.0)]);
        assert_eq!(poll(&mut keyboard), [key(0x45, 1.0, 0.25)]);
        assert_eq!(poll(&mut keyboard), [key(0x45, 1.0, 0.5)]);
        keyboard.set(Button(0x45), false);
        assert_eq!(poll(&mut keyboard), [key(0x45, 0.0, 0.5)]);
        assert_eq!(poll(&mut keyboard), []);
    }

    #[test]
    fn tab_with_alt_is_ignored() {
        let mut keyboard = Keyboard::default();
        keyboard.set(Button(0xa4), true);
        keyboard.set(Button(0x09), true);
        assert_eq!(poll(&mut keyboard), [key(0xa4, 1.0, 0.0)]);
    }

    #[test]
    fn text_comes_before_keys() {
        let mut keyboard = Keyboard::default();
        keyboard.set(Button(0x41), true);
        keyboard.type_character('ä');
        assert_eq!(poll(&mut keyboard), [Signal::Typed('ä'), key(0x41, 1.0, 0.0)]);
    }

    #[test]
    fn impossible_keys_do_nothing() {
        let mut keyboard = Keyboard::default();
        keyboard.set(Button(-1), true);
        keyboard.set(Button(256), true);
        assert_eq!(poll(&mut keyboard), []);
    }

    #[test]
    fn keys_that_come_twice_are_told_apart() {
        assert_eq!(key_of_windows(0x10, 0x36, false), Some(Button(0xa1)));
        assert_eq!(key_of_windows(0x25, 0x4b, false), Some(Button(0x64)), "4 on the keypad");
        assert_eq!(key_of_windows(0x25, 0x4b, true), Some(Button(0x25)), "the arrow to the left");
        assert_eq!(key_of_windows(0xff, 0, false), None);
    }
}
