//! Which picture of a button a text in a menu shows.

/// What stands for an action in a text, such as in "Press [E] to open".
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Label {
    /// A letter of the font `$Controller_Buttons_Inverted`, which has pictures of a gamepad's buttons.
    Picture(char),
    /// The name of a key.
    Key(String),
    /// The name of the action, as it has no button.
    Unbound(String),
}

impl Label {
    /// As the menus want it: HTML for a picture, or a name in brackets. `size` is that of the font.
    pub fn html(&self, size: Option<u32>) -> String {
        const USUAL_SIZE: u32 = 26;

        match self {
            Self::Picture(letter) => {
                let size = size.unwrap_or(USUAL_SIZE);
                format!("<font face='$Controller_Buttons_Inverted' size='{size}'>{letter}</font>")
            }
            Self::Key(name) | Self::Unbound(name) => format!("[{name}]"),
        }
    }
}

/// The letter of the font with buttons that shows the button called `name`.
///
/// The arrows on the keyboard have the same names as four actions of menus. With a gamepad these are on its cross.
pub fn picture(name: &str, uses_gamepad: bool) -> Option<char> {
    Some(match name {
        "Xenon_A" => 'A',
        "Xenon_B" => 'B',
        "Xenon_X" => 'C',
        "Xenon_Y" => 'D',
        "Xenon_Select" => 'E',
        "Xenon_LS" => 'F',
        "Xenon_L1" => 'G',
        "Xenon_L3" => 'H',
        "Xenon_L2" => 'I',
        "Xenon_RS" => 'K',
        "Xenon_R1" => 'L',
        "Xenon_R3" => 'M',
        "Xenon_R2" => 'N',
        "Xenon_Start" => 'O',
        "PSN_A" => 'a',
        "PSN_Y" => 'b',
        "PSN_X" => 'c',
        "PSN_B" => 'd',
        "PSN_L3" => 'f',
        "PSN_L1" => 'g',
        "PSN_LS" => 'i',
        "PSN_L2" => 'j',
        "PSN_R3" => 'l',
        "PSN_R1" => 'm',
        "PSN_RS" => 'n',
        "PSN_R2" => 'o',
        "PSN_Start" => 'p',
        "PSN_Select" => 'z',
        "_Dpad_None" => 's',
        "DPad_Left" => 't',
        "DPad_Right" => 'u',
        "DPad_Down" => 'v',
        "DPad_Up" => 'w',
        "Left" if uses_gamepad => 't',
        "Right" if uses_gamepad => 'u',
        "Down" if uses_gamepad => 'v',
        "Up" if uses_gamepad => 'w',
        "Left" => 'T',
        "Right" => 'U',
        "Down" => 'V',
        "Up" => 'W',
        _ => return None,
    })
}
