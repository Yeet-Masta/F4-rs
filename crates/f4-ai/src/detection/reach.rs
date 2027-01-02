//! Which pairs are near enough to be looked at at all.

use f4_core::settings;

settings! {
    /// How near two people have to be to each other, and to the player.
    pub struct Reach {
        /// Distance between two others than the player.
        others: f32 = Game("fDetectionMaxDistance", 4096.0),
        /// Distance between the player and somebody else.
        player: f32 = Game("fDetectionMaxDistancePlayer", 8192.0),
        /// Distance between two others, one of whom is on the screen.
        others_on_screen: f32 = Game("fDetectionMaxDistanceVisible", 6144.0),
        /// Distance between the player and somebody else, one of whom is on the screen.
        player_on_screen: f32 = Game("fDetectionMaxDistanceVisiblePlayer", 16384.0),
        /// Factor if one of the two flies.
        flying: f32 = Game("fSneakFlyingDistanceMult", 3.0),
    }
}

/// Two people who may be looked at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Distant {
    /// Whether the observer is unconscious.
    pub is_observer_unconscious: bool,
    /// Whether the target is disabled or deleted.
    pub is_target_gone: bool,
    /// Whether one of them is on the screen.
    pub is_on_screen: bool,
    /// Whether one of them is the player.
    pub has_player: bool,
    /// Whether one of them flies.
    pub is_flying: bool,
    /// The square of the distance from the observer to the player. Infinite if they are in different worlds.
    pub to_player_squared: f32,
    /// The square of the distance from the observer to the target.
    pub to_target_squared: f32,
}

impl Reach {
    /// Whether the observer may notice the target, as far as that can be said without a look. Otherwise a look is
    /// [skipped](super::Glance::Skipped).
    ///
    /// `is_undetectable` says whether a perk hides the target from this observer.
    pub fn has(&self, pair: &Distant, is_undetectable: impl FnOnce() -> bool) -> bool {
        if pair.is_observer_unconscious || pair.is_target_gone {
            return false;
        }
        let factor = if pair.is_flying { self.flying } else { 1.0 };
        let [others, player] =
            if pair.is_on_screen { [self.others_on_screen, self.player_on_screen] } else { [self.others, self.player] };
        let to_player = factor * player;
        let to_target = factor * if pair.has_player { player } else { others };
        pair.to_player_squared <= to_player * to_player
            && pair.to_target_squared <= to_target * to_target
            && !is_undetectable()
    }
}
