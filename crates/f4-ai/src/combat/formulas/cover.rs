//! Fighting from behind something.

use f4_core::{random::Random, settings::settings};

use super::{Range, Temper, lean, mix, stretch};

settings! {
    /// Where to look for cover.
    pub struct CoverSearch {
        /// Factor for the least distance from the target.
        min_range_factor: f32 = Game("fCombatCoverRangeMultMin", 1.0),
        /// Added to the least distance from the target.
        min_range_offset: f32 = Game("fCombatCoverRangeOffsetMin", 0.0),
        /// The least distance from the target is never less.
        min_range: f32 = Game("fCombatCoverMinimumRange", 512.0),
        /// Factor for the greatest distance from the target.
        max_range_factor: f32 = Game("fCombatCoverRangeMultMax", 1.25),
        /// Added to the greatest distance from the target.
        max_range_offset: f32 = Game("fCombatCoverRangeOffsetMax", 512.0),
        /// As `min_range_factor`, for cover that is in use.
        min_used_range_factor: f32 = Game("fCombatCoverActiveRangeMultMin", 0.75),
        /// As `min_range_offset`, for cover that is in use.
        min_used_range_offset: f32 = Game("fCombatCoverActiveRangeOffsetMin", 0.0),
        /// As `min_range`, for cover that is in use.
        min_used_range: f32 = Game("fCombatCoverMinimumActiveRange", 192.0),
        /// As `max_range_factor`, for cover that is in use.
        max_used_range_factor: f32 = Game("fCombatCoverActiveRangeMultMax", 1.0),
        /// As `max_range_offset`, for cover that is in use.
        max_used_range_offset: f32 = Game("fCombatCoverActiveRangeOffsetMax", 2048.0),
        /// How far those look for cover who care least about it.
        min_search_distance: f32 = Game("fCombatCoverSearchDistanceMin", 128.0),
        /// How far those look for cover who care most about it.
        max_search_distance: f32 = Game("fCombatCoverSearchDistanceMax", 4096.0),
    }
}

impl CoverSearch {
    /// How far from the target new cover may be. `optimal` is where the weapon works well
    /// ([`OptimalRange::acceptable`](super::ranges::OptimalRange::acceptable)), and `farthest` how far one can shoot
    /// and see.
    pub fn range(&self, optimal: Range, farthest: f32) -> Range {
        let max = (self.max_range_factor * optimal.max + self.max_range_offset).max(0.0).min(farthest);
        let min = (self.min_range_factor * optimal.min + self.min_range_offset).max(self.min_range).min(max);
        Range { min, max }
    }

    /// How far from the target cover may be that is already in use. `optimal` is as for [`Self::range`], and
    /// `farthest` how far one can shoot.
    pub fn range_in_use(&self, optimal: Range, farthest: f32) -> Range {
        let max = (optimal.max * self.max_used_range_factor + self.max_used_range_offset).max(0.0).min(farthest);
        let min =
            (optimal.min * self.min_used_range_factor + self.min_used_range_offset).max(self.min_used_range).min(max);
        Range { min, max }
    }

    /// How far they look for cover, from the `cover_distance` of their style. Those with 0 do not look.
    pub fn search_distance(&self, cover_distance: f32) -> f32 {
        if cover_distance > 0.0 { mix(self.min_search_distance, self.max_search_distance, cover_distance) } else { 0.0 }
    }
}

