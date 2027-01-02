//! The body of somebody, as others ask about it: how large it is, where it looks, and where it is.
//!
//! | Module | What |
//! |---|---|
//! | [`height`] | How high somebody and their eyes are, standing, sneaking and behind cover |
//! | [`eyes`] | Where the eyes are, and where they point |
//! | [`angles`] | Heading, pitch and roll: their limits, and what the ground adds to them |
//! | [`place`] | Whether somebody is at a place, and how their model follows them |
//! | [`course`] | How somebody moves, and one frame of it |
//! | [`fall`] | Jumping, falling, and what it costs |

pub mod angles;
pub mod course;
pub mod eyes;
pub mod fall;
pub mod height;
pub mod place;
#[cfg(test)]
mod tests;

use f4_forms::race::RaceNumbers;

use crate::life::{Flight, Movement, Posture, Stance};

/// Whether somebody is in the air. Who sits somewhere high is not.
pub fn is_airborne(flight: Flight) -> bool {
    !matches!(flight, Flight::None | Flight::Perching)
}

/// Whether somebody sneaks. Nobody does while they swim or ride. In power armor, one does not swim.
pub fn is_sneaking(posture: &Posture, wears_power_armor: bool, rides: bool) -> bool {
    let swims = posture.movement.contains(Movement::SWIMS) && !wears_power_armor;
    posture.stance == Stance::Sneaking && !swims && !rides
}

/// Lets somebody sneak, or stand up again. Gives whether that is a change: then animations, perks and scripts hear of
/// it. Who is behind cover and is to stop sneaking stays there.
pub fn set_sneaking(stance: &mut Stance, sneaks: bool) -> bool {
    if sneaks == (*stance == Stance::Sneaking) {
        return false;
    }
    *stance = if sneaks { Stance::Sneaking } else { Stance::Normal };
    true
}

/// What the race of somebody says about how their body gets along.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Nature {
    /// It can fly.
    pub flies: bool,
    /// It walks.
    pub walks: bool,
    /// It never leaves its place, as a turret. Only such bodies can hang from walls and ceilings.
    pub is_fixed: bool,
    /// It never leans to the side.
    pub stays_upright: bool,
    /// It keeps away from roads.
    pub avoids_roads: bool,
    /// It floats above the ground.
    pub floats: bool,
    /// It moves even if it lies or if its legs are crippled.
    pub moves_regardless: bool,
    /// Its speeds are those at which its animations look best.
    pub follows_animations: bool,
}

impl From<&RaceNumbers> for Nature {
    fn from(race: &RaceNumbers) -> Self {
        let [flag, other] = [race.flags, race.more_flags].map(|flags| move |place: u32| flags >> place & 1 != 0);
        Self {
            flies: flag(7),
            walks: flag(8),
            is_fixed: flag(9),
            stays_upright: flag(4),
            avoids_roads: flag(31),
            floats: other(2),
            moves_regardless: other(10),
            follows_animations: other(17),
        }
    }
}

impl Nature {
    /// Whether it gets over water without swimming.
    pub fn crosses_water(self) -> bool {
        self.flies || self.floats
    }

    /// Whether others walk around somebody of this race. Who flies is only in the way when they landed, and then the
    /// ground on which they stand is cut out of the navigation mesh if they have the keyword for that.
    pub fn is_avoided(self, flight: Flight, cuts_ground: bool) -> bool {
        !self.flies || !cuts_ground || is_airborne(flight)
    }
}
