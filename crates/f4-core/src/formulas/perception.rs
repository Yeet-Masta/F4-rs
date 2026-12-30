//! Who sees and hears whom.
//!
//! Detection levels compare what somebody notices with how well the target hides. The game's code says
//! what is computed, but not why; the names of the parts are its own.

use super::{BodySize, between, limit, not_negative, positive};
use crate::settings::settings;

settings! {
    /// How far somebody can detect others.
    pub struct DetectionRange {
        /// Distance in ordinary cases.
        base: f32 = Game("fSneakMaxDistance", 4096.0),
        /// Factor outdoors.
        exterior: f32 = Game("fSneakExteriorDistanceMult", 1.25),
        /// Factor for targets that the observer's friends already see.
        observed: f32 = Game("fSneakTargetObservedDistanceMult", 1.25),
        /// Factor if one of the two flies.
        flying: f32 = Game("fSneakFlyingDistanceMult", 3.0),
        /// Factor for small targets, which counts only above 1 like the next ones.
        small: f32 = Game("fSneakDetectionSizeSmall", 0.5),
        /// Factor for medium targets.
        medium: f32 = Game("fSneakDetectionSizeNormal", 1.0),
        /// Factor for large targets.
        large: f32 = Game("fSneakDetectionSizeLarge", 1.5),
        /// Factor for very large targets.
        very_large: f32 = Game("fSneakDetectionSizeVeryLarge", 2.0),
        /// Another factor for targets whose size counts.
        by_size: f32 = Game("fSneakLargeActorDistanceMult", 1.0),
    }
}

/// What the range of detection depends on.
#[derive(Clone, Copy, Debug)]
pub struct Encounter {
    /// Size of the target.
    pub target_size: BodySize,
    /// Whether they are outdoors.
    pub exterior: bool,
    /// Whether one of them flies.
    pub flying: bool,
    /// Whether somebody of the observer's group sees the target.
    pub target_observed: bool,
}

impl DetectionRange {
    /// Distance up to which the observer can detect the target.
    pub fn of(&self, encounter: Encounter) -> f32 {
        let factor = |applies, factor| if applies { factor } else { 1.0 };
        let distance = self.base
            * factor(encounter.exterior, self.exterior)
            * factor(encounter.target_observed, self.observed)
            * factor(encounter.flying, self.flying);
        let size = [self.small, self.medium, self.large, self.very_large][encounter.target_size as usize];
        if size > 1.0 { distance * (self.by_size * size) } else { distance }
    }
}

/// Who watches and listens.
#[derive(Clone, Copy, Debug)]
pub struct Observer {
    /// The perception attribute.
    pub perception: f32,
    /// Blindness in percent.
    pub blindness: f32,
    /// Deafness in percent.
    pub deafness: f32,
    /// Whether they expect trouble.
    pub alert: bool,
    /// Whether they sleep.
    pub asleep: bool,
    /// Whether they fight the target.
    pub fights_target: bool,
}

/// Who may be noticed.
#[derive(Clone, Copy, Debug)]
pub struct Target {
    /// The agility attribute.
    pub agility: f32,
    /// Bonus for sneaking.
    pub sneak_skill: f32,
    /// Weight of the equipment.
    pub equipped_weight: f32,
    /// Factor for the noise of moving.
    pub noise_factor: f32,
    /// Size of the body.
    pub size: BodySize,
    /// Whether they sneak.
    pub sneaking: bool,
    /// Whether they move.
    pub moving: bool,
    /// Whether they run.
    pub running: bool,
    /// Whether they are invisible.
    pub invisible: bool,
}

