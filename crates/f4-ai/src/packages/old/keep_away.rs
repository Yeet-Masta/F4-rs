//! People keep away from something without any fight, for [`FleeWithoutCombat`](super::steps::Step::FleeWithoutCombat).
//!
//! The package says from whom or what, and where to go. Once they have to go, they [flee](Flight), which is another package.

use f4_world::ReferenceKey;

use super::deeds::Deed;
use crate::packages::made::Flight;

/// Somebody, and how far it is to them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Distant {
    /// Who or what it is.
    pub reference: ReferenceKey,
    /// Whether it is a person.
    pub is_person: bool,
    /// The square of how far it is, in game units.
    pub distance_squared: f32,
}

/// What somebody is like who keeps away from something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shy {
    /// Who it is.
    pub person: ReferenceKey,
    /// Whether they had a target before they looked for it in this frame.
    pub had_target: bool,
    /// From whom or what they keep away.
    pub target: Option<Distant>,
    /// The target that the package names.
    pub named_target: Option<ReferenceKey>,
    /// Where they are safe.
    pub refuge: Option<Distant>,
    /// How far away they have to be, if the package has a target.
    pub distance: Option<f32>,
    /// How near they have to be to the place of the package.
    pub refuge_distance: f32,
    /// Whether they are at the place of the package.
    pub is_at_place: bool,
    /// Whether they arrived, or never set out.
    pub has_arrived: bool,
    /// Whether they carry too much.
    pub is_overloaded: bool,
    /// Whether the package is done once they are far enough away.
    pub ends: bool,
}

impl Shy {
    /// What everybody does first: they look for what the package is about.
    fn look(&self) -> Vec<Deed> {
        let mut deeds = Vec::new();
        if !self.had_target {
            deeds.push(Deed::FindTarget);
        }
        deeds.push(Deed::FindPlace);
        deeds
    }

    /// Goes on for a frame, if the player sees them.
    pub fn keep_away(&self) -> Vec<Deed> {
        if self.is_overloaded {
            return vec![Deed::GoOn(1)];
        }
        let mut deeds = self.look();
        if self.target.is_none() {
            // This is too late for this frame, as in the original.
            deeds.extend(self.named_target.map(Deed::TakeTarget));
        }
        // Without a target in the package, the original has the distance -1, and squares it.
        let distance = self.distance.unwrap_or(-1.0);
        let has_to_go = match (self.refuge, self.target) {
            (Some(refuge), _) => refuge.distance_squared > self.refuge_distance * self.refuge_distance,
            (None, Some(target)) => target.distance_squared < distance * distance,
            (None, None) => {
                deeds.push(Deed::GoOn(1));
                return deeds;
            }
        };
        if has_to_go {
            let flight = Flight {
                danger: self.target.map(|target| target.reference),
                knows_danger: true,
                distance: self.distance,
                refuge: self.refuge.map(|refuge| refuge.reference),
                refuge_distance: Some(self.refuge_distance),
                ..Flight::default()
            };
            deeds.extend([Deed::EndInterruption, Deed::Flee(flight)]);
        } else if !self.has_arrived {
            deeds.push(Deed::PlayIdle);
        } else if self.ends {
            deeds.push(Deed::Finish);
        }
        deeds
    }

    /// Goes on for a frame, if they are near the player and not seen.
    ///
    /// Two things are turned around here in the original, and stay so: they flee when they are far enough away already, and
    /// that from themselves.
    pub fn keep_away_near(&self) -> Vec<Deed> {
        let mut deeds = self.look();
        let distance = self.distance.unwrap_or(self.refuge_distance);
        match self.target {
            Some(target) if target.distance_squared > distance * distance => {
                let flight =
                    Flight { danger: Some(self.person), knows_danger: true, is_from_fight: true, ..Flight::default() };
                deeds.push(Deed::Flee(flight));
                if target.is_person {
                    deeds.push(Deed::Avoid(target.reference));
                }
            }
            None if !self.is_at_place => {
                deeds.push(if self.has_arrived { Deed::SetOut } else { Deed::Run });
            }
            _ => {}
        }
        deeds
    }

    /// Goes on for a turn, if they are far from the player. Nobody goes anywhere then.
    pub fn keep_away_far(&self) -> Vec<Deed> {
        self.look()
    }
}

/// What somebody does far from the player who [flees](Flight). Such people are moved by something else, and only stop once
/// they are where the package says.
pub fn flee_far(is_at_place: bool) -> Vec<Deed> {
    if is_at_place { vec![Deed::EndInterruption] } else { Vec::new() }
}
