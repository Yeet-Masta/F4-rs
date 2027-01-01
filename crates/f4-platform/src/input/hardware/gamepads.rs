//! Gamepads of all makes, read and shaken with `gilrs`.

use std::{error::Error, fmt};

use gilrs::{
    Axis, EventType, GamepadId, Gilrs, GilrsBuilder,
    ff::{BaseEffect, BaseEffectType, Effect, EffectBuilder, Repeat},
};

use crate::input::{
    gamepad::{Buttons, State},
    rumble::Strength,
};

/// The gamepads that are connected. The game has one: the first, until the player presses a button on another.
pub struct Gamepads {
    all: Gilrs,
    used: Option<GamepadId>,
    /// What shakes the one that is used, once anything has.
    motors: Option<Motors>,
}

/// Lets both motors of a gamepad run without an end, as strongly as the last call said.
struct Motors {
    heavy: Effect,
    light: Effect,
    strength: Strength,
}

/// Why no gamepad can be used.
#[derive(Debug)]
pub struct Unavailable(gilrs::Error);

impl fmt::Display for Unavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "gamepads cannot be used: {}", self.0)
    }
}

impl Error for Unavailable {}

impl fmt::Debug for Gamepads {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Gamepads").field("used", &self.used).finish_non_exhaustive()
    }
}

impl Gamepads {
    /// Looks for gamepads from now on. They can come and go later.
    ///
    /// # Errors
    ///
    /// If the system does not let programs use any.
    pub fn open() -> Result<Self, Unavailable> {
        // The game takes off dead zones itself.
        let all = GilrsBuilder::new().with_default_filters(false).build().map_err(Unavailable)?;
        Ok(Self { all, used: None, motors: None })
    }

    /// The state of the gamepad that is used, or `None` if there is none.
    pub fn read(&mut self) -> Option<State> {
        let mut used = self.used;
        while let Some(event) = self.all.next_event() {
            if matches!(event.event, EventType::ButtonPressed(..)) {
                used = Some(event.id);
            }
        }
        let used = used.filter(|&id| self.is_usable(id));
        let used = used.or_else(|| self.all.gamepads().map(|(id, _)| id).find(|&id| self.is_usable(id)));
        if used != self.used {
            self.used = used;
            self.motors = None;
        }
        let gamepad = self.all.gamepad(used?);
        let pressed = |button| gamepad.button_data(button).map_or(0.0, |data| data.value());
        Some(state(pressed, |axis| gamepad.value(axis)))
    }

    /// Whether it is there, and has what an Xbox controller has. Some mice and keyboards also say that they are
    /// joysticks, and as long as there is a gamepad, the keyboard does nothing.
    fn is_usable(&self, id: GamepadId) -> bool {
        self.all.connected_gamepad(id).is_some_and(|gamepad| {
            let axes = [Axis::LeftStickX, Axis::LeftStickY, Axis::RightStickX, Axis::RightStickY];
            gamepad.button_code(gilrs::Button::South).is_some()
                && axes.into_iter().all(|axis| gamepad.axis_code(axis).is_some())
        })
    }

    /// Lets the gamepad that is used shake from now on, if it can.
    pub fn shake(&mut self, strength: Strength) {
        if self.motors.is_none() && strength != Strength::default() {
            self.motors = self.used.and_then(|id| Motors::start(&mut self.all, id));
        }
        if let Some(motors) = &mut self.motors
            && motors.run(strength).is_err()
        {
            // What plays effects has ended. It is tried again next time.
            self.motors = None;
        }
    }
}

impl Motors {
    fn start(all: &mut Gilrs, id: GamepadId) -> Option<Self> {
        if !all.gamepad(id).is_ff_supported() {
            return None;
        }
        let mut start = |kind| {
            let effect = EffectBuilder::new()
                .add_effect(BaseEffect { kind, ..BaseEffect::default() })
                .repeat(Repeat::Infinitely)
                .gain(0.0)
                .gamepads(&[id])
                .finish(all)?;
            effect.play()?;
            Ok::<_, gilrs::ff::Error>(effect)
        };
        let heavy = start(BaseEffectType::Strong { magnitude: u16::MAX }).ok()?;
        let light = start(BaseEffectType::Weak { magnitude: u16::MAX }).ok()?;
        Some(Self { heavy, light, strength: Strength::default() })
    }

    fn run(&mut self, strength: Strength) -> Result<(), gilrs::ff::Error> {
        if strength != self.strength {
            self.heavy.set_gain(f32::from(strength.heavy) / f32::from(u16::MAX))?;
            self.light.set_gain(f32::from(strength.light) / f32::from(u16::MAX))?;
            self.strength = strength;
        }
        Ok(())
    }
}

