//! Areas with enemies while the game runs: how strong the enemies are, and when new ones come.

use std::{collections::HashMap, num::NonZero};

use f4_core::settings;
use f4_forms::{Forms, Link, world::CellLevels, zone::EncounterZone};
use glam::Vec2;

use super::square_at;

/// Stands for a time when the player was somewhere if they never were there. Then all there is made anew.
pub const NEVER: u32 = u32::MAX;

/// Flag of an [`EncounterZone`] whose enemies never come back.
pub const NEVER_RESETS: u8 = 1;
/// Flag of an [`EncounterZone`] whose enemies are as weak as a player below its least level.
pub const FOLLOWS_WEAK_PLAYERS: u8 = 1 << 1;

settings! {
    /// How the level of enemies follows that of the player.
    pub struct ZoneLevels {
        /// How many levels an area gains for each level of the player above its least one.
        growth: f32 = Game("fLevelScalingMult", 0.6),
        /// What the player's level is multiplied by where a world with levels has none for a square.
        elsewhere: f32 = Game("fLeveledActorMultEasy", 0.25),
        /// How far the level of things goes up in turn.
        most_above: i32 = Game("iCalcLevelAdjustUp", 1),
        /// How far it goes down.
        most_below: i32 = Game("iCalcLevelAdjustDown", 1),
    }

    /// The levels that squares of a world have, by the number that the world says.
    pub struct SquareLevels {
        /// The least for 1.
        least_1: u32 = Game("uDefaultLevelZone01min", 1),
        /// The highest for 1.
        highest_1: u32 = Game("uDefaultLevelZone01max", 9),
        /// The least for 2.
        least_2: u32 = Game("uDefaultLevelZone02min", 10),
        /// The highest for 2.
        highest_2: u32 = Game("uDefaultLevelZone02max", 14),
        /// The least for 3.
        least_3: u32 = Game("uDefaultLevelZone03min", 15),
        /// The highest for 3.
        highest_3: u32 = Game("uDefaultLevelZone03max", 19),
        /// The least for 4.
        least_4: u32 = Game("uDefaultLevelZone04min", 20),
        /// The highest for 4.
        highest_4: u32 = Game("uDefaultLevelZone04max", 24),
        /// The least for 5.
        least_5: u32 = Game("uDefaultLevelZone05min", 25),
        /// The highest for 5.
        highest_5: u32 = Game("uDefaultLevelZone05max", 29),
        /// The least for 6.
        least_6: u32 = Game("uDefaultLevelZone06min", 30),
        /// The highest for 6.
        highest_6: u32 = Game("uDefaultLevelZone06max", 34),
        /// The least for 7.
        least_7: u32 = Game("uDefaultLevelZone07min", 35),
        /// The highest for 7.
        highest_7: u32 = Game("uDefaultLevelZone07max", 39),
        /// The least for 8.
        least_8: u32 = Game("uDefaultLevelZone08min", 40),
        /// The highest for 8.
        highest_8: u32 = Game("uDefaultLevelZone08max", 44),
        /// The least for 9 and above, which have no highest one.
        least_9: u32 = Game("uDefaultLevelZone09min", 45),
    }

    /// How many hours after the player left a place everything there comes back.
    pub struct RespawnHours {
        /// Where a boss is still alive.
        usual: i32 = Game("iHoursToRespawnCell", 72),
        /// In a location that was cleared.
        cleared: i32 = Game("iHoursToRespawnCellCleared", 144),
    }
}

impl ZoneLevels {
    /// The level that an area gets while the player has this one.
    pub fn level(&self, zone: &EncounterZone, player: u16) -> u16 {
        let least = u16::from(zone.least_level);
        let level = if player >= least {
            whole_level(f32::from(player - least) * self.growth + f32::from(least)) as u16
        } else if zone.flags & FOLLOWS_WEAK_PLAYERS != 0 {
            player
        } else {
            least
        };
        // Records have a number with a sign here, and the game reads it without one.
        match zone.highest_level as u8 {
            0 => level,
            highest => level.min(highest.into()),
        }
    }

    /// The level at a point of a world without an area with enemies there.
    pub fn level_in_world(&self, levels: &CellLevels, squares: &SquareLevels, position: Vec2, player: u16) -> u16 {
        let player_level = u32::from(player);
        let level = match level_number(levels, position) {
            None => (whole_level(f32::from(player) * self.elsewhere) as u32).max(1),
            Some(number) => {
                let (least, highest) = squares.range(number);
                // In this order, as the two can be the wrong way around.
                if player_level > highest { highest } else { player_level.max(least) }
            }
        };
        level as u16
    }
}

