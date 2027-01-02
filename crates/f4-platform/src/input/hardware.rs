//! Real devices: what happens in a window of `winit`, and gamepads.
//!
//! The window tells of each change when it happens, and the game asks once in a frame. So [`Devices`] keeps the changes
//! until then.

pub mod gamepads;
pub mod keys;

use std::mem;

use winit::{
    event::{DeviceEvent, ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent},
    keyboard::{Key, KeyCode, PhysicalKey},
    platform::modifier_supplement::KeyEventExtModifierSupplement as _,
};

use self::{
    gamepads::{Gamepads, Unavailable},
    keys::key_of,
};
use super::{
    Hardware,
    buttons::{Button, Device},
    gamepad,
    keyboard::Keyboard,
    mouse::Mouse,
    rumble::Strength,
};

/// A key or a button of the mouse that went down or up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Change {
    device: Device,
    button: Button,
    is_down: bool,
}

impl Change {
    fn is_of_same_button(&self, other: &Self) -> bool {
        (self.device, self.button) == (other.device, other.button)
    }
}

/// The keyboard and the mouse of a window, and the gamepad.
///
/// As long as the window is not in front, nothing is pressed, and the gamepad does not shake.
#[derive(Debug)]
pub struct Devices {
    /// Changes that the game does not know yet, in their order.
    changes: Vec<Change>,
    /// Which keys are down, and what they stood for when they went down. That can be something else when they go up, as
    /// players can change the layout of their keyboard at any time.
    held: Vec<(KeyCode, Button)>,
    typed: Vec<char>,
    /// How far the mouse was moved. Some systems give parts of a step, of which the rest stays here.
    moved: [f64; 2],
    wheel: i16,
    cursor: Option<[i32; 2]>,
    is_in_front: bool,
    /// Whether the window went to the back, and the game still has to hear that nothing is pressed any more.
    lets_go: bool,
    gamepads: Option<Gamepads>,
}

impl Default for Devices {
    /// Without gamepads.
    fn default() -> Self {
        Self {
            changes: Vec::new(),
            held: Vec::new(),
            typed: Vec::new(),
            moved: [0.0; 2],
            wheel: 0,
            cursor: None,
            is_in_front: true,
            lets_go: false,
            gamepads: None,
        }
    }
}

impl Devices {
    /// Looks for gamepads too. If the system does not let programs use any, this also says why.
    pub fn with_gamepads() -> (Self, Option<Unavailable>) {
        let (gamepads, problem) = match Gamepads::open() {
            Ok(gamepads) => (Some(gamepads), None),
            Err(problem) => (None, Some(problem)),
        };
        (Self { gamepads, ..Self::default() }, problem)
    }

    /// Takes in what happened to the window.
    pub fn window_event(&mut self, event: &WindowEvent) {
        match event {
            &WindowEvent::Focused(is_in_front) => self.bring_to_front(is_in_front),
            WindowEvent::KeyboardInput { event, is_synthetic, .. } => self.key_event(event, *is_synthetic),
            &WindowEvent::MouseInput { state, button, .. } => self.click(button, state == ElementState::Pressed),
            &WindowEvent::MouseWheel { delta, .. } => self.turn_wheel(delta),
            WindowEvent::CursorMoved { position, .. } => self.cursor = Some([position.x as i32, position.y as i32]),
            _ => {}
        }
    }

    /// Takes in what happened to a device itself, which is how far the mouse was moved. Leave it out while the mouse
    /// moves a pointer and not the view.
    pub fn device_event(&mut self, event: &DeviceEvent) {
        if let &DeviceEvent::MouseMotion { delta: (right, down) } = event {
            self.moved = [self.moved[0] + right, self.moved[1] + down];
        }
    }

    /// A window that goes to the back does not hear when keys go up, so it forgets everything. It does so again when it
    /// comes to the front: what happened in the meantime was not meant for it.
    fn bring_to_front(&mut self, is_in_front: bool) {
        let lets_go = self.lets_go || !is_in_front;
        *self = Self { is_in_front, lets_go, gamepads: self.gamepads.take(), ..Self::default() };
    }

    fn key_event(&mut self, event: &KeyEvent, is_synthetic: bool) {
        let is_down = event.state == ElementState::Pressed;
        // The window makes up presses for keys that are down when it comes to the front. But whoever gets there with
        // Alt and Tab does not want to open the Pip-Boy.
        if is_synthetic && is_down {
            return;
        }
        if is_down {
            self.typed.extend(event.text.iter().flat_map(|text| text.chars()));
        }
        if let (PhysicalKey::Code(position), false) = (event.physical_key, event.repeat) {
            self.key(position, character(event), is_down);
        }
    }

