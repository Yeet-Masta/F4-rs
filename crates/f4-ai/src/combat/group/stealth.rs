//! How well a target is hidden from a group that fights it.

use f4_core::settings::settings;
use f4_world::time::{Clock, TimeStamp, Timer};

use super::{HuntSettings, Scene, Squad, Target, target::Marks};
use crate::detection::Levels;

settings! {
    /// How fast targets get stealth points, and how they lose them.
    pub struct StealthSettings {
        /// The most that there can be.
        most_points: f32 = Game("fCombatStealthPointMax", 100.0),
        /// Who sees more of somebody who sneaks than this finds them, however many points they have.
        sneaking_sight: i32 = Game("iCombatStealthPointSneakDetectionVisualThreshold", 70),
        /// The same for somebody who does not sneak.
        sight: i32 = Game("iCombatStealthPointDetectionVisualThreshold", 25),
        /// Who hears more of somebody who sneaks than this finds them.
        sneaking_sound: i32 = Game("iCombatStealthPointSneakDetectionSoundThreshold", 40),
        /// The same for somebody who does not sneak.
        sound: i32 = Game("iCombatStealthPointDetectionSoundThreshold", 30),
        /// But only if they are nearer than this.
        sound_radius: f32 = Game("fCombatStealthPointDetectionSoundThresholdRadius", 512.0),
        /// No more points are left after an attack.
        attacked_max: f32 = Game("fCombatStealthPointAttackedMaxValue", 65.0),
        /// No more points are left after somebody was killed.
        killed_max: f32 = Game("fCombatStealthPointKilledMaxValue", 50.0),
        /// No more points are left after a noise.
        heard_max: f32 = Game("fCombatStealthPointDetectedEventMaxValue", 80.0),
        /// Points lost each second for each level of what is seen.
        sight_drain: f32 = Game("fCombatStealthPointDrainVisualMult", 3.0),
        /// The same for what is heard.
        sound_drain: f32 = Game("fCombatStealthPointDrainSoundMult", 1.5),
        /// So many points stay with somebody who is only heard.
        sound_floor: f32 = Game("fCombatStealthPointSoundThreshold", 20.0),
        /// Unless nothing is between them and they are as loud as this.
        open_sound: f32 = Game("fCombatStealthPointLOSSoundValueThreshold", 50.0),
        /// Points gained each second by somebody who was noticed, and is lost now.
        lost_gain: f32 = Game("fCombatStealthPointRegenLostMult", 10.0),
        /// By somebody who was never noticed, but attacked.
        hostile_gain: f32 = Game("fCombatStealthPointRegenHostileMult", 10.0),
        /// By everybody else.
        alert_gain: f32 = Game("fCombatStealthPointRegenAlertMult", 20.0),
        /// At least so many, however near they are.
        min_gain: f32 = Game("fCombatStealthPointRegenMin", 1.0),
        /// Seconds without a trace until somebody who was noticed gets points.
        lost_delay: f32 = Game("fCombatStealthPointRegenLostDelayTime", 1.0),
        /// The same for somebody who was never noticed.
        alert_delay: f32 = Game("fCombatStealthPointRegenAlertDelayTime", 10.0),
        /// Seconds after an attack.
        attack_delay: f32 = Game("fCombatStealthPointRegenAttackedDelayTime", 20.0),
        /// Seconds after a noise.
        heard_delay: f32 = Game("fCombatStealthPointRegenDetectedEventDelayTime", 12.5),
        /// More seconds while there is a good clue to follow.
        clue_delay: f32 = Game("fCombatStealthPointRegenSearchLocationDelayTime", 30.0),
    }
}

/// Seconds between two times.
const INTERVAL: f32 = 0.1;

