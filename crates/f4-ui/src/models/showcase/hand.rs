//! How the hands of the player turn what is shown.

use glam::Vec2;

use super::{MouseSettings, Showcase};

/// What the player does to a thing in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hand {
    /// How far the mouse was moved to the right and down, in pixels.
    Mouse([i32; 2]),
    /// How far the right stick is to the right and up, from -1 to 1.
    Stick(Vec2),
    /// The button of the mouse that holds the thing, `Click`, was pressed or let go.
    Hold(bool),
}

/// Where something comes from that the player does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// The right stick.
    RightStick,
    /// A button, a key, or a movement of the mouse.
    ButtonOrMouse,
    /// Anything else.
    Other,
}

impl<Id: Clone + PartialEq> Showcase<Id> {
    /// Whether the player can touch the thing with this. With a gamepad, only its stick does.
    pub fn listens_to(&self, control: Control, has_gamepad: bool) -> bool {
        !self.ignores_hands
            && match control {
                Control::RightStick => true,
                Control::ButtonOrMouse => !has_gamepad,
                Control::Other => false,
            }
    }

    /// Turns the thing as the player wants it in a frame of so many seconds, which only matter for the stick. Says
    /// whether nobody else should get it.
    pub fn feel(&mut self, hand: Hand, seconds: f32) -> bool {
        match hand {
            Hand::Mouse([right, down]) => {
                if self.is_held {
                    let MouseSettings { speed, sideways, upwards } = self.mouse;
                    let moved = Vec2::new(-(right as f32), down as f32) * Vec2::new(sideways, upwards);
                    self.turn(moved * (speed * self.settings.mouse_speed));
                }
                self.is_held
            }
            Hand::Stick(stick) => {
                let by = -stick * (self.settings.stick_speed * seconds);
                // It turns around one axis at a time.
                let is_sideways = stick.x.abs() > stick.y.abs();
                self.turn(if is_sideways { Vec2::new(by.x, 0.0) } else { Vec2::new(0.0, by.y) });
                true
            }
            Hand::Hold(is_held) => {
                self.is_held = is_held;
                true
            }
        }
    }
}
