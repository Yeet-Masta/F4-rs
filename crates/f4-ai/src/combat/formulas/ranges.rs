//! How far from the target somebody wants to be, and how far away things may be that they fetch.

use f4_core::settings::settings;
use f4_forms::combat::FarMovement;

use super::{Range, Temper, lean, stretch};

/// What the weapons of somebody allow, and their own size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    /// How far the weapons reach at most.
    pub max: f32,
    /// Between which distances they work well.
    pub optimal: Range,
    /// How far one sees the target.
    pub sight: f32,
    /// How far one's own body reaches.
    pub extent: f32,
    /// How near one can get before the bodies touch.
    pub collision_extent: f32,
}

impl Reach {
    /// The greatest distance at which one can see and hit the target.
    pub fn farthest(&self) -> f32 {
        self.max.min(self.sight)
    }
}

settings! {
    /// At which distance from the target somebody shoots.
    pub struct OptimalRange {
        /// Least distance for those who only protect themselves.
        careful_min: f32 = Game("fCombatOptimalActiveMinimumRangeMin", 384.0),
        /// Least distance for those between the two.
        even_min: f32 = Game("fCombatOptimalActiveMinimumRangeMid", 128.0),
        /// Least distance for those who only attack.
        bold_min: f32 = Game("fCombatOptimalActiveMinimumRangeMax", 64.0),
        /// Least distance beyond one's own body.
        body_offset: f32 = Game("fCombatOptimalActiveRangeActorOffset", 128.0),
        /// By how much the least distance has to be less than the weapon reaches.
        max_offset: f32 = Game("fCombatActiveOptimalRangeMaxRangeOffset", 128.0),
        /// Least distance from a target that is higher, for each unit of height.
        height_factor: f32 = Game("fCombatActiveOptimalRangeTargetHeightMult", 2.0),
        /// Added to the greatest distance at which the weapon works well.
        optimal_max_offset: f32 = Game("fCombatOptimalActiveMaxRangeOffset", 0.0),
        /// The greatest distance, whatever the weapon.
        optimal_max: f32 = Game("fCombatOptimalActiveMaxRangeMax", 3072.0),
        /// By how much one may come nearer than the weapon likes.
        optimal_min_offset: f32 = Game("fCombatOptimalActiveMinRangeOffset", 1024.0),
        /// Which part of the distance counts that the weapon wants beyond that.
        optimal_min_factor: f32 = Game("fCombatOptimalActiveMinRangeMult", 0.33),
        /// Part of the range to keep from its near end for those who only protect themselves.
        careful_min_margin: f32 = Game("fCombatOptimalMinRangeOffsetMultMin", 0.33),
        /// Part of the range to keep from its near end for those between the two.
        even_min_margin: f32 = Game("fCombatOptimalMinRangeOffsetMultMid", 0.1),
        /// Part of the range to keep from its near end for those who only attack.
        bold_min_margin: f32 = Game("fCombatOptimalMinRangeOffsetMultMax", 0.1),
        /// Distance to keep at least from the near end of the range.
        least_min_margin: f32 = Game("fCombatOptimalMinRangeOffsetMin", 128.0),
        /// Part of the range to keep from its far end for those who only protect themselves.
        careful_max_margin: f32 = Game("fCombatOptimalMaxRangeOffsetMultMin", 0.1),
        /// Part of the range to keep from its far end for those between the two.
        even_max_margin: f32 = Game("fCombatOptimalMaxRangeOffsetMultMid", 0.1),
        /// Part of the range to keep from its far end for those who only attack.
        bold_max_margin: f32 = Game("fCombatOptimalMaxRangeOffsetMultMax", 0.25),
        /// Distance to keep at least from the far end of the range.
        least_max_margin: f32 = Game("fCombatOptimalMaxRangeOffsetMin", 128.0),
    }
}

impl OptimalRange {
    /// Where somebody stays who is there already. `target_height` is how much higher the target is.
    pub fn acceptable(&self, temper: &Temper, reach: &Reach, target_height: f32) -> Range {
        let by_temper = lean(temper.natural_lead(), [self.careful_min, self.even_min, self.bold_min]);
        let nearest = by_temper
            .max((self.body_offset + reach.extent).max(reach.collision_extent))
            .max(target_height * self.height_factor)
            .min((reach.max - self.max_offset).max(reach.collision_extent));
        let max = (self.optimal_max_offset + reach.optimal.max).min(self.optimal_max);
        let wanted = (reach.optimal.min - self.optimal_min_offset - nearest).max(0.0);
        let min = (wanted * self.optimal_min_factor + nearest).min(max);
        let max = max.min(reach.farthest());
        Range { min: min.min(max), max }
    }

