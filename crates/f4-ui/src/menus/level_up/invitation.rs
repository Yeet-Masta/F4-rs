//! When the chart can be opened, and when the player is asked to.

use f4_world::{Message, MessageKind, Payload};

use crate::{
    menus::terminal::Word,
    names::{GameMenu, Named},
};

/// The text that asks the player to hold the key of the Pip-Boy after a new level, by its setting.
pub const PROMPT: Word = Word { setting: "sLevelUpPromptText", default: "Hold [Pipboy] to open Perks menu." };

/// What the player does now, as far as it keeps the chart from opening.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Situation {
    /// Whether a menu is open that keeps keys from others.
    pub is_asked: bool,
    /// Whether V.A.T.S. is used.
    pub uses_vats: bool,
    /// Whether the player builds.
    pub builds: bool,
}

/// Opens the chart, with music if there is a new level since the last time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Invitation {
    has_new_level: bool,
}

impl Invitation {
    /// The music for a new level.
    pub const MUSIC: &'static str = "MUSSpecialSuccess";

    /// Learns that the player has reached a level.
    pub fn level_reached(&mut self) {
        self.has_new_level = true;
    }

    /// What opens the chart, and whether [`MUSIC`](Self::MUSIC) is heard. Gives nothing if it cannot open now.
    ///
    /// From then on, nobody reminds the player of points that are left.
    pub fn accept(&mut self, is_from_pipboy: bool, situation: Situation) -> Option<([Message; 2], bool)> {
        let Situation { is_asked, uses_vats, builds } = situation;
        if !is_from_pipboy && (is_asked || uses_vats || builds) {
            return None;
        }
        let show = |menu: GameMenu, payload| Message { menu: menu.name(), kind: MessageKind::Show, payload };
        let messages =
            [show(GameMenu::Vignette, Payload::None), show(GameMenu::LevelUp, Payload::Bool(is_from_pipboy))];
        Some((messages, std::mem::take(&mut self.has_new_level)))
    }
}

/// Whether the player is [asked](PROMPT) to open the chart when a new level is announced.
///
/// `is_asked` is as in [`Situation`]. The key of the Pip-Boy is for the question, so the player has to be allowed to use it.
pub fn is_prompted(is_asked: bool, can_open_pipboy: bool, is_open: impl Fn(GameMenu) -> bool) -> bool {
    const BUSY: [GameMenu; 4] = [GameMenu::Workshop, GameMenu::Examine, GameMenu::Dialogue, GameMenu::PowerArmorMod];

    !is_asked && can_open_pipboy && !BUSY.into_iter().any(is_open)
}

/// Says to the chart that the player has other perks now.
pub fn perks_changed() -> Message {
    let payload = Payload::Text(crate::names::Word::RefreshMenu.text().into());
    Message { menu: GameMenu::LevelUp.name(), kind: MessageKind::Update, payload }
}
