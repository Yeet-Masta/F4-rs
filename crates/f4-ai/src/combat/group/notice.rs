//! What a group learns when a member looks at a target, is attacked, or dies.

use f4_core::{random::Random, settings::settings};
use f4_world::ActorKey;
use glam::Vec3;

use super::{
    ClueKind, Moment, OBVIOUS, Scene, Sighting, Squad, Target, hunt::NewClue, seconds_between, squared_distance,
    target::Marks,
};
use crate::{
    combat::{board::keys, controller::Line, events::Event, state::Place},
    detection::{Awareness, Cause, Levels, Priority},
};

settings! {
    /// How precisely a group knows from where it was attacked, and who looks when somebody dies.
    pub struct NoticeSettings {
        /// Least error of the place for a target that is confirmed, in game units.
        confirmed_offset_min: f32 = Game("fCombatDetectionAttackLocationConfirmedOffsetMin", 16.0),
        /// Most error for that.
        confirmed_offset_max: f32 = Game("fCombatDetectionAttackLocationConfirmedOffsetMax", 64.0),
        /// Least error for an attack that somebody saw.
        seen_offset_min: f32 = Game("fCombatDetectionAttackLocationVisualOffsetMin", 64.0),
        /// Most error for that.
        seen_offset_max: f32 = Game("fCombatDetectionAttackLocationVisualOffsetMax", 128.0),
        /// Least error for an attack that was only heard.
        heard_offset_min: f32 = Game("fCombatDetectionAttackLocationSoundOffsetMin", 96.0),
        /// Most error for that.
        heard_offset_max: f32 = Game("fCombatDetectionAttackLocationSoundOffsetMax", 192.0),
        /// Members look less often at targets who are farther away than this.
        low_priority_distance: f32 = Game("fCombatDetectionLowPriorityDistance", 2048.0),
        /// The distance for looking even less often. The original has both in the wrong order, see
        /// [`Squad::hear`].
        very_low_priority_distance: f32 = Game("fCombatDetectionVeryLowPriorityDistance", 4096.0),
        /// Members who are so near may say something about a friend who died.
        comment_distance: f32 = Game("fCombatGroupMemberKilledCommentDistance", 1024.0),
        /// Members who are so near glance there.
        glance_distance: f32 = Game("fCombatGroupMemberKilledGlanceDistance", 256.0),
        /// So many at most.
        glance_count: i32 = Game("iCombatGroupMemberKilledGlanceCount", 2),
        /// Least time until they do, in seconds.
        glance_delay_min: f32 = Game("fCombatGroupMemberKilledGlanceStartTimeMin", 0.0),
        /// Most time until they do.
        glance_delay_max: f32 = Game("fCombatGroupMemberKilledGlanceStartTimeMax", 0.33),
        /// Least time for which they do.
        glance_min: f32 = Game("fCombatGroupMemberKilledGlanceTimeMin", 0.33),
        /// Most time for which they do.
        glance_max: f32 = Game("fCombatGroupMemberKilledGlanceTimeMax", 0.67),
    }
}

impl NoticeSettings {
    /// From where an attack on `member` seems to come: a little to the left or right of where it really came from, if
    /// the group does not know where the target is.
    fn apparent_place(&self, member: Vec3, target: &Target, place: Vec3, was_seen: bool, random: &mut Random) -> Vec3 {
        if target.is_known() {
            return place;
        }
        let [min, max] = match (was_seen, target.is_confirmed()) {
            (true, true) => [self.confirmed_offset_min, self.confirmed_offset_max],
            (true, false) => [self.seen_offset_min, self.seen_offset_max],
            (false, _) => [self.heard_offset_min, self.heard_offset_max],
        };
        let offset = random.between(min, max);
        if offset <= 0.0 {
            return place;
        }
        let offset = if random.number() >= u32::MAX / 2 { -offset } else { offset };
        let aside = (place - member).cross(Vec3::Z);
        let length = aside.length();
        if length > 0.0 { place + aside / length * offset } else { place }
    }
}

