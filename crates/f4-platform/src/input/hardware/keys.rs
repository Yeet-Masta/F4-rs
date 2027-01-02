//! Which number Windows has for a key, also on other systems and on keyboards of other countries.

use winit::keyboard::KeyCode;

use crate::input::buttons::Button;

/// The key that Windows means with this one, or `None` if the game could not know it.
///
/// `position` says where the key is, by what an American keyboard has there. `character` is what the player's keyboard
/// writes with it, without Shift and the like. Windows counts letters by what they write, so that `W` is where the
/// player reads it. It counts digits by their place, also if a French keyboard writes `é` there.
pub fn key_of(position: KeyCode, character: Option<char>) -> Option<Button> {
    let by_character = || character.and_then(|character| of_country(position, character).or_else(|| of(character)));
    fixed(position).or_else(by_character).or_else(|| american(position)).map(Button)
}

/// Keys that have the same number on all keyboards.
fn fixed(position: KeyCode) -> Option<i32> {
    use KeyCode::*;

    Some(match position {
        Backspace => 0x08,
        Tab => 0x09,
        Enter | NumpadEnter => 0x0d,
        Pause => 0x13,
        CapsLock => 0x14,
        Escape => 0x1b,
        Space => 0x20,
        PageUp => 0x21,
        PageDown => 0x22,
        End => 0x23,
        Home => 0x24,
        ArrowLeft => 0x25,
        ArrowUp => 0x26,
        ArrowRight => 0x27,
        ArrowDown => 0x28,
        PrintScreen => 0x2c,
        Insert => 0x2d,
        Delete => 0x2e,
        Digit0 => 0x30,
        Digit1 => 0x31,
        Digit2 => 0x32,
        Digit3 => 0x33,
        Digit4 => 0x34,
        Digit5 => 0x35,
        Digit6 => 0x36,
        Digit7 => 0x37,
        Digit8 => 0x38,
        Digit9 => 0x39,
        SuperLeft => 0x5b,
        SuperRight => 0x5c,
        ContextMenu => 0x5d,
        // Without Num Lock as well, as `key_of_windows` explains.
        Numpad0 => 0x60,
        Numpad1 => 0x61,
        Numpad2 => 0x62,
        Numpad3 => 0x63,
        Numpad4 => 0x64,
        Numpad5 => 0x65,
        Numpad6 => 0x66,
        Numpad7 => 0x67,
        Numpad8 => 0x68,
        Numpad9 => 0x69,
        NumpadMultiply => 0x6a,
        NumpadAdd => 0x6b,
        NumpadSubtract => 0x6d,
        NumpadDecimal => 0x6e,
        NumpadDivide => 0x6f,
        F1 => 0x70,
        F2 => 0x71,
        F3 => 0x72,
        F4 => 0x73,
        F5 => 0x74,
        F6 => 0x75,
        F7 => 0x76,
        F8 => 0x77,
        F9 => 0x78,
        F10 => 0x79,
        F11 => 0x7a,
        F12 => 0x7b,
        F13 => 0x7c,
        F14 => 0x7d,
        F15 => 0x7e,
        F16 => 0x7f,
        F17 => 0x80,
        F18 => 0x81,
        F19 => 0x82,
        F20 => 0x83,
        F21 => 0x84,
        F22 => 0x85,
        F23 => 0x86,
        F24 => 0x87,
        NumLock => 0x90,
        ScrollLock => 0x91,
        ShiftLeft => 0xa0,
        ShiftRight => 0xa1,
        ControlLeft => 0xa2,
        ControlRight => 0xa3,
        AltLeft => 0xa4,
        AltRight => 0xa5,
        // The key beside the left Shift that American keyboards do not have.
        IntlBackslash => 0xe2,
        _ => return None,
    })
}