    /// Where somebody goes who is not there yet: a bit inside of [`Self::acceptable`], so that small movements do not
    /// matter.
    pub fn wanted(&self, temper: &Temper, reach: &Reach, target_height: f32) -> Range {
        let acceptable = self.acceptable(temper, reach, target_height);
        let width = acceptable.max - acceptable.min;
        let lead = temper.natural_lead();
        let min_margin = lean(lead, [self.careful_min_margin, self.even_min_margin, self.bold_min_margin]) * width;
        let max_margin = lean(lead, [self.careful_max_margin, self.even_max_margin, self.bold_max_margin]) * width;
        let max = (acceptable.max - max_margin.max(self.least_max_margin)).max(acceptable.min);
        let min = (min_margin.max(self.least_min_margin) + acceptable.min).min(max);
        let max = max.min(reach.farthest());
        Range { min: min.min(max), max }
    }
}

settings! {
    /// How the distances at which weapons work well differ from person to person.
    pub struct RangeFactor {
        /// Factor for those who only attack.
        bold: f32 = Game("fCombatMaximumOptimalRangeMultMin", 0.67),
        /// Factor for those between the two.
        even: f32 = Game("fCombatMaximumOptimalRangeMultMid", 1.0),
        /// Factor for those who only protect themselves.
        careful: f32 = Game("fCombatMaximumOptimalRangeMultMax", 1.33),
        /// Factor for styles with 0.
        min_style: f32 = Game("fCombatOptimalRangeMultMin", 0.1),
        /// Factor for styles with 0.5.
        middle_style: f32 = Game("fCombatOptimalRangeMultMid", 1.0),
        /// Factor for styles with 1.
        max_style: f32 = Game("fCombatOptimalRangeMultMax", 1.5),
        /// How many have to fight together for it to count how well they see the target.
        group_size: i32 = Game("iCombatOptimalRangeTargetVisibilityGroupCount", 2),
        /// How well one sees a target at most that is hard to see.
        poor_view: f32 = Game("fCombatOptimalRangeTargetVisibilityThresholdMin", 0.0),
        /// How well one sees a target at least that is easy to see.
        good_view: f32 = Game("fCombatOptimalRangeTargetVisibilityThresholdMax", 0.5),
        /// Factor for a target that is hard to see.
        poor_view_factor: f32 = Game("fCombatOptimalRangeTargetVisibilityMultMin", 0.33),
        /// Factor for a target that is easy to see.
        good_view_factor: f32 = Game("fCombatOptimalRangeTargetVisibilityMultMax", 1.0),
    }
}

/// How well somebody in a group sees the target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroupView {
    /// How many fight together.
    pub members: u32,
    /// How well this one sees the target, from 0 to 1.
    pub visibility: f32,
}

impl RangeFactor {
    /// The factor for the distances at which a weapon works well. `view` is given in a fight.
    pub fn of(&self, temper: &Temper, style: &FarMovement, view: Option<GroupView>) -> f32 {
        let by_temper = lean(temper.natural_caution(), [self.bold, self.even, self.careful]);
        let by_style = lean(style.range * 2.0 - 1.0, [self.min_style, self.middle_style, self.max_style]);
        let by_view = match view {
            Some(GroupView { members, visibility })
                if u32::try_from(self.group_size).is_ok_and(|least| members >= least) =>
            {
                stretch(visibility, [self.poor_view, self.good_view], [self.poor_view_factor, self.good_view_factor])
            }
            _ => 1.0,
        };
        by_style * by_temper * by_view
    }
}

settings! {
    /// How much it counts for the choice of a weapon that it suits the distance.
    pub struct RangePreference {
        /// Factor for those who only attack.
        bold: f32 = Game("fCombatInventoryDesiredRangeScoreMultMin", 1.5),
        /// Factor for those between the two.
        even: f32 = Game("fCombatInventoryDesiredRangeScoreMultMid", 2.0),
        /// Factor for those who only protect themselves.
        careful: f32 = Game("fCombatInventoryDesiredRangeScoreMultMax", 10.0),
    }
}

impl RangePreference {
    /// The factor for the score of a weapon that suits the distance.
    pub fn factor(&self, temper: &Temper) -> f32 {
        lean(temper.natural_caution(), [self.bold, self.even, self.careful])
    }
}

