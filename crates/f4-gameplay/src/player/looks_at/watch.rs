//! What changes when the player looks at something else.

use f4_world::ReferenceKey;

use super::LookedAt;
use crate::player::controls::recent::PlayerAction;

/// A thing that the player looks at now, as far as others say something about it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// Whether it is so close that it can be picked up. See [`Viewer::is_close_enough_to_pick_up`].
    ///
    /// [`Viewer::is_close_enough_to_pick_up`]: super::Viewer::is_close_enough_to_pick_up
    pub is_close: bool,
    /// Its lock, if it is an activator, a container or a door that is locked.
    pub lock: Option<Lock>,
    /// Whether it is somebody, who may have something in their pockets.
    pub has_pockets: bool,
}

/// Whose lock something has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lock {
    /// The player's own.
    Own,
    /// Somebody else's.
    Foreign,
}

/// What the rest of the game hears.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// What the player can use now.
    pub thing: Option<ReferenceKey>,
    /// Whether it is something else than before.
    pub is_other: bool,
    /// Whether it is close enough to be picked up and the one before was not, or the other way round.
    pub is_distance_other: bool,
    /// Whether the sound for it is played.
    pub sounds: bool,
    /// What others can remark on for a while.
    pub note: Option<PlayerAction>,
}

impl LookedAt {
    /// What changes when the player looks at this, and not at what they looked at `before`.
    ///
    /// `seen` is about the thing that they can use, and `was_close` whether the one from before is close at this moment.
    pub fn changes(&self, before: &Self, was_close: bool, seen: &Seen, is_sneaking: bool) -> Changes {
        let heard = |looked: &Self| [looked.thing, looked.pulled, looked.speaker];
        let note = if seen.lock == Some(Lock::Foreign) {
            Some(PlayerAction::LookingAtLock)
        } else {
            (seen.has_pockets && is_sneaking).then_some(PlayerAction::LookingAtPockets)
        };
        Changes {
            thing: self.thing,
            is_other: before.thing != self.thing,
            is_distance_other: was_close != seen.is_close,
            sounds: heard(before) != heard(self) && heard(self) != [None; 3],
            note,
        }
    }
}
