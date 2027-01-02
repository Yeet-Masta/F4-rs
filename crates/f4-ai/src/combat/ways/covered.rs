//! Ways from cover to cover: along a path that is known, but with a stop behind cover that is close to it.

use std::f32::consts::FRAC_PI_4;

use f4_core::{
    maths::{self, Sphere},
    settings::settings,
};
use f4_navigation::{Location, PathPoint};
use glam::Vec3;

use super::{
    costs::{Leg, distance, distance_squared},
    goals::Manner,
    kinds::short_turn,
    shooting::{Covers, Range},
};
use crate::combat::{
    formulas::stretch,
    shapes::{Cone, Group, Segment, Shape, Solid},
};

settings! {
    /// Where somebody looks for cover along a path.
    pub struct CoveredWaySettings {
        /// How far from the path cover can be.
        radius: f32 = Game("fCombatCoveredPathCoverSearchRadius", 512.0),
        /// The same at the start, for somebody who is going already.
        radius_while_going: f32 = Game("fCombatCoveredPathCoverSearchRadiusStartMin", 32.0),
        /// The same for everybody else.
        radius_at_start: f32 = Game("fCombatCoveredPathCoverSearchRadiusStartMax", 128.0),
        /// The same at the end.
        radius_at_end: f32 = Game("fCombatCoveredPathCoverSearchRadiusEnd", 128.0),
        /// So far away from both ends the radius is the full one.
        taper: f32 = Game("fCombatCoveredPathCoverSearchRadiusTaperDistance", 768.0),
        /// How much farther from the path than cover the way there can be.
        way_around: f32 = Game("fCombatCoveredPathPathSearchRadiusOffset", 128.0),
        /// How far back cover can be that is behind the fighter.
        back: f32 = Game("fCombatCoveredPathSearchStartDistance", 128.0),
        /// Cover is at least this far away from the end of a part of the path.
        before_end: f32 = Game("fCombatCoveredPathSearchEndDistance", 64.0),
        /// A part in which there is less room than this is not worth a look.
        least_room: f32 = Game("fCombatCoveredPathSearchMinDistance", 32.0),
        /// An enemy whom nobody sees is thought to be this far behind the next corner.
        enemy_behind_corner: f32 = Game("fCombatCoveredPathThreatLocationOffsetMin", 64.0),
        /// The same if the path goes on about straight.
        enemy_ahead: f32 = Game("fCombatCoveredPathThreatLocationOffsetMax", 1024.0),
        /// Up to this angle in degrees it does.
        straight: f32 = Game("fCombatCoveredPathThreatLocationAngleThreshold", 30.0),
        /// Cover is not closer than this to the start, for somebody who is going already.
        least_while_going: f32 = Game("fCombatCoveredPathAdvanceCheckDistance", 128.0),
        /// The same for everybody else.
        least_at_start: f32 = Game("fCombatCoveredPathAdvancePathCheckDistance", 32.0),
        /// After so much of a part of the path, nobody turns back.
        turns_back: f32 = Game("fCombatCoveredPathBacktrackDistance", 64.0),
        /// The angle in degrees from which on it is turning back.
        turn: f32 = Game("fCombatCoveredPathBacktrackAngle", 120.0),
    }
}

/// A path along which somebody goes from cover to cover.
#[derive(Clone, Copy, Debug)]
pub struct AlongPath<'a> {
    /// Its points.
    pub points: &'a [PathPoint],
    /// How far they want to get along it before they take cover again.
    pub advance: f32,
    /// How far from its end they want to stop.
    pub stop: f32,
    /// The compass heading in which they are going, if they are.
    pub heading: Option<f32>,
}

/// Knows where there is cover along a path.
pub trait CoversAlongPath: Covers {
    /// From whom the fighter takes cover, and how far away from them they want to be.
    fn range(&self) -> Range;

    /// Whether nobody knows where the enemy is.
    fn is_enemy_lost(&self) -> bool;

    /// Takes cover from an enemy who is somewhere else.
    fn expect_enemy(&mut self, place: Vec3);

    /// From now on, looks for cover only where all these shapes allow it. Forgets what it has come to.
    fn look_in(&mut self, area: Group);
}

/// Goes along a part of a path, and does not turn back.
#[derive(Clone, Copy, Debug)]
pub struct KeepOn<'a> {
    /// Where this part begins.
    pub start: Vec3,
    /// The compass heading in which it leads.
    pub heading: f32,
    /// When somebody turns back.
    pub settings: &'a CoveredWaySettings,
}

impl Manner for KeepOn<'_> {
    fn price(&self, leg: &Leg<'_>, usual: f32) -> f32 {
        let (from, to) = (leg.from.place.position, leg.to.place.position);
        let least = self.settings.turns_back;
        let turns_back = || {
            maths::heading(to - from)
                .is_some_and(|heading| short_turn(heading, self.heading) > self.settings.turn.to_radians())
        };
        if distance_squared(from, self.start) > least * least && turns_back() { f32::MAX } else { usual }
    }
}

/// A part of a path, between two of its points.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Part {
    direction: Vec3,
    length: f32,
}

impl Part {
    fn heading(&self) -> Option<f32> {
        maths::heading(self.direction)
    }
}

/// A part of a path on the map, and what comes before it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Leading {
    /// The number of the part, which is that of the point where it begins.
    pub(super) number: usize,
    /// The compass heading in which it leads.
    pub(super) heading: f32,
    /// How far it is there from the start.
    walked: f32,
}