/// Keys that Windows gives another number in some countries than [`of`] would say, or that write something that
/// American keys do not.
///
/// A character alone does not decide: `^` is left of the 1 in Germany and right of the P in France, which are different
/// keys for Windows.
fn of_country(position: KeyCode, character: char) -> Option<i32> {
    use KeyCode::*;

    Some(match (position, character) {
        // German.
        (Backquote, '^') => 0xdc,
        (Minus, 'ß') => 0xdb,
        (Equal, '´') => 0xdd,
        (BracketLeft, 'ü') => 0xba,
        (Backslash, '#') => 0xbf,
        (Semicolon, 'ö') => 0xc0,
        (Quote, 'ä') => 0xde,
        // French.
        (Backquote, '²') => 0xde,
        (Minus, ')') => 0xdb,
        (BracketLeft, '^') => 0xdd,
        (BracketRight, '$') => 0xba,
        (Backslash, '*') => 0xdc,
        (Quote, 'ù') => 0xc0,
        (Comma, ';') => 0xbe,
        (Period, ':') => 0xbf,
        (Slash, '!') => 0xdf,
        // Italian.
        (Equal, 'ì') => 0xdd,
        (BracketLeft, 'è') => 0xba,
        (Backslash, 'ù') => 0xbf,
        (Semicolon, 'ò') => 0xc0,
        (Quote, 'à') => 0xde,
        // Spanish, in Spain and in America. Both and the Italian one have the apostrophe right of the 0.
        (Backquote, 'º' | '|') => 0xdc,
        (Minus, '\'') => 0xdb,
        (Equal, '¡' | '¿') => 0xdd,
        (BracketLeft, '`' | '´') => 0xba,
        (Backslash, 'ç' | '}') => 0xbf,
        (Semicolon, 'ñ') => 0xc0,
        (Quote, '´' | '{') => 0xde,
        // Turkish, which has a second I.
        (Quote, 'i') => 0xde,
        _ => return None,
    })
}

/// Keys by what they write.
fn of(character: char) -> Option<i32> {
    Some(match character.to_ascii_uppercase() {
        letter @ 'A'..='Z' => letter as i32,
        ';' => 0xba,
        '+' | '=' => 0xbb,
        ',' => 0xbc,
        '-' => 0xbd,
        '.' => 0xbe,
        '/' => 0xbf,
        '`' => 0xc0,
        '[' => 0xdb,
        '\\' => 0xdc,
        ']' => 0xdd,
        '\'' => 0xde,
        _ => return None,
    })
}

