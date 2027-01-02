//! From a key to what it means in the game: devices, the control map, what is allowed, and shaking gamepads.
//!
//! [`Hardware`] stands for the devices. [`hardware::Devices`] are those of a window.

pub mod buttons;
pub mod controls;
pub mod event;
pub mod gamepad;
pub mod hardware;
pub mod keyboard;
pub mod layers;
pub mod mouse;
pub mod pictures;
pub mod rumble;
pub mod tables;

use f4_core::name::Name;
use f4_formats::Result;

use buttons::{Device, Names};
use controls::{Context, Controls};
use event::{Event, Signal};
use gamepad::{Gamepad, Light, LightColors};
use keyboard::Keyboard;
use layers::Layers;
use mouse::Mouse;
use pictures::{Label, picture};
use rumble::{Rumble, Strength};
use tables::{Layout, Tables};

/// The devices that the computer has.
pub trait Hardware {
    /// Says what happened to the keyboard and the mouse since the last call, and gives the state of the gamepad, if
    /// there is one.
    fn read(&mut self, keyboard: &mut Keyboard, mouse: &mut Mouse) -> Option<gamepad::State>;

    /// Lets the gamepad shake from now on.
    fn shake(&mut self, strength: Strength);

    /// Gives the light of the gamepad a color of red, green and blue up to 255, or its own.
    fn shine(&mut self, color: Option<[u32; 3]>);
}

/// Settings for all of it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Settings {
    /// How a gamepad is read.
    pub gamepad: gamepad::Settings,
    /// How strongly it shakes.
    pub rumble: rumble::Settings,
    /// The colors of its light.
    pub light: LightColors,
}

/// Everything that lies between the devices and the game.
#[derive(Clone, Debug)]
pub struct Input {
    /// Settings for all of it.
    pub settings: Settings,
    /// What buttons are called, by [`Device`].
    names: [Names; Device::ALL.len()],
    /// Which action a button stands for.
    pub controls: Controls,
    /// What the player may do.
    pub layers: Layers,
    /// Keys that are down.
    pub keyboard: Keyboard,
    /// The state of the mouse.
    pub mouse: Mouse,
    /// The state of the gamepad.
    pub gamepad: Gamepad,
    /// What makes the gamepad shake.
    pub rumble: Rumble,
    /// What the light of the gamepad shows.
    pub light: Light,
}

impl Input {
    /// Starts with the tables of the original. `layout` is the kind of keyboard, if it is none of the American kind.
    ///
    /// # Errors
    ///
    /// If a table is not as it should be.
    pub fn new(tables: &Tables, layout: Option<Layout>, settings: Settings) -> Result<Self> {
        let mut keyboard = Names::parse(&tables.keyboard)?;
        if let Some(layout) = layout {
            keyboard.rename(tables.other_keys(layout))?;
        }
        Ok(Self {
            settings,
            names: [keyboard, Names::parse(&tables.mouse)?, Names::parse(&tables.gamepad)?],
            controls: Controls::parse(&tables.controls)?,
            layers: Layers::default(),
            keyboard: Keyboard::default(),
            mouse: Mouse::default(),
            gamepad: Gamepad::new(&settings.gamepad),
            rumble: Rumble::default(),
            light: Light::default(),
        })
    }

    /// What the player did in this frame, which takes `seconds`. Also tells the gamepad to shake and to shine.
    pub fn poll(&mut self, hardware: &mut impl Hardware, seconds: f32) -> Vec<Event> {
        let state = hardware.read(&mut self.keyboard, &mut self.mouse);
        let mut signals = Vec::new();
        self.keyboard.poll(seconds, &mut signals);
        self.mouse.poll(seconds, &mut signals);
        self.gamepad.poll(state, seconds, &self.settings.gamepad, &mut signals);
        hardware.shake(self.rumble.update(seconds, &self.settings.rumble));
        hardware.shine(self.light.color(&self.settings.light));
        signals.into_iter().map(|signal| self.event(signal)).collect()
    }

    fn event(&mut self, signal: Signal) -> Event {
        if let Signal::Connection(is_connected) = signal {
            self.controls.uses_gamepad = is_connected;
        }
        Event { signal, meaning: self.controls.meaning(&signal, &self.layers) }
    }

    /// Forgets what is pressed, as when the window is not in front any more.
    pub fn clear(&mut self) {
        self.keyboard.clear();
        self.mouse.clear();
        self.gamepad.clear();
    }

    /// What the buttons of `device` are called.
    pub fn names(&self, device: Device) -> &Names {
        &self.names[device as usize]
    }

