//! A gamepad: buttons, triggers and sticks.

use std::mem;

use bitflags::bitflags;
use f4_core::settings::settings;

use super::{
    buttons::{Button, Device},
    event::{Press, Signal},
    keyboard::hold,
};

settings! {
    /// How a gamepad is read.
    pub struct Settings {
        /// Whether a gamepad is used at all. As long as one is, the keyboard and the mouse do nothing.
        is_on: bool = Preferences("bGamepadEnable:General", true),
        /// How far a trigger has to be pressed before it counts, between 0 and 1.
        trigger_deadzone: f32 = Ini("fTriggerDeadzone:Controls", 0.05),
        /// How far the left stick has to be moved before it counts, between 0 and 1.
        left_deadzone: f32 = Ini("fLThumbDeadzone:Controls", 0.25),
        /// From where on the left stick counts as moved all the way.
        left_full: f32 = Ini("fLThumbDeadzoneMax:Controls", 0.94),
        /// How far the right stick has to be moved before it counts, between 0 and 1.
        right_deadzone: f32 = Ini("fRThumbDeadzone:Controls", 0.25),
        /// From where on the right stick counts as moved all the way.
        right_full: f32 = Ini("fRThumbDeadzoneMax:Controls", 0.94),
        /// How far a stick has to be moved along an axis to point there, after the dead zone is taken off.
        direction_deadzone: f32 = Ini("fDirectionalDeadzone:Controls", 0.5),
        /// How long a stick has to point somewhere before that repeats, in seconds.
        first_repeat: f32 = Ini("fThumbstickRepeatLong:Controls", 0.5),
        /// The time between repeats later on, in seconds.
        later_repeat: f32 = Ini("fThumbstickRepeatShort:Controls", 0.1),
        /// After how many repeats they come as fast as they can.
        repeats_until_fast: u32 = Ini("uRepeatsUntilShort:Controls", 1),
    }
}

bitflags! {
    /// The buttons of a gamepad that are down. They are named as on an Xbox controller, and mean the place where they
    /// are: `A` is the lowest of its group on every make.
    ///
    /// The value of each is the [`Button`] that it is in the control map.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Buttons: u16 {
        /// The upper one of the cross.
        const UP = 0x1;
        /// The lower one of the cross.
        const DOWN = 0x2;
        /// The left one of the cross.
        const LEFT = 0x4;
        /// The right one of the cross.
        const RIGHT = 0x8;
        /// The right one of the two in the middle.
        const START = 0x10;
        /// The left one of the two in the middle.
        const BACK = 0x20;
        /// Pressing the left stick.
        const LEFT_STICK = 0x40;
        /// Pressing the right stick.
        const RIGHT_STICK = 0x80;
        /// The left one above the trigger.
        const LEFT_SHOULDER = 0x100;
        /// The right one above the trigger.
        const RIGHT_SHOULDER = 0x200;
        /// The lowest one.
        const A = 0x1000;
        /// The rightmost one.
        const B = 0x2000;
        /// The leftmost one.
        const X = 0x4000;
        /// The uppermost one.
        const Y = 0x8000;
    }
}

/// What a gamepad reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// The buttons that are down.
    pub buttons: Buttons,
    /// How far the left and the right trigger are pressed.
    pub triggers: [u8; 2],
    /// How far the left stick is to the right and up.
    pub left: [i16; 2],
    /// How far the right stick is to the right and up.
    pub right: [i16; 2],
}

/// One of the two sticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    /// The left one, which moves the player.
    Left,
    /// The right one, which turns the camera.
    Right,
}

impl Side {
    /// The button that stands for moving it in the control map.
    pub fn button(self) -> Button {
        match self {
            Self::Left => Button::LEFT_STICK,
            Self::Right => Button::RIGHT_STICK,
        }
    }
}

/// Where a stick points, as far as menus care.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Away from the player.
    Up,
    /// To the right.
    Right,
    /// Towards the player.
    Down,
    /// To the left.
    Left,
}

/// How often a stick that points somewhere repeats that, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Repeat {
    /// How long the first repeat takes.
    pub first: f32,
    /// How long those after [`Settings::repeats_until_fast`] take.
    pub later: f32,
}

