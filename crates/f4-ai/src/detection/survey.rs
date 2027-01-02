//! What matters for whether one person notices another, put together for the formulas.

use std::f32::consts::{FRAC_PI_2, PI};

use f4_core::{
    formulas::{
        BodySize,
        perception::{self, DetectionRange, Encounter, Observer, Senses, Surroundings, Target},
    },
    maths, settings,
};
use glam::Vec3;

use super::{
    awareness::BodyPart,
    cones::{self, Gaze, Offset},
    ramp,
    sight::FieldOfView,
};

settings! {
    /// What makes targets harder to see than their distance says.
    pub struct Visibility {
        /// Factor for the height in the distance between two people.
        height: f32 = Game("fDetectionDistanceHeightMult", 0.25),
        /// Factor for the range, for somebody who fights, and others than whom they fight.
        bystander: f32 = Game("fDetectionCombatNonTargetDistanceMult", 0.75),
        /// Light from which on more does not matter.
        full_light: i32 = Game("iLightLevelMax", 300),
        /// Factor for the light for those who see in the dark.
        night_eyes: f32 = Game("fDetectionNightEyeBonus", 3.0),
        /// Factor for the range if the target is behind cover.
        cover: f32 = Game("fSneakVisualCoverMod", 0.5),
        /// Factor for the range if one thing that hides a little, such as a bush, is between the two.
        veil: f32 = Game("fDetectionObjectVisibilityMult", 0.4),
        /// What each further thing takes off that factor.
        veil_step: f32 = Game("fDetectionObjectVisibilityMultOffset", 0.15),
        /// The least that the factor can be.
        veil_least: f32 = Game("fDetectionObjectVisibilityMultMin", 0.15),
        /// How many of these things count.
        veil_count: i32 = Game("iDetectionObjectVisibilityMax", 3),
    }
}

settings! {
    /// How much less one sees at the edge of the field of view.
    pub struct Edges {
        /// Degrees to the side from which on nobody looks for obstacles any more at the full range.
        check_angle: f32 = Game("fDetectionLOSDistanceAngle", 45.0),
        /// The part of the range that is left for that straight behind, outdoors.
        check_exterior: f32 = Game("fDetectionLOSDistanceMultExterior", 0.5),
        /// The same indoors.
        check_interior: f32 = Game("fDetectionLOSDistanceMultInterior", 0.5),
        /// Degrees to the side from which on the range gets shorter.
        side_angle: f32 = Game("fDetectionVisualDistanceAngle", 30.0),
        /// The part of the range that is left at a right angle, outdoors.
        side_exterior: f32 = Game("fDetectionVisualDistanceMultExterior", 0.33),
        /// The same indoors.
        side_interior: f32 = Game("fDetectionVisualDistanceMultInterior", 0.33),
        /// Degrees up from which on the range gets shorter.
        up_start: f32 = Game("fDetectionVisualDistanceAngleUpMin", 15.0),
        /// Degrees up from which on it stays as it is.
        up_end: f32 = Game("fDetectionVisualDistanceAngleUpMax", 45.0),
        /// The part that is left there.
        up: f32 = Game("fDetectionVisualDistanceUpMult", 0.1),
        /// Degrees down from which on the range gets shorter.
        down_start: f32 = Game("fDetectionVisualDistanceAngleDownMin", 15.0),
        /// Degrees down from which on it stays as it is.
        down_end: f32 = Game("fDetectionVisualDistanceAngleDownMax", 60.0),
        /// The part that is left there.
        down: f32 = Game("fDetectionVisualDistanceDownMult", 0.1),
    }
}

settings! {
    /// How somebody who sneaks is found to be behind cover.
    pub struct Hiding {
        /// How far to both sides of the head has to be something.
        side: f32 = Game("fDetectionCoverOffset", 12.0),
        /// How far below the head.
        below: f32 = Game("fDetectionCoverVerticalOffset", 18.0),
        /// How far from the target it can be.
        reach: f32 = Game("fDetectionCoverDistance", 192.0),
        /// How much higher than the eyes of the observer the target has to be to hide behind the edge of what they
        /// stand on.
        ledge: f32 = Game("fDetectionCoverVerticalHeight", 256.0),
        /// Factor for the reach there.
        ledge_reach: f32 = Game("fDetectionCoverVerticalDistanceMult", 2.0),
    }
}

