//! Whether a fighter should go somewhere.

use bitflags::bitflags;
use f4_core::{random::Random, settings::settings};
use glam::Vec3;

bitflags! {
    /// What matters about a place where a fighter wants to go.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct PlaceChecks: u32 {
        /// There must be no danger when they come there.
        const NO_THREATS = 1;
        /// Nobody may aim at it.
        const NO_LINE_OF_FIRE = 1 << 1;
        /// They must not be in the way of their friends there.
        const NO_ALLY_LINE_OF_FIRE = 1 << 2;
        /// They must be able to aim from there.
        const AIM = 1 << 3;
        /// What they aim at must be within reach of their weapon.
        const RANGE = 1 << 4;
        /// They stay near those of their group who are near them.
        const CLUSTER = 1 << 5;
        /// The first good place on the way counts, and not the last.
        const FROM_START = 1 << 31;
    }
}

/// Answers what matters about a place. Only what is asked for is worked out.
pub trait PlaceJudge {
    /// Whether somebody aims at it.
    fn is_in_line_of_fire(&self, place: Vec3) -> bool;
    /// Whether a friend shoots past it.
    fn is_in_ally_line_of_fire(&self, place: Vec3) -> bool;
    /// Whether there will be a danger in so many seconds.
    fn is_threatened(&self, place: Vec3, seconds: f32) -> bool;
    /// Whether the fighter can aim from there, standing upright.
    fn can_aim_from(&self, place: Vec3) -> bool;
    /// Where the fighter aims, if anywhere, and how far the weapon reaches.
    fn aim(&self) -> Option<(Vec3, f32)>;
    /// Cuts a way off where it leaves the area in which the fighter stays. Says whether it did.
    fn cut_at_area(&self, start: Vec3, end: &mut Vec3) -> bool;
    /// Cuts a way off where it leaves those of the group who are near. Says whether it did.
    fn cut_at_cluster(&self, start: Vec3, end: &mut Vec3) -> bool;
    /// Cuts a way off where the fighter can go no farther straight ahead. Says whether enough of it is left.
    fn cut_at_obstacle(&self, start: Vec3, end: &mut Vec3, speed: f32, min_distance: f32) -> bool;
    /// How high the ground is at a place.
    fn ground(&self, place: Vec3) -> Option<f32>;
}

impl PlaceChecks {
    /// Whether a place is good that the fighter reaches after so many seconds.
    pub fn allow(self, place: Vec3, seconds: f32, judge: &impl PlaceJudge) -> bool {
        let is_out_of_range = || judge.aim().is_some_and(|(aim, range)| (place - aim).length_squared() > range * range);
        !(self.contains(Self::RANGE) && is_out_of_range()
            || self.contains(Self::NO_LINE_OF_FIRE) && judge.is_in_line_of_fire(place)
            || self.contains(Self::NO_ALLY_LINE_OF_FIRE) && judge.is_in_ally_line_of_fire(place)
            || self.contains(Self::NO_THREATS) && judge.is_threatened(place, seconds)
            || self.contains(Self::AIM) && !judge.can_aim_from(place))
    }
}

settings! {
    /// Where somebody stops who goes straight ahead.
    pub struct StraightPathSettings {
        /// The distance between two places that are looked at.
        interval: f32 = Game("fCombatPathingStraightPathIntervalDistance", 32.0),
        /// How many places are looked at at most.
        max_count: i32 = Game("iCombatPathingStraightPathIntervalMaxCount", 4),
    }
}

/// A way straight ahead.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StraightPath {
    /// Where it begins.
    pub start: Vec3,
    /// Where it should end.
    pub end: Vec3,
    /// How fast the fighter is.
    pub speed: f32,
    /// How far the fighter has to go at least. If this is negative, they have to go all the way.
    pub min_distance: f32,
}

impl StraightPath {
    /// Where the fighter can go: to the end if it is good, or else to a good place on the way.
    pub fn goal(&self, checks: PlaceChecks, settings: &StraightPathSettings, judge: &impl PlaceJudge) -> Option<Vec3> {
        /// Shorter ways have no direction.
        const SMALLEST: f32 = 1e-6;

        let Self { start, mut end, speed, min_distance } = *self;
        let is_too_short =
            |end: Vec3| min_distance < 0.0 || (start - end).length_squared() < min_distance * min_distance;
        if judge.cut_at_area(start, &mut end) && is_too_short(end)
            || checks.contains(PlaceChecks::CLUSTER) && judge.cut_at_cluster(start, &mut end) && is_too_short(end)
            || !judge.cut_at_obstacle(start, &mut end, speed, min_distance)
        {
            return None;
        }
        if checks.is_empty() {
            return Some(end);
        }
        let (direction, length) = match (end - start).length() {
            length if length > SMALLEST => ((end - start) * (1.0 / length), length),
            _ => (Vec3::ZERO, 0.0),
        };
        let is_reversed = checks.contains(PlaceChecks::FROM_START);
        if !is_reversed && checks.allow(end, length / speed, judge) {
            return Some(end);
        }

        let range = length - min_distance;
        let has_minimum = min_distance > 0.0;
        let most = u32::try_from(settings.max_count).unwrap_or(u32::MAX).max(1);
        // As in the original, a negative number becomes a very large one.
        let count = ((range / settings.interval) as i64 as u32).wrapping_add(u32::from(has_minimum)).clamp(1, most);
        let step = range / (count + u32::from(!has_minimum)) as f32;
        let places = count + u32::from(is_reversed);
        let mut height = if is_reversed { start.z } else { end.z };
        (0..places).find_map(|index| {
            let steps = if is_reversed { places - index - 1 } else { index + 1 };
            let distance = length - steps as f32 * step;
            let flat = start + direction * distance;
            // The height of the last place is a good guess for that of the next one.
            let place = Vec3::new(flat.x, flat.y, height);
            height = judge.ground(place)?;
            let place = place.with_z(height);
            checks.allow(place, distance / speed, judge).then_some(place)
        })
    }
}

settings! {
    /// On which side somebody goes around a target.
    pub struct SideSettings {
        /// Who is so far from the middle of those near them, as a part of the way to their edge, goes outwards.
        edge: f32 = Game("fCombatClusterChooseDirectionThreshold", 0.5),
    }
}

/// Where a fighter is among those of the group who are near.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InCluster {
    /// The same as a part of the way to the edges of the box around them.
    pub part: Vec3,
    /// How far from the middle.
    pub offset: Vec3,
}

impl SideSettings {
    /// Whether a fighter goes in the second of two directions: with a probability, or in any case if that leads away
    /// from the others and the fighter is at the edge.
    pub fn takes_second(
        &self,
        directions: [Vec3; 2],
        probability: f32,
        cluster: Option<InCluster>,
        random: &mut Random,
    ) -> bool {
        let is_lucky = random.unit() <= probability;
        match cluster {
            Some(InCluster { part, offset }) if part.x.abs().max(part.y.abs()) > self.edge => {
                let [first, second] = directions.map(|direction| direction.dot(offset));
                first < second
            }
            _ => is_lucky,
        }
    }
}
