//! What an observer notices when they look once: the target, or something that the target did.

use std::f32::consts::PI;

use f4_core::{
    formulas::perception::{Senses, Surroundings},
    settings,
};
use glam::Vec3;

use super::{
    awareness::{BodyPart, Cause, Look},
    cones::{self, ALL_AROUND},
    knowledge::FightReaction,
    levels::Levels,
    noise::Noise,
    sight::{FieldOfView, Lines, Viewer},
    survey::{Perks, Survey},
};

settings! {
    /// How far away one notices what somebody did.
    pub struct Hints {
        /// Distance for noises of the player.
        noise_of_player: f32 = Game("fDetectEventDistancePlayer", 2048.0),
        /// Distance for noises of others.
        noise: f32 = Game("fDetectEventDistanceNPC", 512.0),
        /// Factor for very loud noises.
        very_loud: f32 = Game("fDetectEventDistanceVeryLoudMult", 2.0),
        /// The loudness from which on a noise is very loud.
        very_loud_from: i32 = Game("iSoundLevelVeryLoud", 200),
        /// Distance for projectiles of the player.
        projectile_of_player: f32 = Game("fDetectProjectileDistancePlayer", 512.0),
        /// Distance for projectiles of others.
        projectile: f32 = Game("fDetectProjectileDistanceNPC", 256.0),
        /// Seconds of its way before now in which a projectile can be noticed.
        projectile_seconds: f32 = Game("fDetectProjectileTime", 0.33),
        /// The light on all of this outdoors.
        light_exterior: i32 = Game("iDetectEventLightLevelExterior", 100),
        /// The light on all of this indoors.
        light_interior: i32 = Game("iDetectEventLightLevelInterior", 100),
    }
}

impl Hints {
    /// How many seconds of its way before now belong to a [`Passing`].
    pub fn projectile_seconds(&self) -> f32 {
        self.projectile_seconds
    }
}

/// Something that is in the air, such as a bullet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Passing {
    /// Whether the target shot or threw it.
    pub is_from_target: bool,
    /// The place on its way in the [last moments](Hints::projectile_seconds) that is closest to the eyes of the observer.
    pub place: Vec3,
    /// How loud it is.
    pub loudness: i32,
}

/// What the two have to do with each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Relation {
    /// What the observer thinks of the target.
    pub reaction: FightReaction,
    /// Whether the observer fights.
    pub is_observer_fighting: bool,
    /// Whether the target fights.
    pub is_target_fighting: bool,
    /// Whether the target is the player.
    pub is_player: bool,
    /// Whether the observer would attack the target.
    pub is_hostile: bool,
}

impl Relation {
    /// Whether the observer is interested in what the target did while they do not notice the target.
    fn heeds_hints(self) -> bool {
        let is_fight = self.is_observer_fighting || self.is_target_fighting || self.is_player && self.is_hostile;
        !self.reaction.is_friendly() && is_fight && (self.is_player || self.is_target_fighting)
    }
}

/// What the target did lately.
#[derive(Clone, Copy, Debug)]
pub struct Deeds<'a> {
    /// Everything that flies through cells with everything in them, also what others shot, in the order of the game's
    /// list. See [`Looker::look`].
    pub projectiles: &'a [Passing],
    /// The last noise that they caused. Without its source, if that is gone by now.
    pub noise: Option<&'a Noise>,
}

/// What an observer looks at, and lines to it. The target of a line is the projectile, or what caused the noise.
pub trait Aims {
    /// Where a part of the target is.
    fn part(&mut self, part: BodyPart) -> Vec3;

    /// Lines to a projectile of the list.
    fn to_projectile(&mut self, index: usize) -> impl Lines;

    /// Lines to what caused the noise.
    fn to_noise(&mut self) -> impl Lines;
}

/// Somebody who looks, with the settings of their senses.
#[derive(Clone, Copy, Debug)]
pub struct Looker<'a> {
    /// The settings of sight and hearing.
    pub senses: &'a Senses,
    /// How far away they notice what somebody did.
    pub hints: &'a Hints,
    /// How far to the sides they see.
    pub view: &'a FieldOfView,
    /// Where they are and where they look.
    pub viewer: Viewer,
}