/// All settings of a survey.
#[derive(Clone, Copy, Debug, Default)]
pub struct Surveyor {
    /// How far one can notice others at all.
    pub range: DetectionRange,
    /// What makes targets harder to see.
    pub visibility: Visibility,
    /// How much less one sees at the edge.
    pub edges: Edges,
    /// What counts as cover.
    pub hiding: Hiding,
    /// How far to the sides one sees.
    pub view: FieldOfView,
}

/// Somebody who may notice a target.
#[derive(Clone, Copy, Debug)]
pub struct Watcher {
    /// Where they stand.
    pub position: Vec3,
    /// Where they look.
    pub gaze: Gaze,
    /// The compass heading in which they aim. Only for targets that are too far away to be noticed.
    pub heading: f32,
    /// What they can see and hear, and what they do. Who sleeps on furniture with the keyword of the default object
    /// `DetectWhileSleepingKeywordDO` counts as awake, and who ignores a fight does not count as alert.
    pub senses: Observer,
    /// Whether they see in the dark.
    pub has_night_eyes: bool,
    /// Whether they are in a fight, even if they do nothing about it now.
    pub is_in_combat: bool,
    /// Whether they look for somebody whom they lost in a fight.
    pub is_searching: bool,
    /// Whether they lie in ambush, and for whom.
    pub ambush: Ambush,
}

/// What an ambush has to do with a target.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ambush {
    /// There is none.
    #[default]
    None,
    /// The target is where the observer waits for them.
    Inside,
    /// The target is somewhere else.
    Outside,
}

impl Ambush {
    /// The number that the formulas take.
    fn number(self) -> i32 {
        match self {
            Self::None => 0,
            Self::Inside => 1,
            Self::Outside => 2,
        }
    }
}

/// Somebody who may be noticed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quarry {
    /// Whether it is the player.
    pub is_player: bool,
    /// Where they stand.
    pub position: Vec3,
    /// How high they reach now.
    pub height: f32,
    /// The size of their race.
    pub size: BodySize,
    /// How much light is on them. See [`light`](super::light).
    pub light: f32,
    /// The loudness of what they do.
    pub loudness: i32,
    /// The noise that they make when they move, as a factor.
    pub noise_factor: f32,
    /// What they wear and hold, as a weight.
    pub equipped_weight: f32,
    /// The agility attribute.
    pub agility: f32,
    /// The sneak value, without perks.
    pub sneak: f32,
    /// How invisible they are, in percent. Nothing if no effect makes them invisible.
    pub invisibility: Option<f32>,
    /// Whether they, or whom they ride, move by at least 5 game units in a second.
    pub is_moving: bool,
    /// Whether they, or whom they ride, run.
    pub is_running: bool,
    /// Whether they crouch.
    pub is_crouching: bool,
    /// Whether they swim.
    pub is_swimming: bool,
    /// Whether they wear power armor.
    pub is_in_power_armor: bool,
    /// Whether they ride.
    pub is_mounted: bool,
    /// The compass heading of the cover that they lean on, if they do.
    pub leans_to: Option<f32>,
}

impl Quarry {
    /// Who crouches sneaks, but not in water, unless power armor keeps them on the ground, and not on a mount.
    fn is_sneaking(&self) -> bool {
        self.is_crouching && (!self.is_swimming || self.is_in_power_armor) && !self.is_mounted
    }

    fn is_invisible(&self) -> bool {
        self.invisibility.is_some_and(|percent| percent >= 100.0)
    }
}

/// What the observer's group knows of the target.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GroupKnowledge {
    /// Whether one of them has seen the target in this fight.
    pub has_seen: bool,
    /// Whether they think that the target is near where they are now. See [`Self::suspects`].
    pub suspects_place: bool,
    /// Whether they suspect the target.
    pub suspects: bool,
}