impl SquareLevels {
    /// The least and the highest level for a number that is not 0.
    fn range(&self, number: u8) -> (u32, u32) {
        match number {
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

/// The number that a world has for the square at a point, if it is not 0.
fn level_number(levels: &CellLevels, position: Vec2) -> Option<u8> {
    let [x, y] = square_at(position);
    let [first_x, first_y] = levels.first.map(i32::from);
    let [width, height] = levels.size.map(i32::from);
    // The rows go from north to south.
    let (column, row) = (x.wrapping_sub(first_x), first_y.wrapping_sub(y));
    if column >= width || row >= height {
        return None;
    }
    // West of the first column, the original gets to the row above.
    let place = usize::try_from(i64::from(row) * i64::from(width) + i64::from(column)).ok()?;
    levels.levels.get(place).copied().filter(|&number| number != 0)
}

/// A number without what is behind the point. What does not fit becomes the lowest one, as in the original.
fn whole_level(number: f32) -> i64 {
    if number.abs() < 9_223_372_036_854_775_808.0 { number as i64 } else { i64::MIN }
}

/// Lets the level of things differ a little: one thing after another gets a higher one, up to the highest, and then
/// it begins again below.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LevelSpread(u16);

impl LevelSpread {
    /// The level of the next thing in a place with this level.
    pub fn next(&mut self, level: u16, settings: &ZoneLevels) -> u16 {
        self.0 = self.0.wrapping_add(1);
        if i32::from(self.0) > settings.most_above {
            self.0 = (settings.most_below as u16).wrapping_neg();
        }
        level.wrapping_add(self.0)
    }
}

/// When everything in a place comes back.
#[derive(Clone, Copy, Debug, Default)]
pub struct Respawn {
    /// The settings.
    pub hours: RespawnHours,
    /// What the hours are multiplied by, the value of the global in `HoursToRespawnCellMult_DO`.
    pub multiplier: Option<f32>,
    /// The same for cleared locations, from `HoursToRespawnCellClearedMult_DO`. Without the other one, it does nothing.
    pub cleared_multiplier: Option<f32>,
}

impl Respawn {
    /// Whether everything comes back in a place where the player was last at `last_seen`.
    pub fn is_due(&self, now: u32, last_seen: u32, is_cleared: bool) -> bool {
        if last_seen == 0 || last_seen == NEVER {
            return true;
        }
        let hours = if is_cleared { self.hours.cleared } else { self.hours.usual } as u32;
        let hours = match self.multiplier {
            None => hours,
            Some(usual) => {
                let multiplier = if is_cleared { self.cleared_multiplier.unwrap_or(1.0) } else { usual };
                whole_level(hours as f32 * multiplier) as u32
            }
        };
        now > last_seen && now - last_seen > hours
    }
}

/// What can change about an area with enemies. Times are in hours since the beginning of the game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ZoneState {
    /// The level of its enemies, once it is decided. Only a script can undo that.
    pub level: Option<NonZero<u16>>,
    /// When the player came last, or 0.
    pub entered_at: u32,
    /// When the player left last, 0, or [`NEVER`].
    pub left_at: u32,
    /// When the player came so late that everything had come back, or 0.
    pub reset_at: u32,
}

impl ZoneState {
    /// Notes that the player left.
    pub fn leave(&mut self, now: u32) {
        self.left_at = now;
    }

    /// Notes that the player came. `is_cleared` is about the location of the area.
    pub fn enter(&mut self, now: u32, is_cleared: bool, respawn: &Respawn) {
        self.entered_at = now;
        if respawn.is_due(now, self.left_at, is_cleared) {
            self.reset_at = now;
        }
    }

    /// Decides the level, if it is not decided yet.
    pub fn decide_level(&mut self, zone: &EncounterZone, player: u16, settings: &ZoneLevels) {
        self.level = self.level.or_else(|| NonZero::new(settings.level(zone, player)));
    }

    /// Makes everything there come back, with a new level, as a script wants it.
    pub fn reset(&mut self) {
        self.left_at = NEVER;
        self.level = None;
    }

    /// Whether everything there comes back now.
    pub fn should_reset(&self, zone: &EncounterZone, now: u32, is_cleared: bool, respawn: &Respawn) -> bool {
        zone.flags & NEVER_RESETS == 0 && (self.level.is_none() || respawn.is_due(now, self.left_at, is_cleared))
    }

    /// Whether everything came back since the player left a cell of it.
    pub fn was_reset_since(&self, left_cell_at: u32) -> bool {
        self.reset_at != 0 && left_cell_at < self.reset_at
    }
}

/// All areas with enemies that something changed about.
#[derive(Clone, Debug, Default)]
pub struct Zones {
    states: HashMap<Link<EncounterZone>, ZoneState>,
}

impl Zones {
    /// What is known of an area. Nothing is, of one where the player never was.
    pub fn get(&self, zone: Link<EncounterZone>) -> ZoneState {
        self.states.get(&zone).copied().unwrap_or_default()
    }

    /// What is known of an area, to change it.
    pub fn get_or_add(&mut self, zone: Link<EncounterZone>) -> &mut ZoneState {
        self.states.entry(zone).or_default()
    }
}

/// What the levels of places depend on.
#[derive(Clone, Copy, Debug)]
pub struct Levels<'a> {
    /// What was decided already.
    pub zones: &'a Zones,
    /// How levels follow that of the player.
    pub settings: &'a ZoneLevels,
    /// The levels of squares of land.
    pub squares: &'a SquareLevels,
    /// The level of the player.
    pub player: u16,
}

impl Levels<'_> {
    /// The level of an area: what was decided, or else what would be decided now.
    pub fn of_zone(&self, zone: Link<EncounterZone>, forms: &Forms) -> Option<u16> {
        let record = &forms.get(zone)?.data;
        let decided = self.zones.get(zone).level.map(NonZero::get);
        Some(decided.unwrap_or_else(|| self.settings.level(record, self.player)))
    }

