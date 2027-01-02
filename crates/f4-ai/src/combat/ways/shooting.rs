//! Searches for a place to fight from: one to shoot from, or behind cover.

use std::{collections::HashSet, f32::consts::PI, fmt::Debug};

use f4_core::{
    maths::{self, Sphere},
    settings::settings,
};
use f4_forms::navmesh::Place;
use f4_navigation::{Location, Meshes, PathBuilder, Reach, Stop, TriangleAt, place_around};
use glam::Vec3;

use super::{
    costs::{distance, distance_squared},
    goals::{Judged, Purpose, Verdict},
    kinds::Danger,
    search::Spot,
};
use crate::combat::questions::{
    directions::{aim_along, turned_right},
    ground::{Floor, RoomSettings, behind_edge},
};

/// How far away from somebody a fighter wants to be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    /// Where the other one is.
    pub target: Vec3,
    /// The distance that is not too close.
    pub least: f32,
    /// The distance that is not too far.
    pub most: f32,
}

impl Range {
    /// How much too close or too far a place is.
    fn missed_by(&self, place: Vec3) -> f32 {
        let squared = distance_squared(place, self.target);
        if squared < self.least * self.least {
            self.least - distance(place, self.target)
        } else if squared > self.most * self.most {
            distance(place, self.target) - self.most
        } else {
            0.0
        }
    }

    fn contains(&self, place: Vec3) -> bool {
        let squared = distance_squared(place, self.target);
        squared >= self.least * self.least && squared <= self.most * self.most
    }
}

/// The estimate for a place that could be an end, and is so much out of range: then rather look elsewhere first.
fn out_of_range(missed: f32, factor: f32, penalty: f32) -> f32 {
    if missed > 0.0 { missed * factor + penalty } else { missed }
}

settings! {
    /// How fighters look for a place to fight from.
    pub struct FightingPlaceSettings {
        /// So far from the start it has to be, or there is no point in going there.
        least_distance: f32 = Game("fCombatFindAttackLocationMinimumDistance", 16.0),
        /// Whoever is higher above their target than this goes to the edge of a ledge, to look over it.
        ledge: f32 = Game("fCombatFindAttackLocationLedgeHeight", 128.0),
        /// Places from which the target is in the same direction, to so many degrees, count as one.
        same_direction: f32 = Game("fCombatFindAttackLocationKeyAngle", 5.0),
        /// Factor for the distance by which a place to shoot from is out of range.
        outside: f32 = Game("fCombatFindAttackLocationGoalHeuristicOutsideRangeMult", 2.0),
        /// What it costs if such a place is out of range at all.
        outside_penalty: f32 = Game("fCombatFindAttackLocationGoalHeuristicOutsideRangePenalty", 1024.0),
        /// Factor for the distance by which cover is out of range.
        cover_outside: f32 = Game("fCombatCoverGoalHeuristicOutsideRangeMult", 2.0),
        /// What it costs if cover is out of range at all.
        cover_outside_penalty: f32 = Game("fCombatCoverGoalHeuristicOutsideRangePenalty", 1024.0),
        /// What each rank costs that cover is worse than the best.
        cover_rank: f32 = Game("fCombatCoverGoalHeuristicCoverRankMult", 32.0),
    }
}

/// Knows whether a fighter can hit somebody from elsewhere.
pub trait Aim: Debug {
    /// Whether nobody on the fighter's side is at the place or in the line of fire, and the fighter in nobody else's.
    fn is_free(&self, place: Vec3) -> bool;

    /// Whether the weapon reaches the target from there.
    fn reaches(&self, place: Vec3) -> bool;

    /// Whether somebody whose eyes are at a position sees the target.
    fn sees(&self, eyes: Vec3) -> bool;
}