/// Where the two are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setting {
    /// Whether that counts as outdoors.
    pub is_exterior: bool,
    /// Whether one of them, or of their mounts, flies.
    pub is_flying: bool,
    /// What the weather leaves of the sight, as a factor.
    pub clearness: f32,
}

/// Two people near each other, one of whom may notice the other.
#[derive(Clone, Copy, Debug)]
pub struct Meeting {
    /// Who may notice the other.
    pub watcher: Watcher,
    /// Who may be noticed.
    pub quarry: Quarry,
    /// What the group of the watcher knows.
    pub group: GroupKnowledge,
    /// Where they are.
    pub setting: Setting,
}

/// What a survey has to ask the world. Each costs time, and not all are always needed.
pub trait World {
    /// The part of the target that the observer could see if they looked there. See
    /// [`Viewer::visible_part`](super::sight::Viewer::visible_part).
    fn visible_part(&mut self) -> Option<BodyPart>;

    /// How many things that hide a little are between the eyes of the observer and a part of the target. It can stop at
    /// `most`.
    fn veils(&mut self, part: BodyPart, most: i32) -> i32;

    /// Where the head of the target is.
    fn head(&mut self) -> Vec3;

    /// Whether nothing is between two places near the target.
    fn is_clear(&mut self, from: Vec3, to: Vec3) -> bool;

    /// Whether the observer would attack the target.
    fn is_hostile(&mut self) -> bool;
}

/// What perks of the target change.
pub trait Perks {
    /// The sneak value against this observer.
    fn sneak(&self, value: f32) -> f32;

    /// The light on the target for this observer.
    fn light(&self, value: f32) -> f32;

    /// Whether running is as silent as walking, and walking makes no noise for those who sneak.
    fn hides_running(&self) -> bool;

    /// What moving adds to how well the target is seen.
    fn motion(&self, value: f32) -> f32;
}

/// What a survey found.
#[derive(Clone, Copy, Debug)]
pub struct Survey {
    /// The observer, for the formulas.
    pub observer: Observer,
    /// The target, for the formulas. Nothing if they are too far away.
    pub target: Option<Target>,
    /// What is between them, for the formulas.
    pub around: Surroundings,
    /// The part of the target that is not hidden.
    pub visible_part: Option<BodyPart>,
}

impl Surveyor {
    /// Finds out what matters for whether the observer notices the target now.
    pub fn survey(&self, meeting: &Meeting, world: &mut impl World, perks: &impl Perks) -> Survey {
        let Meeting { watcher, quarry, group, setting } = meeting;
        let range = self.range(meeting);
        let offset = quarry.position - watcher.position;
        let distance = Vec3::new(offset.x, offset.y, offset.z * self.visibility.height).length_squared();
        let distance = if distance < range * range { distance.sqrt() } else { f32::MAX };
        let is_suspect = quarry.is_player && group.suspects;

        let mut around = surroundings(range, distance, setting);
        let mut visible_part = None;
        if distance >= range {
            if is_suspect {
                visible_part = world.visible_part();
                around.unobstructed = visible_part.is_some();
                let turn = cones::turn_to(watcher.position, watcher.heading, quarry.position);
                around.in_sight = around.unobstructed && self.view.has(turn);
            }
            return Survey { observer: watcher.senses, target: None, around, visible_part };
        }

        let offset = watcher.gaze.offset(quarry.position, quarry.height);
        around.angle = offset.turn.abs();
        around.ambush = watcher.ambush.number();
        let is_watched = is_suspect || watcher.senses.fights_target;
        if range * self.edges.check(around.angle, setting.is_exterior, is_watched) >= distance {
            visible_part = world.visible_part();
            around.unobstructed = visible_part.is_some();
            around.in_sight = around.unobstructed && self.view.has(around.angle);
        }
        let can_hear = watcher.senses.deafness < 100.0;
        around.sound = if can_hear { quarry.loudness } else { 0 };
        around.light = self.visibility.light(watcher, quarry, perks);

        let mut target = target(quarry, perks);
        if !can_hear {
            target = Target { equipped_weight: 0.0, noise_factor: 0.0, ..target };
        }
        target.moving = quarry.is_moving;
        target.running = quarry.is_running;
        if perks.hides_running() {
            target.running = false;
            target.moving &= !target.sneaking;
        }

        let mut visibility = self.visibility.clearness(quarry, setting);
        if watcher.can_overlook(group) {
            let mut is_covered = is_behind_cover(watcher, quarry);
            if let Some(part) = visible_part.filter(|_| around.in_sight && quarry.is_player) {
                visibility *= self.visibility.veiled(world.veils(part, self.visibility.veil_count));
                is_covered = is_covered
                    || target.sneaking
                        && (watcher.senses.fights_target || world.is_hostile())
                        && self.hiding.is_hidden(watcher.gaze.eyes, quarry.position, world);
            }
            visibility *= if is_covered { self.visibility.cover } else { 1.0 };
            around.sight_range *= self.edges.sideways(around.angle, setting.is_exterior);
            if quarry.is_player && !setting.is_flying {
                around.sight_range *= self.edges.above_or_below(offset);
            }
        }
        around.sight_range *= visibility;
        Survey { observer: watcher.senses, target: Some(target), around, visible_part }
    }

