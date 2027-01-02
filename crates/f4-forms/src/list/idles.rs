//! Which of a list of animations somebody can play.

use crate::{Link, furnishing::IdleAnimations, idle::Idle};

impl IdleAnimations {
    /// The flag of a list that is played in its order. Of others, one is chosen by chance.
    pub const IS_IN_ORDER: u8 = 1;

    /// The animations that somebody can play now, in the order of the list. `can_play` knows their conditions and whether
    /// somebody has the animation at all.
    pub fn playable(&self, can_play: impl Fn(Link<Idle>) -> bool) -> impl Iterator<Item = Link<Idle>> {
        self.list.iter().copied().flatten().filter(move |&idle| can_play(idle))
    }

    /// Whether a place with these animations is of use to somebody: they can play one, or there is none to play.
    pub fn is_usable(&self, can_play: impl Fn(Link<Idle>) -> bool) -> bool {
        self.list.is_empty() || self.playable(can_play).next().is_some()
    }
}