/// Where the two are and what is going on.
#[derive(Clone, Copy, Debug)]
pub struct Surroundings {
    /// Distance between them.
    pub distance: f32,
    /// Angle in radians between where the observer looks and the target.
    pub angle: f32,
    /// Light on the target.
    pub light: f32,
    /// Loudness of what the target does.
    pub sound: i32,
    /// Distance up to which the observer can see the target.
    pub sight_range: f32,
    /// Distance up to which the observer can hear the target.
    pub hearing_range: f32,
    /// Whether the observer sees the target.
    pub in_sight: bool,
    /// Whether nothing is between them, wherever the observer looks.
    pub unobstructed: bool,
    /// Whether they are outdoors.
    pub exterior: bool,
    /// 0 for observers that do not lie in ambush.
    pub ambush: i32,
}

/// How much of a target somebody notices.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Detection {
    /// Level from what they see.
    pub sight: f32,
    /// Level from what they hear.
    pub sound: f32,
    /// How well the target hides, without regard to the light.
    pub base_stealth: f32,
    /// How well the target hides from sight. Nothing if the observer does not see them.
    pub stealth: Option<f32>,
}

settings! {
    /// How sight and hearing work.
    pub struct Senses {
        /// Perception of somebody without the attribute.
        perception_min: f32 = Game("fSneakPerceptionSkillMin", 10.0),
        /// Perception of somebody with 10 points of the attribute.
        perception_max: f32 = Game("fSneakPerceptionSkillMax", 90.0),
        /// Stealth of somebody without agility.
        agility_min: f32 = Game("fSneakAgilitySkillMin", 0.0),
        /// Stealth of somebody with 10 points of agility.
        agility_max: f32 = Game("fSneakAgilitySkillMax", 50.0),
        /// Added to the factor for the perception of alert observers.
        alert: f32 = Game("fSneakAlertMod", 0.0),
        /// Added to that of sleeping observers.
        asleep: f32 = Game("fSneakSleepMod", 0.0),
        /// Added to that of alert observers who do not fight the target.
        combat: f32 = Game("fSneakCombatMod", -0.4),
        /// Added to that of observers in ambush.
        ambush: f32 = Game("fSneakAmbushTargetMod", 0.5),
        /// Exponent of the curve by which distance weakens everything.
        distance_curve: f32 = Game("fSneakDistanceAttenuationExponent", 2.0),
        /// Detection level of somebody who hears nothing.
        sound_base: f32 = Game("fSneakSoundBaseValue", -20.0),
        /// Factor for sounds from behind something.
        obstructed_sound: f32 = Game("fSneakSoundLosMult", 0.3),
        /// Factor for all sounds.
        sound_factor: f32 = Game("fSneakSoundsMult", 1.0),
        /// Factor for the loudness of what the target does.
        action_factor: f32 = Game("fSneakActionMult", 1.0),
        /// Factor for perception minus stealth in what is heard.
        heard_skill_factor: f32 = Game("fSneakSkillMovementMult", 0.25),
        /// Added to the factor for what sleeping observers hear.
        asleep_sound: f32 = Game("fSneakSleepBonus", 0.0),
        /// Noise of moving for each unit of weight.
        noise_per_weight: f32 = Game("fSneakEquippedWeightMult", 0.5),
        /// Noise of moving without weight.
        noise_base: f32 = Game("fSneakEquippedWeightBase", 12.0),
        /// Factor for the noise of running.
        running_noise: f32 = Game("fSneakRunningMult", 2.0),
        /// Detection level of somebody who sees nothing.
        sight_base: f32 = Game("fSneakVisualBaseValue", -20.0),
        /// Factor for perception and stealth in what is seen.
        seen_skill_factor: f32 = Game("fSneakSkillMult", 0.5),
        /// Added to the factor for the sight of targets that move.
        moving_sight: f32 = Game("fSneakLightMoveMult", 0.2),
        /// Added to the factor for the sight of targets that run.
        running_sight: f32 = Game("fSneakLightRunMult", 0.4),
        /// Factor for light indoors.
        light_factor: f32 = Game("fSneakLightMult", 0.33),
        /// Factor for light outdoors.
        exterior_light_factor: f32 = Game("fSneakLightExteriorMult", 0.5),
        /// Visibility without light.
        light_base: f32 = Game("fDetectionSneakLightMod", 15.0),
        /// Light from which on stealth is useless.
        full_light: i32 = Game("iLightLevelMax", 300),
        /// Factor for the sight of invisible targets.
        invisible: f32 = Game("fSneakStealthBoyMult", 0.0),
        /// Factor for the sight of small targets.
        small: f32 = Game("fSneakDetectionSizeSmall", 0.5),
        /// Factor for the sight of medium targets.
        medium: f32 = Game("fSneakDetectionSizeNormal", 1.0),
        /// Factor for the sight of large targets.
        large: f32 = Game("fSneakDetectionSizeLarge", 1.5),
        /// Factor for the sight of very large targets.
        very_large: f32 = Game("fSneakDetectionSizeVeryLarge", 2.0),
        /// Another factor for the size.
        by_size: f32 = Game("fSneakLargeActorDistanceMult", 1.0),
        /// Least detection level of targets right in front of the observer.
        near_level: f32 = Game("fSneakVisualMinValue", 25.0),
        /// Distance up to which that level counts fully.
        near_distance: f32 = Game("fSneakVisualMinDistanceMin", 150.0),
        /// Distance from which on it does not count.
        far_distance: f32 = Game("fSneakVisualMinDistanceMax", 300.0),
        /// Angle in degrees up to which it counts.
        near_angle: f32 = Game("fSneakVisualMinAngle", 45.0),
        /// Longest distance at which events can be noticed, before the factor for outdoors.
        event_max_distance: f32 = Game("fSneakMaxDistance", 4096.0),
        /// Factor for the distance at which events can be noticed.
        event_distance_factor: f32 = Game("fDetectEventMaxDistanceMult", 2.0),
        /// Factor for the distance at which events can be noticed outdoors.
        event_exterior_factor: f32 = Game("fSneakExteriorDistanceMult", 1.25),
    }
}

