//! Whether there is room to get out of power armor.

use f4_core::settings::settings;
use glam::Vec3;

use super::Suit;

settings! {
    /// Doors that open by themselves.
    pub struct DoorRules {
        /// How close one has to come to them, in game units.
        distance: f32 = Game("fAutoDoorActivateDistance", 350.0),
    }
}

/// A door that opens by itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Door {
    /// Where it is.
    pub position: Vec3,
    /// How large it is.
    pub scale: f32,
}

/// The place around somebody who wants to get out.
pub trait Place {
    /// Whether their cell is there and ready.
    fn is_loaded(&self) -> bool;

    /// Whether a position is beyond the border of the world. Nothing is for who is not with the player.
    fn is_beyond_border(&self, position: Vec3) -> bool;

    /// The doors nearby that open by themselves.
    fn doors(&self) -> impl Iterator<Item = Door>;

    /// Whether something is in the way from where they stand to a position, for somebody of their size.
    fn is_blocked(&self, position: Vec3) -> bool;

    /// Whether they stand on something that does not move by itself. Who falls or swims does not.
    fn stands_firm(&self) -> bool;
}

impl DoorRules {
    /// Whether somebody at a position would stand in an open door. As in the original, its size counts twice.
    pub fn is_in_way(&self, door: Door, position: Vec3) -> bool {
        let reach = door.scale * self.distance * self.distance;
        door.position.distance_squared(position) < door.scale * reach
    }
}

/// Whether somebody can get out at this position, which is that behind the frame. `is_close` says whether they are
/// close to the player. Far away, only the place has to let them out.
pub fn has_room(
    suit: Option<&Suit>,
    is_close: bool,
    position: impl FnOnce() -> Vec3,
    place: &impl Place,
    rules: &DoorRules,
) -> bool {
    if !is_close {
        return true;
    }
    if suit.is_some_and(|suit| !suit.can_leave) || !place.is_loaded() {
        return false;
    }
    let position = position();
    let is_free = !place.is_beyond_border(position)
        && !place.doors().any(|door| rules.is_in_way(door, position))
        && !place.is_blocked(position);
    is_free && place.stands_firm()
}
