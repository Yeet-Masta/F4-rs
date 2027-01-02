//! Keys and the mouse, as Ruffle wants to hear of them.

use f4_ui::movie::Input;
use ruffle_core::{
    PlayerEvent,
    events::{
        KeyDescriptor, KeyLocation, LogicalKey, MouseButton, MouseWheelDelta, NamedKey, PhysicalKey, TextControlCode,
    },
};

/// What Ruffle has to be told of each thing at the mouse and the keyboard.
#[derive(Debug, Default)]
pub struct Hands {
    /// Where the mouse is, in pixels of the movie's view.
    mouse: [f64; 2],
}

impl Hands {
    /// What happens, one after the other. `top` is how far below the upper edge of the screen the movie begins.
    pub fn events(&mut self, input: Input, top: u32) -> impl Iterator<Item = PlayerEvent> + use<> {
        let (first, second) = match input {
            Input::MouseMoved([x, y]) => {
                self.mouse = [x.into(), f64::from(y) - f64::from(top)];
                let [x, y] = self.mouse;
                (PlayerEvent::MouseMove { x, y }, None)
            }
            Input::MouseButton { button, is_down } => {
                let [x, y] = self.mouse;
                let button = match button {
                    0 => MouseButton::Left,
                    1 => MouseButton::Right,
                    2 => MouseButton::Middle,
                    _ => MouseButton::Unknown,
                };
                let event = if is_down {
                    PlayerEvent::MouseDown { x, y, button, index: None }
                } else {
                    PlayerEvent::MouseUp { x, y, button }
                };
                (event, None)
            }
            Input::Wheel(notches) => (PlayerEvent::MouseWheel { delta: MouseWheelDelta::Lines(notches.into()) }, None),
            Input::Key { code, is_down: true } => {
                let text = editing(code).map(|code| PlayerEvent::TextControl { code });
                (PlayerEvent::KeyDown { key: key(code) }, text)
            }
            Input::Key { code, is_down: false } => (PlayerEvent::KeyUp { key: key(code) }, None),
            Input::Letter(codepoint) => (PlayerEvent::TextInput { codepoint }, None),
        };
        [Some(first), second].into_iter().flatten()
    }
}

/// What a key does in a text field that somebody writes in. Scaleform knows this from the key, and Ruffle wants to be
/// told.
fn editing(code: u32) -> Option<TextControlCode> {
    Some(match code {
        8 => TextControlCode::Backspace,
        13 => TextControlCode::Enter,
        35 => TextControlCode::MoveRightLine,
        36 => TextControlCode::MoveLeftLine,
        37 => TextControlCode::MoveLeft,
        39 => TextControlCode::MoveRight,
        46 => TextControlCode::Delete,
        _ => return None,
    })
}

/// The key with a number of Flash, which is that of Windows.
fn key(code: u32) -> KeyDescriptor {
    use NamedKey::*;

    /// From F1 on.
    const FUNCTIONS: [NamedKey; 24] =
        [F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12, F13, F14, F15, F16, F17, F18, F19, F20, F21, F22, F23, F24];
    let letter = |code: u32| {
        char::from_u32(code).map_or(LogicalKey::Unknown, |letter| LogicalKey::Character(letter.to_ascii_lowercase()))
    };
    let (logical_key, key_location) = match code {
        // The digits beside the keyboard, and what is around them.
        96..=105 => (letter(code - 96 + u32::from(b'0')), KeyLocation::Numpad),
        // Movies see the other Enter here, as in Windows.
        108 => (LogicalKey::Named(Enter), KeyLocation::Numpad),
        106 | 107 | 109..=111 => (letter(code - 106 + u32::from(b'*')), KeyLocation::Numpad),
        _ => {
            let key = match code {
                8 => LogicalKey::Named(Backspace),
                9 => LogicalKey::Named(Tab),
                13 => LogicalKey::Named(Enter),
                16 => LogicalKey::Named(Shift),
                17 => LogicalKey::Named(Control),
                18 => LogicalKey::Named(Alt),
                19 => LogicalKey::Named(Pause),
                20 => LogicalKey::Named(CapsLock),
                27 => LogicalKey::Named(Escape),
                33 => LogicalKey::Named(PageUp),
                34 => LogicalKey::Named(PageDown),
                35 => LogicalKey::Named(End),
                36 => LogicalKey::Named(Home),
                37 => LogicalKey::Named(ArrowLeft),
                38 => LogicalKey::Named(ArrowUp),
                39 => LogicalKey::Named(ArrowRight),
                40 => LogicalKey::Named(ArrowDown),
                45 => LogicalKey::Named(Insert),
                46 => LogicalKey::Named(Delete),
                32 | 48..=57 | 65..=90 => letter(code),
                112..=135 => LogicalKey::Named(FUNCTIONS[(code - 112) as usize]),
                144 => LogicalKey::Named(NumLock),
                145 => LogicalKey::Named(ScrollLock),
                186 => LogicalKey::Character(';'),
                187 => LogicalKey::Character('='),
                // The comma, minus, the full stop and the slash are in the order of their letters.
                188..=191 => letter(code - 188 + u32::from(b',')),
                192 => LogicalKey::Character('`'),
                219..=221 => letter(code - 219 + u32::from(b'[')),
                222 => LogicalKey::Character('\''),
                _ => LogicalKey::Unknown,
            };
            (key, KeyLocation::Standard)
        }
    };
    KeyDescriptor { physical_key: PhysicalKey::Unknown, logical_key, key_location }
}
