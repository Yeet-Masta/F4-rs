//! What the player is told about who notices them.

use f4_core::settings;

use super::{Awareness, Levels};

settings! {
    /// How the meter gets from a level to a percentage.
    pub struct MeterScale {
        /// Detection level of somebody who sees nothing. It is 100 percent hidden.
        unseen: f32 = Game("fSneakVisualBaseValue", -20.0),
        /// Detection level of somebody who hears nothing.
        unheard: f32 = Game("fSneakSoundBaseValue", -20.0),
    }
}

settings! {
    /// How much the player learns to sneak.
    pub struct Lessons {
        /// For hiding from everybody in a fight.
        hidden: f32 = Game("fSkillUsageSneakHidden", 2.5),
    }
}

impl Lessons {
    /// What the player learns when it changes whether all in a fight have lost them.
    pub fn for_hiding(&self, is_in_combat: bool, is_hidden: bool) -> Option<f32> {
        (is_in_combat && is_hidden).then_some(self.hidden)
    }
}

/// What the word on the meter says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Nobody notices the player.
    #[default]
    Hidden,
    /// Somebody notices them, and there is no fight.
    Detected,
    /// Somebody looks for them.
    Caution,
    /// Somebody fights them.
    Danger,
}

/// The one of all others who notices somebody most.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notice {
    /// Their level, or [`Levels::NONE`] without anybody.
    pub level: i16,
    /// How many have nothing between them and the target.
    pub onlookers: u32,
}

/// What the player does and what goes on around them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Situation {
    /// A fight in which somebody knows where the player is.
    Fight {
        /// How far they are from losing the player, from 0 to just below 1.
        lost: f32,
    },
    /// A fight in which all have lost the player.
    Search {
        /// What is left of the points for stealth in this fight.
        points: f32,
    },
    /// No fight.
    Peace {
        /// Who notices the player most.
        notice: Notice,
        /// Whether the player moves.
        is_moving: bool,
    },
}

/// The meter that is shown while the player sneaks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meter {
    /// What it says.
    pub mode: Mode,
    /// How far it is open, from 0 to 100.
    pub percent: i32,
    /// Whether it warns.
    pub is_warning: bool,
    /// Whether the player learns to sneak by this. They do not without onlookers, and not while they stand still.
    pub teaches: bool,
}

impl MeterScale {
    /// Who notices somebody most, from what all of them know.
    ///
    /// If the last of them notices nothing, and the best one hears nothing either, what the best one sees counts, even
    /// if it is less. That is how the original does it.
    pub fn most(&self, all: impl IntoIterator<Item = Awareness>) -> Notice {
        let mut notice = Notice { level: Levels::NONE, onlookers: 0 };
        let mut best = None;
        let mut last = Levels::NONE;
        for awareness in all {
            last = awareness.levels.highest();
            notice.onlookers += u32::from(awareness.unobstructed);
            if last > notice.level {
                notice.level = last;
                best = Some(awareness.levels);
            }
        }
        if let Some(Levels { sight, sound }) = best
            && last < 0
            && sound > sight
            && self.unheard >= f32::from(sound)
        {
            notice.level = sight;
        }
        notice
    }

    /// What the meter shows.
    pub fn meter(&self, situation: Situation) -> Meter {
        let (mode, percent, teaches) = match situation {
            Situation::Fight { lost } => (Mode::Danger, (lost * 100.0) as i32, true),
            Situation::Search { points } => (Mode::Caution, points as i32, true),
            Situation::Peace { notice: Notice { level, onlookers }, is_moving } => {
                let mode = if level > 0 { Mode::Detected } else { Mode::Hidden };
                let level = i32::from(level);
                let percent = if level < 0 { level.wrapping_mul((100.0 / self.unseen) as i32) } else { level };
                (mode, percent, onlookers > 0 && is_moving)
            }
        };
        let is_warning = !matches!(situation, Situation::Peace { .. });
        Meter { mode, percent: percent.clamp(0, 100), is_warning, teaches }
    }
}

#[cfg(test)]
mod tests {
    use super::{Awareness, Levels, MeterScale, Mode, Notice, Situation};

    #[test]
    fn who_is_seen_is_not_hidden() {
        let meter = |level| {
            let notice = Notice { level, onlookers: 1 };
            let meter = MeterScale::default().meter(Situation::Peace { notice, is_moving: true });
            (meter.mode, meter.percent)
        };
        assert_eq!(meter(-20), (Mode::Hidden, 100));
        assert_eq!(meter(-4), (Mode::Hidden, 20));
        assert_eq!(meter(0), (Mode::Hidden, 0));
        assert_eq!(meter(150), (Mode::Detected, 100));
    }

    #[test]
    fn the_one_who_notices_most_counts() {
        let all = [[-10, -20], [5, -20], [-30, -20]].map(|[sight, sound]| Awareness {
            levels: Levels { sight, sound },
            unobstructed: sight > -20,
            ..Awareness::default()
        });
        assert_eq!(MeterScale::default().most(all), Notice { level: 5, onlookers: 2 });
        assert_eq!(MeterScale::default().most([all[2]]), Notice { level: -30, onlookers: 0 });
        assert_eq!(MeterScale::default().most([]), Notice { level: -1000, onlookers: 0 });
    }
}