impl Squad {
    /// Takes in what a member noticed of a target. Gives how soon the member has to look again, or nothing if it need
    /// not, as one of the two does not belong to the group any more.
    ///
    /// Between two distances, the original lets members look more rarely than beyond the larger one.
    pub fn hear(
        &mut self,
        member: ActorKey,
        target: ActorKey,
        awareness: &Awareness,
        moment: &mut Moment<'_, impl Scene>,
    ) -> Option<Priority> {
        self.member(member)?;
        let index = self.targets.iter().position(|known| known.actor == target)?;
        let was_observed = self.targets[index].is_observed();
        self.take_levels(index, member, awareness, moment);
        let was_lost = self.update_knowledge(index, member, awareness, moment);
        if awareness.levels.highest() == 0 {
            self.take_hint(index, member, awareness, moment);
        }

        let (clock, settings) = (moment.clock, moment.settings);
        let knowledge = &settings.knowledge;
        let known = &mut self.targets[index];
        let is_suspected = known.known.at.elapsed(clock) < knowledge.suspected_time
            || known.attacked.at.elapsed(clock) < knowledge.suspected_attack_time;
        known.set_suspected(is_suspected, clock);
        let was_suspected_long = || seconds_between(known.suspected_at, known.attacked.at) > knowledge.confirmed_time;
        if known.detected.is_any() || known.is_suspected() && was_suspected_long() {
            known.marks.insert(Marks::CONFIRMED);
        }

        let is_found = was_lost && !known.is_lost();
        if self.hunt.is_some() && is_found && member != moment.scene.player() && moment.scene.is_active(member) {
            let line = if was_observed { Line::LostToCombat } else { Line::AlertToCombat };
            moment.scene.say(line, member, Some(target), &mut self.board);
        }
        Some(self.report_to(member, index, awareness, moment))
    }

    /// Tells the member what the group knows, if the target is the one whom they fight. Gives how soon they look again.
    fn report_to(
        &self,
        member: ActorKey,
        index: usize,
        awareness: &Awareness,
        moment: &mut Moment<'_, impl Scene>,
    ) -> Priority {
        let known = &self.targets[index];
        let is_player = known.actor == moment.scene.player();
        if moment.scene.condition(member).is_some_and(|condition| condition.target == Some(known.actor)) {
            moment.scene.learn(member, known.actor, known.report(), awareness);
            return if is_player { Priority::Critical } else { Priority::High };
        }
        if is_player || known.observer == Some(member) {
            return Priority::Normal;
        }
        let distance = squared_distance(member, known.actor, moment.scene);
        let is_beyond = |limit: f32| distance > limit * limit;
        let settings = &moment.settings.notice;
        if is_beyond(settings.low_priority_distance) {
            Priority::Low
        } else if is_beyond(settings.very_low_priority_distance) {
            Priority::VeryLow
        } else {
            Priority::Normal
        }
    }

    /// The group notices as much of a target as the member who notices most.
    fn take_levels(
        &mut self,
        index: usize,
        member: ActorKey,
        awareness: &Awareness,
        moment: &mut Moment<'_, impl Scene>,
    ) {
        let Awareness { levels, in_sight, unobstructed, .. } = *awareness;
        let is_alone = self.members.len() <= 1;
        let target = &mut self.targets[index];
        if target.levels.merge(levels) {
            target.set_observer(member, in_sight, unobstructed);
        } else if target.observer.is_none_or(|observer| observer == member || !moment.scene.is_there(observer)) {
            // Who noticed most notices less now, so somebody else may notice more.
            if is_alone {
                target.levels = levels;
                target.set_observer(member, in_sight, unobstructed);
            } else {
                self.ask_everybody(index, moment);
            }
        }
    }