impl From<&Settings> for Repeat {
    fn from(settings: &Settings) -> Self {
        Self { first: settings.first_repeat, later: settings.later_repeat }
    }
}

/// Makes directions out of the positions of a stick.
#[derive(Clone, Debug)]
pub struct Pointing {
    /// How often it repeats. A menu can change that.
    pub repeat: Repeat,
    direction: Option<Direction>,
    /// For how long the stick is not in the middle, in seconds.
    held: f32,
    /// At which time of `held` it repeats next.
    next_repeat: f32,
    repeats: u32,
}

impl Pointing {
    /// A stick in the middle.
    pub fn new(repeat: Repeat) -> Self {
        Self { repeat, direction: None, held: 0.0, next_repeat: repeat.first, repeats: 0 }
    }

    /// Takes the position that the stick has now, `seconds` after the last one. Gives the direction before and now.
    /// A repeat looks as if the stick had pointed nowhere before.
    pub fn follow(
        &mut self,
        position: [f32; 2],
        seconds: f32,
        settings: &Settings,
    ) -> (Option<Direction>, Option<Direction>) {
        let before = self.direction;
        self.direction = direction(position, settings.direction_deadzone);
        if self.direction.is_none() {
            *self = Self::new(self.repeat);
            return (before, None);
        }
        self.held += seconds;
        if self.held <= self.next_repeat {
            return (before, self.direction);
        }
        self.repeats = self.repeats.saturating_add(1);
        let haste = (self.repeats as f32 / settings.repeats_until_fast as f32).min(1.0);
        self.next_repeat += (self.repeat.later - self.repeat.first) * haste + self.repeat.first;
        (None, self.direction)
    }
}

fn direction(position: [f32; 2], deadzone: f32) -> Option<Direction> {
    /// The sine of 45 degrees, where up and down end and the sides begin.
    const DIAGONAL: f32 = std::f32::consts::FRAC_1_SQRT_2;

    let [x, y] = position.map(|axis| if axis.abs() < deadzone { 0.0 } else { axis });
    if x == 0.0 && y == 0.0 {
        return None;
    }
    let scale = 1.0 / (y * y + x * x).sqrt();
    let (x, y) = (x * scale, y * scale);
    let is_upright = x.abs() < DIAGONAL;
    Some(match (is_upright, if is_upright { y < 0.0 } else { x < 0.0 }) {
        (true, true) => Direction::Down,
        (true, false) => Direction::Up,
        (false, true) => Direction::Left,
        (false, false) => Direction::Right,
    })
}

/// How far a trigger counts as pressed, between 0 and 1. `deadzone` is the part of its way that does not count.
pub fn trigger(value: u8, deadzone: f32) -> f32 {
    const MOST: f32 = 255.0;

    let value = f32::from(value);
    let start = deadzone * MOST;
    if value >= start && start != MOST { (value - start) / (MOST - start) } else { 0.0 }
}

/// Where a stick counts as being: in the middle within `deadzone`, and all the way out beyond `full`.
pub fn stick(position: [i16; 2], deadzone: f32, full: f32) -> [f32; 2] {
    const PART_OF_THE_WAY: f32 = 1.0 / 32767.0;

    let [x, y] = position.map(|axis| (f32::from(axis) * PART_OF_THE_WAY).clamp(-1.0, 1.0));
    let distance = (y * y + x * x).sqrt();
    if distance == 0.0 {
        return [0.0, 0.0];
    }
    let counted = (distance - deadzone) / (full - deadzone);
    // Written out, as settings can be so that this is not a number.
    let counted = if counted > 0.0 { if counted < 1.0 { counted } else { 1.0 } } else { 0.0 };
    let scale = counted / distance;
    [scale * x, scale * y]
}

/// What was read from a gamepad, with the dead zones taken off.
#[derive(Clone, Copy, Debug, Default)]
struct Reading {
    buttons: Buttons,
    triggers: [f32; 2],
    left: [f32; 2],
    right: [f32; 2],
}

