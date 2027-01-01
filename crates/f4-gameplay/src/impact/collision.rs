//! Sounds of things that bump into each other, and a limit for the sounds of impacts.

use std::collections::VecDeque;

use f4_core::settings::settings;
use f4_forms::{Any, Forms, Link, impact::Impact, physics::MaterialType};
use glam::Vec3;

use super::impact_on;

settings! {
    /// Sounds of collisions.
    pub struct CollisionSounds {
        /// How long the same two materials are quiet after a sound, in milliseconds.
        pause: i32 = Ini("iCollisionSoundTimeDelta:Audio", 100),
        /// From this speed on, the second sound is heard.
        loud_speed: f32 = Ini("fCollisionSoundHeavyThreshold:Audio", 200.0),
    }
}

impl CollisionSounds {
    /// What one of two things sounds like when it bumps into the other. Each of them can have a sound.
    pub fn sound(
        &self,
        forms: &Forms,
        thing: Link<MaterialType>,
        other: Link<MaterialType>,
        speed: f32,
    ) -> Option<Link<Any>> {
        let impacts = forms.get(thing)?.data.impacts?;
        let impact = impact_on(forms, Link::new(impacts.id), other)?;
        self.sound_of(&forms.get(impact)?.data, speed)
    }

    /// The loud sound needs the other one too, and there is none at all if only the loud one is missing.
    fn sound_of(&self, impact: &Impact, speed: f32) -> Option<Link<Any>> {
        let [soft, loud] = impact.sounds;
        if soft.is_some() && speed >= self.loud_speed { loud } else { soft }
    }
}

/// Which materials have bumped into each other a short time ago. Times are in milliseconds.
#[derive(Clone, Debug, Default)]
pub struct RecentCollisions {
    /// The oldest first.
    collisions: VecDeque<([Link<MaterialType>; 2], u64)>,
}

impl RecentCollisions {
    /// Whether these two can be heard again. Which one is which does not matter.
    pub fn is_due(&self, [a, b]: [Link<MaterialType>; 2]) -> bool {
        !self.collisions.iter().any(|&(pair, _)| pair == [a, b] || pair == [b, a])
    }

    /// Remembers two that were heard. Those whose sound was too far away are not remembered.
    pub fn add(&mut self, pair: [Link<MaterialType>; 2], now: u64) {
        self.collisions.push_back((pair, now));
    }

    /// Forgets those whose pause is over. This has to be done in each frame.
    pub fn forget(&mut self, settings: &CollisionSounds, now: u64) {
        // As in the original, a negative pause is a very long one.
        let pause = u64::from(settings.pause as u32);
        while self.collisions.front().is_some_and(|&(_, time)| now.saturating_sub(time) > pause) {
            self.collisions.pop_front();
        }
    }
}

/// Whether a sound is worth playing for somebody who listens from a place. Sounds that repeat always are, as one may
/// come closer.
pub fn is_audible(sound: Vec3, listener: Vec3, audible_distance: f32, repeats: bool) -> bool {
    repeats || (sound - listener).abs().cmplt(Vec3::splat(audible_distance)).all()
}

/// A few sounds that may be heard at once, such as steps of others. A new one takes the place of an older one that is
/// farther away.
#[derive(Clone, Debug)]
pub struct SoundSlots<const COUNT: usize> {
    slots: [Slot; COUNT],
}

#[derive(Clone, Copy, Debug)]
struct Slot {
    /// When its sound began, in milliseconds.
    start: u64,
    /// See [`SoundSlots::distance`].
    distance: f32,
}

/// Sounds of collisions.
pub type CollisionSlots = SoundSlots<6>;
/// Steps of everybody but the player.
pub type StepSlots = SoundSlots<8>;

impl<const COUNT: usize> Default for SoundSlots<COUNT> {
    fn default() -> Self {
        Self { slots: [Slot { start: 0, distance: f32::MAX }; COUNT] }
    }
}

impl<const COUNT: usize> SoundSlots<COUNT> {
    /// How far away a sound is, as the square of a share of how far one can hear it.
    pub fn distance(sound: Vec3, listener: Vec3, audible_distance: f32) -> f32 {
        let most = audible_distance.max(1.0);
        sound.distance_squared(listener) / (most * most)
    }

    /// The place for a new sound: the first that is free, or else the oldest of those that are farther away. The sound
    /// that was there has to stop. If all are nearer, the new one is not heard.
    pub fn take(&mut self, distance: f32, now: u64, is_free: impl Fn(usize) -> bool) -> Option<usize> {
        let free = (0..COUNT).find(|&slot| is_free(slot));
        let farther = || {
            let farther = (0..COUNT).filter(|&slot| distance < self.slots[slot].distance);
            farther.min_by_key(|&slot| self.slots[slot].start)
        };
        let slot = free.or_else(farther)?;
        self.slots[slot] = Slot { start: now, distance };
        Some(slot)
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;

    use super::*;

    #[test]
    fn the_same_two_materials_wait() {
        let [wood, metal, glass] = [1, 2, 3].map(|id| Link::new(FormId(id)));
        let settings = CollisionSounds::default();
        let mut recent = RecentCollisions::default();
        recent.add([wood, metal], 1000);
        assert!(!recent.is_due([metal, wood]) && recent.is_due([wood, glass]) && recent.is_due([wood, wood]));
        recent.forget(&settings, 1100);
        assert!(!recent.is_due([wood, metal]));
        recent.forget(&settings, 1101);
        assert!(recent.is_due([wood, metal]));
    }

    #[test]
    fn fast_things_are_loud() {
        let [soft, loud] = [1, 2].map(|id| Some(Link::new(FormId(id))));
        let sound = |sounds, speed| CollisionSounds::default().sound_of(&Impact { sounds, ..Impact::default() }, speed);
        assert_eq!([sound([soft, loud], 199.0), sound([soft, loud], 200.0)], [soft, loud]);
        assert_eq!([sound([soft, None], 200.0), sound([None, loud], 200.0)], [None, None]);
    }

    #[test]
    fn near_sounds_take_the_place_of_far_ones() {
        let mut slots = SoundSlots::<2>::default();
        let nothing_is_free = |_| false;
        assert_eq!(slots.take(0.5, 10, |_| true), Some(0));
        assert_eq!(slots.take(0.7, 20, |slot| slot == 1), Some(1));
        assert_eq!(slots.take(0.9, 30, nothing_is_free), None);
        assert_eq!(slots.take(0.6, 40, nothing_is_free), Some(1));
        // Both are farther away now, and the first is the older one.
        assert_eq!(slots.take(0.1, 50, nothing_is_free), Some(0));
    }
}