/// Somebody who wants to shoot.
#[derive(Clone, Copy, Debug)]
pub struct Shooter<'a> {
    /// How far away from the target they would like to be. They look there first.
    pub range: Range,
    /// How far away they can be.
    pub possible_range: Range,
    /// Where they aim.
    pub aims_at: Vec3,
    /// What they can hit.
    pub aim: &'a dyn Aim,
    /// What is dangerous.
    pub danger: &'a dyn Danger,
    /// The ground, and how they walk there.
    pub ground: PathBuilder<'a>,
    /// Where they start.
    pub start: Vec3,
    /// The space that this is in.
    pub space: Place,
    /// How fast they are, in game units in a second.
    pub speed: f32,
    /// Where their eyes are, as seen from their feet when they look north.
    pub eyes: Vec3,
    /// When a place is good.
    pub settings: &'a FightingPlaceSettings,
    /// How much room they need.
    pub room: &'a RoomSettings,
}

impl Shooter<'_> {
    /// The place to stand on a triangle, if there is enough room. Whoever is high above the target goes to the ledge.
    fn place_on(&self, here: Location) -> Option<Location> {
        let meshes = self.ground.meshes;
        let walker = self.ground.walker;
        let is_high = here.position.z - self.range.target.z > self.settings.ledge;
        let ledge = is_high.then(|| meshes.exit(here, self.range.target)).flatten();
        let place = match ledge {
            Some((edge, position)) if behind_edge(meshes, edge, walker.moves).is_none() => {
                Location { position, ..here }
            }
            _ => here,
        };
        self.room.find(self, place, walker.radius, walker.moves)
    }

    /// Numbers for the direction in which a place is, as seen from the target. All that counts is whether two are the
    /// same.
    pub(super) fn direction_of(&self, place: Vec3) -> [i32; 2] {
        let aim = aim_along(place - self.aims_at);
        let steps = 1.0 / self.settings.same_direction;
        // One bit less than what `to_degrees` takes, and it can decide at the edge of a step.
        let degrees = 180.0 / PI;
        [aim.x, aim.y].map(|angle| (angle * degrees * steps) as i32)
    }

    fn eyes_at(&self, place: Vec3) -> Vec3 {
        let heading = maths::raw_heading(self.aims_at - place).unwrap_or_default();
        place + turned_right(self.eyes, heading)
    }
}

impl Floor for Shooter<'_> {
    fn meshes(&self) -> &Meshes {
        self.ground.meshes
    }

    fn triangle_at(&self, position: Vec3, reach: &Reach) -> Option<TriangleAt> {
        let mut stop = Stop::at(position, place_around(position, self.space));
        self.ground.find_mesh(&mut stop, reach);
        self.ground.triangle_of(&stop)
    }

    fn water_height(&self, place: Vec3) -> f32 {
        self.ground.surroundings.water_height(place, place_around(place, self.space))
    }
}

/// Looks for a place to shoot from.
#[derive(Clone, Debug)]
pub struct Shoot<'a> {
    shooter: Shooter<'a>,
    /// The directions from which it has looked at the target. A look takes a while, and the next place in the same one
    /// would be no better.
    directions: HashSet<[i32; 2]>,
    found: Option<Vec3>,
}

impl<'a> Shoot<'a> {
    /// The search for somebody.
    pub fn new(shooter: Shooter<'a>) -> Self {
        Self { shooter, directions: HashSet::new(), found: None }
    }

    /// Looks closely at a place: whether the fighter gets there in one piece, and can hit the target from there.
    fn looks_good(&mut self, spot: &Spot) -> Option<Vec3> {
        let shooter = self.shooter;
        let place = shooter.place_on(spot.place)?.position;
        let direction = shooter.direction_of(place);
        let body = Sphere { center: place, radius: shooter.ground.walker.radius };
        if self.directions.contains(&direction)
            || !shooter.aim.is_free(place)
            || shooter.danger.threatens(body, spot.walked / shooter.speed)
        {
            return None;
        }
        self.directions.insert(direction);
        (shooter.aim.reaches(place) && shooter.aim.sees(shooter.eyes_at(place))).then_some(place)
    }
}

