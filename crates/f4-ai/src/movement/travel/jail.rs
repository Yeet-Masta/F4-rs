//! Followers of the player who goes to jail: they are put to where the door of the jail leads, and wait there.

/// Somebody who is there when the player goes to jail or comes out again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Companion {
    /// Whether they follow the player.
    pub follows_player: bool,
    /// Whether they wait for the player.
    pub waits: bool,
    /// Whether their package says so, and not only something else that makes them wait.
    pub package_waits: bool,
    /// How far they are from where the door of the jail leads, in game units. Nothing if it leads nowhere.
    pub distance_inside: Option<f32>,
}

/// What a [`Companion`] does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JailOrder {
    /// They are [put](super::leap) to the other side of the door, begin anew there, and wait if they are told to.
    GoThroughDoor,
    /// They do not wait any more.
    StopWaiting,
}

impl Companion {
    /// What they do. `has_door` says whether anybody knows which door that is.
    pub fn order(&self, has_door: bool) -> Option<JailOrder> {
        /// Who is so close to the other side of the door is there, in game units.
        const INSIDE: f32 = 200.0;

        if self.follows_player && has_door {
            return Some(JailOrder::GoThroughDoor);
        }
        let is_inside = self.distance_inside.is_some_and(|distance| distance * distance < INSIDE * INSIDE);
        (self.waits && self.package_waits && is_inside).then_some(JailOrder::StopWaiting)
    }
}