    fn key(&mut self, position: KeyCode, character: Option<char>, is_down: bool) {
        let place = self.held.iter().position(|&(held, _)| held == position);
        let is_held = |held: &[(KeyCode, Button)], button| held.iter().any(|&(_, other)| other == button);
        match (place, is_down) {
            (None, true) => {
                let Some(button) = key_of(position, character) else { return };
                // Two keys can mean the same, such as both for Enter.
                let was_held = is_held(&self.held, button);
                self.held.push((position, button));
                if !was_held {
                    self.change(Device::Keyboard, button, true);
                }
            }
            (Some(place), false) => {
                let (_, button) = self.held.swap_remove(place);
                if !is_held(&self.held, button) {
                    self.change(Device::Keyboard, button, false);
                }
            }
            // It is known already, or went down when the window was not in front.
            (Some(_), true) | (None, false) => {}
        }
    }

    fn click(&mut self, button: MouseButton, is_down: bool) {
        let number = match button {
            MouseButton::Left => 0,
            MouseButton::Right => 1,
            MouseButton::Middle => 2,
            MouseButton::Back => 3,
            MouseButton::Forward => 4,
            // The game knows five.
            MouseButton::Other(_) => return,
        };
        self.change(Device::Mouse, Button(number), is_down);
    }

    fn change(&mut self, device: Device, button: Button, is_down: bool) {
        let change = Change { device, button, is_down };
        // Whoever presses a key faster than there are frames would otherwise fill the list. Going up and down again
        // cancel each other out if the game still has to hear about what was before.
        let mut waiting = self.changes.iter().enumerate().rev().filter(|(_, other)| other.is_of_same_button(&change));
        if let (Some((last, _)), Some(_)) = (waiting.next(), waiting.next()) {
            self.changes.remove(last);
        } else {
            self.changes.push(change);
        }
    }

    fn turn_wheel(&mut self, delta: MouseScrollDelta) {
        /// What Windows has for one step of a wheel.
        const STEP: f64 = 120.0;
        /// How far a page moves for one step, about. Only touchpads give a distance.
        const PIXELS: f64 = 40.0;
        let steps = match delta {
            MouseScrollDelta::LineDelta(_, up) => f64::from(up),
            MouseScrollDelta::PixelDelta(distance) => distance.y / PIXELS,
        };
        self.wheel = self.wheel.saturating_add((steps * STEP) as i16);
    }

    /// Tells the game of the changes. Of each button it hears only the first one, and of the others in the next frames:
    /// it asks for the state of a button, and would never know of one that goes down and up again between two frames.
    fn tell_changes(&mut self, keyboard: &mut Keyboard, mouse: &mut Mouse) {
        let mut told: Vec<Change> = Vec::new();
        self.changes.retain(|change| {
            let has_to_wait = told.iter().any(|other| other.is_of_same_button(change));
            if !has_to_wait {
                told.push(*change);
                match change.device {
                    Device::Mouse => mouse.set(change.button, change.is_down),
                    Device::Keyboard | Device::Gamepad => keyboard.set(change.button, change.is_down),
                }
            }
            has_to_wait
        });
    }
}

impl Hardware for Devices {
    fn read(&mut self, keyboard: &mut Keyboard, mouse: &mut Mouse) -> Option<gamepad::State> {
        let gamepad = self.gamepads.as_mut().and_then(Gamepads::read);
        if mem::take(&mut self.lets_go) {
            keyboard.clear();
            mouse.clear();
        }
        if !self.is_in_front {
            return gamepad.map(|_| gamepad::State::default());
        }
        self.tell_changes(keyboard, mouse);
        self.typed.drain(..).for_each(|character| keyboard.type_character(character));
        let whole = self.moved.map(f64::trunc);
        self.moved = [self.moved[0] - whole[0], self.moved[1] - whole[1]];
        mouse.move_by(whole.map(|steps| steps as i32));
        match mem::take(&mut self.wheel) {
            0 => {}
            turned => mouse.turn_wheel(turned),
        }
        if let Some(place) = self.cursor.take() {
            mouse.point_at(place);
        }
        gamepad
    }

    fn shake(&mut self, strength: Strength) {
        if let Some(gamepads) = &mut self.gamepads {
            gamepads.shake(if self.is_in_front { strength } else { Strength::default() });
        }
    }

