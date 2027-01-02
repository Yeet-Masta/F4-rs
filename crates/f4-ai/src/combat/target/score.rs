//! How good a target is for a fighter.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};

use f4_core::settings::settings;
use f4_world::time::TimeStamp;
use glam::Vec3;

use super::{Choosing, Opponents};
use crate::{
    combat::{
        area::{Kind, Purpose, RangedSettings},
        formulas::{stretch, stretch_bent},
        group::Target,
        state::Place,
    },
    detection::cones,
};

settings! {
    /// When a target is known well enough to be judged, and how little one counts that is not.
    pub struct DoubtSettings {
        /// A fighter goes on towards the last trace of their target for so many seconds.
        suspected_time: f32 = Game("fCombatTargetSelectorLastSuspectedTimeLimit", 30.0),
        /// Somebody who is suspected and attacked less than so many seconds ago is known.
        attack_time: f32 = Game("fCombatTargetSelectorLastAttackTimeLimit", 5.0),
        /// So is somebody whom the group knew so many seconds ago, and who can be seen from here.
        known_time: f32 = Game("fCombatTargetSelectorLastKnownTimeLimit", 1.0),
        /// The score of all others.
        undetected: f32 = Game("fCombatTargetSelectorScoreUndetected", -100_000.0),
        /// What is added for each second since the group knew them.
        per_second: f32 = Game("fCombatTargetSelectorScoreLastKnownTime", -1.0),
        /// More seconds than these do not count.
        most_seconds: f32 = Game("fCombatTargetSelectorLastKnownTimeMax", 120.0),
    }

    /// What is added to the score of a target for what is so or not.
    pub struct MeritSettings {
        /// Nothing is between them and the fighter.
        clear_view: f32 = Game("fCombatTargetSelectorScore360LOS", 1000.0),
        /// The fighter noticed them less than so many seconds ago. Otherwise it does not count what is between them.
        noticed_time: f32 = Game("fCombatTargetSelectorDetectionTimeLimit", 2.0),
        /// Nothing was between them so many seconds ago.
        view_time: f32 = Game("fCombatTargetSelectorRecentLOSTimeLimit", 2.0),
        /// The fighter fights them already.
        current: f32 = Game("fCombatTargetSelectorScoreCurrentTarget", 100.0),
        /// Both fight hand to hand, or neither does.
        same_weapons: f32 = Game("fCombatTargetSelectorScoreWeaponType", 100.0),
        /// They fight the fighter.
        engaged: f32 = Game("fCombatTargetSelectorScoreTargetEngaged", 100.0),
        /// They are nearer than this.
        close_distance: f32 = Game("fCombatTargetSelectorTargetCloseDistance", 256.0),
        /// What is added for that.
        close: f32 = Game("fCombatTargetSelectorScoreTargetClose", 50.0),
        /// The cone in degrees in which somebody is before the fighter.
        front_cone: f32 = Game("fCombatTargetSelectorTargetDirectionCone", 120.0),
        /// They are in that cone.
        in_front: f32 = Game("fCombatTargetSelectorScoreTargetDirection", 100.0),
        /// The fighter cannot come to them.
        unreachable: f32 = Game("fCombatTargetSelectorScoreTargetUnreachable", -2000.0),
        /// How many degrees beyond its limits a turret still counts as able to hit them.
        aim_offset: f32 = Game("fCombatTargetSelectorAimConeOffset", 15.0),
        /// They are in a room or a world where the fighter cannot be.
        wrong_space: f32 = Game("fCombatTargetSelectorScoreTargetSpaceInvalid", -2500.0),
        /// They are dead or about to die.
        dying: f32 = Game("fCombatTargetSelectorScoreTargetDying", -500.0),
        /// They flee.
        fleeing: f32 = Game("fCombatTargetSelectorScoreTargetFleeing", -500.0),
        /// They ride, and the fighter fights hand to hand.
        mounted: f32 = Game("fCombatTargetSelectorScoreTargetMountedMelee", -1000.0),
        /// They are the one that somebody wants the fighter to attack.
        preferred: f32 = Game("fCombatTargetSelectorScorePreferredTarget", 10_000.0),
    }

    /// What is added to the score of a target for how near it is.
    pub struct DistanceScore {
        /// The best distance is this part of the shortest one at which the weapons of the fighter are good.
        optimal_mult: f32 = Game("fCombatTargetSelectorOptimalRangeMult", 0.5),
        /// And so much more.
        optimal_offset: f32 = Game("fCombatTargetSelectorOptimalRangeOffset", 384.0),
        /// From so far away on, distance adds nothing.
        farthest: f32 = Game("fCombatTargetSelectorDistanceMax", 4096.0),
        /// How many times as far as it is counts what is above or below.
        height_mult: f32 = Game("fCombatTargetSelectorDistanceHeightMult", 2.0),
        /// What is added right beside the fighter.
        nearest_score: f32 = Game("fCombatTargetSelectorScoreDistanceMin", 1250.0),
        /// What is added at the best distance.
        optimal_score: f32 = Game("fCombatTargetSelectorScoreDistanceMax", 1000.0),
    }

    /// What is added to the score of a target for how many of the group fight it.
    pub struct SharingSettings {
        /// Somebody else does.
        bonus: f32 = Game("fCombatTargetSelectorScoreTargetSharedBonus", 50.0),
        /// More than so many do.
        most: i32 = Game("iCombatTargetSelectorTargetSharedPenaltyThreshold", 2),
        /// What is added for each one beyond that.
        penalty: f32 = Game("fCombatTargetSelectorScoreTargetSharedPenalty", -100.0),
        /// Nobody does, and nobody of the group looks at them, though they shoot at the fighter. The name of this setting
        /// has a space at its end.
        behind: f32 = Game("fCombatTargetSelectorScoreTargetBehind ", 100.0),
        /// That counts if they attacked less than so many seconds ago.
        behind_time: f32 = Game("fCombatTargetSelectorTargetBehindLastAttackTime", 5.0),
    }

    /// What is added to the score of a target for how dangerous it is.
    pub struct ThreatScore {
        /// The danger from all targets counts as at least this part of the health of the group, each second.
        min_health_part: f32 = Game("fCombatTargetSelectorThreatPercentMemberHealthMultMin", 0.1),
        /// It counts as at most this part.
        max_health_part: f32 = Game("fCombatTargetSelectorThreatPercentMemberHealthMultMax", 0.33),
        /// How much nearer somebody counts as who fights the fighter.
        engaged_offset: f32 = Game("fCombatTargetSelectorThreatEngagedDistanceOffset", 768.0),
        /// Up to so far beyond their reach, people are as dangerous as they can be.
        near: f32 = Game("fCombatTargetSelectorThreatDistanceMin", 1536.0),
        /// From so far on, they are not any less dangerous.
        far: f32 = Game("fCombatTargetSelectorThreatDistanceMax", 3072.0),
        /// What their danger is multiplied with when they are near.
        near_mult: f32 = Game("fCombatTargetSelectorThreatDistanceMultMin", 1.0),
        /// And when they are far away.
        far_mult: f32 = Game("fCombatTargetSelectorThreatDistanceMultMax", 0.25),
        /// The first of five parts of all danger.
        part_1: f32 = Game("fCombatTargetSelectorThreatPercent1", 0.01),
        /// The second.
        part_2: f32 = Game("fCombatTargetSelectorThreatPercent2", 0.05),
        /// The third.
        part_3: f32 = Game("fCombatTargetSelectorThreatPercent3", 0.1),
        /// The fourth.
        part_4: f32 = Game("fCombatTargetSelectorThreatPercent4", 0.25),
        /// The fifth.
        part_5: f32 = Game("fCombatTargetSelectorThreatPercent5", 0.5),
        /// What is added for somebody who is the first part of all danger.
        score_1: f32 = Game("fCombatTargetSelectorScoreThreatPercent1", -500.0),
        /// The second.
        score_2: f32 = Game("fCombatTargetSelectorScoreThreatPercent2", -250.0),
        /// The third.
        score_3: f32 = Game("fCombatTargetSelectorScoreThreatPercent3", 0.0),
        /// The fourth.
        score_4: f32 = Game("fCombatTargetSelectorScoreThreatPercent4", 150.0),
        /// The fifth.
        score_5: f32 = Game("fCombatTargetSelectorScoreThreatPercent5", 250.0),
    }

    /// When a fighter keeps to a dangerous target.
    pub struct FocusSettings {
        /// The target has at least this level.
        min_level: i32 = Game("iCombatTargetSelectorFocusTargetMinLevel", 25),
        /// Others count less unless they attacked so many seconds ago.
        attack_time: f32 = Game("fCombatTargetSelectorFocusTargetLastAttackTime", 5.0),
        /// Or are before the fighter and nearer than this.
        distance: f32 = Game("fCombatTargetSelectorFocusTargetDistance", 512.0),
        /// What is added to their score.
        others: f32 = Game("fCombatTargetSelectorScoreFocusTarget", -500.0),
    }
}