/// Keys by where they are, if what they write says nothing. So Greek and Russian keyboards work like an American one.
fn american(position: KeyCode) -> Option<i32> {
    use KeyCode::*;

    Some(match position {
        KeyA => 0x41,
        KeyB => 0x42,
        KeyC => 0x43,
        KeyD => 0x44,
        KeyE => 0x45,
        KeyF => 0x46,
        KeyG => 0x47,
        KeyH => 0x48,
        KeyI => 0x49,
        KeyJ => 0x4a,
        KeyK => 0x4b,
        KeyL => 0x4c,
        KeyM => 0x4d,
        KeyN => 0x4e,
        KeyO => 0x4f,
        KeyP => 0x50,
        KeyQ => 0x51,
        KeyR => 0x52,
        KeyS => 0x53,
        KeyT => 0x54,
        KeyU => 0x55,
        KeyV => 0x56,
        KeyW => 0x57,
        KeyX => 0x58,
        KeyY => 0x59,
        KeyZ => 0x5a,
        Semicolon => 0xba,
        Equal => 0xbb,
        Comma => 0xbc,
        Minus => 0xbd,
        Period => 0xbe,
        Slash => 0xbf,
        Backquote => 0xc0,
        BracketLeft => 0xdb,
        Backslash => 0xdc,
        BracketRight => 0xdd,
        Quote => 0xde,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use winit::keyboard::KeyCode::{self, *};

    use super::{Button, key_of};

    /// Checks a row of keys, from left to right, against what they write and their numbers.
    fn check<const COUNT: usize>(positions: [KeyCode; COUNT], written: &str, numbers: [i32; COUNT]) {
        assert_eq!(written.chars().count(), COUNT);
        for ((position, character), number) in positions.into_iter().zip(written.chars()).zip(numbers) {
            assert_eq!(key_of(position, Some(character)), Some(Button(number)), "{position:?} writes {character}");
        }
    }

    const TOP: [KeyCode; 6] = [KeyQ, KeyW, KeyE, KeyR, KeyT, KeyY];
    const SIGNS: [KeyCode; 11] =
        [Backquote, Minus, Equal, BracketLeft, BracketRight, Backslash, Semicolon, Quote, Comma, Period, Slash];

    #[test]
    fn letters_are_where_the_player_reads_them() {
        check(TOP, "qwerty", [0x51, 0x57, 0x45, 0x52, 0x54, 0x59]);
        check(TOP, "azerty", [0x41, 0x5a, 0x45, 0x52, 0x54, 0x59]);
        check(TOP, "qwertz", [0x51, 0x57, 0x45, 0x52, 0x54, 0x5a]);
        // Dvorak has signs where others have letters.
        check(TOP, "',.pyf", [0xde, 0xbc, 0xbe, 0x50, 0x59, 0x46]);
        // French keyboards have the M right of the L, and the comma in its place.
        check([Semicolon, KeyM], "m,", [0x4d, 0xbc]);
    }

    #[test]
    fn keyboards_without_latin_letters_work_like_an_american_one() {
        check(TOP, "йцукен", [0x51, 0x57, 0x45, 0x52, 0x54, 0x59]);
        assert_eq!(key_of(KeyW, None), Some(Button(0x57)));
    }

    /// As Windows' own layouts have them, which the game's tables of names confirm for what they have
    /// (`crates/f4-oracle/tests/turning.rs`).
    #[test]
    fn signs_have_the_numbers_of_their_country() {
        check(SIGNS, "`-=[]\\;',./", [0xc0, 0xbd, 0xbb, 0xdb, 0xdd, 0xdc, 0xba, 0xde, 0xbc, 0xbe, 0xbf]);
        check(SIGNS, "^ß´ü+#öä,.-", [0xdc, 0xdb, 0xdd, 0xba, 0xbb, 0xbf, 0xc0, 0xde, 0xbc, 0xbe, 0xbd]);
        check(SIGNS, "²)=^$*mù;:!", [0xde, 0xdb, 0xbb, 0xdd, 0xba, 0xdc, 0x4d, 0xc0, 0xbe, 0xbf, 0xdf]);
        check(SIGNS, "\\'ìè+ùòà,.-", [0xdc, 0xdb, 0xdd, 0xba, 0xbb, 0xbf, 0xc0, 0xde, 0xbc, 0xbe, 0xbd]);
        check(SIGNS, "º'¡`+çñ´,.-", [0xdc, 0xdb, 0xdd, 0xba, 0xbb, 0xbf, 0xc0, 0xde, 0xbc, 0xbe, 0xbd]);
        check(SIGNS, "|'¿´+}ñ{,.-", [0xdc, 0xdb, 0xdd, 0xba, 0xbb, 0xbf, 0xc0, 0xde, 0xbc, 0xbe, 0xbd]);
    }

    #[test]
    fn other_keys_do_not_depend_on_what_they_write() {
        check([Digit1, Digit2, Digit6], "&é-", [0x31, 0x32, 0x36]);
        check([Numpad8, NumpadDecimal, NumpadEnter], "8,\r", [0x68, 0x6e, 0x0d]);
        check([Tab, Space, IntlBackslash], "\t <", [0x09, 0x20, 0xe2]);
        assert_eq!(key_of(ShiftRight, None), Some(Button(0xa1)));
        assert_eq!(key_of(BrowserBack, None), None);
    }
}