settings! {
    /// What somebody does behind cover.
    pub struct CoverUse {
        /// Time to hide for those who only attack.
        bold_wait: f32 = Game("fCombatCoverWaitTimeMin", 2.5),
        /// Time to hide for those between the two.
        even_wait: f32 = Game("fCombatCoverWaitTimeMid", 3.5),
        /// Time to hide for those who only protect themselves.
        careful_wait: f32 = Game("fCombatCoverWaitTimeMax", 6.0),
        /// By which part the time to hide differs at random.
        wait_variance: f32 = Game("fCombatCoverWaitTimeVariance", 0.5),
        /// Time to attack for those who only protect themselves.
        careful_attack: f32 = Game("fCombatCoverAttackTimeMin", 2.0),
        /// Time to attack for those between the two.
        even_attack: f32 = Game("fCombatCoverAttackTimeMid", 4.0),
        /// Time to attack for those who only attack.
        bold_attack: f32 = Game("fCombatCoverAttackTimeMax", 8.0),
        /// By which part the time to attack differs at random.
        attack_variance: f32 = Game("fCombatCoverAttackTimeVariance", 0.33),
        /// Part of their health that the careful may lose before they think of stopping an attack.
        min_loss: f32 = Game("fCombatCoverAttackStopHealthPercentageMin", 0.05),
        /// Part of their health that others may lose before, and from which on the chance is greatest.
        max_loss: f32 = Game("fCombatCoverAttackStopHealthPercentageMax", 0.25),
        /// Chance to stop an attack after the least loss that counts.
        min_stop_chance: f32 = Game("fCombatCoverAttackStopChanceMin", 0.25),
        /// Chance to stop an attack after a great loss.
        max_stop_chance: f32 = Game("fCombatCoverAttackStopChanceMax", 0.75),
        /// Chance to shoot without looking for those who only attack.
        bold_blind_fire: f32 = Game("fCombatCoverBlindFireChanceMin", 0.05),
        /// Chance to shoot without looking for those between the two.
        even_blind_fire: f32 = Game("fCombatCoverBlindFireChanceMid", 0.2),
        /// Chance to shoot without looking for those who only protect themselves.
        careful_blind_fire: f32 = Game("fCombatCoverBlindFireChanceMax", 0.33),
        /// For how long an attack makes it likelier that they shoot without looking.
        blind_fire_bonus_time: f32 = Game("fCombatCoverBlindFireChanceBonusLastAttackedTime", 5.0),
        /// Factor for that chance during this time.
        blind_fire_bonus: f32 = Game("fCombatCoverBlindFireChanceBonus", 3.0),
        /// Least time to shoot without looking.
        min_blind_fire_time: f32 = Game("fCombatCoverBlindFireTimeMin", 2.0),
        /// Greatest time to shoot without looking.
        max_blind_fire_time: f32 = Game("fCombatCoverBlindFireTimeMax", 4.0),
    }
}

impl CoverUse {
    /// How long they hide before they attack.
    pub fn wait(&self, temper: &Temper, random: &mut Random) -> f32 {
        let time = lean(temper.caution(), [self.bold_wait, self.even_wait, self.careful_wait]);
        (random.between(-self.wait_variance, self.wait_variance) + 1.0) * time
    }

    /// How long they attack before they hide.
    pub fn attack_time(&self, temper: &Temper, random: &mut Random) -> f32 {
        let time = lean(temper.lead(), [self.careful_attack, self.even_attack, self.bold_attack]);
        (random.between(-self.attack_variance, self.attack_variance) + 1.0) * time
    }

    /// How likely they stop an attack because they have just lost `loss` of their health, from 0 to 1. Nothing stands
    /// for somebody outside a fight.
    pub fn attack_stop_chance(&self, temper: &Temper, loss: Option<f32>) -> f32 {
        let bearable = mix(self.max_loss, self.min_loss, temper.defensive);
        match loss {
            Some(loss) if loss > bearable => {
                stretch(loss, [bearable, self.max_loss], [self.min_stop_chance, self.max_stop_chance])
            }
            _ => 0.0,
        }
    }

    /// How likely they shoot without looking. `since_attacked` is the time since they were attacked, in a fight.
    pub fn blind_fire_chance(&self, temper: &Temper, since_attacked: Option<f32>) -> f32 {
        let chance =
            lean(temper.natural_caution(), [self.bold_blind_fire, self.even_blind_fire, self.careful_blind_fire]);
        if since_attacked.is_some_and(|time| time < self.blind_fire_bonus_time) {
            chance * self.blind_fire_bonus
        } else {
            chance
        }
    }

