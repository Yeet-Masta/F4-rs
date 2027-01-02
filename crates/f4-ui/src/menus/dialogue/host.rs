//! What the menu for talking needs from the rest of the game.

use std::sync::Arc;

use f4_core::{formulas::persuasion::Challenge, settings::settings};
use f4_platform::input::controls::Context;

use super::Choice;
use crate::objects::color::{Color, GameColors, from_bytes};

/// What the player can say in one of the directions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    /// What the player reads.
    pub text: Arc<str>,
    /// How hard it is to persuade somebody with it, if it is meant for that.
    pub challenge: Option<Challenge>,
    /// Whether the player has said it before.
    pub is_said: bool,
}

settings! {
    /// The colors of answers that can persuade somebody: red, green and blue, from 0 to 255.
    pub struct ChallengeTints {
        /// Red, if it is easy.
        easy_red: i32 = Ini("iDialogueSC_Easy_TintR:Interface", 240),
        /// Green, if it is easy.
        easy_green: i32 = Ini("iDialogueSC_Easy_TintG:Interface", 255),
        /// Blue, if it is easy.
        easy_blue: i32 = Ini("iDialogueSC_Easy_TintB:Interface", 57),
        /// Red, if it is neither easy nor hard.
        medium_red: i32 = Ini("iDialogueSC_Med_TintR:Interface", 240),
        /// Green, if it is neither easy nor hard.
        medium_green: i32 = Ini("iDialogueSC_Med_TintG:Interface", 164),
        /// Blue, if it is neither easy nor hard.
        medium_blue: i32 = Ini("iDialogueSC_Med_TintB:Interface", 22),
        /// Red, if it is hard.
        hard_red: i32 = Ini("iDialogueSC_Hard_TintR:Interface", 238),
        /// Green, if it is hard.
        hard_green: i32 = Ini("iDialogueSC_Hard_TintG:Interface", 86),
        /// Blue, if it is hard.
        hard_blue: i32 = Ini("iDialogueSC_Hard_TintB:Interface", 55),
    }

    /// How the mouse turns the camera while the player can choose.
    pub struct Looking {
        /// How wide the edges are at the left, the right and the top, as a share of the screen.
        edge: f32 = Ini("fDialogueScreenDivider:Dialogue", 0.2),
        /// How high the edge at the bottom is, as a share of the screen.
        bottom_edge: f32 = Ini("fDialogueScreenBottomDivider:Dialogue", 0.1),
        /// How fast the camera turns if the mouse is at the very end of an edge.
        most_speed: f32 = Ini("fDialogueMaxCursorLookSpeed:Dialogue", 10.0),
        /// Whether the player chooses with the mouse.
        uses_cursor: bool = Ini("bUseDialogueCursor:Dialogue", true),
    }
}

impl ChallengeTints {
    /// The color for a challenge.
    pub fn color(&self, challenge: Challenge) -> Color {
        let parts = match challenge {
            Challenge::Easy => [self.easy_red, self.easy_green, self.easy_blue],
            Challenge::Medium => [self.medium_red, self.medium_green, self.medium_blue],
            Challenge::Hard => [self.hard_red, self.hard_green, self.hard_blue],
        };
        // As in the original, only the lowest byte counts.
        from_bytes(parts.map(|part| part as u8))
    }
}

impl Looking {
    /// How fast the camera turns to the right and up if the mouse is at `place` on a screen of `size`, in pixels.
    pub fn speed(&self, place: [f32; 2], size: [u32; 2]) -> [f32; 2] {
        let [x, y] = place.map(|part| part as i32);
        let [width, height] = size.map(u32::cast_signed);
        let part = |size: u32, share: f32| (size as f32 * share) as i32;
        let [side, top] = size.map(|size| part(size, self.edge));
        let bottom = part(size[1], self.bottom_edge);
        let share = |inside: i32, edge: i32| inside as f32 / edge as f32;
        let right = if x <= side {
            -share(side - x, side)
        } else if x >= width - side {
            share(x - width + side, side)
        } else {
            0.0
        };
        let up = if y <= top {
            share(top - y, top)
        } else if y >= height - bottom {
            -share(y - height + bottom, bottom)
        } else {
            0.0
        };
        [right, up].map(|share| self.most_speed * share)
    }
}

/// What the menu needs from the rest of the game.
pub trait Host {
    /// What the player can say in a direction.
    fn answer(&self, choice: Choice) -> Answer;

    /// The colors of answers that can persuade somebody.
    fn tints(&self) -> ChallengeTints;

    /// The colors of the game.
    fn colors(&self) -> GameColors;

    /// How the mouse turns the camera.
    fn looking(&self) -> Looking;

    /// Width and height of the screen in pixels.
    fn screen(&self) -> [u32; 2];

    /// Whether the camera for talking shows those who talk.
    fn is_in_camera(&self) -> bool;

    /// Whether the player uses a gamepad.
    fn uses_gamepad(&self) -> bool;

    /// Changes what keys mean as long as the menu is open. Nothing stands for what they mean without it.
    ///
    /// The layer of the menu forbids actions while there are keys: the events with the bits `0x940`. Keys that are down
    /// count as let go then.
    fn set_keys(&mut self, old: Option<Context>, new: Option<Context>);

    /// Switches the HUD to its mode `DialogueMode`, or back.
    fn set_shown(&mut self, is_shown: bool);

    /// Makes all sounds but voices quieter, or as loud as before.
    fn soften_sounds(&mut self, softens: bool);

    /// Plays a sound of menus.
    fn play(&mut self, sound: &str);

    /// Turns the camera so fast to the right and up, until this is called again.
    fn turn_camera(&mut self, speed: [f32; 2]);

    /// Whether the player has persuaded somebody since this was last asked.
    fn take_success(&mut self) -> bool;

    /// Says whether the movie shows that the player has persuaded somebody. Other news wait for that.
    fn set_celebrating(&mut self, is_celebrating: bool);

    /// The player chooses an answer: [`Conversation::choose`](super::Conversation::choose).
    fn choose(&mut self, choice: Choice);

    /// The player interrupts somebody: [`Conversation::interrupt`](super::Conversation::interrupt).
    fn interrupt(&mut self, choice: Choice);

    /// Whether the player can choose now: [`Conversation::can_choose`](super::Conversation::can_choose).
    fn can_choose(&self) -> bool;
}
