//! Sitting or lying down on furniture, and who has to get up for the player.

/// Furniture that the player wants to use, and who does already.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seat {
    /// Whether a place on it is free.
    pub has_free_place: bool,
    /// Whether others get up from it for the player: from a terminal, a workbench, and what the player asked for last.
    pub is_for_work: bool,
    /// Who is on its first place, if somebody is.
    pub user: Option<SeatUser>,
}

/// Somebody who is on furniture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeatUser {
    /// Whether they can be sent away: they have no package, or one with a certain flag. What else that says is not known.
    pub can_be_sent_away: bool,
}

/// What comes of the wish to sit down.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SitDown {
    /// The player goes there. They cannot be steered from then on, put away what they hold in both hands, and a package
    /// that the game makes brings them to the furniture.
    Goes,
    /// Somebody else is on it. The player reads `sObjectInUse`.
    InUse {
        /// Whether whoever it is gets up now and goes a little away.
        sends_away: bool,
    },
    /// Nobody can use it now. The player reads `sFailedActivation`.
    Impossible,
}

impl Seat {
    /// What comes of it if the player wants to sit down. Nothing does while they are led somewhere already.
    pub fn sit_down(&self, is_led: bool) -> Option<SitDown> {
        if is_led {
            return None;
        }
        Some(if self.has_free_place {
            SitDown::Goes
        } else if let Some(user) = self.user.filter(|_| self.is_for_work) {
            SitDown::InUse { sends_away: user.can_be_sent_away }
        } else {
            SitDown::Impossible
        })
    }
}
