//! What the player is asked around building: before a thing goes, and whether they want to come back.

use std::sync::Arc;

use f4_core::name::Name;
use f4_platform::input::layers::{Actions, Layers};

use super::host::WorkshopSettings;

/// The place of a name in the texts.
const NAME: &str = "%s";

/// The questions before something is scrapped or stored, from settings.
///
/// The first one is for [`Deed::AskToScrap`](super::Deed::AskToScrap). It is shown in `ExamineConfirmMenu`, with what the
/// player gets and the button [`SCRAP`](Self::SCRAP). The other one is for
/// [`Deed::AskToStore`](super::Deed::AskToStore), and in `MessageBoxMenu`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Questions {
    /// `sWorkshopScrapItemPrompt`
    pub scrap_this: Arc<str>,
    /// `sWorkshopScrapPrompt`, for what has no name.
    pub scrap: Arc<str>,
    /// `sWorkshopStoreItemPrompt`
    pub store_this: Arc<str>,
    /// `sWorkshopWire`
    pub wire: Arc<str>,
}

impl Default for Questions {
    fn default() -> Self {
        Self {
            scrap_this: "Scrap %s?".into(),
            scrap: "Scrap?".into(),
            store_this: "Store %s in the Workshop?".into(),
            wire: "Wire".into(),
        }
    }
}

impl Questions {
    /// What the button says that scraps a thing. The movie translates it.
    pub const SCRAP: &'static str = "$SCRAP";

    /// Asks whether a thing is to be scrapped. `name` is its own, and `built` that of what its recipe makes, which
    /// counts if its base was only made in this game, as that has no name then.
    pub fn scrap(&self, name: &str, built: Option<&str>) -> String {
        match built {
            _ if !name.is_empty() => self.scrap_this.replacen(NAME, name, 1),
            Some(built) => self.scrap_this.replacen(NAME, built, 1),
            None => self.scrap.to_string(),
        }
    }

    /// Asks whether a thing is to be stored. Wires have no name.
    pub fn store(&self, name: &str, is_wire: bool) -> String {
        self.store_this.replacen(NAME, if is_wire { &self.wire } else { name }, 1)
    }
}

/// What `PromptMenu` offers after the menu was closed: to hold a key to build again.
#[derive(Clone, Debug, PartialEq)]
pub struct ReturnOffer {
    /// What the player has to do.
    pub action: Name,
    /// What they see, which is `sWorkshopMenuPromptText`.
    pub text: Arc<str>,
    /// For how many seconds they see it.
    pub seconds: f32,
}

impl ReturnOffer {
    /// The offer with this text.
    pub fn new(text: Arc<str>, settings: &WorkshopSettings) -> Self {
        Self { action: Name::new("TogglePOV"), text, seconds: settings.reenter_time }
    }

    /// Whether it stays: as long as the player is in the area of a settlement, and neither sits nor sleeps.
    pub fn stays(is_inside: bool, is_standing: bool) -> bool {
        is_inside && is_standing
    }

    /// Whether building begins again now that the player has held the key. That is so if they may walk. Then the key no
    /// longer changes the view, and who they talk to does not have the camera any more.
    pub fn is_taken(layers: &Layers) -> bool {
        layers.allow_actions(Actions::MOVEMENT)
    }
}

#[cfg(test)]
mod tests {
    use super::Questions;

    #[test]
    fn things_are_called_by_their_names() {
        let questions = Questions::default();
        assert_eq!(questions.scrap("Old %s", Some("Chair")), "Scrap Old %s?");
        assert_eq!(questions.scrap("", Some("Chair")), "Scrap Chair?");
        assert_eq!(questions.scrap("", None), "Scrap?");
        assert_eq!(questions.store("", true), "Store Wire in the Workshop?");
    }
}