impl Reading {
    fn new(state: &State, settings: &Settings) -> Self {
        Self {
            buttons: state.buttons,
            triggers: state.triggers.map(|value| trigger(value, settings.trigger_deadzone)),
            left: stick(state.left, settings.left_deadzone, settings.left_full),
            right: stick(state.right, settings.right_deadzone, settings.right_full),
        }
    }
}

/// How many bits [`Buttons`] has.
const BITS: usize = u16::BITS as usize;

/// The gamepad that is used.
#[derive(Clone, Debug)]
pub struct Gamepad {
    is_connected: bool,
    before: Reading,
    /// For how long each button is down, in seconds, by its bit.
    held: [f32; BITS],
    held_triggers: [f32; 2],
    /// Where the left stick points.
    pub left: Pointing,
    /// Where the right stick points.
    pub right: Pointing,
}

impl Gamepad {
    /// No gamepad so far.
    pub fn new(settings: &Settings) -> Self {
        let pointing = Pointing::new(Repeat::from(settings));
        Self {
            is_connected: false,
            before: Reading::default(),
            held: [0.0; BITS],
            held_triggers: [0.0; 2],
            left: pointing.clone(),
            right: pointing,
        }
    }

    /// Whether there is one that is turned on. The player then uses it instead of the keyboard and the mouse.
    pub fn is_connected(&self) -> bool {
        self.is_connected
    }

    /// Forgets what was pressed, but not for how long, as for [keys](super::keyboard::Keyboard::clear).
    pub fn clear(&mut self) {
        self.before = Reading::default();
    }

    /// What happened since the last call, which was `seconds` ago. `state` is `None` if there is no gamepad.
    pub(super) fn poll(&mut self, state: Option<State>, seconds: f32, settings: &Settings, signals: &mut Vec<Signal>) {
        let state = state.filter(|_| settings.is_on);
        if self.is_connected != state.is_some() {
            *self = Self { is_connected: state.is_some(), ..Self::new(settings) };
            signals.push(Signal::Connection(self.is_connected));
            // What it reports counts from the next frame on.
            return;
        }
        let Some(state) = state else { return };

        let now = Reading::new(&state, settings);
        let before = mem::replace(&mut self.before, now);
        let mut press = |button, held: &mut f32, before, value| {
            if let Some(held) = hold(held, before, value, seconds) {
                signals.push(Signal::Button(Press { device: Device::Gamepad, button, value, held }));
            }
        };
        for button in Buttons::all().iter() {
            let value = |reading: &Reading| if reading.buttons.contains(button) { 1.0 } else { 0.0 };
            let held = &mut self.held[button.bits().trailing_zeros() as usize];
            press(Button(i32::from(button.bits())), held, value(&before), value(&now));
        }
        for (index, button) in [Button::LEFT_TRIGGER, Button::RIGHT_TRIGGER].into_iter().enumerate() {
            press(button, &mut self.held_triggers[index], before.triggers[index], now.triggers[index]);
        }
        let sticks = [
            (Side::Left, &mut self.left, before.left, now.left),
            (Side::Right, &mut self.right, before.right, now.right),
        ];
        for (side, pointing, before, position) in sticks {
            if before != [0.0, 0.0] || position != [0.0, 0.0] {
                let (before, now) = pointing.follow(position, seconds, settings);
                signals.push(Signal::Stick { side, position, before, now });
            }
        }
    }
}

settings! {
    /// The colors that the light of a gamepad has, each as parts of red, green and blue up to 255.
    pub struct LightColors {
        /// Red while the lamp of the power armor is on.
        armor_lamp_red: u32 = Ini("uiPowerArmorLightR:GamepadLight", 255),
        /// Green while the lamp of the power armor is on.
        armor_lamp_green: u32 = Ini("uiPowerArmorLightG:GamepadLight", 255),
        /// Blue while the lamp of the power armor is on.
        armor_lamp_blue: u32 = Ini("uiPowerArmorLightB:GamepadLight", 255),
        /// Red while the player wears power armor.
        armor_red: u32 = Ini("uiPowerArmorR:GamepadLight", 255),
        /// Green while the player wears power armor.
        armor_green: u32 = Ini("uiPowerArmorG:GamepadLight", 173),
        /// Blue while the player wears power armor.
        armor_blue: u32 = Ini("uiPowerArmorB:GamepadLight", 0),
        /// Red while the light of the Pip-Boy is on.
        pipboy_red: u32 = Ini("uiPipboyLightR:GamepadLight", 0),
        /// Green while the light of the Pip-Boy is on.
        pipboy_green: u32 = Ini("uiPipboyLightG:GamepadLight", 255),
        /// Blue while the light of the Pip-Boy is on.
        pipboy_blue: u32 = Ini("uiPipboyLightB:GamepadLight", 0),
    }
}