/// All settings by which a target gets its score.
#[derive(Clone, Copy, Debug, Default)]
pub struct ScoreSettings {
    /// Whether it is known.
    pub doubt: DoubtSettings,
    /// What is so or not.
    pub merits: MeritSettings,
    /// How near it is.
    pub distance: DistanceScore,
    /// How many fight it.
    pub sharing: SharingSettings,
    /// How dangerous it is.
    pub threat: ThreatScore,
    /// Who does not turn to somebody else.
    pub focus: FocusSettings,
    /// Who fights from afar.
    pub ranged: RangedSettings,
}

/// What matters about a fighter who looks for a target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OwnFacts {
    /// The shortest distance at which all their weapons are good.
    pub optimal_min_range: f32,
    /// How far their weapons reach that are for attacks.
    pub offensive_range: f32,
    /// How far those are good.
    pub optimal_offensive_range: f32,
    /// How far away they notice somebody.
    pub detection_range: f32,
    /// Whether they fight hand to hand.
    pub uses_melee: bool,
    /// Who cannot move, such as a turret, can only turn so far.
    pub turning: Option<TurningLimits>,
    /// Whether they [really fight](crate::combat::state::TargetSight::is_engaged) their target.
    pub is_engaged: bool,
    /// Whether they are clever enough to keep to a dangerous target.
    pub is_clever: bool,
}