/// The state that an Xbox controller would report. `pressed` says how far a button is pressed, from 0 to 1, and `moved`
/// how far something is moved to the right or up, from -1 to 1.
fn state(pressed: impl Fn(gilrs::Button) -> f32, moved: impl Fn(Axis) -> f32) -> State {
    use gilrs::Button;

    const BUTTONS: [(Button, Buttons); 14] = [
        (Button::DPadUp, Buttons::UP),
        (Button::DPadDown, Buttons::DOWN),
        (Button::DPadLeft, Buttons::LEFT),
        (Button::DPadRight, Buttons::RIGHT),
        (Button::Start, Buttons::START),
        (Button::Select, Buttons::BACK),
        (Button::LeftThumb, Buttons::LEFT_STICK),
        (Button::RightThumb, Buttons::RIGHT_STICK),
        (Button::LeftTrigger, Buttons::LEFT_SHOULDER),
        (Button::RightTrigger, Buttons::RIGHT_SHOULDER),
        (Button::South, Buttons::A),
        (Button::East, Buttons::B),
        (Button::West, Buttons::X),
        (Button::North, Buttons::Y),
    ];
    /// From where on a button, or a cross that reports itself as a stick, counts as pressed.
    const HALF: f32 = 0.5;

    // Many gamepads have the cross as two axes.
    let cross = [
        (moved(Axis::DPadY), Buttons::UP),
        (-moved(Axis::DPadY), Buttons::DOWN),
        (-moved(Axis::DPadX), Buttons::LEFT),
        (moved(Axis::DPadX), Buttons::RIGHT),
    ];
    let buttons = BUTTONS.map(|(button, flag)| (pressed(button), flag));
    State {
        buttons: buttons.into_iter().chain(cross).filter(|&(value, _)| value > HALF).map(|(_, flag)| flag).collect(),
        triggers: [Button::LeftTrigger2, Button::RightTrigger2].map(|button| trigger(pressed(button))),
        left: [Axis::LeftStickX, Axis::LeftStickY].map(|axis| stick(moved(axis))),
        right: [Axis::RightStickX, Axis::RightStickY].map(|axis| stick(moved(axis))),
    }
}

fn trigger(value: f32) -> u8 {
    (value * f32::from(u8::MAX)).round() as u8
}

/// Undoes what `gilrs` does with a whole number from -32,768 to 32,767: it adds 1 and divides by 32,768.
fn stick(value: f32) -> i16 {
    // The middle is 0 for gamepads whose numbers are not as fine.
    if value == 0.0 { 0 } else { (value * 32_768.0 - 1.0) as i16 }
}

#[cfg(test)]
mod tests {
    use gilrs::{Axis, Button};

    use super::{Buttons, State, state, stick};

    #[test]
    fn a_gamepad_reports_like_an_xbox_controller() {
        let pressed = |button| match button {
            Button::South | Button::RightTrigger | Button::Select => 1.0,
            Button::LeftTrigger2 => 0.2,
            Button::RightTrigger2 => 1.0,
            _ => 0.0,
        };
        let moved = |axis| match axis {
            Axis::LeftStickX => -1.0,
            Axis::LeftStickY => 0.5,
            Axis::RightStickY => 1.0,
            Axis::DPadX => -1.0,
            Axis::DPadY => 1.0,
            _ => 0.0,
        };
        let expected = State {
            buttons: Buttons::A | Buttons::RIGHT_SHOULDER | Buttons::BACK | Buttons::LEFT | Buttons::UP,
            triggers: [51, 255],
            left: [-32_768, 16_383],
            right: [0, 32_767],
        };
        assert_eq!(state(pressed, moved), expected);
    }

    #[test]
    fn a_cross_can_be_buttons() {
        let pressed = |button| if button == Button::DPadDown { 1.0 } else { 0.0 };
        assert_eq!(state(pressed, |_| 0.0), State { buttons: Buttons::DOWN, ..State::default() });
    }

    #[test]
    fn sticks_have_the_numbers_of_the_driver() {
        // As `gilrs` calculates it. Only 0 is one off, which is 0 as well here.
        for number in i16::MIN..=i16::MAX {
            let value = (((f32::from(number) + 32_768.0 + 1.0) / 65_536.0) * 2.0 - 1.0).clamp(-1.0, 1.0);
            let expected = if number == -1 { 0 } else { number };
            assert_eq!(stick(value), expected, "{value}");
        }
    }
}