impl StealthSettings {
    /// What the group really knows of a target that it notices: nothing as long as the target is hidden. Who is noticed
    /// well enough is not hidden any more.
    ///
    /// `distance` is the square of how far the one who noticed them is away.
    pub(super) fn noticed(&self, target: &mut Target, is_sneaking: bool, distance: f32) -> Levels {
        let levels = target.levels;
        if levels.highest() <= 0 || target.stealth_points <= 0.0 {
            return levels;
        }
        let (sight, sound) =
            if is_sneaking { (self.sneaking_sight, self.sneaking_sound) } else { (self.sight, self.sound) };
        let is_audible = distance <= self.sound_radius * self.sound_radius;
        if i32::from(levels.sight) > sight || is_audible && i32::from(levels.sound) > sound {
            target.stealth_points = 0.0;
            levels
        } else {
            Levels::NOTHING
        }
    }

    /// The points that a target has left after being noticed for some time.
    fn drained(&self, target: &Target, seconds: f32) -> f32 {
        let Levels { sight, sound } = target.levels;
        let [sight, sound] = [sight, sound].map(f32::from);
        let is_open = target.marks.contains(Marks::UNOBSTRUCTED) && sound >= self.open_sound;
        let floor = if sight > 0.0 || is_open { 0.0 } else { self.sound_floor };
        let drain = (sight * self.sight_drain).max(sound * self.sound_drain);
        (target.stealth_points - drain * seconds).max(floor.min(target.stealth_points))
    }

    /// The points that a lost target has after some time.
    ///
    /// `nearness` is how [easily it is noticed](Scene::nearness) by whoever is nearest to it, and `has_clue` whether
    /// the group can follow one.
    fn regained(&self, target: &Target, nearness: f32, has_clue: bool, seconds: f32, clock: Clock) -> f32 {
        let (was_noticed, has_attacked) = (target.detected.is_any(), target.attacked.is_any());
        let gain = match (was_noticed, has_attacked) {
            (true, _) => self.lost_gain,
            (false, true) => self.hostile_gain,
            (false, false) => self.alert_gain,
        };
        let gain = ((1.0 - nearness) * gain).max(self.min_gain);

        // Of all traces, the one counts that keeps the target from getting points for the longest time.
        let elapsed = |at: TimeStamp| at.elapsed(clock);
        let lost_delay = if was_noticed { self.lost_delay } else { self.alert_delay };
        let lost = lost_delay - elapsed(target.lost_at).min(elapsed(target.known.at));
        let attacked = self.attack_delay - elapsed(target.attacked.at);
        let heard = self.heard_delay - elapsed(target.heard.at);
        let delay = if lost > attacked && lost > heard {
            lost_delay
        } else if heard > attacked {
            self.heard_delay
        } else {
            self.attack_delay
        };
        let waited = delay - lost.max(attacked).max(heard);
        let delay = if has_clue { self.clue_delay } else { 0.0 } + delay;

        let missing = self.most_points - target.stealth_points;
        let gain = if waited < delay + self.most_points / gain {
            // The gain grows with the time, so that all points are there when the delay and the time are over.
            let rest = (delay - waited) * gain + missing;
            (((4.0 * waited * gain * missing + rest * rest).sqrt() - rest) / (waited * 2.0)).max(0.0)
        } else {
            gain
        };
        (target.stealth_points + gain * seconds).min(self.most_points)
    }
}

