//! Who fights whom, who cannot, and how much room people and things take up.

use std::f32::consts::FRAC_PI_3;

use f4_forms::{Link, zone::EncounterZone};
use f4_world::ReferenceKey;

use crate::{detection::cones, packages::places::Spot};

/// What somebody does in a fight, as far as it shows whom they fight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fighter {
    /// The player, of whom nobody knows what they are up to.
    Player {
        /// Whether their side fights the one who is asked about.
        is_enemy: bool,
        /// How far they have to turn to aim at them, in radians.
        turn: f32,
    },
    /// Anybody else.
    Other {
        /// Whether they fight at the moment, and neither flee nor hide.
        is_fighting: bool,
        /// Whom they fight.
        target: Option<ReferenceKey>,
    },
}

impl Fighter {
    /// Whether they fight somebody. The player does if they aim about there.
    pub fn fights(&self, somebody: ReferenceKey) -> bool {
        /// The cone in which the player aims at somebody.
        const AIM: f32 = FRAC_PI_3;
        match *self {
            Self::Player { is_enemy, turn } => is_enemy && cones::is_within(turn, AIM),
            Self::Other { is_fighting, target } => is_fighting && target == Some(somebody),
        }
    }

    /// Whether they fight somebody in earnest. For the player, `sees` them is enough, and everybody else has to
    /// [be engaged](crate::combat::state) with them.
    pub fn engages(
        &self,
        somebody: ReferenceKey,
        sees: impl FnOnce() -> bool,
        is_engaged: impl FnOnce() -> bool,
    ) -> bool {
        self.fights(somebody) && (matches!(self, Self::Player { .. }) && sees() || is_engaged())
    }
}

/// What keeps somebody from doing anything.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Trouble {
    /// Whether they stagger.
    pub staggers: bool,
    /// Whether they cannot help but move as their animation does. For the player, this always counts.
    pub follows_animation: bool,
    /// Whether their blow was stopped and throws them back.
    pub recoils: bool,
    /// Whether they are stuck, down, dead, or sitting.
    pub is_immobile: bool,
}

impl Trouble {
    /// Whether they cannot do anything now.
    pub fn is_helpless(&self) -> bool {
        self.staggers && self.follows_animation || self.recoils || self.is_immobile
    }
}

/// Whether somebody can go on fighting in an area: one of their own two, which are that of the place where they belong
/// and that where they are, or any if one of these does not hold them.
///
/// Who or what is in no area is in the one that the game has for that. `flags` gives [those](EncounterZone::flags) of
/// an area.
pub fn can_fight_in(
    area: Link<EncounterZone>,
    own: [Link<EncounterZone>; 2],
    flags: impl Fn(Link<EncounterZone>) -> u8,
) -> bool {
    /// The flag of areas that people leave while they fight.
    const HAS_NO_BORDER: u8 = 1 << 2;
    own.into_iter().any(|own| own == area || flags(own) & HAS_NO_BORDER != 0)
}

/// Whether somebody can be in a place: those who are always there can be everywhere, and others only where the world
/// is loaded.
pub fn can_be_there(is_always_there: bool, is_loaded: impl FnOnce() -> bool) -> bool {
    is_always_there || is_loaded()
}

/// How far something reaches to its front.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Front {
    /// Somebody.
    Person {
        /// How far their body does.
        body: f32,
        /// How far the form does that stops them at walls, if they have one.
        walls: Option<f32>,
    },
    /// Anything else.
    Thing {
        /// How far its model does.
        model: f32,
        /// How many times as large as its model it is.
        scale: f32,
    },
}

impl Front {
    /// How far the body or the model reaches.
    pub fn reach(&self) -> f32 {
        match *self {
            Self::Person { body, .. } => body,
            Self::Thing { model, scale } => model * scale,
        }
    }

    /// How near to something else it can get.
    pub fn reach_to_walls(&self) -> f32 {
        match *self {
            Self::Person { walls: Some(walls), .. } => walls,
            Self::Person { walls: None, .. } | Self::Thing { .. } => self.reach(),
        }
    }
}

/// The square of the distance between two places, if they are in the same space.
pub fn distance_squared(one: &Spot, other: &Spot) -> Option<f32> {
    (one.space == other.space).then(|| one.position.distance_squared(other.position))
}

#[cfg(test)]
mod tests {
    use slotmap::KeyData;

    use super::{Fighter, Trouble};

    #[test]
    fn the_player_fights_whom_they_aim_at() {
        let somebody = KeyData::from_ffi(1 << 32 | 1).into();
        let player = |is_enemy, degrees: f32| Fighter::Player { is_enemy, turn: degrees.to_radians() };
        assert!(player(true, 29.0).fights(somebody) && player(true, -29.0).fights(somebody));
        assert!(!player(true, 31.0).fights(somebody) && !player(false, 0.0).fights(somebody));
        let other = Fighter::Other { is_fighting: true, target: Some(somebody) };
        assert!(!other.engages(somebody, || true, || false) && other.engages(somebody, || false, || true));
        assert!(player(true, 0.0).engages(somebody, || true, || false));
    }

    #[test]
    fn who_staggers_can_still_act_unless_the_animation_moves_them() {
        let staggers = Trouble { staggers: true, ..Trouble::default() };
        assert!(!staggers.is_helpless());
        assert!(Trouble { follows_animation: true, ..staggers }.is_helpless());
        assert!(!Trouble { follows_animation: true, ..Trouble::default() }.is_helpless());
    }
}