impl Purpose for Shoot<'_> {
    fn begin(&mut self) {
        self.directions.clear();
        self.found = None;
    }

    fn rest(&self, spot: &Spot) -> f32 {
        self.shooter.range.missed_by(spot.place.position)
    }

    fn rest_at_end(&self, _: &Spot, rest: f32) -> f32 {
        out_of_range(rest, self.shooter.settings.outside, self.shooter.settings.outside_penalty)
    }

    fn judge(&mut self, judged: &Judged<'_>, _: &mut Vec<(Vec3, u16)>) -> Verdict {
        let Judged { spot, is_start, .. } = *judged;
        if spot.stage == 0 {
            let least = self.shooter.settings.least_distance;
            let is_away = distance_squared(spot.place.position, self.shooter.start) > least * least;
            let is_possible = !is_start && is_away && self.shooter.possible_range.contains(spot.place.position);
            return if is_possible { Verdict::LookCloser(None) } else { Verdict::GoOn };
        }
        if spot.stage > 1 {
            return Verdict::GoOn;
        }
        match self.looks_good(spot) {
            Some(place) => {
                self.found = Some(place);
                Verdict::Arrived
            }
            None => Verdict::GoOn,
        }
    }

    fn end(&self) -> Option<Vec3> {
        self.found
    }
}

/// A place behind cover.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Covered {
    /// Where to stand.
    pub place: Vec3,
    /// How good it is there, up to 6.
    pub rank: u32,
}

/// Knows where there is cover.
pub trait Covers: Debug {
    /// Gives up the place that it has found. The way there was too narrow, so there is another search.
    fn begin(&mut self) {}

    /// Whether a triangle has edges behind which one could take cover.
    fn has_cover(&self, spot: &Spot) -> bool;

    /// The places behind these edges.
    fn places(&mut self, spot: &Spot) -> Vec<Covered>;

    /// Whether the fighter can take cover at such a place. `number` counts all that [`Self::places`] gave for this
    /// search.
    fn is_good(&mut self, number: usize, spot: &Spot) -> bool;

    /// Where somebody stands at the place that was good, if that is not where [`Self::places`] had it.
    fn stands_at(&self) -> Option<Vec3> {
        None
    }
}

/// Looks for cover.
#[derive(Debug)]
pub struct TakeCover<'a> {
    range: Range,
    covers: &'a mut dyn Covers,
    settings: &'a FightingPlaceSettings,
    ranks: Vec<u32>,
}

impl<'a> TakeCover<'a> {
    /// The search for somebody who wants to be so far away from whom they take cover from.
    pub fn new(range: Range, covers: &'a mut dyn Covers, settings: &'a FightingPlaceSettings) -> Self {
        Self { range, covers, settings, ranks: Vec::new() }
    }
}

impl Purpose for TakeCover<'_> {
    fn begin(&mut self) {
        self.covers.begin();
    }

    fn rest(&self, spot: &Spot) -> f32 {
        self.range.missed_by(spot.place.position)
    }

    fn rest_at_end(&self, spot: &Spot, rest: f32) -> f32 {
        /// The best rank.
        const BEST: u32 = 6;
        match spot.stage {
            0 => rest,
            1 => {
                let &FightingPlaceSettings { cover_outside, cover_outside_penalty, cover_rank, .. } = self.settings;
                let rank = self.ranks.get(usize::from(spot.label)).copied().unwrap_or_default();
                let worse = BEST.wrapping_sub(rank) as f32 * cover_rank;
                out_of_range(self.range.missed_by(spot.place.position), cover_outside, cover_outside_penalty) + worse
            }
            _ => 0.0,
        }
    }

    fn end(&self) -> Option<Vec3> {
        self.covers.stands_at()
    }

    fn judge(&mut self, judged: &Judged<'_>, ends: &mut Vec<(Vec3, u16)>) -> Verdict {
        let spot = judged.spot;
        match spot.stage {
            0 if self.covers.has_cover(spot) => Verdict::LookCloser(None),
            1 => {
                for Covered { place, rank } in self.covers.places(spot) {
                    // The original has as many bits for the number.
                    ends.push((place, self.ranks.len() as u16));
                    self.ranks.push(rank);
                }
                Verdict::GoOn
            }
            2 if self.covers.is_good(usize::from(spot.label), spot) => Verdict::Arrived,
            _ => Verdict::GoOn,
        }
    }
}
