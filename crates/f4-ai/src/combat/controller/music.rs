//! When the music of a fight plays.

use f4_core::settings::settings;
use f4_world::time::{Clock, TimeStamp, Timer};

settings! {
    /// When the music of a fight plays.
    pub struct MusicSettings {
        /// Seconds between two decisions.
        interval: f32 = Game("fCombatMusicUpdateTime", 1.0),
        /// Seconds for which it goes on after the last fight.
        rest: f32 = Game("fCombatMusicStopTime", 5.0),
        /// How near a fight of others has to be to start it.
        inner_radius: f32 = Game("fCombatMusicNearCombatInnerRadius", 2500.0),
        /// How near a fight of others has to be for it to go on.
        outer_radius: f32 = Game("fCombatMusicNearCombatOuterRadius", 3500.0),
        /// It starts if the player is less than so many times as strong as those who attack.
        player_ratio: f32 = Game("fCombatMusicPlayerTargetedThreatRatio", 2.0),
        /// How much the strength of the player counts when others fight.
        player_strength: f32 = Game("fCombatMusicPlayerNearStrengthMult", 1.0),
    }
}

/// What has to be done with the music.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackChange {
    /// It starts.
    Start,
    /// It ends.
    Stop,
}

/// How strong the player and a group are against each other.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Duel {
    health: f32,
    group: f32,
    /// What the player does to each member, times its health.
    player: f32,
}

impl Duel {
    /// Adds somebody of the group: their health, how strong they are against the player, and the player against them.
    pub fn add(&mut self, health: f32, strength: f32, player: f32) {
        self.health += health;
        self.group += strength;
        self.player += player * health;
    }

    /// The strength of the player, on average.
    fn player(&self) -> f32 {
        if self.health > 0.0 { self.player / self.health } else { 0.0 }
    }

    /// How many times as strong as the group the player is.
    fn player_ratio(&self) -> f32 {
        if self.group > 0.0 { self.player() / self.group } else { f32::MAX }
    }
}

/// A group that fights, as far as the music is concerned.
pub trait Battle {
    /// Whether it really fights: it has targets, does not search for them, and does not flee.
    fn is_open(&self) -> bool;
    /// Whether the player is one of its targets.
    fn hunts_player(&self) -> bool;
    /// Whether it lost the player.
    fn has_lost_player(&self) -> bool;
    /// Whether it is a fight that deserves music though the player is not in it.
    fn is_worth_music(&self) -> bool;
    /// Whether one of its members is so near to the player.
    fn is_near_player(&self, radius: f32) -> bool;
    /// Whether the player noticed one of its members.
    fn is_noticed_by_player(&self) -> bool;
    /// How strong it is against the player. Who flees does not count, and with `only_noticed` only those whom the player
    /// noticed.
    fn duel(&self, only_noticed: bool) -> Duel;
}

impl MusicSettings {
    /// Whether any of the fights deserves music.
    pub fn should_play<B: Battle>(&self, battles: impl IntoIterator<Item = B>, is_playing: bool) -> bool {
        let mut is_noticed = false;
        let mut danger = 0.0;
        battles.into_iter().filter(Battle::is_open).any(|battle| {
            if battle.hunts_player() {
                return !battle.has_lost_player()
                    && (is_playing || battle.duel(true).player_ratio() < self.player_ratio);
            }
            if !battle.is_worth_music() {
                return false;
            }
            if is_playing {
                return battle.is_near_player(self.outer_radius);
            }
            if !battle.is_near_player(self.inner_radius) {
                return false;
            }
            is_noticed = is_noticed || battle.is_noticed_by_player();
            let duel = battle.duel(false);
            let player = duel.player();
            if player > 0.0 {
                danger += duel.group / (player * self.player_strength);
            }
            is_noticed && danger > 1.0
        })
    }
}

/// The music of fights.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Music {
    /// When it began to play, or never if it does not.
    pub(super) started_at: TimeStamp,
    /// Runs while no fight deserves it any more, until it ends.
    pub(super) stop: Timer,
    /// Runs until the next decision.
    pub(super) next: Timer,
}

impl Music {
    /// Whether it plays.
    pub fn is_playing(&self) -> bool {
        self.started_at != TimeStamp::NEVER
    }

    /// Decides whether it plays, if it is time for it. `should_play` is asked with whether it plays already.
    pub fn update(
        &mut self,
        should_play: impl FnOnce(bool) -> bool,
        settings: &MusicSettings,
        clock: Clock,
    ) -> Option<TrackChange> {
        if !self.next.is_over(clock) {
            return None;
        }
        self.next = Timer::start(settings.interval, clock);
        match (self.is_playing(), should_play(self.is_playing())) {
            // As in the original, the time until it ends goes on if a fight deserves it again meanwhile.
            (true, true) | (false, false) => None,
            (false, true) => {
                (self.started_at, self.stop) = (TimeStamp::now(clock), Timer::STOPPED);
                Some(TrackChange::Start)
            }
            (true, false) if !self.stop.is_started() => {
                self.stop = Timer::start(settings.rest, clock);
                None
            }
            (true, false) if !self.stop.is_over(clock) => None,
            (true, false) => {
                (self.started_at, self.stop) = (TimeStamp::NEVER, Timer::STOPPED);
                Some(TrackChange::Stop)
            }
        }
    }

    /// Ends it at once, as before a save is loaded.
    pub fn reset(&mut self) -> Option<TrackChange> {
        let was_playing = self.is_playing();
        *self = Self::default();
        was_playing.then_some(TrackChange::Stop)
    }
}

#[cfg(test)]
mod tests {
    use f4_world::time::Clock;

    use super::{Music, MusicSettings, TrackChange};

    #[test]
    fn it_goes_on_for_a_while() {
        let (mut music, settings, mut clock) = (Music::default(), MusicSettings::default(), Clock::default());
        let mut second = |should_play| {
            let change = music.update(|_| should_play, &settings, clock);
            clock.advance(1.0);
            change
        };
        assert_eq!(second(true), Some(TrackChange::Start));
        assert_eq!([(); 5].map(|()| second(false)), [None; 5]);
        assert_eq!(second(false), Some(TrackChange::Stop));
        assert_eq!(second(false), None);
    }
}