/// How far somebody can turn who stays where they are, in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TurningLimits {
    /// The direction of their body.
    pub heading: f32,
    /// How far to the left.
    pub left: f32,
    /// How far to the right.
    pub right: f32,
}

/// When somebody noticed another one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Noticed {
    /// The last time that they did.
    pub at: TimeStamp,
    /// The last time that nothing was between them.
    pub unobstructed_at: TimeStamp,
}

const DEGREE: f32 = PI / 180.0;

/// A target that is being judged.
struct Candidate<'a> {
    known: &'a Target,
    place: Place,
    /// Whether the fighter fights them already.
    is_current: bool,
    /// Whether they fight hand to hand.
    uses_melee: bool,
    /// Whether the fighter keeps to somebody, and whether it is them.
    has_focus: bool,
    /// Whether they are in another room or world than the fighter.
    is_elsewhere: bool,
    /// How far away they are, where heights count more.
    distance: f32,
    is_close: bool,
    /// Whether they fight the fighter.
    is_engaged: bool,
    /// Whether nothing is between them and the fighter.
    has_view: bool,
}

impl<O: Opponents> Choosing<'_, O> {
    /// How good a target is. Nothing if it cannot be fought at all.
    pub fn score(&self, target: &Target, own: &OwnFacts) -> Option<f32> {
        if !self.is_valid(target.actor) {
            return None;
        }
        let is_current = self.fighter.target() == Some(target.actor);
        let is_looking = is_current && self.is_going_to_last_trace(target, own);
        if !self.is_known(target, is_current, is_looking) {
            let doubt = &self.settings.score.doubt;
            let seconds = target.known.at.elapsed(self.clock).min(doubt.most_seconds);
            return Some(doubt.undetected + seconds * doubt.per_second);
        }

        let candidate = self.candidate(target, own, is_current, is_looking);
        let merits = &self.settings.score.merits;
        let (actor, scene) = (self.fighter.actor, self.scene);
        let mut score = 0.0;
        let mut add = |is_so: bool, merit: f32| score += if is_so { merit } else { 0.0 };
        add(candidate.has_view, merits.clear_view);
        add(is_current, merits.current);
        add(candidate.uses_melee == own.uses_melee, merits.same_weapons);
        add(true, self.distance_score(candidate.distance, own));
        add(candidate.is_close, merits.close);
        add(candidate.is_engaged, merits.engaged);
        add(self.is_in_front(&candidate), merits.in_front);
        add(target.attackers > u16::from(is_current), self.settings.score.sharing.bonus);
        add(true, self.sharing_penalty(&candidate));
        add(self.is_behind_group(&candidate), self.settings.score.sharing.behind);
        add(true, self.threat_score(&candidate));
        add(self.would_distract(&candidate), self.settings.score.focus.others);
        add(self.is_out_of_reach(&candidate, own), merits.unreachable);
        add(own.turning.is_some_and(|turning| !self.can_turn_to(&turning, &candidate)), merits.unreachable);
        add(candidate.is_elsewhere && !scene.can_follow_to(actor, target.actor), merits.wrong_space);
        add(scene.is_dead(target.actor), merits.dying);
        add(scene.is_fleeing(target.actor), merits.fleeing);
        add(own.uses_melee && scene.is_mounted(target.actor), merits.mounted);
        Some(score)
    }

    /// Whether the fighter is on their way to where the target was last, if that is out of sight.
    fn is_going_to_last_trace(&self, target: &Target, own: &OwnFacts) -> bool {
        let last = target.known.at.later(target.attacked.at);
        if last.elapsed(self.clock) >= self.settings.score.doubt.suspected_time {
            return false;
        }
        let place = self.scene.place(target.actor).position;
        let Some(trace) = self.fighter.state.target.suspected_place(place, Some(&target.traces())) else {
            return false;
        };
        let sight_squared = own.detection_range * own.detection_range;
        let is_far = (self.own_place().position - trace).length_squared() > sight_squared;
        is_far
            && (self.places.of(self.fighter.actor, Purpose::Main))
                .is_some_and(|goal| (goal - trace).length_squared() < sight_squared)
    }

    fn is_known(&self, target: &Target, is_current: bool, is_looking: bool) -> bool {
        let doubt = &self.settings.score.doubt;
        target.level() > 0
            || is_current && target.is_suspected()
            || is_looking
            || target.is_suspected() && target.attacked.at.elapsed(self.clock) < doubt.attack_time
            || target.known.at.elapsed(self.clock) < doubt.known_time
                && self.scene.has_clear_view(self.fighter.actor, target.actor)
    }

    fn own_place(&self) -> Place {
        self.scene.place(self.fighter.actor)
    }

    fn candidate<'a>(&self, known: &'a Target, own: &OwnFacts, is_current: bool, is_looking: bool) -> Candidate<'a> {
        let (actor, scene, settings) = (self.fighter.actor, self.scene, &self.settings.score);
        let (here, place) = (self.own_place(), scene.place(known.actor));
        let merits = &settings.merits;
        let has_view = scene.noticed(actor, known.actor).is_some_and(|noticed| {
            noticed.at.elapsed(self.clock) <= merits.noticed_time
                && (is_looking
                    || noticed.unobstructed_at.elapsed(self.clock) < merits.view_time
                    || is_current && own.is_engaged)
        });
        let is_elsewhere = here.space != place.space;
        let distance = match (is_elsewhere, is_current) {
            (false, _) => {
                let heights = Vec3::new(1.0, 1.0, settings.distance.height_mult);
                ((place.position - here.position) * heights).length()
            }
            (true, true) => 0.0,
            (true, false) => settings.distance.farthest,
        };
        Candidate {
            known,
            place,
            is_current,
            uses_melee: scene.uses_melee(known.actor),
            has_focus: self.has_focus(own),
            is_elsewhere,
            distance,
            is_close: distance < merits.close_distance,
            is_engaged: known.attacked.is_any() && scene.is_engaging(known.actor, actor),
            has_view,
        }
    }

    /// Whether the fighter keeps to their target, as that could kill them within a second. Nobody keeps to the player.
    fn has_focus(&self, own: &OwnFacts) -> bool {
        let (actor, scene) = (self.fighter.actor, self.scene);
        self.fighter.target().is_some_and(|target| {
            target != scene.player()
                && i32::from(scene.experience_level(target)) >= self.settings.score.focus.min_level
                && own.is_engaged
                && own.is_clever
                && scene.damage_per_second(target, actor) > scene.health(actor)
        })
    }

    fn distance_score(&self, distance: f32, own: &OwnFacts) -> f32 {
        let settings = &self.settings.score.distance;
        let optimal = settings.optimal_mult * own.optimal_min_range + settings.optimal_offset;
        let scores = [settings.nearest_score, settings.optimal_score, 0.0];
        stretch_bent(distance, [0.0, optimal, settings.farthest], scores)
    }

    fn is_in_front(&self, target: &Candidate<'_>) -> bool {
        let angle = self.settings.score.merits.front_cone * DEGREE;
        target.has_view
            && (target.is_engaged && target.is_close
                || self.scene.is_aiming_at(self.fighter.actor, target.place.position, angle))
    }

    /// What is added for those of the group who are too many around the target. It does not matter to somebody who is
    /// in the middle of it.
    fn sharing_penalty(&self, target: &Candidate<'_>) -> f32 {
        let settings = &self.settings.score.sharing;
        let is_busy = target.is_engaged && target.is_close || target.is_current && target.has_focus;
        // As in the original, a number below zero is a very large one.
        match u32::from(target.known.attackers).checked_sub(settings.most.cast_unsigned()) {
            Some(extra) if !is_busy => extra as f32 * settings.penalty,
            _ => 0.0,
        }
    }

    /// Whether the target shoots at the fighter from behind, and nobody of the group cares, while others help the fighter
    /// with their target.
    fn is_behind_group(&self, target: &Candidate<'_>) -> bool {
        let (scene, known) = (self.scene, target.known);
        let current = self.fighter.target().and_then(|current| self.squad.target(current));
        !target.uses_melee
            && target.has_view
            && known.attackers == 0
            && current.is_some_and(|current| current.attackers > 1)
            && known.attacked.at.elapsed(self.clock) < self.settings.score.sharing.behind_time
            && scene.is_aiming_at(known.actor, self.own_place().position, FRAC_PI_4)
            && !self.squad.is_aimed_at(target.place.position, FRAC_PI_2, scene)
    }

    fn threat_score(&self, target: &Candidate<'_>) -> f32 {
        let settings = &self.settings.score.threat;
        let balance = self.squad.balance();
        let health = balance.members.health;
        let (least, most) = (settings.min_health_part * health, settings.max_health_part * health);
        // Not `clamp`, as settings can turn the limits around.
        let all = match balance.targets.damage {
            damage if damage > most => most,
            damage if damage < least => least,
            damage => damage,
        };

        let distance = if target.is_current && target.has_focus {
            0.0
        } else {
            let offset = if target.is_engaged { settings.engaged_offset } else { 0.0 };
            target.distance - self.scene.attack_range(target.known.actor, self.fighter.actor) - offset
        };
        let mult = stretch(distance, [settings.near, settings.far], [settings.near_mult, settings.far_mult]);
        let part = target.known.strength.damage / all;
        let part = mult * if part < settings.part_5 { part } else { settings.part_5 };
        if part < settings.part_3 {
            let scores = [settings.score_1, settings.score_2, settings.score_3];
            stretch_bent(part, [settings.part_1, settings.part_2, settings.part_3], scores)
        } else {
            let scores = [settings.score_3, settings.score_4, settings.score_5];
            stretch_bent(part, [settings.part_3, settings.part_4, settings.part_5], scores)
        }
    }

    /// Whether the fighter would turn away from a dangerous target for somebody who does nothing to them.
    fn would_distract(&self, target: &Candidate<'_>) -> bool {
        let settings = &self.settings.score.focus;
        let position = target.place.position;
        let is_right_there = || {
            self.scene.is_aiming_at(self.fighter.actor, position, FRAC_PI_4)
                && (self.own_place().position - position).length_squared() <= settings.distance * settings.distance
        };
        target.has_focus
            && !target.is_current
            && target.known.attacked.at.elapsed(self.clock) > settings.attack_time
            && !is_right_there()
    }

    /// Whether the fighter would have to go to the target to hurt them, and cannot.
    fn is_out_of_reach(&self, target: &Candidate<'_>, own: &OwnFacts) -> bool {
        if own.offensive_range >= self.settings.score.ranged.distance && !target.is_elsewhere {
            return false;
        }
        let extents = self.scene.extents(self.fighter.actor, target.known.actor);
        let is_kept_away = self.areas.of(self.fighter).is_some_and(|area| {
            !matches!(area.kind, Kind::Standard(_))
                && !area.bounds.contains(&target.place, extents + own.offensive_range)
        });
        let known = self.fighter.state.reach.distance(target.known.actor);
        is_kept_away || known >= extents + own.optimal_offensive_range
    }

    fn can_turn_to(&self, turning: &TurningLimits, target: &Candidate<'_>) -> bool {
        let offset = self.settings.score.merits.aim_offset * DEGREE;
        let turn = cones::turn_to(self.own_place().position, turning.heading, target.place.position);
        cones::is_between(turn, turning.left + offset, turning.right + offset)
    }
}