    /// Works out anew how much the group notices of a target.
    fn ask_everybody(&mut self, index: usize, moment: &mut Moment<'_, impl Scene>) {
        let Self { targets, members, .. } = self;
        let target = &mut targets[index];
        target.clear_levels();
        if !moment.scene.is_there(target.actor) {
            return;
        }
        let low_distance = moment.settings.times.low_distance;
        let members = members.iter().map(|member| member.actor);
        for member in members.filter(|&member| moment.scene.is_there(member)).collect::<Vec<_>>() {
            let (levels, in_sight, unobstructed) = if moment.scene.is_near(member) {
                let awareness = moment.scene.look(member, target.actor).unwrap_or_default();
                (awareness.levels, awareness.in_sight, awareness.unobstructed)
            } else {
                let is_noticed = !moment.scene.is_near(target.actor)
                    && squared_distance(member, target.actor, moment.scene) < low_distance * low_distance;
                (if is_noticed { OBVIOUS } else { Levels::NOTHING }, is_noticed, is_noticed)
            };
            if target.levels.merge(levels) {
                target.set_observer(member, in_sight, unobstructed);
            }
        }
    }

    /// Finds out whether the group knows where a target is, and whether it lost it. Gives whether it was lost for some
    /// time already.
    fn update_knowledge(
        &mut self,
        index: usize,
        member: ActorKey,
        awareness: &Awareness,
        moment: &mut Moment<'_, impl Scene>,
    ) -> bool {
        let &mut Moment { ref scene, settings, clock, .. } = moment;
        let knowledge = &settings.knowledge;
        let target = &mut self.targets[index];
        let place = scene.place(target.actor);
        let distance = squared_distance(member, target.actor, *scene);
        let is_sneaking = scene.is_sneaking(target.actor);
        let levels = settings.stealth.noticed(target, is_sneaking, distance);
        if levels.highest() > 0 {
            target.set_detected(place, awareness, clock);
        }

        if target.is_known() {
            let is_recent = target.detected.at.elapsed(clock) < knowledge.known_time;
            let is_close = |last: &Place| {
                place.distance_squared(last).is_some_and(|distance| distance < knowledge.known_distance.powi(2))
            };
            if is_recent && is_close(&target.detected.place) {
                target.set_known(place, clock);
            } else {
                // Whoever goes through a door is followed that far.
                if place.space != target.known.place.space {
                    target.set_known(place, clock);
                }
                target.marks.remove(Marks::KNOWN);
            }
        }
        // Somebody sees the target, but it is hidden too well for the group to know it.
        if target.levels.sight > 0 && levels.sight <= 0 {
            target.set_known(place, clock);
            target.set_lost(true, clock);
        }

        let was_lost = target.is_lost();
        if !was_lost && target.known.at.elapsed(clock) > knowledge.lost_time {
            target.set_lost(true, clock);
        } else if target.is_known() {
            target.set_lost(false, clock);
        }
        if levels.highest() < 0 && !target.is_lost() {
            let sees_nobody = awareness.in_sight && (!target.is_known() || scene.is_invisible(target.actor));
            let sees_empty_place = || {
                let last = &target.known.place;
                !target.is_known()
                    && scene
                        .place(member)
                        .distance_squared(last)
                        .is_some_and(|it| it < knowledge.check_distance.powi(2))
                    && scene.is_open_ground(member, last.position)
            };
            if sees_nobody || sees_empty_place() {
                target.set_lost(true, clock);
            }
        }
        was_lost
    }

    /// Takes in a shot that flew by or a noise, if it is news.
    fn take_hint(
        &mut self,
        index: usize,
        member: ActorKey,
        awareness: &Awareness,
        moment: &mut Moment<'_, impl Scene>,
    ) {
        let &mut Moment { ref scene, settings, clock, .. } = moment;
        let (knowledge, stealth) = (&settings.knowledge, &settings.stealth);
        let position = awareness.suspicious_place;
        let was_seen = awareness.levels.sight >= 0;
        let is_news = |last: &Sighting, seconds: f32, distance: f32| {
            last.at.elapsed(clock) > seconds || (last.place.position - position).length_squared() > distance * distance
        };
        let target = &mut self.targets[index];
        let space = scene.place(target.actor).space;
        let clue = if awareness.cause == Cause::Projectile {
            if !is_news(&target.attacked, knowledge.attack_time, knowledge.attack_distance) {
                return;
            }
            let from = scene.place(member).position;
            let position = settings.notice.apparent_place(from, target, position, was_seen, moment.random);
            target.set_attacked(Place { position, space }, stealth.attacked_max, clock);
            let radius = if was_seen { settings.hunt.attack_seen_radius } else { settings.hunt.attack_heard_radius };
            NewClue { place: target.attacked.place, kind: ClueKind::Attack, radius }
        } else {
            if !is_news(&target.heard, knowledge.event_time, knowledge.event_distance) {
                return;
            }
            target.heard = Sighting::now(Place { position, space }, clock);
            target.stealth_points = target.stealth_points.min(stealth.heard_max);
            let radius = if was_seen { settings.hunt.event_seen_radius } else { settings.hunt.event_heard_radius };
            NewClue { place: target.heard.place, kind: ClueKind::Event, radius }
        };
        let actor = target.actor;
        if let Some(hunt) = &mut self.hunt {
            hunt.add_clue(actor, clue, None, &settings.hunt, clock);
        }
    }

