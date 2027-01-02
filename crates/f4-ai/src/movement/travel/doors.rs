//! Going through doors on the way.

use crate::movement::controller::messages::Delivery;

/// Whether somebody fades out as they come close to a door: if it goes off by itself from some distance, and they can
/// still be seen. They are about to go through it from then on, until they are at a door.
pub fn fades_before(opening_distance: f32, is_shown: bool) -> bool {
    opening_distance > 0.0 && is_shown
}

/// Somebody at a door that is on their way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AtDoor {
    /// Whether they are just telling somebody to leave a room.
    pub is_warning: bool,
    /// Whether they are already playing the animation for this door.
    pub is_opening: bool,
    /// Whether the game looks at them closely.
    pub is_near: bool,
    /// Whether the player sleeps or waits.
    pub player_rests: bool,
    /// Whether the door leads to another place.
    pub leads_elsewhere: bool,
    /// Whether it is a door that nobody sees.
    pub is_hidden: bool,
    /// Whether they bring the player somewhere.
    pub leads_player: bool,
}

/// Who goes through a door.
pub trait Opener {
    /// Plays an animation for opening it, if there is one. Says whether there is. If so, it is the door that they are
    /// opening from now on.
    fn play_opening(&mut self) -> bool;

    /// Opens it, or goes through it. Says whether that worked.
    fn open(&mut self) -> bool;

    /// Remembers that it did not.
    fn note_failure(&mut self);

    /// Forgets the path.
    fn forget_path(&mut self);
}

impl AtDoor {
    /// Goes through the door, and says whether the rest of what happened on the way still matters.
    pub fn go_through(&self, opener: &mut impl Opener) -> Delivery {
        if self.is_warning || self.is_opening {
            return Delivery::GoesOn;
        }
        let shows_it = self.is_near && !self.player_rests && self.leads_elsewhere && !self.is_hidden;
        let works = (shows_it && opener.play_opening()) || opener.open();
        if !works {
            opener.note_failure();
        }
        // Who leads the player waits for them on this side.
        let waits = self.leads_elsewhere && self.leads_player;
        if waits {
            opener.forget_path();
        }
        if works && !waits { Delivery::GoesOn } else { Delivery::Ends }
    }
}
