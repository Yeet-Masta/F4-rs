//! How fast people have to be to keep their place around a leader.
//!
//! Speeds are in the game's own measure, in which 1 is walking and 2 is running.

use f4_core::settings::settings;

use crate::packages::rules::flags::Speed;

/// Speeds and distances for people who range. They are constants of the game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    /// The fastest that they are on the screen.
    fastest: f32,
    /// The slowest that they want to be near their goal, if the leader moves.
    slowest_near: f32,
    /// The slowest that they want to be far from it.
    slowest_far: f32,
    /// What they want to reach very far from it.
    fastest_far: f32,
    /// The slowest that they are off the screen if the player leads them.
    slowest_off_screen: f32,
    /// Up to here they are near.
    near: f32,
    /// From here on they are far.
    middle: f32,
    /// From here on, more distance makes no difference.
    far: f32,
    /// How quickly they get to the speed that they want.
    response: f32,
    /// How much their own speed slows them down.
    damping: f32,
}

impl Pace {
    /// For a leader who does not sneak.
    pub const NORMAL: Self = Self {
        fastest: 2.15,
        slowest_near: 0.25,
        slowest_far: 1.0,
        fastest_far: 2.5,
        slowest_off_screen: 2.85,
        near: 128.0,
        middle: 448.0,
        far: 1024.0,
        response: 5.0,
        damping: 0.125,
    };

    /// For a leader who sneaks.
    pub const SNEAKING: Self = Self {
        fastest: 1.25,
        slowest_near: 0.1,
        slowest_far: 1.0,
        fastest_far: 1.25,
        slowest_off_screen: 1.75,
        near: 256.0,
        middle: 512.0,
        far: 768.0,
        response: 5.0,
        damping: 0.125,
    };
}

/// Whether the player can see somebody who ranges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sight {
    /// Somebody else leads them, so it does not matter.
    Irrelevant,
    /// They are on the screen, and were so before.
    OnScreen,
    /// They have just come onto the screen.
    Appears,
    /// They are not on the screen.
    OffScreen,
}

/// What decides how fast somebody has to be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chase {
    /// Their own speed.
    pub speed: f32,
    /// That of the leader.
    pub leader_speed: f32,
    /// How far they have to go, in game units.
    pub distance: f32,
    /// Whether they keep a place in a formation.
    pub is_in_formation: bool,
    /// Whether the player can see them.
    pub sight: Sight,
}

impl Pace {
    /// How fast somebody is in this frame, which took so many seconds. It is never slower than walking.
    pub fn speed(&self, chase: &Chase, seconds: f32) -> f32 {
        const WALKING: f32 = 1.0;

        let wanted = self.wanted(chase);
        let change = (wanted - chase.speed) * self.response - self.damping * chase.speed;
        let gradual = (change * seconds + chase.speed).max(0.0);
        let speed = match chase.sight {
            Sight::Irrelevant | Sight::OnScreen => gradual.min(self.fastest),
            Sight::Appears => wanted,
            // Nobody sees how fast they catch up.
            Sight::OffScreen => wanted.max(self.slowest_off_screen),
        };
        speed.max(WALKING)
    }

    /// How fast they would be if nothing held them back.
    fn wanted(&self, chase: &Chase) -> f32 {
        /// Who stands beside others in a formation has to hurry more.
        const HURRY: f32 = 3.0;

        let leader = chase.leader_speed;
        let share = |from: f32| ((chase.distance - from) / (self.far - self.near)).clamp(0.0, 1.0);
        let (slowest, fastest, share) = if chase.distance > self.middle {
            (leader.max(self.slowest_far), self.fastest_far, share(self.middle))
        } else {
            let slowest = if leader > 0.0 { leader.max(self.slowest_near) } else { 1.0 };
            let hurry = if chase.is_in_formation { HURRY } else { 1.0 };
            (slowest, (hurry * leader).max(slowest), share(self.near))
        };
        (fastest - slowest) * share + slowest
    }
}

settings! {
    /// How far people have to go before they hurry on their way to a waypoint, in game units.
    pub struct Gaits {
        /// They run above this.
        run: f32 = Ini("fMinDistToRun:Pathing", 1400.0),
        /// They jog above this.
        jog: f32 = Ini("fMinDistToJog:Pathing", 1200.0),
        /// They walk fast above this.
        fast_walk: f32 = Ini("fMinDistToWalkFast:Pathing", 500.0),
    }
}

impl Gaits {
    /// How somebody moves who has to go this far.
    pub fn at(&self, distance: f32) -> Speed {
        if distance > self.run {
            Speed::Run
        } else if distance > self.jog {
            Speed::Jog
        } else if distance > self.fast_walk {
            Speed::FastWalk
        } else {
            Speed::Walk
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Chase, Pace, Sight};

    #[test]
    fn nobody_is_faster_on_the_screen_than_looks_right() {
        let chase =
            Chase { speed: 2.0, leader_speed: 2.0, distance: 2000.0, is_in_formation: false, sight: Sight::OnScreen };
        // They want 2.5, and get (0.5 * 5 - 2 * 0.125) * 0.1 faster in a tenth of a second.
        assert!((Pace::NORMAL.speed(&Chase { speed: 1.0, ..chase }, 0.1) - 1.7375).abs() < 1e-5);
        assert_eq!(Pace::NORMAL.speed(&chase, 0.1), 2.15);
        assert_eq!(Pace::NORMAL.speed(&Chase { sight: Sight::OffScreen, ..chase }, 0.1), 2.85);
        assert_eq!(Pace::SNEAKING.speed(&chase, 0.1), 1.25);
    }
}