settings! {
    /// How far somebody looks for a place to attack from.
    pub struct PlaceSearch {
        /// Distance for those who only protect themselves.
        careful: f32 = Game("fCombatFindAttackLocationSearchDistanceMin", 1024.0),
        /// Distance for those between the two.
        even: f32 = Game("fCombatFindAttackLocationSearchDistanceMid", 2048.0),
        /// Distance for those who only attack.
        bold: f32 = Game("fCombatFindAttackLocationSearchDistanceMax", 4096.0),
    }
}

impl PlaceSearch {
    /// How far they look.
    pub fn distance(&self, temper: &Temper) -> f32 {
        lean(temper.natural_lead(), [self.careful, self.even, self.bold])
    }
}

settings! {
    /// How far away a target will be that moves.
    pub struct TargetDistance {
        /// How far those look ahead who are not in the air.
        look_ahead: f32 = Game("fCombatEffectiveDistanceAnticipateTime", 1.0),
        /// The distance that counts for those who fly and do not hover.
        in_flight: f32 = Game("fCombatFlightEffectiveDistance", 512.0),
    }
}

impl TargetDistance {
    /// How far ahead to look for the distances of [`Self::range`], in seconds.
    pub fn look_ahead(&self) -> f32 {
        self.look_ahead
    }

    /// The distances that the target will have soon, for somebody who is not in the air. These `squared` ones are known:
    /// from here to where it is, from here to where it will be, and from where one will be to where it will be.
    pub fn range(&self, squared: [f32; 3]) -> Range {
        let [now, to_future, between_futures] = squared;
        Range {
            min: now.min(to_future.min(between_futures)).sqrt(),
            max: now.max(to_future.max(between_futures)).sqrt(),
        }
    }

    /// The distances for somebody who flies and does not hover.
    pub fn range_in_flight(&self) -> Range {
        Range { min: self.in_flight, max: self.in_flight }
    }
}

/// How somebody in a fight can move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mobility {
    /// Not at all.
    Fixed,
    /// On the ground.
    OnGround,
    /// In the air, also on the back of something that flies.
    InAir,
}

settings! {
    /// How far weapons have to reach.
    pub struct NeededRange {
        /// At least, for those in the air.
        in_air: f32 = Game("fCombatFlightMinimumRange", 1536.0),
    }
}

impl NeededRange {
    /// How far weapons have to reach. `unreachable_distance` is the distance of a target that one cannot get to, or 0,
    /// and `target_distance` the greatest that the target will have soon.
    pub fn of(&self, mobility: Mobility, unreachable_distance: f32, target_distance: f32) -> f32 {
        match mobility {
            Mobility::Fixed => unreachable_distance.max(target_distance),
            Mobility::InAir => unreachable_distance.max(self.in_air),
            Mobility::OnGround => unreachable_distance,
        }
    }
}

settings! {
    /// How far somebody notices others during a fight.
    pub struct DetectionRange {
        /// How much is taken off.
        offset: f32 = Game("fCombatDetectionRangeOffset", 96.0),
        /// The greatest distance.
        max: f32 = Game("fCombatDetectionRangeMax", 8192.0),
    }
}

impl DetectionRange {
    /// The distance that counts, for the one at which somebody is just noticed.
    pub fn limited(&self, distance: f32) -> f32 {
        let distance = distance - self.offset;
        if distance > self.max { self.max } else { distance.max(0.0) }
    }
}