    /// What a text shows for `action`, which is the name of an action or of a gamepad's button.
    ///
    /// The number of a [`Context`] can follow after a colon, as in `Accept:16`. The action is looked for there first.
    pub fn label(&self, action: &str) -> Label {
        let uses_gamepad = self.gamepad.is_connected();
        let (action, context) = match action.split_once(':') {
            Some((action, number)) => (action, Context::ALL.get(leading_number(number)).copied()),
            None => (action, None),
        };
        if let Some(letter) = picture(action, uses_gamepad) {
            return Label::Picture(letter);
        }
        let devices: &[Device] = if uses_gamepad { &[Device::Gamepad] } else { &[Device::Keyboard, Device::Mouse] };
        let name = devices.iter().find_map(|&device| {
            let button = self.controls.button(Name::new(action), device, context)?;
            Some(self.names(device).name(button))
        });
        match name.flatten() {
            Some(name) => picture(name, uses_gamepad).map_or_else(|| Label::Key(name.into()), Label::Picture),
            None => Label::Unbound(action.into()),
        }
    }
}

/// The number that `text` begins with, or 0.
fn leading_number(text: &str) -> usize {
    let text = text.trim_start();
    let end = text.find(|character: char| !character.is_ascii_digit()).unwrap_or(text.len());
    text[..end].parse().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;

    use super::{
        Hardware, Input, Settings,
        buttons::Button,
        controls::Context,
        event::{Meaning, Signal},
        gamepad,
        keyboard::Keyboard,
        mouse::Mouse,
        pictures::Label,
        rumble::{Motor, Strength},
        tables::Tables,
    };

    /// Presses E each time, and remembers what it was told.
    #[derive(Default)]
    struct Made {
        gamepad: Option<gamepad::State>,
        strength: Strength,
        color: Option<[u32; 3]>,
    }

    impl Hardware for Made {
        fn read(&mut self, keyboard: &mut Keyboard, _: &mut Mouse) -> Option<gamepad::State> {
            keyboard.set(Button(0x45), true);
            self.gamepad
        }

        fn shake(&mut self, strength: Strength) {
            self.strength = strength;
        }

        fn shine(&mut self, color: Option<[u32; 3]>) {
            self.color = color;
        }
    }

    fn input() -> Input {
        let program = b"Forward\t0x57\t0xff\t0xff\t1\t1\t0\t0x1\n\
            Activate\t0x45\t0xff\t0x1000\t1\t1\t1\t0x04\n\
            Attack\t0xff\t0x0\t0x000a\t1\t1\t1\t0x40\n\n\
            Accept\t0x0d\t0xff\t0x2000\t0\t0\t0\t0x8\n\n\
            Accept\t0x45\t0xff\t0x4000\t0\t0\t0\t0x8\n\0\
            DPad_Up\t0x1\nXenon_A\t0x1000\n\0Backspace\t0x08\t8\nE\t0x45\t69\nEnter\t0x0D\t13\n\0\
            \xb4\t0xBA\0\xe8\t0xBA\0\xe0\t0x30\0\xfc\t0xBA\0Mouse1\t0x0\t0\0";
        let mut input = Input::new(&Tables::find(program).unwrap(), None, Settings::default()).unwrap();
        input.controls.push(Context::Gameplay);
        input
    }

    #[test]
    fn a_gamepad_turns_the_keyboard_off() {
        let mut input = input();
        let mut hardware = Made::default();
        let activate = Name::new("Activate");
        let meanings = |input: &mut Input, hardware: &mut Made| -> Vec<Meaning> {
            input.poll(hardware, 0.1).iter().map(|event| event.meaning).collect()
        };
        assert_eq!(meanings(&mut input, &mut hardware), [Meaning::Action(activate)]);
        hardware.gamepad = Some(gamepad::State { buttons: gamepad::Buttons::A, ..Default::default() });
        // Keys come first, so that they count once more.
        let expected = [Meaning::Action(activate), Meaning::Nothing];
        assert_eq!(meanings(&mut input, &mut hardware), expected);
        let expected = [Meaning::Forbidden(activate), Meaning::Action(activate)];
        assert_eq!(meanings(&mut input, &mut hardware), expected);
    }

    #[test]
    fn the_gamepad_shakes_and_shines() {
        let mut input = input();
        let mut hardware = Made::default();
        input.rumble.shake(Motor::Light, 1.0, 0.1);
        input.light.armor = true;
        input.light.pipboy = true;
        let events = input.poll(&mut hardware, 0.1);
        assert!(matches!(events[0].signal, Signal::Button(_)));
        assert_eq!(hardware.strength, Strength { heavy: 0, light: 65535 });
        assert_eq!(hardware.color, Some([255, 173, 0]));
    }

    #[test]
    fn labels_show_keys_or_pictures() {
        let mut input = input();
        let key = |name: &str| Label::Key(name.into());
        assert_eq!(input.label("Activate"), key("E"));
        assert_eq!(input.label("Attack"), key("Mouse1"));
        assert_eq!(input.label("Accept"), key("Enter"));
        assert_eq!(input.label("Accept:2"), key("E"));
        assert_eq!(input.label("Jump"), Label::Unbound("Jump".into()));
        assert_eq!(input.label("Forward").html(None), "[Forward]", "W has no name here");
        assert_eq!(input.label("Left"), Label::Picture('T'));
        input.poll(&mut Made { gamepad: Some(Default::default()), ..Default::default() }, 0.1);
        let html = input.label("Activate").html(Some(20));
        assert_eq!(html, "<font face='$Controller_Buttons_Inverted' size='20'>A</font>");
    }
}
