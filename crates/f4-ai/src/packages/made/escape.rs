//! Somebody flees because the game tells them to.

use f4_core::settings;
use f4_forms::{
    Link,
    package::{PackagePlace, PackageTarget, PlaceChoice, TargetChoice},
};
use f4_navigation::{Hazard, HazardKind};
use f4_world::{
    ReferenceKey,
    time::{Clock, TimeStamp},
};
use glam::Vec3;

use crate::packages::{
    inputs::older::Older,
    places::{Kind, Presence, Surroundings},
    tree::guard::{Others, distance_squared, there},
};

settings! {
    /// When people feel safe again.
    pub struct Safety {
        /// Somebody from whom they flee in a fight is forgotten if they were not noticed for so many seconds.
        memory: f32 = Game("fFleeIsSafeTimer", 30.0),
    }
}

/// What somebody remembers who flees.
#[derive(Clone, Debug, PartialEq)]
pub struct Escape {
    /// From whom or what they flee. Nobody is in it twice.
    pub avoided: Vec<ReferenceKey>,
    /// A position that only saves have. Nothing in the original reads or changes it.
    pub unused_position: Vec3,
    /// For how many seconds they have been safe. It is below zero as long as they never were.
    pub safe_seconds: f32,
    /// The door through which they flee.
    pub door: Option<ReferenceKey>,
    /// To whom or what they flee.
    pub refuge: Option<ReferenceKey>,
    /// Whether they look for a place themselves. If not, the package says it.
    pub finds_own_goal: bool,
    /// Whether they flee from a fight. Then only people count, and only as long as they are noticed.
    pub is_from_fight: bool,
    /// Whether they have got away.
    pub has_escaped: bool,
    /// Whether they know from whom they flee.
    pub knows_danger: bool,
    /// Whether they ride.
    pub rides: bool,
}

impl Default for Escape {
    fn default() -> Self {
        Self {
            avoided: Vec::new(),
            unused_position: Vec3::ZERO,
            safe_seconds: -1.0,
            door: None,
            refuge: None,
            finds_own_goal: true,
            is_from_fight: true,
            has_escaped: false,
            knows_danger: false,
            rides: false,
        }
    }
}

/// What somebody who flees has to know of others.
pub trait Hunted: Others {
    /// Asks for a look at somebody, and gives when they were last noticed, if they are known at all.
    fn last_noticed(&mut self, person: ReferenceKey) -> Option<TimeStamp>;

    /// Whether the player fights.
    fn is_player_in_fight(&self) -> bool;

    /// The time now.
    fn clock(&self) -> Clock;
}

impl Escape {
    /// Flees from somebody else too.
    pub fn add(&mut self, danger: ReferenceKey) {
        if !self.avoided.contains(&danger) {
            self.avoided.push(danger);
        }
    }

    /// Does not flee from somebody any more, as when they give up. `package` is what they do it for, which is about
    /// another one then.
    pub fn remove(&mut self, danger: ReferenceKey, package: &mut Older, world: &impl Surroundings) {
        self.avoided.retain(|&other| other != danger);
        if is_about(package, danger, world) {
            self.turn_to_next(package, world);
        }
        if self.refuge == Some(danger) {
            self.refuge = None;
        }
    }

    /// Takes out everybody who is no danger any more: who is gone or dead and, if they flee from a fight, who was not
    /// noticed for a while.
    pub fn forget_harmless(&mut self, world: &mut impl Hunted, safety: &Safety) {
        let clock = world.clock();
        self.avoided.retain(|&danger| {
            let Some(presence) = world.presence(danger) else { return false };
            if world.is_dead(danger) || presence.is_absent {
                return false;
            }
            !self.is_from_fight
                || presence.kind == Kind::Actor
                    && world.last_noticed(danger).is_none_or(|noticed| noticed.elapsed(clock) <= safety.memory)
        });
    }

    /// Whether there is no reason left to flee. Who flees only from the player feels safe once the player stops to
    /// fight, and who flees from nobody but their refuge has nothing to do either.
    pub fn is_pointless(&self, world: &impl Hunted) -> bool {
        match *self.avoided {
            [] => true,
            [danger] if self.is_from_fight => match there(Some(danger), world) {
                Some(_) => danger == world.player() && !world.is_player_in_fight(),
                None => true,
            },
            [danger] => {
                let is_there = |reference| there(reference, world).map(|(reference, _)| reference);
                is_there(Some(danger)) == is_there(self.refuge)
            }
            _ => false,
        }
    }

    /// Who is closest to somebody, if anybody is in the same space.
    ///
    /// Who is dead or absent is taken out, and the package is about the next one then. Nobody counts if the package
    /// says where to flee.
    pub fn closest(&mut self, fleeing: ReferenceKey, package: &mut Older, world: &impl Others) -> Option<ReferenceKey> {
        let (_, person) = there(Some(fleeing), world)?;
        if !self.finds_own_goal {
            return None;
        }
        let (mut closest, mut least) = (None, f32::MAX);
        let mut is_about_other = false;
        self.avoided.retain(|&danger| {
            let Some(presence) = present(danger, world) else {
                is_about_other |= is_about(package, danger, world);
                return false;
            };
            // From the danger to the person: it is the person who must not be absent.
            if let Some(distance) = distance_squared(&presence, &person, world).filter(|&distance| distance < least) {
                (closest, least) = (Some(danger), distance);
            }
            true
        });
        if is_about_other {
            self.turn_to_next(package, world);
        }
        closest
    }

    /// What a way out has to keep away from: everybody from whom they flee. Who is dead or absent is taken out.
    pub fn hazards(&mut self, package: &Older, world: &impl Others) -> Vec<Hazard> {
        const LEAST_RADIUS: f32 = 256.0;
        /// How far to keep away if the package is about nobody.
        const USUAL_RADIUS: f32 = 512.0;
        const LEAST_COST: f32 = 100.0;

        let radius = package.target.map_or(USUAL_RADIUS, |target| (target.value as f32).max(LEAST_RADIUS));
        let mut hazards = Vec::new();
        self.avoided.retain(|&danger| {
            let Some(presence) = present(danger, world) else { return false };
            let cost = (radius * radius).max(LEAST_COST);
            hazards.push(Hazard { position: presence.position, radius, cost, kind: HazardKind::Sphere });
            true
        });
        hazards
    }

    /// Makes the package about the first one from whom they still flee, or about nobody.
    fn turn_to_next(&self, package: &mut Older, world: &impl Surroundings) {
        let next = self.avoided.first().and_then(|&next| world.id(next)).map(Link::new);
        if let Some(PackageTarget { who: TargetChoice::Reference(target), .. }) = &mut package.target {
            *target = next;
        }
        if let Some(PackagePlace { at, .. }) = &mut package.place {
            *at = PlaceChoice::Reference(next);
        }
    }
}

/// Whether a package is about somebody. If both are gone, they are taken for the same.
fn is_about(package: &Older, danger: ReferenceKey, world: &impl Surroundings) -> bool {
    let Some(PackageTarget { who: TargetChoice::Reference(Some(target)), .. }) = package.target else { return false };
    world.reference(target.id).map_or_else(|| world.presence(danger).is_none(), |target| target == danger)
}

/// What is known of somebody who is a danger still.
fn present(danger: ReferenceKey, world: &impl Others) -> Option<Presence> {
    world.presence(danger).filter(|presence| !presence.is_absent && !world.is_dead(danger))
}