    /// How long they shoot without looking.
    pub fn blind_fire_time(&self, random: &mut Random) -> f32 {
        random.between(self.min_blind_fire_time, self.max_blind_fire_time)
    }
}

settings! {
    /// How likely somebody behind cover moves.
    pub struct CoverChange {
        /// Chance to get up or down.
        stance: f32 = Game("fCombatCoverChangeStanceChance", 0.33),
        /// Chance to go to another place behind the same cover.
        position: f32 = Game("fCombatCoverChangePositionChance", 0.25),
        /// Chance to go to other cover.
        cover: f32 = Game("fCombatCoverChangeCoverChance", 0.01),
        /// Chance to advance for those who only protect themselves.
        careful_advance: f32 = Game("fCombatCoverAdvanceChanceMin", 0.1),
        /// Chance to advance for those between the two.
        even_advance: f32 = Game("fCombatCoverAdvanceChanceMid", 0.5),
        /// Chance to advance for those who only attack.
        bold_advance: f32 = Game("fCombatCoverAdvanceChanceMax", 0.75),
        /// Chance to flank for those who only protect themselves.
        careful_flank: f32 = Game("fCombatCoverFlankChanceMin", 0.05),
        /// Chance to flank for those between the two.
        even_flank: f32 = Game("fCombatCoverFlankChanceMid", 0.2),
        /// Chance to flank for those who only attack.
        bold_flank: f32 = Game("fCombatCoverFlankChanceMax", 0.33),
        /// Chance to rush ahead with somebody else for those who only protect themselves.
        careful_rush: f32 = Game("fCombatCoverPairedRushChanceMin", 0.25),
        /// Chance to rush ahead with somebody else for those between the two.
        even_rush: f32 = Game("fCombatCoverPairedRushChanceMid", 0.75),
        /// Chance to rush ahead with somebody else for those who only attack.
        bold_rush: f32 = Game("fCombatCoverPairedRushChanceMax", 1.0),
    }
}

impl CoverChange {
    /// How likely they get up or down.
    pub fn stance_chance(&self) -> f32 {
        self.stance
    }

    /// How likely they go to another place behind the same cover.
    pub fn position_chance(&self) -> f32 {
        self.position
    }

    /// How likely they go to other cover.
    pub fn cover_chance(&self) -> f32 {
        self.cover
    }

    /// How likely they advance to cover nearer to the enemy.
    pub fn advance_chance(&self, temper: &Temper) -> f32 {
        lean(temper.natural_lead(), [self.careful_advance, self.even_advance, self.bold_advance])
    }

    /// How likely they flank the enemy.
    pub fn flank_chance(&self, temper: &Temper) -> f32 {
        lean(temper.natural_lead(), [self.careful_flank, self.even_flank, self.bold_flank])
    }

    /// How likely two of them rush ahead together.
    pub fn paired_rush_chance(&self, temper: &Temper) -> f32 {
        lean(temper.natural_lead(), [self.careful_rush, self.even_rush, self.bold_rush])
    }
}

#[cfg(test)]
mod tests {
    use super::{CoverSearch, CoverUse};
    use crate::combat::formulas::{Range, Temper};

    #[test]
    fn cover_is_neither_too_near_nor_out_of_range() {
        let range = CoverSearch::default().range(Range { min: 100.0, max: 800.0 }, 1200.0);
        assert_eq!(range, Range { min: 512.0, max: 1200.0 });
    }

    #[test]
    fn an_attack_makes_blind_fire_likelier() {
        let temper = Temper { offensive: 0.5, defensive: 0.5, restraint: 1.0 };
        let cover = CoverUse { even_blind_fire: 0.25, ..CoverUse::default() };
        assert_eq!([Some(4.0), Some(5.0), None].map(|time| cover.blind_fire_chance(&temper, time)), [0.75, 0.25, 0.25]);
    }
}