    /// The distance from which on the observer would see the target with the level `wanted`, if they stood still before
    /// the observer's eyes. Nothing if the observer does not see them even then.
    pub fn sight_distance(&self, senses: &Senses, meeting: &Meeting, perks: &impl Perks, wanted: f32) -> Option<f32> {
        let Meeting { watcher, quarry, group, setting } = meeting;
        let range = self.range(meeting);
        if range <= 0.0 {
            return None;
        }
        let mut visibility = self.visibility.clearness(quarry, setting);
        if watcher.can_overlook(group) {
            visibility *= if is_behind_cover(watcher, quarry) { self.visibility.cover } else { 1.0 };
        }
        let around = Surroundings {
            in_sight: true,
            unobstructed: true,
            ambush: watcher.ambush.number(),
            light: self.visibility.light(watcher, quarry, perks),
            sight_range: range * visibility,
            ..surroundings(range, 0.0, setting)
        };
        // Noise does not matter for what is seen.
        let observer = Observer { deafness: 100.0, ..watcher.senses };
        let detection = senses.detect(observer, target(quarry, perks), around, |motion| perks.motion(motion));
        senses.sight_distance(detection, around, wanted)
    }

    fn range(&self, Meeting { watcher, quarry, group, setting }: &Meeting) -> f32 {
        let range = self.range.of(Encounter {
            target_size: quarry.size,
            exterior: setting.is_exterior,
            flying: setting.is_flying,
            target_observed: watcher.senses.fights_target && group.has_seen,
        });
        let is_bystander =
            !quarry.is_player && watcher.is_in_combat && !watcher.is_searching && !watcher.senses.fights_target;
        if is_bystander { range * self.visibility.bystander } else { range }
    }
}

impl Watcher {
    /// Whether they do not see everything that is before their eyes. In a fight they do, until they lost the target and
    /// have no idea where it is.
    fn can_overlook(&self, group: &GroupKnowledge) -> bool {
        let knows_place = self.senses.fights_target && group.suspects_place;
        !self.senses.alert || self.is_searching && !knows_place
    }
}

/// Everything that is known from the start, without sight.
fn surroundings(range: f32, distance: f32, setting: &Setting) -> Surroundings {
    Surroundings {
        distance,
        angle: 0.0,
        light: 0.0,
        sound: 0,
        sight_range: range,
        hearing_range: range,
        in_sight: false,
        unobstructed: false,
        exterior: setting.is_exterior,
        ambush: 0,
    }
}

/// The target as they are when they stand still.
fn target(quarry: &Quarry, perks: &impl Perks) -> Target {
    Target {
        agility: quarry.agility,
        sneak_skill: perks.sneak(quarry.sneak),
        equipped_weight: if quarry.is_mounted { 0.0 } else { quarry.equipped_weight },
        noise_factor: quarry.noise_factor,
        size: quarry.size,
        sneaking: quarry.is_sneaking(),
        moving: false,
        running: false,
        invisible: quarry.is_invisible(),
    }
}

