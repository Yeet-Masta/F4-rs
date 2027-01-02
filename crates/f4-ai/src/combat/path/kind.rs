//! What kinds of paths there are, and the numbers that saves have for them.
//!
//! A kind is made of three parts: how the path is walked, what is asked for, and where it leads. Not all of them go
//! together. The original has a class for each that it uses, 140 in all.

use std::iter;

use crate::combat::controller::Class;

/// How a path is walked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Walk {
    /// Whether the fighter goes from cover to cover.
    pub is_covered: bool,
    /// Whether they look for a partner who comes along.
    pub is_shared: bool,
}

/// What a fighter looks for who does not know yet where to go. Each has a
/// [`Purpose`](crate::combat::ways::Purpose) that says what ends the search.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Search {
    /// A place out of the way of something dangerous.
    AvoidThreat,
    /// A place from which the target can be attacked at once.
    Charge,
    /// A place where the target looks at the fighter, and not at others.
    Distract,
    /// A place to shoot from.
    FindAttackLocation,
    /// A place behind cover.
    FindCover,
    /// A place behind cover from which one gets around the target.
    FindFlankCover,
    /// A place for who fights the same target as others.
    FindTargetLocation,
    /// Any place where the fighter can stand.
    FindValidLocation,
    /// A place beside or behind the target.
    Flank,
    /// The same, from far away.
    FlankDistant,
    /// A place far away from everybody who is dangerous.
    Flee,
    /// A place behind somebody who walks.
    Follow,
    /// A place from which one sees where the target was.
    InvestigateLocation,
    /// A place at some distance from somebody.
    Retreat,
    /// A place in the area that the fighter should not leave.
    ReturnToCombatArea,
    /// A place where the target could be.
    Search,
    /// Any place, while nobody knows where the target is.
    SearchWander,
    /// A place to draw back to from somebody who charges.
    Withdraw,
}

/// What a path is asked for with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AskKind {
    /// A way from cover to cover.
    Covered,
    /// Through the air.
    Flight,
    /// Through the air, to attack somebody.
    FlyingAttack,
    /// From place to place in the air, staying there.
    Hover,
    /// Out of the air to the ground.
    Landing,
    /// To the best one of several goals.
    MultiGoal,
    /// Around a place in the air.
    Orbit,
    /// Nowhere: the fighter only turns.
    RotatePath,
    /// Over the ground.
    Standard,
    /// Straight ahead.
    StraightPath,
    /// To the best one of several goals, of which each has its own cost.
    WeightedMultiGoal,
    /// To a place that is not known yet.
    Search(Search),
}

/// Where a path leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DestinationKind {
    /// To whatever the search finds.
    None,
    /// To a place.
    Location,
    /// To one of several places.
    Locations,
    /// To a thing, which can move.
    Ref,
    /// To one of several things.
    Refs,
    /// To somebody.
    Actor,
    /// To somebody, and it also matters where they look.
    FollowActor,
}

/// A kind of path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Kind {
    /// How it is walked.
    pub walk: Walk,
    /// What is asked for.
    pub ask: AskKind,
    /// Where it leads.
    pub destination: DestinationKind,
}

impl Walk {
    /// All ways to walk.
    pub const ALL: [Self; 4] = [
        Self { is_covered: false, is_shared: false },
        Self { is_covered: true, is_shared: false },
        Self { is_covered: false, is_shared: true },
        Self { is_covered: true, is_shared: true },
    ];

    fn number(self) -> u32 {
        let base = named(if self.is_covered { "CombatCoveredPath" } else { "CombatPath" });
        if self.is_shared { base ^ named("CombatSharedPath") } else { base }
    }
}

impl Search {
    /// The names of what ends the search, and of how steps are chosen, without what they have in common.
    fn names(self) -> (&'static str, &'static str) {
        const USUAL: &str = "Standard";
        match self {
            Self::AvoidThreat => ("AvoidThreat", USUAL),
            Self::Charge => ("Charge", "Charge"),
            Self::Distract => ("Distract", "Distract"),
            Self::FindAttackLocation => ("FindAttackLocation", USUAL),
            Self::FindCover => ("FindCover", USUAL),
            Self::FindFlankCover => ("FindFlankCover", USUAL),
            Self::FindTargetLocation => ("FindTargetLocation", USUAL),
            Self::FindValidLocation => ("FindValidLocation", USUAL),
            Self::Flank => ("Flank", "Flank"),
            Self::FlankDistant => ("FlankDistant", USUAL),
            Self::Flee => ("Flee", USUAL),
            Self::Follow => ("Follow", USUAL),
            Self::InvestigateLocation => ("InvestigateLocation", USUAL),
            Self::Retreat => ("Retreat", USUAL),
            Self::ReturnToCombatArea => ("ReturnToCombatArea", USUAL),
            Self::Search => ("Search", USUAL),
            Self::SearchWander => ("SearchWander", USUAL),
            Self::Withdraw => ("Withdraw", "Withdraw"),
        }
    }

