//! What a key is called, and which action it stands for in a menu.
//!
//! Texts with an action in them use [`Input::label`]. The bar with what the buttons do wants the names of two buttons at
//! once, and shows the one for the device that the player uses.

use f4_core::name::Name;
use f4_platform::input::{Input, buttons::Device};

/// The names of the buttons for an action. One is empty if there is no such button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ButtonNames<'a> {
    /// The key, or the button of the mouse if the action has no key.
    pub computer: &'a str,
    /// The button of a gamepad, such as `Xenon_A`.
    pub gamepad: &'a str,
}

impl<'a> ButtonNames<'a> {
    /// Looks for the buttons of an action.
    pub fn of(input: &'a Input, action: Name) -> Self {
        let name = |device| {
            let button = input.controls.button(action, device, None)?;
            Some(input.names(device).name(button).unwrap_or_default())
        };
        Self {
            computer: name(Device::Keyboard).or_else(|| name(Device::Mouse)).unwrap_or_default(),
            gamepad: name(Device::Gamepad).unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;

    use super::ButtonNames;
    use crate::controls::tests::input;

    #[test]
    fn the_mouse_is_named_if_there_is_no_key() {
        let input = input();
        let names = |action| {
            let ButtonNames { computer, gamepad } = ButtonNames::of(&input, Name::new(action));
            (computer, gamepad)
        };
        assert_eq!(names("Activate"), ("E", "Xenon_A"));
        assert_eq!(names("Attack"), ("Mouse1", ""));
        assert_eq!(names("Nothing"), ("", ""));
    }
}