/// Whether the cover that the target leans on is between the two.
fn is_behind_cover(watcher: &Watcher, quarry: &Quarry) -> bool {
    quarry
        .leans_to
        .is_some_and(|heading| cones::is_within(cones::turn_to(quarry.position, heading, watcher.position), PI))
}

impl Visibility {
    /// The light on the target as the observer sees it.
    fn light(&self, watcher: &Watcher, quarry: &Quarry, perks: &impl Perks) -> f32 {
        let light = quarry.light * if watcher.has_night_eyes { self.night_eyes } else { 1.0 };
        let full = self.full_light as f32;
        perks.light(if light > full { full } else { light })
    }

    /// What effects and the weather leave of the range.
    fn clearness(&self, quarry: &Quarry, setting: &Setting) -> f32 {
        let seen = match quarry.invisibility {
            Some(percent) if !quarry.is_invisible() => (100.0 - percent) * 0.01,
            _ => 1.0,
        };
        setting.clearness * seen
    }

    /// What so many things that hide a little leave of it.
    fn veiled(&self, count: i32) -> f32 {
        if count > 0 {
            let factor = self.veil - (count - 1) as f32 * self.veil_step;
            if factor > self.veil_least { factor } else { self.veil_least }
        } else {
            1.0
        }
    }
}

impl Edges {
    /// The part of the range up to which it is worth to look for obstacles. All of it for somebody who `is_watched`.
    fn check(&self, angle: f32, is_exterior: bool, is_watched: bool) -> f32 {
        let start = self.check_angle.to_radians();
        if !is_watched && angle > start {
            let least = if is_exterior { self.check_exterior } else { self.check_interior };
            fade(angle, start, PI, least)
        } else {
            1.0
        }
    }

    /// The part of the range that is left for targets to the left or right.
    fn sideways(&self, angle: f32, is_exterior: bool) -> f32 {
        let start = self.side_angle.to_radians();
        if angle > start {
            fade(angle, start, FRAC_PI_2, if is_exterior { self.side_exterior } else { self.side_interior })
        } else {
            1.0
        }
    }

    /// The part of the range that is left for targets above or below.
    fn above_or_below(&self, offset: Offset) -> f32 {
        let up = self.up_start.to_radians();
        let down = -self.down_start.to_radians();
        if offset.rise > up || offset.rise < down {
            if offset.rise > 0.0 {
                fade(offset.rise, up, self.up_end.to_radians(), self.up)
            } else {
                fade(offset.rise, down, -self.down_end.to_radians(), self.down)
            }
        } else {
            1.0
        }
    }
}

/// Goes from 1 at `start` to `least` at `end`, and stays there.
fn fade(angle: f32, start: f32, end: f32, least: f32) -> f32 {
    ramp(angle, [start, end], [1.0, least])
}

impl Hiding {
    /// Whether something near the target covers one side of their head, or they look over a ledge at somebody far below.
    fn is_hidden(&self, eyes: Vec3, position: Vec3, world: &mut impl World) -> bool {
        // The head, but straight above where they stand.
        let center = position + Vec3::Z * (world.head().z - position.z);
        let sideways = maths::direction((center - eyes).cross(Vec3::Z)) * self.side;
        let [right, left] = [center + sideways, center - sideways];
        let reach = self.reach / (eyes - right).length();
        let mut is_blocked = |from: Vec3, factor: f32| {
            let way = (eyes - from) * reach;
            !world.is_clear(from, from + way * factor)
        };
        is_blocked(right, 1.0)
            || is_blocked(left, 1.0)
            || center.z - eyes.z > self.ledge && is_blocked(center - Vec3::Z * self.below, self.ledge_reach)
    }
}

impl Survey {
    /// What the observer notices of the target themselves. Nothing if they are too far away.
    pub fn detect(&self, senses: &Senses, perks: &impl Perks) -> Option<perception::Detection> {
        let target = self.target?;
        Some(senses.detect(self.observer, target, self.around, |motion| perks.motion(motion)))
    }
}
