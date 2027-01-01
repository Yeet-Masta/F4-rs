//! What happens to areas with enemies while the game runs: which level they get, and when enemies come back.

use f4_core::settings::settings;

use crate::{cast::lowest_bytes, levels::LevelSettings, zone::EncounterZone};

settings! {
    /// When places become as they were.
    pub struct RespawnSettings {
        /// The hours after which a place becomes as it was, in the time of the game.
        hours: i32 = Game("iHoursToRespawnCell", 72),
        /// The same for places whose enemies the player killed.
        hours_if_cleared: i32 = Game("iHoursToRespawnCellCleared", 144),
    }
}

/// What the hours of [`RespawnSettings`] are multiplied by, which depends on the difficulty.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RespawnFactors {
    /// For `hours` (the default object `HoursToRespawnCellMult_DO`).
    pub usual: f32,
    /// For `hours_if_cleared` (the default object `HoursToRespawnCellClearedMult_DO`).
    pub if_cleared: f32,
}

impl RespawnSettings {
    /// Whether a place has to become as it was, when the player left it at an hour `left_at`.
    ///
    /// Hours count from the start of the game. 0 and [`ZoneState::WAS_RESET`] are for places where the player never was.
    pub fn is_over(&self, now: u32, left_at: u32, is_cleared: bool, factors: Option<RespawnFactors>) -> bool {
        if left_at == 0 || left_at == ZoneState::WAS_RESET {
            return true;
        }
        let hours = if is_cleared { self.hours_if_cleared } else { self.hours }.cast_unsigned();
        let hours = match factors {
            Some(factors) => {
                // The original only keeps the lowest bytes.
                lowest_bytes(hours as f32 * if is_cleared { factors.if_cleared } else { factors.usual })
            }
            None => hours,
        };
        now.checked_sub(left_at).is_some_and(|gone| gone > hours)
    }
}

/// What has happened in an [`EncounterZone`], which is saved with the game. Hours count from the start of the game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ZoneState {
    /// The hour when the player left it, or [`WAS_RESET`](Self::WAS_RESET).
    pub left_at: u32,
    /// The hour when the player came there.
    pub entered_at: u32,
    /// The hour when the player came there and everything was as it had been before. 0 if that never happened.
    pub reset_at: u32,
    /// The level that it got when the player came there. 0 if it has none.
    pub level: u16,
}

impl ZoneState {
    /// What `left_at` says after a script has reset the area.
    pub const WAS_RESET: u32 = u32::MAX;

    /// The state after a script has reset the area (`EncounterZone.Reset`).
    pub fn reset(&mut self) {
        self.left_at = Self::WAS_RESET;
        self.level = 0;
    }

    /// Notes that the player came there.
    pub fn enter(&mut self, now: u32, is_cleared: bool, settings: &RespawnSettings, factors: Option<RespawnFactors>) {
        self.entered_at = now;
        if settings.is_over(now, self.left_at, is_cleared, factors) {
            self.reset_at = now;
        }
    }

    /// Gives the area a level, if it has none.
    pub fn choose_level(&mut self, zone: &EncounterZone, player_level: u16, settings: &LevelSettings) {
        if self.level == 0 {
            self.level = zone.level_for(player_level, settings);
        }
    }

    /// Whether the area has to become as it was.
    ///
    /// `is_cleared` is about its location. The [area that stands for none](crate::territory::NO_ZONE) always has to.
    pub fn is_over(
        &self,
        zone: &EncounterZone,
        now: u32,
        is_cleared: bool,
        settings: &RespawnSettings,
        factors: Option<RespawnFactors>,
    ) -> bool {
        zone.flags & EncounterZone::NEVER_RESETS == 0
            && (self.level == 0 || settings.is_over(now, self.left_at, is_cleared, factors))
    }

    /// Whether the area became as it was after the player left one of its cells, so that the cell has to as well.
    pub fn is_newer_than(&self, cell_left_at: u32) -> bool {
        cell_left_at < self.reset_at
    }
}

#[cfg(test)]
mod tests {
    use super::{RespawnFactors, RespawnSettings, ZoneState};
    use crate::{levels::LevelSettings, zone::EncounterZone};

    #[test]
    fn enemies_come_back_after_some_days() {
        let settings = RespawnSettings::default();
        let is_over = |now, is_cleared, factors| settings.is_over(now, 100, is_cleared, factors);
        assert_eq!([50, 172, 173].map(|now| is_over(now, false, None)), [false, false, true]);
        assert_eq!([173, 244, 245].map(|now| is_over(now, true, None)), [false, false, true]);
        let factors = Some(RespawnFactors { usual: 2.0, if_cleared: 0.5 });
        assert_eq!([244, 245].map(|now| is_over(now, false, factors)), [false, true]);
        assert_eq!([172, 173].map(|now| is_over(now, true, factors)), [false, true]);
        assert_eq!([0, u32::MAX].map(|left_at| settings.is_over(1, left_at, false, None)), [true, true]);
    }

    #[test]
    fn an_area_is_reset_once_for_all_its_cells() {
        let (zone, respawn) =
            (EncounterZone { least_level: 5, ..EncounterZone::default() }, RespawnSettings::default());
        let mut state = ZoneState::default();
        assert!(state.is_over(&zone, 10, false, &respawn, None));
        state.enter(10, false, &respawn, None);
        state.choose_level(&zone, 1, &LevelSettings::default());
        // Later, the player is stronger, but the level stays.
        state.choose_level(&zone, 90, &LevelSettings::default());
        state.left_at = 20;
        let expected = ZoneState { left_at: 20, entered_at: 10, reset_at: 10, level: 5 };
        assert_eq!(state, expected);
        assert!(!state.is_over(&zone, 30, false, &respawn, None));
        state.enter(30, false, &respawn, None);
        assert_eq!(state, ZoneState { entered_at: 30, ..expected });
        assert_eq!([9, 10].map(|left_at| state.is_newer_than(left_at)), [true, false]);

        state.reset();
        assert!(state.is_over(&zone, 30, false, &respawn, None));
        let zone = EncounterZone { flags: EncounterZone::NEVER_RESETS, ..zone };
        assert!(!state.is_over(&zone, 30, false, &respawn, None));
    }
}
