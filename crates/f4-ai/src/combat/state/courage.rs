//! How bold a fighter is, and when they would rather flee or hide.

use f4_core::{random::Random, settings::settings};
use f4_world::time::{Clock, Timer};

use super::Past;

settings! {
    /// The odds below which people of each confidence flee.
    pub struct ConfidenceLevels {
        /// For cowards.
        cowardly: f32 = Game("fConfidenceCowardly", 1000.0),
        /// For the cautious.
        cautious: f32 = Game("fConfidenceCautious", 2.0),
        /// For most people.
        average: f32 = Game("fConfidenceAverage", 1.0),
        /// For the brave.
        brave: f32 = Game("fConfidenceBrave", 0.5),
        /// For the foolhardy.
        foolhardy: f32 = Game("fConfidenceFoolhardy", 0.0),
    }

    /// How bold people are.
    pub struct CourageSettings {
        /// The least that chance adds to somebody's confidence.
        min_modifier: f32 = Game("fCombatConfidenceModifierMin", -0.5),
        /// The most that it adds.
        max_modifier: f32 = Game("fCombatConfidenceModifierMax", 0.5),
        /// Seconds between two times of comparing both sides.
        interval: f32 = Game("fCombatThreatRatioUpdateTime", 5.0),
    }

    /// When somebody hides who cannot fight back.
    pub struct HideSettings {
        /// For so many seconds after an attack they do.
        attacked: f32 = Game("fCombatHideAttackedTimeThreshold", 1.0),
        /// The distance at which they do if the target just has them in view, at its edge.
        min_distance: f32 = Game("fCombatHideCheckViewConeDistanceMin", 1024.0),
        /// The distance at which they do if the target looks right at them.
        max_distance: f32 = Game("fCombatHideCheckViewConeDistanceMax", 4096.0),
        /// A target who can attack from farther away than this is dangerous from afar.
        ranged: f32 = Game("fCombatRangedDistance", 1024.0),
    }
}

/// The highest confidence, that of the foolhardy.
const FOOLHARDY: u8 = 4;

impl ConfidenceLevels {
    fn all(&self) -> [f32; 5] {
        [self.cowardly, self.cautious, self.average, self.brave, self.foolhardy]
    }

    /// The odds below which somebody flees with a confidence from 0 to 4. Above that nobody does.
    pub fn of(&self, confidence: u8) -> f32 {
        self.all().get(usize::from(confidence)).copied().unwrap_or(0.0)
    }

    /// The same for a confidence between two of those.
    pub fn between(&self, confidence: f32) -> f32 {
        let confidence = confidence.clamp(0.0, FOOLHARDY.into());
        // Both are from 0 to 4 now.
        let [low, high] = [confidence.floor(), confidence.ceil()].map(|whole| self.of(whole as u8));
        low + (high - low) * confidence.fract()
    }
}

/// How strong both sides are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strengths {
    /// The fighter and their group.
    pub own: f32,
    /// The targets of the group.
    pub targets: f32,
}

/// How bold a fighter is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Courage {
    /// Their confidence when the fight began, from 0 for cowards to 4 for the foolhardy.
    pub first_confidence: u8,
    /// Their confidence now.
    pub confidence: u8,
    /// What chance adds to it.
    pub(super) modifier: f32,
    /// How much stronger their side is than the other. Below 1 it is weaker.
    pub odds: f32,
    /// Runs until both sides are compared again.
    pub(super) timer: Timer,
}

impl Courage {
    /// The odds if nobody attacks.
    const SAFE: f32 = 100.0;

    pub(super) fn new(settings: &CourageSettings, random: &mut Random) -> Self {
        Self {
            first_confidence: 0,
            confidence: 0,
            modifier: random.between(settings.min_modifier, settings.max_modifier),
            odds: Self::SAFE,
            timer: Timer::STOPPED,
        }
    }

    /// Begins a fight with the value that somebody has for their confidence.
    pub fn begin(&mut self, confidence: f32) {
        // As the original does it: of a number that is too high only the lowest bits are left.
        let confidence = confidence as i64 as u8;
        (self.first_confidence, self.confidence) = (confidence, confidence);
    }

    /// Makes the fighter bolder, unless they already flee only from odds of 100 or more. Says whether it did.
    pub fn boost(&mut self, levels: &ConfidenceLevels) -> bool {
        let can_grow = self.confidence < FOOLHARDY && levels.of(self.confidence) < Self::SAFE;
        if can_grow {
            self.confidence += 1;
        }
        can_grow
    }

    /// Whether it is time to compare both sides again.
    pub fn is_due(&self, clock: Clock) -> bool {
        self.timer.is_over(clock)
    }

