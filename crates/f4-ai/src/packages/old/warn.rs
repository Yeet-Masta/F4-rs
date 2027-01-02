//! People warn others, and take back what these took.

use f4_core::settings;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::deeds::{Deed, Remark};
use crate::packages::{made::Eviction, rules::kind::Kind};

settings! {
    /// How patient people are.
    pub struct Patience {
        /// How many seconds a trespasser has after a warning.
        after_warning: f32 = Game("fAITrespassWarningTimer", 10.0),
        /// How many seconds people try to take something back before they fight.
        for_thief: f32 = Game("fTakeBackTimerSetting", 20.0),
    }
}

/// Whom somebody warns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Warned {
    /// Who it is. Nobody is warned who is no person.
    pub person: ReferenceKey,
    /// Whether they are where they may not be.
    pub is_trespassing: bool,
}

/// Warns somebody, for [`Warn`](super::steps::Step::Warn).
///
/// `eviction` is there if the package is one to send away a trespasser. These are warned again and again, and run after in
/// between. Others are warned once, by the kind of the package. `can_gesture` says whether the person is free to play an
/// animation.
pub fn warn(
    kind: Option<Kind>,
    eviction: Option<&mut Eviction>,
    warned: Warned,
    player: ReferenceKey,
    can_gesture: bool,
    patience: &Patience,
) -> Vec<Deed> {
    let Some(eviction) = eviction else {
        let remark = if kind == Some(Kind::StealWarning) { Remark::Theft } else { Remark::Pickpocket };
        return vec![Deed::Say(remark, warned.person), Deed::GoOn(1)];
    };
    if !warned.is_trespassing {
        return vec![Deed::GoOn(1)];
    }
    if eviction.until_warning > 0.0 {
        return Vec::new();
    }
    eviction.until_warning += patience.after_warning;
    eviction.warnings += 1;
    let mut deeds = Vec::new();
    if can_gesture {
        deeds.push(Deed::Gesture);
    }
    // It is only ever the player who trespasses.
    deeds.extend([Deed::Say(Remark::Trespass, player), Deed::GoOn(-1)]);
    deeds
}

/// Somebody takes back what was stolen from them, for [`TakeBackItem`](super::steps::Step::TakeBackItem).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TakeBack {
    /// How many seconds are left before they fight. Nothing if they have just begun.
    pub left: Option<f32>,
    /// Whether they have taken it.
    pub has_taken: bool,
}

/// What somebody is like who takes something back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Victim {
    /// Whether they use furniture.
    pub uses_furniture: bool,
    /// Whom they want to have it from, if they know, and whether that is a person.
    pub target: Option<(ReferenceKey, bool)>,
    /// Whether they are where the package wants them to be: near the thief.
    pub is_there: bool,
    /// How far the player is, squared.
    pub distance_squared_to_player: f32,
    /// Whether they look at the player.
    pub faces_player: bool,
    /// Whether they move.
    pub is_moving: bool,
    /// Whether they know of a theft, or of a hand in a pocket.
    pub knows_theft: bool,
    /// Whether they go on with following somebody after this.
    pub follows_after: bool,
    /// How many seconds the frame took.
    pub seconds: f32,
}

/// What else happens when somebody takes something back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Settlement {
    /// Nothing yet.
    Open,
    /// They remember the first theft that they know of, and will not forgive it.
    Remembers,
    /// The stolen things go back, and the thefts that they know of are forgotten.
    Settled,
}

impl TakeBack {
    /// Goes on for a frame.
    pub fn go_on(
        &mut self,
        victim: &Victim,
        player: (ReferenceKey, Vec3),
        patience: &Patience,
    ) -> (Vec<Deed>, Settlement) {
        /// Who is farther from the player than that, squared, runs.
        const FAR: f32 = 250_000.0;

        let mut deeds = Vec::new();
        if victim.uses_furniture {
            deeds.push(Deed::GetUp);
        }
        let (player, player_position) = player;
        if victim.target.is_none() {
            deeds.push(Deed::TakeTarget(player));
        }
        let thief = victim.target.filter(|(_, is_person)| *is_person).map_or(player, |(thief, _)| thief);
        let left = match self.left {
            None => patience.for_thief,
            Some(left) => left - victim.seconds,
        };
        self.left = Some(left);
        if left <= 0.0 {
            if !victim.knows_theft {
                return (deeds, Settlement::Open);
            }
            deeds.push(Deed::Fight(thief));
            return (deeds, Settlement::Remembers);
        }
        if !victim.is_there {
            deeds.push(Deed::Travel { runs: victim.distance_squared_to_player > FAR });
        } else if self.has_taken {
            if victim.follows_after {
                deeds.extend([Deed::TakeTarget(thief), Deed::Follow]);
            } else {
                deeds.push(Deed::GoOn(1));
            }
        } else if !victim.faces_player {
            deeds.push(Deed::TurnTo(player_position));
        } else {
            deeds.extend([Deed::PutWeaponAway, Deed::StopIdle]);
            if !victim.is_moving {
                self.has_taken = true;
                deeds.push(Deed::Take(player));
                return (deeds, Settlement::Settled);
            }
        }
        (deeds, Settlement::Open)
    }
}
