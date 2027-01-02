//! Who follows whom for a package, and what follows from it.

use std::collections::HashSet;

use f4_core::settings;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::steps::Step;
use crate::packages::rules::{
    flags::Flags,
    kind::{Action, Kind},
};

settings! {
    /// How much room followers need who appear behind somebody.
    pub struct Spacing {
        /// How much room is between two of them at a door, in game units.
        at_doors: f32 = Game("fFollowerSpacingAtDoors", 200.0),
        /// The same for how far somebody steps out of the door, so that all find a place behind them.
        behind: f32 = Ini("fFollowerTeleportOffsetFudge:Pathfinding", 30.0),
    }
}

/// What somebody does, as far as it says whether they follow somebody.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Following {
    /// The kind of their own package.
    pub kind: Option<Kind>,
    /// What they do for it.
    pub action: Option<Action>,
    /// Whether it says that they count as a follower of the player.
    pub counts_for_player: bool,
    /// Whom their package is about.
    pub target: Option<ReferenceKey>,
    /// Whom they follow without any package that says so, as somebody who waits for the player to talk does.
    pub leader: Option<ReferenceKey>,
    /// Whether they escort the player without any package that says so.
    pub escorts_player: bool,
}

impl Following {
    /// Whether they follow somebody. Who only comes along to talk does so without that package counting.
    pub fn follows(&self, leader: ReferenceKey, player: ReferenceKey) -> bool {
        let for_package = match self.kind {
            Some(Kind::Follow) => self.action != Some(Action::Follow),
            Some(Kind::Accompany) => true,
            _ => false,
        };
        leader == player && self.counts_for_player
            || for_package && self.target == Some(leader)
            || self.leader == Some(leader)
    }

    /// Whether they follow anybody. `running` is the kind of the package that they do now, which may be another one than
    /// their own, and whether the game made it. Those that it made do not count.
    pub fn follows_anybody(&self, running: Option<(Kind, bool)>) -> bool {
        running == Some((Kind::Follow, false)) || self.leader.is_some()
    }

    /// Whether they escort the player. `running` is the kind of the package that they do now.
    pub fn is_escorting(&self, running: Option<Kind>, player: ReferenceKey) -> bool {
        running == Some(Kind::Escort) && self.target == Some(player) || self.escorts_player
    }
}

/// What matters besides [`Following`] for who comes along with the player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Readiness {
    /// Whether they can do anything at all: they live, are there, and are neither paralyzed nor
    /// [restrained](crate::life::LifeState::Restrained).
    pub is_able: bool,
    /// Whether they [wait](is_waiting).
    pub is_waiting: bool,
}

impl Following {
    /// Whether they come along if the player goes somewhere else at once, as with a journey over the map.
    ///
    /// `flags` are those of their package, which has to be the newest one: the game lets them choose again first, unless they
    /// follow somebody already or avoid a push. `is_for_player` says that the package is about whoever the player is, though
    /// they know nobody for it yet.
    pub fn comes_along(
        &self,
        readiness: Readiness,
        flags: Flags,
        has_target: bool,
        is_for_player: bool,
        player: ReferenceKey,
    ) -> bool {
        if !readiness.is_able {
            return false;
        }
        match self.kind {
            None => false,
            Some(Kind::Follow | Kind::Accompany) => {
                let is_player = self.target.map_or(is_for_player, |target| target == player);
                has_target && is_player && !flags.contains(Flags::IS_WAITING)
            }
            Some(_) => self.follows(player, player) || self.is_escorting(self.kind, player),
        }
    }

    /// Whether they follow the player now, without any package that says so.
    pub fn follows_closely(&self, readiness: Readiness, player: ReferenceKey) -> bool {
        readiness.is_able && !readiness.is_waiting && self.leader == Some(player)
    }
}

/// Whether somebody waits: because a follower was told to, or because it is the step that they are at.
pub fn is_waiting(action: Option<Action>, step: Option<Step>, flags: Flags) -> bool {
    action.is_some() && (flags.contains(Flags::IS_WAITING) || step == Some(Step::Wait))
}

/// Everybody who follows somebody, or follows those who do. Nobody comes twice, and who leads is not in it.
///
/// `followers` gives those who follow one person, without who is gone or has no mind of their own. Who `waits` for the
/// player has nobody who comes along.
pub fn company(
    leader: ReferenceKey,
    mut followers: impl FnMut(ReferenceKey) -> Vec<ReferenceKey>,
    mut waits: impl FnMut(ReferenceKey) -> bool,
) -> Vec<ReferenceKey> {
    let (mut company, mut known) = (vec![leader], HashSet::from([leader]));
    let mut place = 0;
    while let Some(&person) = company.get(place) {
        if !waits(person) {
            company.extend(followers(person).into_iter().filter(|&follower| known.insert(follower)));
        }
        place += 1;
    }
    company.remove(0);
    company
}

/// Somebody in a company that appears somewhere else.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Companion {
    /// Who it is.
    pub person: ReferenceKey,
    /// How much room they take, in game units.
    pub radius: f32,
    /// Whether they come along: they live, are there, do not wait, and nobody sees them go.
    pub comes: bool,
}

/// How long a line of followers is behind somebody, from the middle of the one to the middle of the last one.
///
/// It counts each `companion` by their radius, and not at all who finds no way.
pub fn line_length(leader_radius: f32, companions: &[(f32, bool)], spacing: f32) -> f32 {
    let Some(&(first, _)) = companions.first() else { return 0.0 };
    let line = companions.iter().filter(|(_, finds_way)| *finds_way);
    line.fold(0.0, |length, (radius, _)| length + (radius * 2.0 + spacing)) - first + leader_radius
}

/// Where the followers of somebody appear who goes through a door. They stand in a line on the way on which that person
/// came.
///
/// `point` gives where the way is so far from the door, if it goes on that far in the same room or world. Who does not
/// find a place there appears where the one before them did, or else where the `leader` is.
pub fn line_up(
    leader: Vec3,
    leader_radius: f32,
    companions: &[Companion],
    spacing: f32,
    mut point: impl FnMut(f32) -> Option<Vec3>,
) -> Vec<(ReferenceKey, Vec3)> {
    let (mut position, mut distance) = (leader, leader_radius);
    let coming = companions.iter().filter(|companion| companion.comes);
    coming
        .map(|companion| {
            distance += companion.radius * 2.0 + spacing;
            position = point(distance).unwrap_or(position);
            distance += companion.radius;
            (companion.person, position)
        })
        .collect()
}