    fn number(self) -> u32 {
        let (goal, steps) = self.names();
        named(&format!("CombatPathingGoalPolicy{goal}"))
            ^ named(&format!("CombatPathingSearchPolicy{steps}"))
            ^ named("CombatPathRequestGeneric")
    }
}

impl AskKind {
    fn number(self) -> u32 {
        let name = match self {
            // The original does not call it like the others.
            Self::Covered => return named("CoveredPath"),
            Self::Flight => "Flight",
            Self::FlyingAttack => "FlyingAttack",
            Self::Hover => "Hover",
            Self::Landing => "Landing",
            Self::MultiGoal => "MultiGoal",
            Self::Orbit => "Orbit",
            Self::RotatePath => "RotatePath",
            Self::Standard => "Standard",
            Self::StraightPath => "StraightPath",
            Self::WeightedMultiGoal => "WeightedMultiGoal",
            Self::Search(search) => return search.number(),
        };
        named(&format!("CombatPathRequest{name}"))
    }
}

impl DestinationKind {
    fn number(self) -> u32 {
        named(match self {
            Self::None => "CombatPathDestinationNone",
            Self::Location => "CombatPathDestinationLocation",
            Self::Locations => "CombatPathDestinationLocations",
            Self::Ref => "CombatPathDestinationRef",
            Self::Refs => "CombatPathDestinationRefs",
            Self::Actor => "CombatPathDestinationActor",
            Self::FollowActor => "CombatPathDestinationFollowActor",
        })
    }
}

/// What can be asked for together with each destination.
const PAIRS: [(AskKind, DestinationKind); 35] = {
    use AskKind::{
        Covered, Flight, FlyingAttack, Hover, Landing, MultiGoal, Orbit, RotatePath, Standard, StraightPath,
        WeightedMultiGoal,
    };
    use DestinationKind::{Actor, FollowActor, Location, Locations, None, Ref, Refs};
    [
        (Covered, None),
        (Flight, Actor),
        (Flight, Location),
        (Flight, Ref),
        (FlyingAttack, None),
        (Hover, None),
        (Landing, Location),
        (MultiGoal, Locations),
        (MultiGoal, Refs),
        (Orbit, Location),
        (RotatePath, Location),
        (Standard, Actor),
        (Standard, Location),
        (Standard, Ref),
        (StraightPath, Location),
        (WeightedMultiGoal, Locations),
        (WeightedMultiGoal, Refs),
        (AskKind::Search(Search::AvoidThreat), None),
        (AskKind::Search(Search::Charge), Actor),
        (AskKind::Search(Search::Distract), Actor),
        (AskKind::Search(Search::FindAttackLocation), Location),
        (AskKind::Search(Search::FindCover), None),
        (AskKind::Search(Search::FindFlankCover), None),
        (AskKind::Search(Search::FindTargetLocation), Actor),
        (AskKind::Search(Search::FindValidLocation), None),
        (AskKind::Search(Search::Flank), Actor),
        (AskKind::Search(Search::FlankDistant), Location),
        (AskKind::Search(Search::Flee), None),
        (AskKind::Search(Search::Follow), FollowActor),
        (AskKind::Search(Search::InvestigateLocation), Location),
        (AskKind::Search(Search::Retreat), None),
        (AskKind::Search(Search::ReturnToCombatArea), Location),
        (AskKind::Search(Search::Search), None),
        (AskKind::Search(Search::SearchWander), None),
        (AskKind::Search(Search::Withdraw), Location),
    ]
};

impl Kind {
    /// All kinds that saves can have.
    pub fn all() -> impl Iterator<Item = Self> {
        Walk::ALL.into_iter().flat_map(|walk| {
            iter::repeat(walk).zip(PAIRS).map(|(walk, (ask, destination))| Self { walk, ask, destination })
        })
    }

    /// What saves have for it. The order of the parts does not matter, as their numbers are combined with exclusive or.
    pub fn class(self) -> Class {
        Class(self.walk.number() ^ self.ask.number() ^ self.destination.number())
    }

    /// The kind with a number, if there is one.
    pub fn of_class(class: Class) -> Option<Self> {
        Self::all().find(|kind| kind.class() == class)
    }
}

fn named(name: &str) -> u32 {
    Class::named(name).0
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{AskKind, DestinationKind, Kind, Walk};

    #[test]
    fn all_kinds_have_numbers_of_their_own() {
        let classes: HashSet<u32> = Kind::all().map(|kind| kind.class().0).collect();
        assert_eq!(classes.len(), 140);
        assert!(Kind::all().all(|kind| Kind::of_class(kind.class()) == Some(kind)));
    }

    #[test]
    fn what_does_not_go_together_has_no_number() {
        let walk = Walk::default();
        let odd = Kind { walk, ask: AskKind::Hover, destination: DestinationKind::Actor };
        assert_eq!(Kind::of_class(odd.class()), None);
    }
}