    /// Notes that somebody attacked a member.
    pub fn be_attacked(&mut self, member: ActorKey, attacker: ActorKey, moment: &mut Moment<'_, impl Scene>) {
        let position = moment.scene.place(attacker).position;
        let was_seen = moment.scene.is_before(member, position);
        let (max, radius) = (moment.settings.stealth.attacked_max, moment.settings.hunt.attack_hit_radius);
        self.note_attack(member, attacker, was_seen, max, radius, moment);
    }

    fn note_attack(
        &mut self,
        member: ActorKey,
        attacker: ActorKey,
        was_seen: bool,
        most_points: f32,
        radius: f32,
        moment: &mut Moment<'_, impl Scene>,
    ) {
        let &mut Moment { ref scene, settings, clock, .. } = moment;
        let Some(target) = self.targets.iter_mut().find(|target| target.actor == attacker) else { return };
        let Place { position, space } = scene.place(attacker);
        let from = scene.place(member).position;
        let position = settings.notice.apparent_place(from, target, position, was_seen, moment.random);
        target.set_attacked(Place { position, space }, most_points, clock);
        let clue = NewClue { place: target.attacked.place, kind: ClueKind::Attack, radius };
        if let Some(hunt) = &mut self.hunt {
            hunt.add_clue(attacker, clue, None, &settings.hunt, clock);
        }
    }

    /// Notes that a member was killed. Those who are near may say something and glance there, and everybody is told.
    pub fn be_bereaved(&mut self, dead: ActorKey, attacker: Option<ActorKey>, moment: &mut Moment<'_, impl Scene>) {
        if self.board.has(keys::KILLED_MEMBERS, &dead) {
            return;
        }
        if let Some(attacker) = attacker {
            let (max, radius) = (moment.settings.stealth.killed_max, moment.settings.hunt.attack_killed_radius);
            self.note_attack(dead, attacker, false, max, radius, moment);
        }
        let notice = &moment.settings.notice;
        let place = moment.scene.place(dead);
        let player = moment.scene.player();
        let near = self.members_near(&place, notice.comment_distance, Some(player), moment.scene);
        let speaker = near
            .first()
            .map(|&(nearest, _)| nearest)
            .filter(|&nearest| moment.scene.say_if_seen(Line::AllyKilled, nearest, dead, &mut self.board));
        let glance_distance = notice.glance_distance * notice.glance_distance;
        // As in the original, a negative number stands for everybody.
        let glance_count = usize::try_from(notice.glance_count).unwrap_or(usize::MAX);
        for (member, distance) in near.into_iter().take(glance_count) {
            if moment.scene.condition(member).is_some() && (speaker == Some(member) || distance < glance_distance) {
                let seconds = moment.random.between(notice.glance_min, notice.glance_max);
                let delay = moment.random.between(notice.glance_delay_min, notice.glance_delay_max);
                moment.scene.glance(member, dead, delay, seconds);
            }
        }
        self.tell(&Event::Killed { actor: dead, attacker }, Some(dead), moment.scene);
        self.board.add(keys::KILLED_MEMBERS, dead);
    }
}