    /// The level at a point of a world without an area with enemies there.
    pub fn at(&self, levels: &CellLevels, position: Vec2) -> u16 {
        self.settings.level_in_world(levels, self.squares, position, self.player)
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::{world::CellLevels, zone::EncounterZone};
    use glam::Vec2;

    use super::{LevelSpread, NEVER, NEVER_RESETS, Respawn, SquareLevels, ZoneLevels, ZoneState};

    #[test]
    fn areas_grow_more_slowly_than_the_player() {
        let levels = ZoneLevels::default();
        let mut zone = EncounterZone { least_level: 10, ..EncounterZone::default() };
        // 10 + 0.6 * 10
        assert_eq!([1, 10, 20].map(|player| levels.level(&zone, player)), [10, 10, 16]);
        zone.highest_level = 12;
        zone.flags = super::FOLLOWS_WEAK_PLAYERS;
        assert_eq!([1, 10, 20].map(|player| levels.level(&zone, player)), [1, 10, 12]);
        // 200 in the record.
        zone.highest_level = -56;
        assert_eq!(levels.level(&zone, 1000), 200);
    }

    #[test]
    fn squares_have_levels_of_their_own() {
        let levels = CellLevels { first: [-1, 1], size: [2, 2], levels: vec![1, 0, 9, 2] };
        let at = |x: f32, y: f32, player: u16| {
            ZoneLevels::default().level_in_world(&levels, &SquareLevels::default(), Vec2::new(x, y), player)
        };
        assert_eq!([1, 30].map(|player| at(-1.0, 5000.0, player)), [1, 9]);
        assert_eq!([1, 12, 30].map(|player| at(1.0, 1.0, player)), [10, 12, 14]);
        assert_eq!([1, 2000].map(|player| at(-1.0, 1.0, player)), [45, 2000]);
        // A quarter of the player's where there is none, but at least 1.
        assert_eq!([2, 30].map(|player| at(1.0, 5000.0, player)), [1, 7]);
        assert_eq!(at(1.0e6, 1.0, 30), 7);
    }

    #[test]
    fn things_get_levels_above_and_below_in_turn() {
        let mut spread = LevelSpread::default();
        let levels = ZoneLevels::default();
        assert_eq!([0; 5].map(|_| spread.next(10, &levels)), [11, 9, 10, 11, 9]);
    }

    #[test]
    fn everything_comes_back_after_three_days() {
        let mut respawn = Respawn::default();
        assert_eq!([72, 73].map(|hours| respawn.is_due(100 + hours, 100, false)), [false, true]);
        assert_eq!([144, 145].map(|hours| respawn.is_due(100 + hours, 100, true)), [false, true]);
        assert!(respawn.is_due(1, 0, false) && respawn.is_due(1, NEVER, false) && !respawn.is_due(1, 2, false));
        respawn.multiplier = Some(0.5);
        assert_eq!([36, 37].map(|hours| respawn.is_due(100 + hours, 100, false)), [false, true]);
    }

    #[test]
    fn a_level_stays_until_a_script_resets_it() {
        let (levels, respawn) = (ZoneLevels::default(), Respawn::default());
        let zone = EncounterZone { least_level: 5, ..EncounterZone::default() };
        let mut state = ZoneState::default();
        state.enter(10, false, &respawn);
        state.decide_level(&zone, 5, &levels);
        state.decide_level(&zone, 50, &levels);
        assert_eq!(state.level.map(u16::from), Some(5));
        state.leave(20);
        assert!(!state.should_reset(&zone, 92, false, &respawn) && state.should_reset(&zone, 93, false, &respawn));
        state.enter(93, false, &respawn);
        assert!(state.was_reset_since(20) && !state.was_reset_since(93));

        state.reset();
        assert!(state.should_reset(&zone, 94, false, &respawn));
        let never = EncounterZone { flags: NEVER_RESETS, ..zone };
        assert!(!state.should_reset(&never, 94, false, &respawn));
    }
}
