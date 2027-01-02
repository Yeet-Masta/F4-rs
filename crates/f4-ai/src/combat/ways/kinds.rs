//! Kinds of searches: who gets away, and who gets around somebody.

use std::{
    f32::consts::{PI, TAU},
    fmt::Debug,
};

use f4_core::{
    maths::{self, Sphere},
    settings::settings,
};
use f4_navigation::{Meshes, Moves, Surface};
use f4_world::{ReferenceKey, time::Clock};
use glam::Vec3;

use super::{
    costs::{Leg, distance, distance_squared},
    goals::{Judged, Manner, Purpose, Verdict},
    search::Spot,
};
use crate::combat::{
    shapes::Solid,
    threat::{ThreatSettings, Threats, score},
};

/// Knows what somebody is afraid of.
pub trait Danger: Debug {
    /// Whether they would be in danger if they came to a place after so many seconds.
    fn threatens(&self, place: Sphere, seconds: f32) -> bool;

    /// How bad it is at a place now and within some seconds, in parts of their health.
    fn score(&self, place: Sphere, seconds: f32) -> f32;
}

/// The [`Danger`] that comes from the threats that somebody knows of.
#[derive(Clone, Copy, Debug)]
pub struct Known<'a> {
    /// The threats.
    pub threats: &'a Threats,
    /// Who is afraid.
    pub person: ReferenceKey,
    /// Their health.
    pub health: f32,
    /// When threats count.
    pub settings: &'a ThreatSettings,
    /// What time it is.
    pub clock: Clock,
}

impl Danger for Known<'_> {
    fn threatens(&self, place: Sphere, seconds: f32) -> bool {
        self.threats.threaten_place(self.person, place, seconds, self.settings, self.clock)
    }

    fn score(&self, place: Sphere, seconds: f32) -> f32 {
        let shape = Solid::Ball(place).into();
        score(&self.threats.reaching(self.person, &shape, [0.0, seconds], self.settings, self.clock), self.health)
    }
}

/// Keeps so far away from a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeepAway {
    /// The place.
    pub from: Vec3,
    /// The distance that is far enough.
    pub distance: f32,
}

impl KeepAway {
    fn is_far_enough(&self, place: Vec3) -> bool {
        distance_squared(self.from, place) >= self.distance * self.distance
    }
}

impl Purpose for KeepAway {
    fn rest(&self, spot: &Spot) -> f32 {
        let place = spot.place.position;
        if self.is_far_enough(place) { 0.0 } else { self.distance - distance(place, self.from) }
    }

    fn judge(&mut self, judged: &Judged<'_>, _: &mut Vec<(Vec3, u16)>) -> Verdict {
        if self.is_far_enough(judged.spot.place.position) { Verdict::Arrived } else { Verdict::GoOn }
    }
}

/// Flees from a place to another one that is safe when one gets there.
#[derive(Clone, Copy, Debug)]
pub struct Flee<'a> {
    /// What to flee from, and how far.
    pub away: KeepAway,
    /// What else is dangerous.
    pub danger: &'a dyn Danger,
    /// The meshes. Whoever can walk does not stop in water.
    pub meshes: &'a Meshes,
    /// How the fighter gets ahead.
    pub moves: Moves,
    /// Half of their width.
    pub radius: f32,
    /// How fast they are, in game units in a second.
    pub speed: f32,
}

impl Purpose for Flee<'_> {
    fn rest(&self, spot: &Spot) -> f32 {
        self.away.rest(spot)
    }

    fn judge(&mut self, judged: &Judged<'_>, _: &mut Vec<(Vec3, u16)>) -> Verdict {
        let Spot { place, walked, .. } = *judged.spot;
        let is_wet = || self.moves.contains(Moves::WALK) && self.meshes.surface(place.at).contains(Surface::WATER);
        let body = Sphere { center: place.position, radius: self.radius };
        let is_good =
            self.away.is_far_enough(place.position) && !is_wet() && !self.danger.threatens(body, walked / self.speed);
        if is_good { Verdict::Arrived } else { Verdict::GoOn }
    }
}

