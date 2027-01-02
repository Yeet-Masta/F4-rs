//! What the player is asked in the menu that stops the game and in the main menu.

use f4_core::name::Name;
use f4_world::{Message, MessageKind, Payload};

use crate::{menus::terminal::Word, names::GameMenu, names::Named};

/// A question for a message box, or something to confirm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    /// The save cannot be loaded.
    Corrupt,
    /// There is no save to go on with.
    NoSave,
    /// To the main menu, although the game cannot be saved now?
    QuitUnsaved,
    /// The same for the end of the program.
    QuitToDesktopUnsaved,
    /// Begin survival?
    EnterSurvival,
    /// Leave survival, which one cannot begin again?
    LeaveSurvival,
    /// Start again, as there are other add-ons now?
    AddOnsChanged,
}

/// The text of a question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text {
    /// The one that a game setting has.
    Setting(Word),
    /// The one that the translations have for this.
    Translated(&'static str),
}

impl Question {
    const ALL: [Self; 7] = [
        Self::Corrupt,
        Self::NoSave,
        Self::QuitUnsaved,
        Self::QuitToDesktopUnsaved,
        Self::EnterSurvival,
        Self::LeaveSurvival,
        Self::AddOnsChanged,
    ];

    /// What is asked.
    pub fn text(self) -> Text {
        match self {
            Self::Corrupt => Text::Setting(Word {
                setting: "sSaveGameCorruptMenuMessage",
                default: "The save game is corrupt and cannot be loaded.",
            }),
            Self::NoSave => Text::Setting(Word { setting: "sSaveNotAvailable", default: "No valid save game found." }),
            Self::QuitUnsaved => Text::Translated("$sNoExitSaveQuitConfirm"),
            Self::QuitToDesktopUnsaved => Text::Translated("$sNoExitSaveQuitToDesktopConfirm"),
            Self::EnterSurvival => Text::Translated("$SetToSurvivalConfirmMessage"),
            Self::LeaveSurvival => Text::Translated("$ExitSurvivalConfirmMessage"),
            Self::AddOnsChanged => Text::Translated("$ChangedDLC_ConfirmReset"),
        }
    }

    /// What the buttons say, from the first one. The translations have the texts.
    pub fn buttons(self) -> &'static [&'static str] {
        match self {
            Self::Corrupt | Self::NoSave => &["$OK"],
            Self::QuitUnsaved | Self::QuitToDesktopUnsaved | Self::AddOnsChanged => &["$Yes", "$No"],
            Self::EnterSurvival | Self::LeaveSurvival => &["$No", "$Yes"],
        }
    }

    /// Whether the player has agreed, if they chose the button with this number.
    pub(in crate::menus) fn is_agreed(self, button: u32) -> bool {
        self.buttons().get(button as usize) == Some(&"$Yes")
    }

    /// The message that brings the answer back to the menu: the number of the button that the player chose.
    pub fn answered(self, button: u32) -> Message {
        let menu = if self == Self::AddOnsChanged { GameMenu::Main } else { GameMenu::Pause };
        let payload = Payload::Named(self.name(), Box::new(Payload::Unsigned(button)));
        Message { menu: menu.name(), kind: MessageKind::Custom, payload }
    }

    /// Reads such a message.
    pub(in crate::menus) fn answer(payload: &Payload) -> Option<(Self, u32)> {
        let Payload::Named(name, button) = payload else { return None };
        let Payload::Unsigned(button) = **button else { return None };
        Some((Self::ALL.into_iter().find(|question| question.name() == *name)?, button))
    }

    fn name(self) -> Name {
        Name::new(match self {
            Self::Corrupt => "Corrupt",
            Self::NoSave => "NoSave",
            Self::QuitUnsaved => "QuitUnsaved",
            Self::QuitToDesktopUnsaved => "QuitToDesktopUnsaved",
            Self::EnterSurvival => "EnterSurvival",
            Self::LeaveSurvival => "LeaveSurvival",
            Self::AddOnsChanged => "AddOnsChanged",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Question;

    #[test]
    fn answers_come_back_to_the_question() {
        for question in Question::ALL {
            for button in 0..question.buttons().len() as u32 {
                assert_eq!(Question::answer(&question.answered(button).payload), Some((question, button)));
            }
        }
        // In survival, no is the first button.
        assert!(Question::QuitUnsaved.is_agreed(0) && !Question::QuitUnsaved.is_agreed(1));
        assert!(!Question::EnterSurvival.is_agreed(0) && Question::EnterSurvival.is_agreed(1));
    }
}