/// Where somebody looks for cover beside a part of a path.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Window {
    /// Where the way there can go.
    pub(super) way: Shape,
    /// Where the cover can be.
    pub(super) cover: Group,
    /// Where an enemy could be whom nobody sees.
    pub(super) ahead: Vec3,
}

/// Finds out along which part of a path the next cover should be.
#[derive(Debug)]
pub(super) struct Advance<'a> {
    along: &'a AlongPath<'a>,
    settings: &'a CoveredWaySettings,
    parts: Vec<Part>,
    /// The first part that is not straight up or down.
    first: Option<usize>,
    /// How far it is to the start of the path, and to its end.
    to_path: f32,
    to_end: f32,
    /// How far the fighter should get. A turn on the way makes it less.
    goal: f32,
}

impl<'a> Advance<'a> {
    /// For somebody who is at a place. Gives nothing for a path without points.
    pub(super) fn new(along: &'a AlongPath<'a>, place: Vec3, settings: &'a CoveredWaySettings) -> Option<Self> {
        let to_path = distance(place, along.points.first()?.position);
        let part = |ends: &[PathPoint]| {
            let way = ends[1].position - ends[0].position;
            let direction = maths::direction(way);
            Part { direction, length: if direction == Vec3::ZERO { 0.0 } else { way.length() } }
        };
        let parts: Vec<_> = along.points.windows(2).map(part).collect();
        let first = parts.iter().position(|part| part.heading().is_some());
        let to_end = parts.iter().fold(to_path, |sum, part| sum + part.length);
        Some(Self { along, settings, parts, first, to_path, to_end, goal: along.advance })
    }

    /// All parts that are not straight up or down.
    pub(super) fn leading(&self) -> Vec<Leading> {
        let mut walked = self.to_path;
        let mut leading = Vec::new();
        for (number, part) in self.parts.iter().enumerate() {
            leading.extend(part.heading().map(|heading| Leading { number, heading, walked }));
            walked += part.length;
        }
        leading
    }

    /// Cover is not closer than this to the start of the path.
    fn least(&self) -> f32 {
        if self.along.heading.is_some() { self.settings.least_while_going } else { self.settings.least_at_start }
    }

    /// Whoever turns on the way takes cover before that.
    fn stop_before_turn(&mut self, leading: &Leading) {
        let &Leading { number, heading, walked } = leading;
        let Some(first) = self.first.filter(|&first| number > first) else { return };
        if walked >= self.goal || walked <= self.least() {
            return;
        }
        let before = self.along.heading.or_else(|| self.parts[first].heading()).unwrap_or_default();
        if short_turn(before, heading) > FRAC_PI_4 {
            self.goal = (walked - self.settings.back).max(walked.min(self.settings.back));
        }
    }

    /// Where there could be cover along a part that is between two places on meshes. Nothing if it is too close to the enemy,
    /// or too short.
    pub(super) fn window(&mut self, leading: &Leading, ends: [Location; 2], range: &Range) -> Option<Window> {
        self.stop_before_turn(leading);
        let [start, end] = ends.map(|end| end.position);
        let is_close = |place: Vec3| distance_squared(place, range.target) < range.least * range.least;
        if range.least > 0.0 && is_close(start) && is_close(end) {
            return None;
        }
        let (settings, goal) = (self.settings, self.goal);
        let &Leading { number, walked, .. } = leading;
        let Part { direction, length } = self.parts[number];
        let left = self.to_end - walked;
        let left_after = left - length;
        let before_end = (self.along.stop - left_after).max(settings.before_end);
        if length + walked < before_end + goal + settings.least_room {
            return None;
        }
        let radii = {
            let is_going = self.along.heading.is_some() && number == 0;
            let least = if is_going { settings.radius_while_going } else { settings.radius_at_start };
            let first = (((goal - walked) - least).max(0.0) + walked).min(left);
            let last = (length + walked).min(left_after + (before_end - settings.radius_at_end).max(0.0));
            let radius = |place, least| stretch(place, [0.0, settings.taper], [least, settings.radius]);
            [radius(first, least), radius(last, settings.radius_at_end)]
        };
        let cone = |start, end, [start_radius, end_radius]: [f32; 2]| {
            Shape::from(Solid::Cone(Cone { segment: Segment::between(start, end), start_radius, end_radius }))
        };
        let mut cover = Group::default();
        let from = if walked < goal { goal - walked } else { -(walked - goal).min(settings.back) };
        cover.add(0, cone(start + direction * from, end - direction * before_end, radii), false);
        let center = self.along.points[0].position;
        cover.add(0, Solid::Ball(Sphere { center, radius: self.least() }).into(), true);
        Some(Window {
            way: cone(start - direction * settings.back, end, radii.map(|radius| settings.way_around + radius)),
            cover,
            ahead: end + self.ahead(leading),
        })
    }

    /// How far beyond the end of a part an enemy could be.
    fn ahead(&self, leading: &Leading) -> Vec3 {
        let settings = self.settings;
        let is_straight = |next: &&Part| {
            next.heading().is_some_and(|next| short_turn(leading.heading, next) < settings.straight.to_radians())
        };
        match self.parts.get(leading.number + 1).filter(is_straight) {
            Some(next) => next.direction * settings.enemy_ahead,
            None => self.parts[leading.number].direction * settings.enemy_behind_corner,
        }
    }
}