    /// Does nothing: `gilrs` cannot change the light of a gamepad.
    fn shine(&mut self, _: Option<[u32; 3]>) {}
}

/// What a key writes without Shift and the like, also if it is an accent that waits for a letter.
fn character(event: &KeyEvent) -> Option<char> {
    let accent = |key: &Key| if let Key::Dead(accent) = key { *accent } else { None };
    let character = match event.key_without_modifiers() {
        Key::Character(text) => text.chars().next(),
        other => accent(&other),
    };
    // Some systems have accents as characters that stand above the one before.
    character.or_else(|| accent(&event.logical_key)).map(|character| match character {
        '\u{300}' => '`',
        '\u{301}' => '´',
        '\u{302}' => '^',
        other => other,
    })
}

#[cfg(test)]
mod tests {
    use winit::{
        dpi::PhysicalPosition,
        event::{DeviceId, TouchPhase},
    };

    use super::*;
    use crate::input::event::{Press, Signal};

    /// The devices together with what the game knows of them.
    #[derive(Default)]
    struct Desk {
        devices: Devices,
        keyboard: Keyboard,
        mouse: Mouse,
    }

    impl Desk {
        fn frame(&mut self) -> Vec<Signal> {
            assert_eq!(self.devices.read(&mut self.keyboard, &mut self.mouse), None, "there is no gamepad");
            let mut signals = Vec::new();
            self.keyboard.poll(0.5, &mut signals);
            self.mouse.poll(0.5, &mut signals);
            signals
        }

        /// What happens to keys and buttons in a frame: their numbers, whether they are down, and for how long.
        fn buttons(&mut self) -> Vec<(i32, bool, f32)> {
            let presses = self.frame().into_iter().filter_map(|signal| match signal {
                Signal::Button(Press { button, value, held, .. }) => Some((button.0, value != 0.0, held)),
                _ => None,
            });
            presses.collect()
        }

        fn key(&mut self, position: KeyCode, is_down: bool) {
            self.devices.key(position, None, is_down);
        }

        fn click(&mut self, button: MouseButton, state: ElementState) {
            let device_id = DeviceId::dummy();
            self.devices.window_event(&WindowEvent::MouseInput { device_id, state, button });
        }
    }

    const W: i32 = 0x57;
    const ENTER: i32 = 0x0d;

    #[test]
    fn keys_go_down_and_up() {
        let mut desk = Desk::default();
        desk.key(KeyCode::KeyW, true);
        assert_eq!(desk.buttons(), [(W, true, 0.0)]);
        assert_eq!(desk.buttons(), [(W, true, 0.5)]);
        desk.key(KeyCode::KeyW, false);
        assert_eq!(desk.buttons(), [(W, false, 0.5)]);
        assert_eq!(desk.buttons(), []);
    }

    #[test]
    fn a_tap_between_two_frames_is_not_lost() {
        let mut desk = Desk::default();
        desk.key(KeyCode::KeyW, true);
        desk.key(KeyCode::KeyW, false);
        desk.click(MouseButton::Right, ElementState::Pressed);
        desk.click(MouseButton::Right, ElementState::Released);
        assert_eq!(desk.buttons(), [(W, true, 0.0), (1, true, 0.0)]);
        assert_eq!(desk.buttons(), [(W, false, 0.0), (1, false, 0.0)]);
        assert_eq!(desk.buttons(), []);
    }

    #[test]
    fn letting_go_and_pressing_again_between_two_frames_is_a_new_press() {
        let mut desk = Desk::default();
        desk.key(KeyCode::KeyW, true);
        desk.buttons();
        desk.key(KeyCode::KeyW, false);
        desk.key(KeyCode::KeyW, true);
        assert_eq!(desk.buttons(), [(W, false, 0.0)]);
        assert_eq!(desk.buttons(), [(W, true, 0.0)]);
    }

    #[test]
    fn presses_that_are_faster_than_the_game_do_not_pile_up() {
        let mut desk = Desk::default();
        for is_down in [true, false].into_iter().cycle().take(101) {
            desk.key(KeyCode::KeyW, is_down);
        }
        assert_eq!(desk.buttons(), [(W, true, 0.0)]);
        assert_eq!(desk.buttons(), [(W, true, 0.5)], "the last one went down");
    }

