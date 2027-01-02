//! Keys and buttons: their numbers, and what they are called.

use std::collections::HashMap;

use f4_formats::{Error, Result};

use super::tables::{fields, hexadecimal, is_blank};

/// What a player can press or move with their hands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Device {
    /// The keyboard.
    Keyboard,
    /// The mouse with its buttons and its wheel.
    Mouse,
    /// A gamepad.
    Gamepad,
}

impl Device {
    /// All of them, in the order of columns in the control map and of parts in the player's own controls.
    pub const ALL: [Self; 3] = [Self::Keyboard, Self::Mouse, Self::Gamepad];
}

/// The number of a key or button of one [`Device`].
///
/// Keys have the numbers that Windows gives them, and buttons of a gamepad have a bit each, as in an Xbox controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Button(pub i32);

impl Button {
    /// Stands in the control map where an action has no button.
    pub const NONE: Self = Self(0xff);

    /// A gamepad's left trigger.
    pub const LEFT_TRIGGER: Self = Self(0x9);
    /// A gamepad's right trigger.
    pub const RIGHT_TRIGGER: Self = Self(0xa);
    /// Moving a gamepad's left stick.
    pub const LEFT_STICK: Self = Self(0xb);
    /// Moving a gamepad's right stick.
    pub const RIGHT_STICK: Self = Self(0xc);

    /// Turning the mouse's wheel away from oneself.
    pub const WHEEL_UP: Self = Self(0x800);
    /// Turning the mouse's wheel towards oneself.
    pub const WHEEL_DOWN: Self = Self(0x900);
    /// Moving the mouse.
    pub const MOUSE_MOVE: Self = Self(0xa00);
}

/// What the buttons of one device are called.
#[derive(Clone, Debug, Default)]
pub struct Names {
    buttons: HashMap<Button, Named>,
    /// The English names, also if `buttons` has those of another keyboard.
    by_name: HashMap<Box<str>, Button>,
}

#[derive(Clone, Debug)]
struct Named {
    name: Box<str>,
    menu_key: u32,
}

impl Names {
    /// Reads a table with a line for each button: its name, its number, and the number that Flash has for the key.
    ///
    /// # Errors
    ///
    /// If a line has no number.
    pub fn parse(table: &str) -> Result<Self> {
        let mut names = Self::default();
        for line in table.lines().filter(|line| !is_blank(line)) {
            let (name, button, mut rest) = named_button(line)?;
            let menu_key = rest.next().and_then(|number| number.trim().parse().ok()).unwrap_or(0);
            names.buttons.insert(button, Named { name: name.into(), menu_key });
            names.by_name.insert(name.into(), button);
        }
        Ok(names)
    }

    /// Gives keys the names that they have on the keyboard of another country. `table` has a name and a number in each
    /// line. Keys without a name so far do not get one.
    ///
    /// # Errors
    ///
    /// If a line has no number.
    pub fn rename(&mut self, table: &str) -> Result<()> {
        for line in table.lines().filter(|line| !is_blank(line)) {
            let (name, button, _) = named_button(line)?;
            if let Some(named) = self.buttons.get_mut(&button) {
                named.name = name.into();
            }
        }
        Ok(())
    }

    /// What `button` is called, such as `L Shift` or `Xenon_A`.
    pub fn name(&self, button: Button) -> Option<&str> {
        self.buttons.get(&button).map(|named| &*named.name)
    }

    /// The button with this English name. Upper and lower case are not the same.
    pub fn button(&self, name: &str) -> Option<Button> {
        self.by_name.get(name).copied()
    }

    /// The number that Flash, and so the menus, have for `button`. It is 0 for a button that Flash does not know.
    pub fn menu_key(&self, button: Button) -> Option<u32> {
        self.buttons.get(&button).map(|named| named.menu_key)
    }
}

fn named_button(line: &str) -> Result<(&str, Button, impl Iterator<Item = &str>)> {
    let mut fields = fields(line);
    let (Some(name), Some(number)) = (fields.next(), fields.next().and_then(hexadecimal)) else {
        return Err(Error::Invalid { position: 0, problem: format!("a button without a name or number: {line:?}") });
    };
    Ok((name, Button(number), fields))
}

#[cfg(test)]
mod tests {
    use super::{Button, Names};

    const TABLE: &str = "// keys\nEsc\t0x1B\t27\n;\t0xBA\t186\n\nF13\t0x7C\n";

    #[test]
    fn a_table_names_buttons() {
        let names = Names::parse(TABLE).unwrap();
        assert_eq!(names.name(Button(0x1b)), Some("Esc"));
        assert_eq!(names.button("Esc"), Some(Button(0x1b)));
        assert_eq!(names.button("esc"), None);
        assert_eq!(names.menu_key(Button(0xba)), Some(186));
        assert_eq!(names.menu_key(Button(0x7c)), Some(0));
        assert_eq!(names.menu_key(Button(0x7d)), None);
    }

    #[test]
    fn another_keyboard_changes_what_is_shown() {
        let mut names = Names::parse(TABLE).unwrap();
        names.rename("ü\t0xBA\nö\t0xC0\n").unwrap();
        assert_eq!(names.name(Button(0xba)), Some("ü"));
        assert_eq!(names.button(";"), Some(Button(0xba)));
        assert_eq!(names.name(Button(0xc0)), None, "it had no name before");
    }

    #[test]
    fn a_button_without_a_number_is_an_error() {
        assert!(Names::parse("Esc\n").is_err());
        assert!(Names::parse("Esc\tnone\n").is_err());
    }
}