settings! {
    /// How far somebody goes for a weapon that lies around.
    pub struct Scavenging {
        /// For how long it counts that somebody has lost their weapon.
        disarmed_time: f32 = Game("fCombatAcquireObjectDisarmedTime", 30.0),
        /// Least distance for those who have lost their weapon.
        disarmed_min: f32 = Game("fCombatAcquireObjectDisarmedDistanceMin", 512.0),
        /// Greatest distance for those who have lost their weapon.
        disarmed_max: f32 = Game("fCombatAcquireObjectDisarmedDistanceMax", 2048.0),
        /// How far weapons reach at most that are not for shooting.
        melee_reach: f32 = Game("fCombatRangedDistance", 1024.0),
        /// Least distance for those who shoot.
        ranged_min: f32 = Game("fCombatAcquireObjectRangedDistanceMin", 512.0),
        /// Greatest distance for those who shoot.
        ranged_max: f32 = Game("fCombatAcquireObjectRangedDistanceMax", 2048.0),
        /// Least distance for those without a weapon.
        unarmed_min: f32 = Game("fCombatAcquireObjectUnarmedDistanceMin", 256.0),
        /// Greatest distance for those without a weapon.
        unarmed_max: f32 = Game("fCombatAcquireObjectUnarmedDistanceMax", 2048.0),
        /// Least distance for those with a melee weapon.
        melee_min: f32 = Game("fCombatAcquireObjectCloseDistanceMin", 256.0),
        /// Greatest distance for those with a melee weapon.
        melee_max: f32 = Game("fCombatAcquireObjectCloseDistanceMax", 768.0),
        /// How much nearer the target has to be than the weapon likes before the distance grows.
        optimal_offset: f32 = Game("fCombatAcquireObjectOptimalRangeOffset", 384.0),
        /// Greatest distance for those who are far from the target.
        max: f32 = Game("fCombatAcquireObjectMaximumDistance", 6144.0),
    }
}

/// What counts for somebody who may go for another weapon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scavenger {
    /// Time since they lost their weapon. Nothing outside a fight.
    pub since_disarmed: Option<f32>,
    /// Whether they cannot get to the target.
    pub target_is_unreachable: bool,
    /// How far their weapon reaches.
    pub reach: f32,
    /// Whether they fight with bare hands.
    pub is_unarmed: bool,
    /// The least distance at which their weapons work well, or 0 outside a fight.
    pub optimal_min: f32,
    /// The square of the distance of the target.
    pub target_distance_squared: f32,
}

impl Scavenging {
    /// How far away the other weapon may be.
    pub fn range(&self, scavenger: &Scavenger) -> Range {
        let range = if scavenger.since_disarmed.is_some_and(|time| time < self.disarmed_time) {
            Range { min: self.disarmed_min, max: self.disarmed_max }
        } else if scavenger.target_is_unreachable || scavenger.reach > self.melee_reach {
            Range { min: self.ranged_min, max: self.ranged_max }
        } else if scavenger.is_unarmed {
            Range { min: self.unarmed_min, max: self.unarmed_max }
        } else {
            Range { min: self.melee_min, max: self.melee_max }
        };
        let needed = scavenger.optimal_min + self.optimal_offset;
        let squared = scavenger.target_distance_squared;
        if squared > range.max * range.max && squared > needed * needed {
            Range { max: range.max.max((squared.sqrt() - needed).min(self.max)), ..range }
        } else {
            range
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Mobility, NeededRange, OptimalRange, Range, Reach, Scavenger, Scavenging, TargetDistance};
    use crate::combat::formulas::Temper;

    #[test]
    fn shooters_keep_inside_of_the_range() {
        let temper = Temper { offensive: 0.5, defensive: 0.5, restraint: 1.0 };
        let optimal = Range { min: 500.0, max: 1000.0 };
        let reach = Reach { max: 2000.0, optimal, sight: 900.0, extent: 50.0, collision_extent: 40.0 };
        let range = OptimalRange { even_min_margin: 0.25, ..OptimalRange::default() };
        assert_eq!(range.acceptable(&temper, &reach, 0.0), Range { min: 178.0, max: 900.0 });
        assert_eq!(range.wanted(&temper, &reach, 0.0), Range { min: 358.5, max: 772.0 });
        assert_eq!(range.acceptable(&temper, &reach, 200.0).min, 400.0);
    }

    #[test]
    fn targets_come_nearer() {
        let range = TargetDistance::default().range([400.0, 100.0, 900.0]);
        assert_eq!(range, Range { min: 10.0, max: 30.0 });
        let needed = [Mobility::Fixed, Mobility::OnGround, Mobility::InAir]
            .map(|mobility| NeededRange::default().of(mobility, 300.0, 700.0));
        assert_eq!(needed, [700.0, 300.0, 1536.0]);
    }

    #[test]
    fn those_far_from_the_target_go_farther_for_a_weapon() {
        let range = |distance: f32| {
            Scavenging::default().range(&Scavenger {
                since_disarmed: None,
                target_is_unreachable: false,
                reach: 100.0,
                is_unarmed: false,
                optimal_min: 16.0,
                target_distance_squared: distance * distance,
            })
        };
        assert_eq!([500.0, 2000.0, 20_000.0].map(|distance| range(distance).max), [768.0, 1600.0, 6144.0]);
    }
}