    #[test]
    fn a_window_in_the_back_lets_go_of_everything() {
        let mut desk = Desk::default();
        desk.key(KeyCode::KeyW, true);
        desk.click(MouseButton::Left, ElementState::Pressed);
        desk.buttons();
        // Nobody hears that they go up, but one of them waits.
        desk.key(KeyCode::KeyA, true);
        desk.devices.window_event(&WindowEvent::Focused(false));
        assert_eq!(desk.frame(), []);
        desk.devices.device_event(&DeviceEvent::MouseMotion { delta: (5.0, 5.0) });
        desk.key(KeyCode::KeyS, true);
        assert_eq!(desk.frame(), []);

        desk.devices.window_event(&WindowEvent::Focused(true));
        desk.key(KeyCode::KeyW, false);
        desk.key(KeyCode::KeyA, false);
        assert_eq!(desk.frame(), []);
        desk.key(KeyCode::KeyA, true);
        assert!(desk.buttons().iter().any(|&(key, is_down, _)| key == 0x41 && is_down));
    }

    #[test]
    fn going_to_the_back_and_to_the_front_between_two_frames_lets_go_too() {
        let mut desk = Desk::default();
        desk.key(KeyCode::KeyW, true);
        desk.buttons();
        desk.devices.window_event(&WindowEvent::Focused(false));
        desk.devices.window_event(&WindowEvent::Focused(true));
        assert_eq!(desk.buttons(), []);
    }

    #[test]
    fn a_key_goes_up_although_the_layout_has_changed() {
        let mut desk = Desk::default();
        desk.devices.key(KeyCode::KeyW, Some('z'), true);
        assert_eq!(desk.buttons(), [(0x5a, true, 0.0)]);
        desk.devices.key(KeyCode::KeyW, Some('w'), false);
        assert_eq!(desk.buttons(), [(0x5a, false, 0.0)]);
        assert_eq!(desk.buttons(), []);
    }

    #[test]
    fn two_keys_can_mean_the_same() {
        let mut desk = Desk::default();
        desk.key(KeyCode::Enter, true);
        desk.key(KeyCode::NumpadEnter, true);
        assert_eq!(desk.buttons(), [(ENTER, true, 0.0)]);
        desk.key(KeyCode::Enter, false);
        assert_eq!(desk.buttons(), [(ENTER, true, 0.5)]);
        desk.key(KeyCode::NumpadEnter, false);
        assert_eq!(desk.buttons(), [(ENTER, false, 0.5)]);

        for is_down in [true, false] {
            desk.key(KeyCode::Enter, is_down);
            desk.key(KeyCode::NumpadEnter, is_down);
        }
        assert_eq!(desk.buttons(), [(ENTER, true, 0.0)]);
        assert_eq!(desk.buttons(), [(ENTER, false, 0.0)]);
    }

    #[test]
    fn the_mouse_moves_in_whole_steps_and_keeps_the_rest() {
        let mut desk = Desk::default();
        let mut moved = |right, down| {
            desk.devices.device_event(&DeviceEvent::MouseMotion { delta: (right, down) });
            desk.frame()
        };
        assert_eq!(moved(1.75, -0.5), [Signal::MouseMove([1, 0])]);
        assert_eq!(moved(0.25, -0.5), [Signal::MouseMove([1, -1])]);
        assert_eq!(moved(0.0, 0.0), []);
    }

    #[test]
    fn the_wheel_and_the_pointer_reach_the_game() {
        let mut desk = Desk::default();
        let device_id = DeviceId::dummy();
        for delta in [MouseScrollDelta::LineDelta(0.0, 1.0), MouseScrollDelta::PixelDelta((0.0, 20.0).into())] {
            desk.devices.window_event(&WindowEvent::MouseWheel { device_id, delta, phase: TouchPhase::Moved });
        }
        let position = PhysicalPosition::new(7.9, 8.0);
        desk.devices.window_event(&WindowEvent::CursorMoved { device_id, position });
        let wheel = |value| {
            let button = Button::WHEEL_UP;
            Signal::Button(Press { device: Device::Mouse, button, value, held: 0.0 })
        };
        assert_eq!(desk.frame(), [wheel(180.0), wheel(0.0), Signal::Cursor([7, 8])]);
        assert_eq!(desk.frame(), []);
    }

    #[test]
    fn buttons_of_the_mouse_have_the_numbers_of_windows() {
        let all = [MouseButton::Left, MouseButton::Right, MouseButton::Middle, MouseButton::Back, MouseButton::Forward];
        let mut desk = Desk::default();
        all.into_iter().for_each(|button| desk.click(button, ElementState::Pressed));
        desk.click(MouseButton::Other(9), ElementState::Pressed);
        assert_eq!(desk.buttons(), [0, 1, 2, 3, 4].map(|number| (number, true, 0.0)));
    }
}