    /// Compares both sides and starts the time until the next comparison.
    ///
    /// Without `strengths` the odds stay as they are, as for somebody who is running away.
    pub fn weigh(&mut self, strengths: Option<Weighing>, past: &Past, settings: &CourageSettings, clock: Clock) {
        /// For so many seconds after an attack the other side counts.
        const MEMORY: f32 = 120.0;

        if let Some(Weighing { strengths: Strengths { own, targets }, is_frenzied }) = strengths {
            let matters = past.was_attacked_at.elapsed(clock) < MEMORY && !is_frenzied;
            self.odds = if matters && own >= 0.0 && targets > 0.0 { own / targets } else { Self::SAFE };
        }
        self.timer = Timer::start(settings.interval, clock);
    }

    /// Whether the fighter wants to flee.
    pub fn should_flee(&self, facts: &FleeFacts, levels: &ConfidenceLevels) -> bool {
        if facts.is_essential_down || facts.is_child || facts.best_damage <= 0.0 {
            return true;
        }
        // Chance makes no difference for cowards and for the foolhardy.
        let modifier = if matches!(self.confidence, 0 | FOOLHARDY) { 0.0 } else { self.modifier };
        levels.between(f32::from(self.confidence) + modifier) > self.odds
    }
}

/// What a fighter weighs before they go on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weighing {
    /// How strong both sides are.
    pub strengths: Strengths,
    /// Whether the fighter attacks everybody, whatever the odds.
    pub is_frenzied: bool,
}

/// What makes somebody flee beside the odds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FleeFacts {
    /// Whether they are down, but cannot die.
    pub is_essential_down: bool,
    /// Whether they are a child.
    pub is_child: bool,
    /// The damage per second of the best thing that they can attack with.
    pub best_damage: f32,
}

/// What makes somebody hide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HideFacts {
    /// How far the weapons of the fighter reach at most, where they are still good.
    pub reach: f32,
    /// How near the fighter has to be at least to do anything.
    pub needed_reach: f32,
    /// How far the target can attack.
    pub target_range: f32,
    /// The angle between where the target looks and where the fighter is, in radians.
    pub angle_in_view: f32,
    /// The square of the distance between them.
    pub distance_squared: f32,
    /// How much room both take up between them.
    pub extents: f32,
}

impl HideSettings {
    /// Whether somebody should hide who does not do so yet: the target is out of their reach, and attacked just now or
    /// could do so.
    pub fn should_hide(&self, facts: &HideFacts, past: &Past, clock: Clock) -> bool {
        /// Half the width of the cone in which the target sees well.
        const VIEW: f32 = std::f32::consts::FRAC_PI_4;
        const TOLERANCE: f32 = 0.0001;

        if facts.reach > facts.needed_reach + TOLERANCE {
            return false;
        }
        if past.was_attacked_at.elapsed(clock) < self.attacked {
            return true;
        }
        if facts.target_range <= self.ranged || facts.angle_in_view >= VIEW {
            return false;
        }
        let part = ((facts.angle_in_view) / VIEW).clamp(0.0, 1.0);
        let distance = (self.min_distance - self.max_distance) * part + self.max_distance + facts.extents;
        distance * distance > facts.distance_squared
    }
}

#[cfg(test)]
mod tests {
    use f4_core::random::Random;
    use f4_world::time::Clock;

    use super::{ConfidenceLevels, Courage, CourageSettings, FleeFacts, Strengths, Weighing};
    use crate::combat::state::{DamageSettings, Past};

    #[test]
    fn levels_lie_between_the_settings() {
        let levels = ConfidenceLevels::default();
        assert_eq!(
            [0.0, 0.5, 2.0, 2.5, 4.0, 9.0, -1.0].map(|confidence| levels.between(confidence)),
            [1000.0, 501.0, 1.0, 0.75, 0.0, 0.0, 1000.0]
        );
    }

    #[test]
    fn the_odds_decide_who_flees() {
        let (clock, settings) = (Clock::default(), CourageSettings::default());
        let mut courage = Courage::new(&settings, &mut Random::new(1));
        courage.begin(3.0);
        courage.modifier = 0.0;
        let facts = FleeFacts { is_essential_down: false, is_child: false, best_damage: 1.0 };
        let weighing = |own| Some(Weighing { strengths: Strengths { own, targets: 10.0 }, is_frenzied: false });
        let mut past = Past::default();
        past.be_attacked(0.0, &DamageSettings::default(), clock);

        courage.weigh(weighing(4.0), &past, &settings, clock);
        assert!(courage.should_flee(&facts, &ConfidenceLevels::default()));
        courage.weigh(weighing(6.0), &past, &settings, clock);
        assert!(!courage.should_flee(&facts, &ConfidenceLevels::default()));
        assert!(courage.should_flee(&FleeFacts { best_damage: 0.0, ..facts }, &ConfidenceLevels::default()));
        courage.weigh(weighing(4.0), &Past::default(), &settings, clock);
        assert_eq!(courage.odds, 100.0);
    }
}
