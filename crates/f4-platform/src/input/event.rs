//! What a player did, and what it means in the game.

use f4_core::name::Name;

use super::{
    buttons::{Button, Device},
    gamepad::{Direction, Side},
};

/// Something that a player did with a device.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Signal {
    /// A key or button is down, or was just let go.
    Button(Press),
    /// A stick of the gamepad is not in its middle, or has just returned to it.
    Stick {
        /// Which one.
        side: Side,
        /// How far it is to the right and up, between -1 and 1.
        position: [f32; 2],
        /// Where it pointed before. `None` also when a held stick repeats itself, as menus want it.
        before: Option<Direction>,
        /// Where it points.
        now: Option<Direction>,
    },
    /// The mouse was moved, by this much to the right and down.
    MouseMove([i32; 2]),
    /// The pointer is at this place in the window.
    Cursor([i32; 2]),
    /// The player typed a character.
    Typed(char),
    /// The gamepad was found (`true`) or has gone.
    Connection(bool),
}

/// The state of a button that is down or was just let go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Press {
    /// What it belongs to.
    pub device: Device,
    /// Which one it is.
    pub button: Button,
    /// How far it is pressed: 1 for keys and buttons, up to 1 for triggers, and how far the mouse's wheel was turned.
    /// It is 0 if the button was let go.
    pub value: f32,
    /// For how long it was held down, in seconds. It is 0 in the frame in which it goes down.
    pub held: f32,
}

impl Press {
    /// Whether the button went down in this frame.
    pub fn is_new(&self) -> bool {
        self.value != 0.0 && self.held == 0.0
    }

    /// Whether the button is down, and has been for at least this many seconds.
    pub fn is_held_for(&self, seconds: f32) -> bool {
        self.value != 0.0 && self.held >= seconds
    }

    /// Whether the button was let go in this frame.
    pub fn is_released(&self) -> bool {
        self.value == 0.0
    }
}

impl Signal {
    /// The device and button whose meaning the control map may know.
    pub fn source(&self) -> Option<(Device, Button)> {
        match self {
            Self::Button(press) => Some((press.device, press.button)),
            Self::Stick { side, .. } => Some((Device::Gamepad, side.button())),
            Self::MouseMove(_) | Self::Cursor(_) => Some((Device::Mouse, Button::MOUSE_MOVE)),
            Self::Typed(_) | Self::Connection(_) => None,
        }
    }
}

/// What a signal means in the game at the moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meaning {
    /// Nothing that the control map knows.
    Nothing,
    /// The action with this name, such as `Activate`.
    Action(Name),
    /// This action, but the player may not do it now.
    Forbidden(Name),
}

/// A signal together with its meaning.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Event {
    /// What the player did.
    pub signal: Signal,
    /// What it stands for.
    pub meaning: Meaning,
}

impl Event {
    /// The action that the player wants and may do.
    pub fn action(&self) -> Option<Name> {
        match self.meaning {
            Meaning::Action(action) => Some(action),
            Meaning::Nothing | Meaning::Forbidden(_) => None,
        }
    }
}
