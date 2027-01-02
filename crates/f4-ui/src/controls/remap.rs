//! Changing keys in the settings.
//!
//! The movie shows a list of [actions with their keys](Changeable). When the player chooses one, it calls the game, and
//! [`Remapping`] waits for the next key.

use f4_core::name::Name;
use f4_platform::input::{
    Input,
    buttons::{Button, Device},
    controls::{Context, Controls},
    event::{Event, Signal},
};

use crate::{
    movie::{Calls, Movie, Object, Value, decode},
    objects,
};

/// An action whose key the player can change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changeable {
    /// The name of the action, which the movie translates.
    pub action: Name,
    /// The device that it has a button on.
    pub device: Device,
    /// Its button.
    pub button: Button,
    /// The name of the button.
    pub button_name: String,
    /// Where the action is in the list: the movie sorts by this.
    pub place: u8,
}

impl Changeable {
    /// All of them, for the devices that the player uses now.
    ///
    /// An action is only there once, with its button on the mouse if it has one. Without any button, it is not there.
    pub fn all(input: &Input) -> Vec<Self> {
        let devices: &[Device] =
            if input.gamepad.is_connected() { &[Device::Gamepad] } else { &[Device::Mouse, Device::Keyboard] };
        let mut all: Vec<Self> = Vec::new();
        for &device in devices {
            for mapping in input.controls.mappings(Context::Gameplay, device).iter().filter(|it| it.is_remappable) {
                let name = input.names(device).name(mapping.button).filter(|name| !name.is_empty());
                let Some(name) = name.filter(|_| all.iter().all(|other| other.action != mapping.action)) else {
                    continue;
                };
                all.push(Self {
                    action: mapping.action,
                    device,
                    button: mapping.button,
                    button_name: name.to_owned(),
                    place: mapping.line,
                });
            }
        }
        all
    }

    /// The entry for the movie's list.
    fn to_movie(&self, movie: &mut dyn Movie) -> Value {
        let entry = movie.create_object(None);
        if let Value::Object(entry) = &entry {
            let button = if self.device == Device::Gamepad { "buttonName" } else { "PCKeyName" };
            movie.set_member(entry, "text", (&*decode(self.action.as_bytes())).into());
            movie.set_member(entry, button, (&*decode(self.button_name.as_bytes())).into());
            movie.set_member(entry, "sortIndex", u32::from(self.place).into());
            movie.set_member(entry, "buttonID", self.button.0.into());
        }
        entry
    }
}

/// Adds all actions whose key can be changed to a list of the movie.
pub fn show_all(input: &Input, movie: &mut dyn Movie, list: &Object) {
    for changeable in Changeable::all(input) {
        let entry = changeable.to_movie(movie);
        objects::push(movie, list, entry);
    }
}

/// Waits for the key that an action gets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Remapping {
    action: Option<Name>,
}

impl Remapping {
    /// Waits for a key for this action from now on.
    pub fn start(&mut self, action: Name) {
        self.action = Some(action);
    }

    /// Whether it waits. The menu cannot be closed then.
    pub fn is_waiting(&self) -> bool {
        self.action.is_some()
    }

    /// Gives the action the first key that the player lets go in this frame, and says whether that could be done.
    /// Without a key, it goes on waiting.
    ///
    /// The menu has to call [`finish`] with the answer. If it is `true`, other parts of the game have to read the names
    /// of keys again.
    pub fn follow(&mut self, events: &[Event], input: &mut Input) -> Option<bool> {
        let action = self.action?;
        let uses_gamepad = input.gamepad.is_connected();
        let press = events.iter().find_map(|event| match event.signal {
            Signal::Button(press) if press.is_released() => {
                Some(press).filter(|press| (press.device == Device::Gamepad) == uses_gamepad)
            }
            _ => None,
        })?;
        self.action = None;
        Some(input.controls.remap(action, press.device, press.button))
    }
}

/// Tells the movie how [`Remapping::follow`] ended. The list is made anew if the key was changed.
pub fn finish(
    is_changed: bool,
    input: &Input,
    movie: &mut dyn Movie,
    menu: &Object,
    list: &Object,
    game: &mut dyn Calls,
) {
    if is_changed {
        objects::clear(movie, list);
        show_all(input, movie, list);
    }
    movie.invoke(menu, "onFinishRemapMode", &[is_changed.into()], game);
}

/// Gives all actions their usual keys. `swaps_sticks` is the setting `bInvertMovementThumbstick:Controls`: the player
/// walks with the right stick.
pub fn reset(controls: &mut Controls, swaps_sticks: bool) {
    controls.reset();
    if swaps_sticks {
        controls.remap(Name::new("Move"), Device::Gamepad, Button::RIGHT_STICK);
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;
    use f4_platform::input::{
        buttons::{Button, Device},
        event::{Event, Meaning, Press, Signal},
    };

    use super::{Changeable, Remapping};
    use crate::controls::tests::input;

    fn shown(all: &[Changeable]) -> Vec<(&str, &str, u8)> {
        all.iter().map(|one| (&*one.action, &*one.button_name, one.place)).collect()
    }

    #[test]
    fn the_next_key_that_goes_up_is_the_new_one() {
        let mut input = input();
        // What cannot be changed is not there.
        let before = [("Attack", "Mouse1", 2), ("Activate", "E", 1), ("Forward", "W", 0)];
        assert_eq!(shown(&Changeable::all(&input)), before);

        let press = |device, button, value| Event {
            signal: Signal::Button(Press { device, button: Button(button), value, held: 0.1 }),
            meaning: Meaning::Nothing,
        };
        let mut remapping = Remapping::default();
        let up = press(Device::Keyboard, 0x57, 0.0);
        assert_eq!(remapping.follow(&[up], &mut input), None);
        remapping.start(Name::new("Activate"));
        let others = [press(Device::Keyboard, 0x08, 1.0), press(Device::Gamepad, 0x1000, 0.0)];
        assert_eq!(remapping.follow(&others, &mut input), None);
        assert!(remapping.is_waiting());
        assert_eq!(remapping.follow(&[up, press(Device::Keyboard, 0x08, 0.0)], &mut input), Some(true));
        assert!(!remapping.is_waiting());
        let after = [("Attack", "Mouse1", 2), ("Forward", "E", 0), ("Activate", "W", 1)];
        assert_eq!(shown(&Changeable::all(&input)), after);
    }
}