settings! {
    /// When somebody has got away.
    pub struct EscapeSettings {
        /// A place is good if threats are only this part as bad there.
        enough: f32 = Game("fCombatAvoidThreatThreatScorePercentage", 0.5),
        /// How many seconds ahead threats count.
        seconds: f32 = Game("fCombatAvoidThreatCalculateThreatScoreTime", 2.0),
        /// Whoever draws back before another charge goes at least so far.
        least_distance: f32 = Game("fCombatChargingWithdrawMinDistance", 128.0),
        /// Turns by up to so many degrees cost nothing for them.
        free_turn: f32 = Game("fCombatChargingWithdrawTurnTolerance", 30.0),
        /// Factor for the cost of going the opposite way. Smaller turns cost less.
        turning_back: f32 = Game("fCombatChargingWithdrawTurnCostMult", 4.0),
    }
}

/// Gets out of danger: to the closest place where threats are much less bad.
#[derive(Clone, Copy, Debug)]
pub struct LeaveDanger<'a> {
    /// What is dangerous.
    pub danger: &'a dyn Danger,
    /// How bad it is where the fighter is now.
    pub score_now: f32,
    /// Half of their width.
    pub radius: f32,
    /// When a place is good enough.
    pub settings: &'a EscapeSettings,
}

impl Purpose for LeaveDanger<'_> {
    fn rest(&self, _: &Spot) -> f32 {
        0.0
    }

    fn judge(&mut self, judged: &Judged<'_>, _: &mut Vec<(Vec3, u16)>) -> Verdict {
        let body = Sphere { center: judged.spot.place.position, radius: self.radius };
        let score = self.danger.score(body, self.settings.seconds);
        if self.settings.enough * self.score_now > score { Verdict::Arrived } else { Verdict::GoOn }
    }
}

/// Draws back from somebody, to charge at them once more.
#[derive(Clone, Copy, Debug)]
pub struct DrawBack<'a> {
    /// Where the fighter starts.
    pub start: Vec3,
    /// Whom they draw back from, and how far.
    pub away: KeepAway,
    /// How far they go at least.
    pub settings: &'a EscapeSettings,
}

impl Purpose for DrawBack<'_> {
    fn rest(&self, _: &Spot) -> f32 {
        0.0
    }

    fn judge(&mut self, judged: &Judged<'_>, _: &mut Vec<(Vec3, u16)>) -> Verdict {
        let place = judged.spot.place.position;
        let KeepAway { from, distance } = self.away;
        let least = self.settings.least_distance;
        let is_far =
            distance_squared(place, from) > distance * distance && distance_squared(place, self.start) > least * least;
        if is_far { Verdict::Arrived } else { Verdict::GoOn }
    }
}

/// Goes on in about the same direction, as turning costs more.
#[derive(Clone, Copy, Debug)]
pub struct KeepHeading<'a> {
    /// The compass heading in which the fighter goes.
    pub heading: f32,
    /// What turns cost.
    pub settings: &'a EscapeSettings,
}

impl Manner for KeepHeading<'_> {
    fn price(&self, leg: &Leg<'_>, usual: f32) -> f32 {
        let free = self.settings.free_turn.to_radians();
        let way = leg.to.place.position - leg.from.place.position;
        let turn = short_turn(maths::heading(way).unwrap_or_default(), self.heading) - free;
        if turn > 0.0 { usual * (turn / (PI - free) * (self.settings.turning_back - 1.0) + 1.0) } else { usual }
    }
}

/// The angle between two headings, the short way around.
pub(super) fn short_turn(from: f32, to: f32) -> f32 {
    let turn = to - from;
    if turn > PI {
        (TAU - turn).abs()
    } else if turn > -PI {
        turn.abs()
    } else {
        (turn + TAU).abs()
    }
}

/// Gets behind somebody from far away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GetBehind {
    /// Where the fighter starts. Behind is on the other side.
    pub start: Vec3,
    /// Whom they get behind, and how far away from them they stay.
    pub away: KeepAway,
}

impl Purpose for GetBehind {
    fn rest(&self, _: &Spot) -> f32 {
        0.0
    }

    fn judge(&mut self, judged: &Judged<'_>, _: &mut Vec<(Vec3, u16)>) -> Verdict {
        let KeepAway { from, distance } = self.away;
        let (here, there) = (judged.spot.place.position - from, self.start - from);
        let is_far = distance_squared(judged.spot.place.position, from) > distance * distance;
        let along = here.y * there.y + here.x * there.x + here.z * there.z;
        if is_far && along < 0.0 { Verdict::Arrived } else { Verdict::GoOn }
    }
}
