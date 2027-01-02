//! The mouse: how it moves, its buttons and its wheel.

use std::mem;

use super::{
    buttons::{Button, Device},
    event::{Press, Signal},
    keyboard::hold,
};

const BUTTONS: usize = 5;

/// The state of the mouse.
#[derive(Clone, Debug, Default)]
pub struct Mouse {
    down: [bool; BUTTONS],
    before: [bool; BUTTONS],
    /// For how long each button is down, in seconds.
    held: [f32; BUTTONS],
    wheel: i16,
    moved: [i32; 2],
    cursor: Option<[i32; 2]>,
}

impl Mouse {
    /// Says that a button is down or up. The left one is 0, the right one 1, and the middle one 2. The game knows five.
    pub fn set(&mut self, button: Button, is_down: bool) {
        if let Some(state) = usize::try_from(button.0).ok().and_then(|button| self.down.get_mut(button)) {
            *state = is_down;
        }
    }

    /// Says that the mouse was moved by this much to the right and down. Several moves add up.
    pub fn move_by(&mut self, [right, down]: [i32; 2]) {
        self.moved = [self.moved[0].wrapping_add(right), self.moved[1].wrapping_add(down)];
    }

    /// Says how far the wheel was turned away from the player. Windows has 120 for each step. Only the last turn before
    /// a frame counts.
    pub fn turn_wheel(&mut self, distance: i16) {
        self.wheel = distance;
    }

    /// Says where the pointer is in the window.
    pub fn point_at(&mut self, place: [i32; 2]) {
        self.cursor = Some(place);
    }

    /// Forgets which buttons are down, and everything else since the last frame, but not for how long buttons were held,
    /// as for [keys](super::keyboard::Keyboard::clear).
    pub fn clear(&mut self) {
        *self = Self { held: self.held, ..Self::default() };
    }

    /// What happened since the last call, which was `seconds` ago.
    pub(super) fn poll(&mut self, seconds: f32, signals: &mut Vec<Signal>) {
        let press = |button, value, held| Signal::Button(Press { device: Device::Mouse, button, value, held });

        let moved = mem::take(&mut self.moved);
        if moved != [0, 0] {
            signals.push(Signal::MouseMove(moved));
        }
        for button in 0..BUTTONS {
            let value = |is_down| if is_down { 1.0 } else { 0.0 };
            let (before, now) = (value(self.before[button]), value(self.down[button]));
            if let Some(held) = hold(&mut self.held[button], before, now, seconds) {
                signals.push(press(Button(button as i32), now, held));
            }
        }
        self.before = self.down;
        // A turn of the wheel is a button that goes down and up again at once.
        let wheel = mem::take(&mut self.wheel);
        if wheel != 0 {
            let button = if wheel > 0 { Button::WHEEL_UP } else { Button::WHEEL_DOWN };
            signals.extend([press(button, f32::from(wheel), 0.0), press(button, 0.0, 0.0)]);
        }
        signals.extend(self.cursor.take().map(Signal::Cursor));
    }
}

#[cfg(test)]
mod tests {
    use super::Mouse;
    use crate::input::{
        buttons::{Button, Device},
        event::{Press, Signal},
    };

    #[test]
    fn a_frame_has_moves_then_buttons_then_the_wheel() {
        let press = |button, value| Signal::Button(Press { device: Device::Mouse, button, value, held: 0.0 });
        let mut mouse = Mouse::default();
        mouse.point_at([7, 8]);
        mouse.turn_wheel(-120);
        mouse.set(Button(4), true);
        mouse.move_by([3, -1]);
        mouse.move_by([2, 0]);
        let mut signals = Vec::new();
        mouse.poll(0.1, &mut signals);
        let expected = [
            Signal::MouseMove([5, -1]),
            press(Button(4), 1.0),
            press(Button::WHEEL_DOWN, -120.0),
            press(Button::WHEEL_DOWN, 0.0),
            Signal::Cursor([7, 8]),
        ];
        assert_eq!(signals, expected);

        mouse.clear();
        signals.clear();
        mouse.poll(0.1, &mut signals);
        assert_eq!(signals, []);
    }
}
