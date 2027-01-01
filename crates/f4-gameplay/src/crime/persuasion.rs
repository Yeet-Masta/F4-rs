//! Bribes and threats.

use f4_core::settings::settings;

use super::Date;

settings! {
    /// What a bribe costs.
    pub struct Bribes {
        /// For each level of the other one. Levels of the player count fully.
        other_level_factor: f32 = Game("fBribeNPCLevelMult", 0.1),
        /// How steeply it rises with the levels.
        curve: f32 = Game("fBribeCostCurve", 1.5),
        /// Factor for all of it.
        scale: f32 = Game("fBribeScale", 1.0),
        /// For each point of the other one's morality.
        morality_factor: f32 = Game("fBribeMoralityMult", 1.0),
        /// For how many days a bribe is good.
        days: i32 = Game("iAINumberDaysToStayBribed", 1),
    }

    /// Who can be intimidated. The factors are for the other one's level, by their confidence.
    pub struct Threats {
        /// For cowards.
        cowardly_factor: f32 = Game("fIntimidateConfidenceMultCowardly", 0.0),
        /// For cautious people.
        cautious_factor: f32 = Game("fIntimidateConfidenceMultCautious", 0.5),
        /// For average people.
        average_factor: f32 = Game("fIntimidateConfidenceMultAverage", 1.0),
        /// For brave people.
        brave_factor: f32 = Game("fIntimidateConfidenceMultBrave", 1.5),
        /// For those who never flee.
        foolhardy_factor: f32 = Game("fIntimidateConfidenceMultFoolhardy", 100.0),
        /// For how many days somebody stays intimidated.
        days: i32 = Game("iAINumberDaysToStayIntimidated", 1),
    }
}

impl Bribes {
    /// What somebody wants, in caps. `perks` is what the player's perks make of it.
    pub fn price(
        &self,
        player_level: u16,
        other_level: u16,
        morality: f32,
        perks: impl FnOnce(f32) -> f32,
    ) -> u32 {
        const TOO_LARGE: f32 = 9_223_372_036_854_775_808.0;
        let level = f32::from(other_level) * self.other_level_factor + f32::from(player_level);
        let greed = morality * self.morality_factor + 1.0;
        let price = perks(level.powf(self.curve) * (self.scale * greed));
        // What does not fit becomes what it does in the original.
        let whole = if price.abs() < TOO_LARGE { price as i64 } else { i64::MIN };
        whole as u32
    }
}

impl Threats {
    /// Whether the player can intimidate somebody. `perks` is what the player's perks make of their level.
    pub fn work(
        &self,
        player_level: u16,
        other_level: u16,
        confidence: u8,
        perks: impl FnOnce(f32) -> f32,
    ) -> bool {
        let factor = match confidence {
            0 => self.cowardly_factor,
            1 => self.cautious_factor,
            2 => self.average_factor,
            3 => self.brave_factor,
            4 => self.foolhardy_factor,
            _ => 1.0,
        };
        perks(player_level.into()) >= f32::from(other_level) * factor
    }
}

/// Somebody does what the player wants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Favor {
    /// Why.
    pub reason: Reason,
    /// The last day on which they do.
    pub until: Date,
}

/// Why somebody does what the player wants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// They got caps.
    Bribed,
    /// They are afraid.
    Intimidated,
}

impl Favor {
    /// For so many days from today.
    pub fn new(reason: Reason, today: Date, days: i32) -> Self {
        Self { reason, until: Date { day: today.day.saturating_add_signed(days), ..today } }
    }

    /// Whether it still holds, and for this reason.
    pub fn holds(&self, reason: Reason, today: Date) -> bool {
        self.reason == reason && today <= self.until
    }
}

#[cfg(test)]
mod tests {
    use super::{Date, Favor, Reason};

    #[test]
    fn favors_end_with_the_month() {
        let day = |month, day| Date { year: 287, month, day };
        let favor = Favor::new(Reason::Bribed, day(9, 30), 1);
        assert!(favor.holds(Reason::Bribed, day(9, 30)));
        assert!(!favor.holds(Reason::Intimidated, day(9, 30)));
        // The 31st of September is before the 1st of October.
        assert!(!favor.holds(Reason::Bribed, day(10, 1)));
    }
}