impl Senses {
    /// What `observer` notices of `target`. `perks` of the target change what moving adds to the factor
    /// for being seen.
    pub fn detect(
        &self,
        observer: Observer,
        target: Target,
        around: Surroundings,
        perks: impl FnOnce(f32) -> f32,
    ) -> Detection {
        let perception = self.perception(observer, around.ambush != 0);
        let base_stealth = if target.sneaking {
            (self.agility_max - self.agility_min) * target.agility * 0.1 + (self.agility_min + target.sneak_skill)
        } else {
            0.0
        };
        let sound = self.sound_base + self.heard(observer, target, around, perception, base_stealth);
        if !around.in_sight || observer.asleep {
            return Detection { sight: self.sight_base, sound, base_stealth, stealth: None };
        }

        let near = self.nearness(around.sight_range, around.distance);
        let full_light = self.full_light as f32;
        let darkness = positive((full_light - around.light) / full_light);
        let stealth = darkness * base_stealth * self.seen_skill_factor;
        let seen = self.seen(observer, target, around, near, perks);
        let sight = self.sight_base + ((near * perception * self.seen_skill_factor - stealth) + seen);
        let sight = if target.invisible { sight } else { self.raise_if_near(sight, around) };
        Detection { sight, sound, base_stealth, stealth: Some(stealth) }
    }

    /// What `observer` notices of an event such as an explosion: the levels from sight and from sound.
    pub fn detect_event(&self, observer: Observer, around: Surroundings) -> [f32; 2] {
        let perception = self.perception(observer, false);
        let range = around.hearing_range * self.event_distance_factor;
        let range = if range < self.event_max_distance { range } else { self.event_max_distance };
        let range = range * if around.exterior { self.event_exterior_factor } else { 1.0 };
        let near = self.nearness(range, around.distance);

        let mut sound = self.sound_base;
        if observer.deafness < 100.0 {
            let action = around.sound as f32 * self.action_factor;
            let hearing = (100.0 - observer.deafness) * 0.01;
            let clear = if around.unobstructed { 1.0 } else { self.obstructed_sound };
            sound += positive(clear * near * self.sound_factor * action * hearing);
        }
        let mut sight = self.sight_base;
        if around.in_sight && !observer.asleep {
            let vision = (100.0 - observer.blindness) * 0.01;
            sight += near * perception * self.seen_skill_factor + near * self.visibility(around) * vision;
        }
        [sight, sound]
    }