/// What the light of a gamepad can show. If there are several, the first one counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Light {
    /// The lamp of the power armor is on.
    pub armor_lamp: bool,
    /// The player wears power armor.
    pub armor: bool,
    /// The light of the Pip-Boy is on.
    pub pipboy: bool,
}

impl Light {
    /// The color that it has, or `None` for the one that the gamepad has by itself.
    pub fn color(&self, colors: &LightColors) -> Option<[u32; 3]> {
        if self.armor_lamp {
            Some([colors.armor_lamp_red, colors.armor_lamp_green, colors.armor_lamp_blue])
        } else if self.armor {
            Some([colors.armor_red, colors.armor_green, colors.armor_blue])
        } else if self.pipboy {
            Some([colors.pipboy_red, colors.pipboy_green, colors.pipboy_blue])
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Buttons, Direction, Gamepad, Pointing, Repeat, Settings, Side, State, stick, trigger};
    use crate::input::{
        buttons::{Button, Device},
        event::{Press, Signal},
    };

    #[test]
    fn dead_zones_are_taken_off() {
        assert_eq!(trigger(0, 0.2), 0.0);
        assert_eq!(trigger(51, 0.2), 0.0);
        assert_eq!(trigger(153, 0.2), 0.5);
        assert_eq!(trigger(255, 0.2), 1.0);
        assert_eq!(trigger(255, 1.0), 0.0);
        assert_eq!(stick([8000, 0], 0.25, 0.94), [0.0, 0.0]);
        assert_eq!(stick([0, i16::MIN], 0.25, 0.94), [0.0, -1.0]);
        assert_eq!(stick([32767, 0], 0.5, 1.5), [0.5, 0.0]);
    }

    #[test]
    fn a_held_stick_repeats_faster_and_faster() {
        let settings = Settings { repeats_until_fast: 2, ..Settings::default() };
        let mut pointing = Pointing::new(Repeat { first: 1.0, later: 0.5 });
        let up = Some(Direction::Up);
        // It repeats after 1 second, then 0.75 later, then every 0.5.
        let expected = [(None, up), (up, up), (None, up), (up, up), (None, up), (None, up)];
        for (seconds, expected) in [0.5, 0.5, 0.25, 0.25, 0.5, 0.5].into_iter().zip(expected) {
            assert_eq!(pointing.follow([0.1, 0.9], seconds, &settings), expected);
        }
        assert_eq!(pointing.follow([0.0, 0.0], 0.5, &settings), (up, None));
    }

    #[test]
    fn a_gamepad_comes_and_goes() {
        let settings = Settings::default();
        let mut gamepad = Gamepad::new(&settings);
        let mut poll = |state, settings: &Settings| {
            let mut signals = Vec::new();
            gamepad.poll(state, 0.25, settings, &mut signals);
            signals
        };
        let state = State { buttons: Buttons::Y, left: [-32767, 0], ..State::default() };
        let y = |held| Signal::Button(Press { device: Device::Gamepad, button: Button(0x8000), value: 1.0, held });
        let left =
            |before| Signal::Stick { side: Side::Left, position: [-1.0, 0.0], before, now: Some(Direction::Left) };
        assert_eq!(poll(None, &settings), []);
        assert_eq!(poll(Some(state), &settings), [Signal::Connection(true)]);
        assert_eq!(poll(Some(state), &settings), [y(0.0), left(None)]);
        assert_eq!(poll(Some(state), &settings), [y(0.25), left(Some(Direction::Left))]);
        assert_eq!(poll(Some(state), &Settings { is_on: false, ..settings }), [Signal::Connection(false)]);
        assert_eq!(poll(None, &settings), []);
    }
}