impl Looker<'_> {
    /// Puts together what the observer notices. `target` is where the target stands.
    ///
    /// The target themselves come first. If the observer notices nothing of them, it can be something that they shot,
    /// and then a noise that they caused.
    ///
    /// The original goes through the projectiles only until one is not noticed, and not until one is. So a shot counts
    /// only if nobody else's is before it in the list. That looks like a mistake, but it is kept: it decides who starts
    /// to search for a hidden shooter.
    pub fn look(
        &self,
        survey: &Survey,
        relation: Relation,
        deeds: Deeds<'_>,
        target: Vec3,
        aims: &mut impl Aims,
        perks: &impl Perks,
    ) -> Look {
        let mut look = Look {
            in_sight: survey.around.in_sight,
            unobstructed: survey.around.unobstructed,
            visible_part: survey.visible_part,
            target,
            visible_place: survey.visible_part.map_or(Vec3::ZERO, |part| aims.part(part)),
            ..Look::NOTHING
        };
        if let Some(detection) = survey.detect(self.senses, perks) {
            look.levels = Levels::of(detection);
            look.noticed_place = target;
        }
        if look.levels.highest() < 0 && relation.heeds_hints() {
            let hint = self
                .notice_projectiles(survey, relation, deeds.projectiles, target, aims)
                .or_else(|| self.notice_noise(survey, relation, deeds.noise?, aims));
            if let Some((cause, levels, place)) = hint {
                look.cause = cause;
                look.levels = levels;
                look.noticed_place = place;
            }
        }
        look
    }

    /// The last projectile that the observer notices before one that they do not. They look for its origin then, and so
    /// the place is that of the target.
    fn notice_projectiles(
        &self,
        survey: &Survey,
        relation: Relation,
        projectiles: &[Passing],
        target: Vec3,
        aims: &mut impl Aims,
    ) -> Option<(Cause, Levels, Vec3)> {
        let mut noticed = None;
        for (index, projectile) in projectiles.iter().enumerate() {
            let levels = if projectile.is_from_target {
                self.notice_projectile(survey, relation, projectile, target, aims.to_projectile(index))
            } else {
                None
            };
            noticed = Some(levels.or(noticed)?);
        }
        noticed.map(|levels| (Cause::Projectile, levels, target))
    }

    fn notice_projectile(
        &self,
        survey: &Survey,
        relation: Relation,
        projectile: &Passing,
        target: Vec3,
        mut lines: impl Lines,
    ) -> Option<Levels> {
        let range = if relation.is_player { self.hints.projectile_of_player } else { self.hints.projectile };
        let distance = self.viewer.eyes.distance_squared(projectile.place);
        if distance >= range * range {
            return None;
        }
        let unobstructed = self.viewer.sees_target(projectile.place, ALL_AROUND, &mut lines);
        let around = self.around(survey, range, distance, projectile.loudness, projectile.place, unobstructed);
        let [sight, sound] = self.senses.detect_event(survey.observer, around);
        // Who sees a shot that comes from behind does not see the target for it, but knows as much.
        let is_from_behind = !cones::is_within(self.turn_to(target), PI);
        Levels::hint(if sight > 0.0 && is_from_behind {
            [0.0, if sound > sight { sound } else { sight }]
        } else {
            [sight, sound]
        })
    }

    fn notice_noise(
        &self,
        survey: &Survey,
        relation: Relation,
        noise: &Noise,
        aims: &mut impl Aims,
    ) -> Option<(Cause, Levels, Vec3)> {
        let hints = self.hints;
        let range = if relation.is_player { hints.noise_of_player } else { hints.noise };
        let factor = if noise.loudness >= hints.very_loud_from { hints.very_loud } else { 1.0 };
        let range = factor * range;
        let distance = self.viewer.position.distance_squared(noise.place);
        if distance >= range * range {
            return None;
        }
        let lines = &mut aims.to_noise();
        let unobstructed = if noise.source.is_some() {
            self.viewer.sees_target(noise.place, ALL_AROUND, lines)
        } else {
            self.viewer.sees_point(noise.place, ALL_AROUND, lines)
        };
        let around = self.around(survey, range, distance, noise.loudness, noise.place, unobstructed);
        let levels = Levels::hint(self.senses.detect_event(survey.observer, around))?;
        Some((Cause::Noise, levels, noise.place))
    }

    /// What is between the observer and something else than the target.
    fn around(
        &self,
        survey: &Survey,
        range: f32,
        distance_squared: f32,
        loudness: i32,
        place: Vec3,
        unobstructed: bool,
    ) -> Surroundings {
        let exterior = survey.around.exterior;
        Surroundings {
            distance: distance_squared.sqrt(),
            light: if exterior { self.hints.light_exterior } else { self.hints.light_interior } as f32,
            sound: loudness,
            sight_range: range,
            hearing_range: range,
            unobstructed,
            in_sight: unobstructed && self.view.has(self.turn_to(place)),
            ..survey.around
        }
    }

    fn turn_to(&self, place: Vec3) -> f32 {
        cones::turn_to(self.viewer.position, self.viewer.heading, place)
    }
}