    /// Distance at which the observer would see the target with the level `wanted` if everything else
    /// stayed as it was in `detection`. Nothing if the observer sees nothing.
    pub fn sight_distance(&self, detection: Detection, around: Surroundings, wanted: f32) -> Option<f32> {
        let stealth = detection.stealth.unwrap_or(0.0);
        self.distance_of_level(detection.sight, self.sight_base, stealth, around.sight_range, around.distance, wanted)
    }

    /// Distance at which the observer would hear the target with the level `wanted` if everything else
    /// stayed as it was in `detection`. Nothing if the observer hears nothing.
    pub fn hearing_distance(&self, detection: Detection, around: Surroundings, wanted: f32) -> Option<f32> {
        self.distance_of_level(detection.sound, self.sound_base, 0.0, around.hearing_range, around.distance, wanted)
    }

    /// How much is left at `distance` of what works up to `range`: 1 at no distance, 0 from the range on.
    pub fn nearness(&self, range: f32, distance: f32) -> f32 {
        positive((range - distance) / range).powf(self.distance_curve)
    }

    fn distance_of_level(
        &self,
        level: f32,
        base: f32,
        stealth: f32,
        range: f32,
        distance: f32,
        wanted: f32,
    ) -> Option<f32> {
        if level > base {
            let wanted = wanted - base + stealth;
            Some(if wanted > 0.0 {
                let near = (wanted / (level - base + stealth)).powf(1.0 / self.distance_curve);
                let result = range - near * (range - distance);
                if result >= range { range } else { result }
            } else {
                range
            })
        } else {
            None
        }
    }

    fn perception(&self, observer: Observer, in_ambush: bool) -> f32 {
        let bonus = |applies, bonus| if applies { bonus } else { 0.0 };
        let factor = 1.0
            + bonus(observer.alert, self.alert)
            + bonus(observer.asleep, self.asleep)
            + bonus(observer.alert && !observer.fights_target, self.combat)
            + bonus(in_ambush, self.ambush);
        factor * between(self.perception_min, self.perception_max, observer.perception * 0.1)
    }

    fn heard(&self, observer: Observer, target: Target, around: Surroundings, perception: f32, stealth: f32) -> f32 {
        if observer.deafness < 100.0 {
            let clear = if around.unobstructed || around.ambush == 1 { 1.0 } else { self.obstructed_sound };
            let near = self.nearness(around.hearing_range, around.distance) * clear;
            let noise = if target.moving {
                let running = if target.running { self.running_noise } else { 1.0 };
                (self.noise_base + self.noise_per_weight * target.equipped_weight)
                    * not_negative(target.noise_factor)
                    * running
            } else {
                0.0
            };
            let noticed = (1.0 + around.ambush as f32) * (near * perception) - stealth;
            let moving = positive(noticed * self.heard_skill_factor + noise);
            let all = moving + around.sound as f32 * self.action_factor;
            let asleep = if observer.asleep { self.asleep_sound } else { 0.0 };
            all * (near * self.sound_factor) * (asleep + 1.0) * ((100.0 - observer.deafness) * 0.01)
        } else {
            0.0
        }
    }

    fn seen(
        &self,
        observer: Observer,
        target: Target,
        around: Surroundings,
        near: f32,
        perks: impl FnOnce(f32) -> f32,
    ) -> f32 {
        let moving = if target.moving { self.moving_sight } else { 0.0 };
        let running = if target.running { self.running_sight } else { 0.0 };
        let movement = 1.0 + perks(moving + running);
        let vision = (100.0 - observer.blindness) * 0.01;
        let invisible = if target.invisible { self.invisible } else { 1.0 };
        let size = [self.small, self.medium, self.large, self.very_large][target.size as usize];
        movement * near * self.visibility(around) * vision * invisible * (self.by_size * size)
    }

