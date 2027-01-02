//! Small rules about the player.

use f4_core::settings::settings;

settings! {
    /// When the game may be saved by itself as the player opens a menu.
    pub struct SafeToSave {
        /// The player needs more of their health than this, as a part of all of it.
        health: f32 = Ini("fPlayerHealthSaveOnPauseLimit:GamePlay", 0.25),
    }

    /// How long somebody remembers that they warned the player who came too close to their pockets.
    pub struct WarningTime {
        /// The seconds.
        seconds: f32 = Game("fWarningTimer", 5.0),
    }
}

impl SafeToSave {
    /// Whether it may. `health` is the part that the player has left.
    pub fn allows(&self, is_in_fight: bool, health: f32) -> bool {
        !is_in_fight && health > self.health
    }
}

/// How often the player was warned to keep out of pockets.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Warnings {
    /// How often.
    pub count: u32,
    /// The seconds until that is forgotten, if it is not already.
    pub seconds_left: Option<f32>,
}

impl Warnings {
    /// Somebody warned the player. Another warning does not make it last longer.
    pub fn warn(&mut self, time: &WarningTime) {
        self.count = self.count.wrapping_add(1);
        self.seconds_left.get_or_insert(time.seconds);
    }
}

#[cfg(test)]
mod tests {
    use super::{SafeToSave, WarningTime, Warnings};

    #[test]
    fn a_second_warning_does_not_last_longer() {
        let (time, mut warnings) = (WarningTime::default(), Warnings::default());
        warnings.warn(&time);
        warnings.seconds_left = Some(2.0);
        warnings.warn(&time);
        assert_eq!(warnings, Warnings { count: 2, seconds_left: Some(2.0) });
    }

    #[test]
    fn nobody_saves_in_a_fight() {
        let safe = SafeToSave::default();
        assert_eq!(
            [(false, 0.5), (true, 0.5), (false, 0.25)].map(|(fights, health)| safe.allows(fights, health)),
            [true, false, false]
        );
    }
}
