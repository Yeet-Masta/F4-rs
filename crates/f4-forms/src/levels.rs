//! The levels that people and places have next to that of the player.

use f4_core::settings::settings;

use crate::{cast::lowest_bytes, person::PersonStats, world::CellLevels, zone::EncounterZone, zone_state::ZoneState};

settings! {
    /// Numbers for the levels of places.
    pub struct LevelSettings {
        /// By how much the level of an area rises with each level of the player above its least one.
        zone_growth: f32 = Game("fLevelScalingMult", 0.6),
        /// By how much the levels of things in the same place can be above it.
        most_above: i32 = Game("iCalcLevelAdjustUp", 1),
        /// By how much the levels of things in the same place can be below it.
        most_below: i32 = Game("iCalcLevelAdjustDown", 1),
        /// The share of the level of the player in cells of a world that do not say anything, if others do.
        share_elsewhere: f32 = Game("fLeveledActorMultEasy", 0.25),
        /// The least level in cells of kind 1.
        least_1: u32 = Game("uDefaultLevelZone01min", 1),
        /// The highest level in cells of kind 1.
        highest_1: u32 = Game("uDefaultLevelZone01max", 9),
        /// The least level in cells of kind 2.
        least_2: u32 = Game("uDefaultLevelZone02min", 10),
        /// The highest level in cells of kind 2.
        highest_2: u32 = Game("uDefaultLevelZone02max", 14),
        /// The least level in cells of kind 3.
        least_3: u32 = Game("uDefaultLevelZone03min", 15),
        /// The highest level in cells of kind 3.
        highest_3: u32 = Game("uDefaultLevelZone03max", 19),
        /// The least level in cells of kind 4.
        least_4: u32 = Game("uDefaultLevelZone04min", 20),
        /// The highest level in cells of kind 4.
        highest_4: u32 = Game("uDefaultLevelZone04max", 24),
        /// The least level in cells of kind 5.
        least_5: u32 = Game("uDefaultLevelZone05min", 25),
        /// The highest level in cells of kind 5.
        highest_5: u32 = Game("uDefaultLevelZone05max", 29),
        /// The least level in cells of kind 6.
        least_6: u32 = Game("uDefaultLevelZone06min", 30),
        /// The highest level in cells of kind 6.
        highest_6: u32 = Game("uDefaultLevelZone06max", 34),
        /// The least level in cells of kind 7.
        least_7: u32 = Game("uDefaultLevelZone07min", 35),
        /// The highest level in cells of kind 7.
        highest_7: u32 = Game("uDefaultLevelZone07max", 39),
        /// The least level in cells of kind 8.
        least_8: u32 = Game("uDefaultLevelZone08min", 40),
        /// The highest level in cells of kind 8.
        highest_8: u32 = Game("uDefaultLevelZone08max", 44),
        /// The least level in cells of kind 9 and above. They have no highest one, whatever
        /// `uDefaultLevelZone09max` says.
        least_9: u32 = Game("uDefaultLevelZone09min", 45),
    }
}

impl PersonStats {
    /// The level of a person while the player has another one.
    pub fn level_beside(&self, player_level: u16) -> u16 {
        /// What `level` counts if it is a factor.
        const STEP: f32 = 0.001;

        if self.flags & Self::DEPENDS_ON_PLAYER == 0 {
            return self.level;
        }
        let factor = f32::from(self.level) * STEP;
        // The original only keeps the lowest bytes.
        let level = lowest_bytes(f32::from(player_level) * factor) as u16;
        if self.least_level != 0 && level < self.least_level {
            // Even if that is above the highest one.
            return self.least_level;
        }
        if self.highest_level != 0 { level.min(self.highest_level) } else { level }
    }
}

impl EncounterZone {
    /// The flag of an area whose enemies never come back.
    pub const NEVER_RESETS: u8 = 1 << 0;
    /// The flag of an area whose level can be below its least one, if that of the player is.
    pub const FITS_WEAK_PLAYER: u8 = 1 << 1;

    /// The level that the area gets when a player of this level comes there.
    pub fn level_for(&self, player_level: u16, settings: &LevelSettings) -> u16 {
        let least = u16::from(self.least_level);
        let level = if player_level >= least {
            // The original only keeps the lowest bytes.
            lowest_bytes(f32::from(player_level - least) * settings.zone_growth + f32::from(least)) as u16
        } else if self.flags & Self::FITS_WEAK_PLAYER != 0 {
            player_level
        } else {
            least
        };
        // The field is a number without a sign.
        match self.highest_level.cast_unsigned() {
            0 => level,
            highest => level.min(highest.into()),
        }
    }
}

impl LevelSettings {
    /// The least and the highest level for a kind of cells.
    fn limits(&self, kind: u8) -> (u32, u32) {
        match kind {
            0 | 1 => (self.least_1, self.highest_1),
            2 => (self.least_2, self.highest_2),
            3 => (self.least_3, self.highest_3),
            4 => (self.least_4, self.highest_4),
            5 => (self.least_5, self.highest_5),
            6 => (self.least_6, self.highest_6),
            7 => (self.least_7, self.highest_7),
            8 => (self.least_8, self.highest_8),
            9.. => (self.least_9, u32::MAX),
        }
    }
}

impl CellLevels {
    /// The kind of a cell, which says how strong enemies are there. Nothing if the world does not say it.
    ///
    /// The rows go from north to south, and [`first`](Self::first) is the cell in the north-west.
    pub fn kind_at(&self, [x, y]: [i32; 2]) -> Option<u8> {
        let [width, height] = self.size.map(usize::from);
        // For cells to the west or the north, the original reads what is before its list.
        let column = usize::try_from(x.wrapping_sub(self.first[0].into())).ok().filter(|column| *column < width)?;
        let row = usize::try_from(i32::from(self.first[1]).wrapping_sub(y)).ok().filter(|row| *row < height)?;
        self.levels.get(row * width + column).copied().filter(|kind| *kind != 0)
    }