impl Squad {
    /// Lets targets lose points as long as they are noticed, and get some while they are lost.
    pub(super) fn update_stealth(
        &mut self,
        scene: &impl Scene,
        settings: &StealthSettings,
        hunt: &HuntSettings,
        clock: Clock,
    ) {
        /// Somebody is there to look for the target, however far away.
        const ANYWHERE: f32 = 1_000_000.0;

        if !self.stealth_timer.is_over(clock) {
            return;
        }
        let seconds = if self.stealth_timer.is_started() { super::age(self.stealth_timer, clock) } else { INTERVAL };
        for index in 0..self.targets.len() {
            let target = &self.targets[index];
            let points = if target.levels.highest() >= 0 && target.stealth_points > 0.0 {
                settings.drained(target, seconds)
            } else if target.is_lost() && target.stealth_points < settings.most_points {
                let actor = target.actor;
                let nearness = Some(actor)
                    .filter(|&actor| scene.is_there(actor))
                    .and_then(|actor| self.nearest_member(&scene.place(actor), ANYWHERE, scene))
                    .map_or(0.0, |member| scene.nearness(actor, member));
                let has_clue = self.hunt.as_ref().is_some_and(|it| it.has_good_clue(actor, hunt, clock));
                settings.regained(target, nearness, has_clue, seconds, clock)
            } else {
                continue;
            };
            self.targets[index].stealth_points = points;
        }
        self.stealth_timer = Timer::start(INTERVAL, clock);
    }
}

#[cfg(test)]
mod tests {
    use f4_world::{
        ActorKey,
        time::{Clock, TimeStamp},
    };
    use slotmap::KeyData;

    use super::{StealthSettings, Target};
    use crate::detection::Levels;

    fn target(levels: Levels, stealth_points: f32) -> Target {
        let actor = ActorKey::from(KeyData::from_ffi(1 << 32 | 1));
        Target { levels, stealth_points, ..Target::new(actor, 100.0) }
    }

    #[test]
    fn who_is_seen_well_enough_is_found_at_once() {
        let settings = StealthSettings::default();
        let seen = Levels { sight: 26, sound: -5 };
        let mut somebody = target(seen, 80.0);
        assert_eq!(settings.noticed(&mut somebody, true, 1e9), Levels::NOTHING);
        assert_eq!(settings.noticed(&mut somebody, false, 1e9), seen);
        assert_eq!(somebody.stealth_points, 0.0);

        // Loud people are only found if they are not farther away than 512 units.
        let heard = Levels { sight: -5, sound: 31 };
        assert_eq!(settings.noticed(&mut target(heard, 80.0), false, 513.0 * 513.0), Levels::NOTHING);
        assert_eq!(settings.noticed(&mut target(heard, 80.0), false, 512.0 * 512.0), heard);
    }

    #[test]
    fn points_go_down_to_a_limit() {
        let settings = StealthSettings::default();
        // 10 * 3 points each second.
        assert_eq!(settings.drained(&target(Levels { sight: 10, sound: 0 }, 50.0), 0.5), 35.0);
        // 20 * 1.5 points each second, but 20 stay with who is only heard.
        assert_eq!(settings.drained(&target(Levels { sight: 0, sound: 20 }, 50.0), 2.0), 20.0);
        assert_eq!(settings.drained(&target(Levels { sight: 0, sound: 20 }, 15.0), 2.0), 15.0);
    }

    #[test]
    fn points_come_back_once_all_traces_are_old() {
        let settings = StealthSettings::default();
        let mut clock = Clock::default();
        clock.advance(1000.0);
        let mut lost = target(Levels::NOTHING, 40.0);
        lost.detected.at = TimeStamp::from_now(-900.0, clock);
        // 10 points each second, or 5 if somebody is half as near as can be, and never fewer than 1.
        assert_eq!(settings.regained(&lost, 0.0, false, 0.1, clock), 41.0);
        assert_eq!(settings.regained(&lost, 0.5, false, 0.1, clock), 40.5);
        assert_eq!(settings.regained(&lost, 1.0, false, 0.1, clock), 40.1);
        assert_eq!(settings.regained(&lost, 0.0, false, 10.0, clock), 100.0);
        // After an attack nobody waits for 20 seconds to get the 60 points in the next 6. They come slowly from the
        // beginning, 60 in 26 seconds.
        lost.attacked.at = TimeStamp::from_now(-0.01, clock);
        assert!((settings.regained(&lost, 0.0, false, 0.1, clock) - 40.23).abs() < 0.02);
    }
}