    fn visibility(&self, around: Surroundings) -> f32 {
        let factor = if around.exterior { self.exterior_light_factor } else { self.light_factor };
        around.light * factor + self.light_base
    }

    fn raise_if_near(&self, level: f32, around: Surroundings) -> f32 {
        if level < self.near_level
            && around.distance > 0.0
            && around.distance < self.far_distance
            && around.angle < self.near_angle * (std::f32::consts::PI / 180.0)
        {
            let part = (around.distance - self.far_distance) / (self.near_distance - self.far_distance);
            between(level, self.near_level, limit(part, 0.0, 1.0))
        } else {
            level
        }
    }
}

settings! {
    /// How loud things are.
    pub struct SoundLevels {
        /// Loud.
        loud: i32 = Game("iSoundLevelLoud", 100),
        /// Normal.
        normal: i32 = Game("iSoundLevelNormal", 50),
        /// Silent.
        silent: i32 = Game("iSoundLevelSilent", 10),
        /// Very loud.
        very_loud: i32 = Game("iSoundLevelVeryLoud", 200),
        /// Quiet.
        quiet: i32 = Game("iSoundLevelQuiet", 25),
    }
}

/// How loud something is, in the order of the game's data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundLevel {
    /// Loud.
    Loud,
    /// Normal.
    Normal,
    /// Silent.
    Silent,
    /// Very loud.
    VeryLoud,
    /// Quiet.
    Quiet,
}

impl SoundLevels {
    /// Loudness of something of `level`, for [`Surroundings::sound`].
    pub fn loudness(&self, level: SoundLevel, factor: f32) -> i32 {
        ([self.loud, self.normal, self.silent, self.very_loud, self.quiet][level as usize] as f32 * factor) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::{Observer, Senses, Surroundings, Target};
    use crate::formulas::BodySize;

    const OBSERVER: Observer =
        Observer { perception: 5.0, blindness: 0.0, deafness: 0.0, alert: false, asleep: false, fights_target: false };
    const TARGET: Target = Target {
        agility: 5.0,
        sneak_skill: 0.0,
        equipped_weight: 10.0,
        noise_factor: 1.0,
        size: BodySize::Medium,
        sneaking: false,
        moving: true,
        running: false,
        invisible: false,
    };
    const AROUND: Surroundings = Surroundings {
        distance: 500.0,
        angle: 0.5,
        light: 100.0,
        sound: 0,
        sight_range: 2000.0,
        hearing_range: 2000.0,
        in_sight: true,
        unobstructed: true,
        exterior: false,
        ambush: 0,
    };

    #[test]
    fn hiding_helps() {
        let senses = Senses::default();
        let detect = |target, around| senses.detect(OBSERVER, target, around, |offset| offset);
        let plain = detect(TARGET, AROUND);
        assert!(detect(Target { sneaking: true, ..TARGET }, AROUND).sight < plain.sight);
        assert!(detect(TARGET, Surroundings { distance: 1500.0, ..AROUND }).sight < plain.sight);
        assert!(detect(TARGET, Surroundings { light: 10.0, ..AROUND }).sight < plain.sight);
        let hidden = detect(TARGET, Surroundings { in_sight: false, ..AROUND });
        assert_eq!((hidden.sight, hidden.stealth), (senses.sight_base, None));
    }

    #[test]
    fn distance_of_the_same_level_is_the_distance() {
        let senses = Senses::default();
        let detection = senses.detect(OBSERVER, TARGET, AROUND, |offset| offset);
        let distance = senses.hearing_distance(detection, AROUND, detection.sound).unwrap();
        assert!((distance - AROUND.distance).abs() < 0.01, "{distance}");
        assert_eq!(senses.nearness(2000.0, 3000.0), 0.0);
    }
}