    /// The level of a cell for a player.
    pub fn level_for(&self, cell: [i32; 2], player_level: u16, settings: &LevelSettings) -> u16 {
        let player = u32::from(player_level);
        let level = match self.kind_at(cell) {
            Some(kind) => {
                let (least, highest) = settings.limits(kind);
                // If the least one is above the highest one, strong players still get the latter.
                if player > highest { highest } else { player.max(least) }
            }
            None => lowest_bytes(f32::from(player_level) * settings.share_elsewhere).max(1),
        };
        // The original only keeps the lowest bytes.
        level as u16
    }
}

/// What the level of a place follows from. [`Territories::place`](crate::territory::Territories::place) finds it.
#[derive(Clone, Copy, Debug)]
pub enum Place<'a> {
    /// An area with enemies, and what has happened there.
    Zone(&'a EncounterZone, ZoneState),
    /// A cell in a world that has levels for its cells, as x and y.
    Cell(&'a CellLevels, [i32; 2]),
    /// Somewhere that only the level of the player counts for.
    Anywhere,
}

impl Place<'_> {
    /// The level of the place. An area keeps the one that it got when the player came there.
    pub fn level(self, player_level: u16, settings: &LevelSettings) -> u16 {
        self.level_or_0(player_level, settings).max(1)
    }

    fn level_or_0(self, player_level: u16, settings: &LevelSettings) -> u16 {
        match self {
            Self::Zone(_, ZoneState { level: known @ 1.., .. }) => known,
            Self::Zone(zone, _) => zone.level_for(player_level, settings),
            Self::Cell(levels, cell) => levels.level_for(cell, player_level, settings),
            Self::Anywhere => player_level,
        }
    }
}

/// Makes the levels of things differ a little from one to the next.
///
/// With the usual settings, the first one is one level above its place, the second one is one below it, and the third
/// one fits. Then it begins anew.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LevelVariation(u16);

impl LevelVariation {
    /// The level of the next thing.
    pub fn next_level(&mut self, place: Place<'_>, player_level: u16, settings: &LevelSettings) -> u16 {
        self.0 = self.0.wrapping_add(1);
        if i32::from(self.0) > settings.most_above {
            // A number below 0 is a very high one here. Adding it is right all the same, as the sum wraps around.
            self.0 = (settings.most_below as u16).wrapping_neg();
        }
        place.level_or_0(player_level, settings).wrapping_add(self.0).max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::{LevelSettings, LevelVariation, Place};
    use crate::{person::PersonStats, world::CellLevels, zone::EncounterZone, zone_state::ZoneState};

    #[test]
    fn people_can_follow_the_level_of_the_player() {
        let stats = |flags, level, least_level, highest_level| PersonStats {
            flags,
            level,
            least_level,
            highest_level,
            ..PersonStats::default()
        };
        assert_eq!(stats(0, 1500, 20, 30).level_beside(10), 1500);
        let beside =
            |least, highest, player| stats(PersonStats::DEPENDS_ON_PLAYER, 1500, least, highest).level_beside(player);
        assert_eq!([1, 10, 15].map(|player| beside(0, 0, player)), [1, 15, 22]);
        assert_eq!([1, 15, 30].map(|player| beside(20, 30, player)), [20, 22, 30]);
        assert_eq!(beside(40, 30, 1), 40);
    }

    #[test]
    fn areas_grow_slower_than_the_player() {
        let settings = LevelSettings::default();
        let zone = EncounterZone { least_level: 20, highest_level: 30, ..EncounterZone::default() };
        assert_eq!([1, 20, 30, 99].map(|player| zone.level_for(player, &settings)), [20, 20, 26, 30]);
        let zone = EncounterZone { flags: EncounterZone::FITS_WEAK_PLAYER, highest_level: -56, ..zone };
        assert_eq!([1, 30, 1000].map(|player| zone.level_for(player, &settings)), [1, 26, 200]);
    }

    #[test]
    fn areas_keep_their_level() {
        let zone = EncounterZone { least_level: 20, ..EncounterZone::default() };
        let level = |level| {
            Place::Zone(&zone, ZoneState { level, ..ZoneState::default() }).level(50, &LevelSettings::default())
        };
        assert_eq!([0, 7].map(level), [38, 7]);
    }

    #[test]
    fn cells_of_worlds_have_levels() {
        let settings = LevelSettings::default();
        // Two columns from -3 to the east, and two rows from 5 to the south.
        let levels = CellLevels { first: [-3, 5], size: [2, 2], levels: vec![1, 2, 0, 200] };
        let at = |cell, player| levels.level_for(cell, player, &settings);
        assert_eq!([5, 50].map(|player| at([-3, 5], player)), [5, 9]);
        assert_eq!([5, 12, 50].map(|player| at([-2, 5], player)), [10, 12, 14]);
        assert_eq!([5, 5000].map(|player| at([-2, 4], player)), [45, 5000]);
        // Nothing is said about these, and the last four are outside.
        for cell in [[-3, 4], [-4, 5], [-1, 5], [-3, 6], [-3, 3]] {
            assert_eq!([1, 50].map(|player| at(cell, player)), [1, 12]);
        }
    }

    #[test]
    fn levels_vary_in_turns() {
        let (settings, mut variation) = (LevelSettings::default(), LevelVariation::default());
        let mut next = |player| variation.next_level(Place::Anywhere, player, &settings);
        assert_eq!([10, 10, 10, 10, 1, 1].map(&mut next), [11, 9, 10, 11, 1, 1]);
    }
}
