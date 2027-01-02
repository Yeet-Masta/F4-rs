//! How a group searches for targets that it lost.

use std::ops::Range;

use f4_core::{maths::direction, settings::settings};
use f4_world::{
    ActorKey, ReferenceKey,
    time::{Clock, TimeStamp, Timer},
};
use glam::Vec3;

use super::{
    Lookout, Moment, Scene, SeenKey, Squad, Target, is_later, squared_distance,
    target::{Marks, NOWHERE},
};
use crate::{
    combat::{
        controller::{Group, Line},
        state::Place,
    },
    packages::places::Space,
};

settings! {
    /// Where a group searches for lost targets, and how long.
    pub struct HuntSettings {
        /// Seconds between two times to note what the group sees.
        interval: f32 = Game("fCombatSearchUpdateTime", 1.0),
        /// Seconds between two times to work out the area.
        area_interval: f32 = Game("fCombatSearchAreaUpdateTime", 5.0),
        /// How far one sees while searching.
        sight: f32 = Game("fCombatSearchSightRadius", 1536.0),
        /// The smallest area outdoors.
        exterior_min: f32 = Game("fCombatSearchExteriorRadiusMin", 1536.0),
        /// The largest area outdoors.
        exterior_max: f32 = Game("fCombatSearchExteriorRadiusMax", 3072.0),
        /// The smallest area in a room.
        interior_min: f32 = Game("fCombatSearchInteriorRadiusMin", 768.0),
        /// The largest area in a room.
        interior_max: f32 = Game("fCombatSearchInteriorRadiusMax", 1536.0),
        /// The area reaches so far beyond the clues.
        margin: f32 = Game("fCombatSearchRadiusBufferDistance", 256.0),
        /// Without clues, the area is where the members are. Those count less who are farther from their target, up to
        /// this distance.
        member_distance: f32 = Game("fCombatSearchRadiusMemberDistance", 4096.0),
        /// An attack is a clue at the beginning if it was less than so many seconds ago.
        start_attack_time: f32 = Game("fCombatSearchStartAttackLocationTimeLimit", 10.0),
        /// The same for where the target was known.
        start_known_time: f32 = Game("fCombatSearchStartKnownLocationTimeLimit", 30.0),
        /// The same for a noise.
        start_event_time: f32 = Game("fCombatSearchStartDetectionEventTimeLimit", 5.0),
        /// How many points a clue has for where somebody was who was never really noticed.
        alert_score: f32 = Game("fCombatSearchLocationAlertTargetScore", 15.0),
        /// For where a target was lost.
        lost_score: f32 = Game("fCombatSearchLocationLostTargetScore", 45.0),
        /// For a noise.
        event_score: f32 = Game("fCombatSearchLocationDetectionEventScore", 35.0),
        /// For an attack.
        attack_score: f32 = Game("fCombatSearchLocationAttackLocationScore", 60.0),
        /// What the middle of the area before counts for the next one.
        center_score: f32 = Game("fCombatSearchLocationSearchCenterScore", 20.0),
        /// A clue with so many points is of use.
        standard_score: f32 = Game("fCombatSearchLocationStandardScore", 0.0),
        /// A clue with so many points is a good one.
        important_score: f32 = Game("fCombatSearchLocationImportantScore", 30.0),
        /// A clue with so many points is one of the best.
        critical_score: f32 = Game("fCombatSearchLocationCriticalScore", 40.0),
        /// A clue with less than so many points is forgotten. Each second takes one.
        forget_score: f32 = Game("fCombatSearchLocationRemoveScoreThreshold", -30.0),
        /// So far around a clue one has to look.
        radius: f32 = Game("fCombatSearchLocationRadiusStandard", 64.0),
        /// Whoever was so near to a clue has looked at it.
        investigate_distance: f32 = Game("fCombatSearchLocationInvestigateDistance", 256.0),
        /// Two clues that are nearer to each other than this are one.
        same_distance: f32 = Game("fCombatSearchLocationDuplicateDistance", 128.0),
        /// The radius for an attack before the search began.
        attack_start_radius: f32 = Game("fCombatSearchLocationAttackInitialRadius", 1536.0),
        /// For an attack that hit somebody.
        attack_hit_radius: f32 = Game("fCombatSearchLocationAttackHitRadius", 128.0),
        /// For an attack that somebody saw.
        attack_seen_radius: f32 = Game("fCombatSearchLocationAttackSeenRadius", 256.0),
        /// For an attack that somebody heard.
        attack_heard_radius: f32 = Game("fCombatSearchLocationAttackHeardRadius", 512.0),
        /// For an attack that killed somebody.
        attack_killed_radius: f32 = Game("fCombatSearchLocationAttackKilledRadius", 256.0),
        /// For a noise before the search began.
        event_start_radius: f32 = Game("fCombatSearchLocationEventInitialRadius", 256.0),
        /// For a noise whose place somebody saw.
        event_seen_radius: f32 = Game("fCombatSearchLocationEventSeenRadius", 64.0),
        /// For a noise that somebody heard.
        event_heard_radius: f32 = Game("fCombatSearchLocationEventHeardRadius", 256.0),
        /// Nobody tries a door again that they could not get to more often than this.
        door_failures: i32 = Game("iCombatSearchDoorFailureMax", 3),
    }
}

impl HuntSettings {
    /// How many points a new clue has.
    pub fn score(&self, kind: ClueKind) -> f32 {
        match kind {
            ClueKind::Alert => self.alert_score,
            ClueKind::Lost => self.lost_score,
            ClueKind::Event => self.event_score,
            ClueKind::Attack => self.attack_score,
        }
    }

    fn least_score(&self, importance: Importance) -> f32 {
        match importance {
            Importance::Standard => self.standard_score,
            Importance::Important => self.important_score,
            Importance::Critical => self.critical_score,
        }
    }

    /// How important new clues of a kind are, if they are of any use.
    pub fn importance(&self, kind: ClueKind) -> Option<Importance> {
        let score = self.score(kind);
        [Importance::Critical, Importance::Important, Importance::Standard]
            .into_iter()
            .find(|&importance| score >= self.least_score(importance))
    }

    /// The smallest and the largest radius of an area.
    fn radii(&self, space: Option<Space>) -> [f32; 2] {
        match space {
            Some(Space::Room(_)) => [self.interior_min, self.interior_max],
            Some(Space::World(_)) | None => [self.exterior_min, self.exterior_max],
        }
    }
}

/// What a clue is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClueKind {
    /// Where somebody was who was never really noticed.
    Alert,
    /// Where a target was when the group lost it.
    Lost,
    /// Where a noise came from.
    Event,
    /// Where an attack came from.
    Attack,
}

/// How important a clue is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Importance {
    /// It is of use.
    Standard,
    /// It is a good one.
    Important,
    /// It is one of the best.
    Critical,
}

/// What became of a clue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ClueState {
    /// It is from this moment, and nobody has looked at it yet.
    Open(TimeStamp),
    /// Somebody looked there.
    Investigated,
    /// There is a better one.
    Replaced,
}

/// A place where a target could be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clue {
    /// Whom it is about, if they are still there.
    pub actor: Option<ActorKey>,
    /// Where it is.
    pub place: Place,
    /// What it is.
    pub kind: ClueKind,
    /// What became of it.
    pub state: ClueState,
    /// How far around the place one has to look.
    pub radius: f32,
    /// Whether no member can go there.
    pub is_out_of_reach: bool,
}

/// A clue that somebody just found.
#[derive(Clone, Copy, Debug)]
pub(super) struct NewClue {
    pub(super) place: Place,
    pub(super) kind: ClueKind,
    /// How far around the place one has to look. Without any, it is the [usual](HuntSettings::radius) distance.
    pub(super) radius: f32,
}

impl Clue {
    /// Since when there is this clue, if it is still one.
    pub fn opened_at(&self) -> Option<TimeStamp> {
        match self.state {
            ClueState::Open(at) => Some(at),
            ClueState::Investigated | ClueState::Replaced => None,
        }
    }

    /// How many points it has now, if it is still a clue. It loses one each second.
    pub fn score(&self, settings: &HuntSettings, clock: Clock) -> Option<f32> {
        Some(settings.score(self.kind) - self.opened_at()?.elapsed(clock))
    }
}

/// A door through which a target could have gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DoorToSearch {
    /// The door, if it is still there.
    pub door: Option<ReferenceKey>,
    /// The door at the other end.
    pub other_side: Option<ReferenceKey>,
    /// How often somebody could not get there.
    pub failures: u8,
    /// Whether somebody looked behind it.
    pub is_investigated: bool,
    /// Whether somebody is on the way there.
    pub is_reserved: bool,
}

/// The search of a group for targets that it lost.
#[derive(Clone, Debug, PartialEq)]
pub struct Hunt {
    /// How often the group has begun to look through the area, counted from 1.
    pub round: u32,
    /// Runs until the group notes again what it sees.
    pub(super) timer: Timer,
    /// Runs until the area is worked out again.
    pub(super) area_timer: Timer,
    /// When it began.
    pub began_at: TimeStamp,
    /// The middle of the area.
    pub center: Place,
    /// How large the area is around it.
    pub radius: f32,
    pub(super) clues: Vec<Clue>,
    pub(super) doors: Vec<DoorToSearch>,
    pub(super) seen: Option<SeenKey>,
}

impl Hunt {
    /// One without a clue, whose area has to be worked out.
    fn new(settings: &HuntSettings, clock: Clock) -> Self {
        Self {
            round: 1,
            timer: super::due_at_once(Timer::STOPPED),
            area_timer: Timer::start(settings.area_interval, clock),
            began_at: TimeStamp::now(clock),
            center: NOWHERE,
            radius: 0.0,
            clues: Vec::new(),
            doors: Vec::new(),
            seen: None,
        }
    }

    /// The places where targets could be.
    pub fn clues(&self) -> &[Clue] {
        &self.clues
    }

    /// The doors through which they could have gone.
    pub fn doors(&self) -> &[DoorToSearch] {
        &self.doors
    }

    /// What the group has seen of the area, if that is noted.
    pub fn seen(&self) -> Option<SeenKey> {
        self.seen
    }

    /// Whether there is a good clue about somebody, and a member who can go there.
    pub(super) fn has_good_clue(&self, actor: ActorKey, settings: &HuntSettings, clock: Clock) -> bool {
        self.clues.iter().any(|clue| {
            clue.actor == Some(actor)
                && settings.importance(clue.kind) >= Some(Importance::Important)
                && !clue.is_out_of_reach
                && clue.score(settings, clock).is_some_and(|score| score > 0.0)
        })
    }

    /// Adds a clue, unless there is a better one at the same place. It takes the place of others that are near it, and
    /// of the one of the same kind about the same person.
    ///
    /// Without `at` it is from now.
    pub(super) fn add_clue(
        &mut self,
        actor: ActorKey,
        NewClue { place, kind, radius }: NewClue,
        at: Option<TimeStamp>,
        settings: &HuntSettings,
        clock: Clock,
    ) {
        let score = settings.score(kind);
        let mut replaced = Vec::new();
        for (index, clue) in self.clues.iter().enumerate() {
            let Some(old_score) = clue.score(settings, clock) else { continue };
            if clue.kind != kind || clue.actor != Some(actor) {
                if !is_about(&clue.place, &place, settings.same_distance) {
                    continue;
                }
                if old_score >= score {
                    return;
                }
            }
            replaced.push(index);
        }
        for index in replaced {
            self.clues[index].state = ClueState::Replaced;
        }
        self.clues.push(Clue {
            actor: Some(actor),
            place,
            kind,
            state: ClueState::Open(at.unwrap_or_else(|| TimeStamp::now(clock))),
            radius: if radius > 0.0 { radius } else { settings.radius },
            is_out_of_reach: false,
        });
    }

    fn door_mut(&mut self, door: ReferenceKey) -> Option<&mut DoorToSearch> {
        self.doors.iter_mut().find(|known| [known.door, known.other_side].contains(&Some(door)))
    }

    /// Adds a door, unless it or its other side is known already.
    pub(super) fn add_door(&mut self, door: ReferenceKey, scene: &impl Scene) {
        if self.door_mut(door).is_none() {
            self.doors.push(DoorToSearch {
                door: Some(door),
                other_side: scene.other_side(door),
                failures: 0,
                is_investigated: false,
                is_reserved: false,
            });
        }
    }

    fn add_doors(&mut self, scene: &impl Scene) {
        scene.doors(&self.center, self.radius).into_iter().for_each(|door| self.add_door(door, scene));
    }

    /// Notes that somebody looked behind a door.
    pub fn finish_door(&mut self, door: ReferenceKey) {
        if let Some(door) = self.door_mut(door) {
            door.is_investigated = true;
        }
    }

    /// Notes that somebody could not get to a door. Others may try then.
    pub fn fail_door(&mut self, door: ReferenceKey) {
        if let Some(door) = self.door_mut(door) {
            door.failures = door.failures.wrapping_add(1);
            door.is_reserved = false;
        }
    }

    /// Notes whether somebody is on the way to a door, so that nobody else goes there.
    pub fn reserve_door(&mut self, door: ReferenceKey, is_reserved: bool) {
        if let Some(door) = self.door_mut(door) {
            door.is_reserved = is_reserved;
        }
    }

    /// The nearest door that a member could look behind, if there is one nearer than `radius`. Whoever cannot use doors
    /// should not ask.
    pub fn find_door(
        &self,
        member: ActorKey,
        radius: f32,
        scene: &impl Scene,
        settings: &HuntSettings,
    ) -> Option<ReferenceKey> {
        let place = scene.place(member);
        let is_near = scene.is_near(member);
        // As in the original, a negative number means that nobody ever gives up.
        let most_failures = u8::try_from(settings.door_failures.min(u8::MAX.into())).ok();
        let mut nearest = None;
        let mut least = radius * radius;
        for known in &self.doors {
            let DoorToSearch { door: Some(door), other_side: Some(other_side), failures, .. } = *known else {
                continue;
            };
            let (Some(door_place), Some(_)) = (scene.door_place(door), scene.door_place(other_side)) else {
                continue;
            };
            if most_failures.is_none_or(|most| failures <= most)
                && !known.is_reserved
                && !known.is_investigated
                && (is_near || scene.can_follow(member, door))
                && scene.can_reach(member, &door_place)
                && let Some(distance) = place.distance_squared(&door_place).filter(|&distance| distance < least)
            {
                (nearest, least) = (Some(door), distance);
            }
        }
        nearest
    }

    /// The best clue that a member could follow, out of those from a span of time that are at least so important.
    pub fn find_clue(
        &self,
        member: ActorKey,
        importance: Importance,
        times: &Range<TimeStamp>,
        scene: &impl Scene,
        settings: &HuntSettings,
        clock: Clock,
    ) -> Option<&Clue> {
        let position = scene.place(member).position;
        let speed = scene.running_speed(member);
        let mut best = None;
        let mut most = settings.least_score(importance);
        for clue in &self.clues {
            let (Some(at), Some(score)) = (clue.opened_at(), clue.score(settings, clock)) else { continue };
            let seconds = || (clue.place.position - position).length() / speed;
            if score >= most
                && !is_later(times.start, at)
                && is_later(times.end, at)
                && scene.may_go(member, &clue.place, clue.radius)
                && !scene.is_threatened(member, clue.place.position, seconds())
            {
                (best, most) = (Some(clue), score);
            }
        }
        best
    }

    /// Forgets old clues, and finds out which of the others nobody can follow.
    fn update_clues(&mut self, squad: &[ActorKey], scene: &impl Scene, settings: &HuntSettings, clock: Clock) {
        let mut index = 0;
        while let Some(clue) = self.clues.get_mut(index) {
            if clue.score(settings, clock).is_none_or(|score| score < settings.forget_score) {
                self.clues.swap_remove(index);
                continue;
            }
            clue.is_out_of_reach = !squad.iter().any(|&member| {
                scene.can_move(member)
                    && scene.condition(member).is_some()
                    && scene.may_go(member, &clue.place, clue.radius)
            });
            index += 1;
        }
    }

    /// Works out the area: around the best clues, or around the members if there are none.
    fn update_area(&mut self, members: &[ActorKey], scene: &impl Scene, settings: &HuntSettings, clock: Clock) {
        if self.clues.is_empty() && self.center.space.is_some() {
            return;
        }
        let mut places = self.weighted_clues(settings, clock);
        if places.is_empty() {
            places = weighted_members(members, scene, settings);
        }
        sort_by_weight(&mut places);
        let Some(&(_, heaviest)) = places.last() else { return };

        let inside: Vec<_> = places.iter().filter(|(_, place)| place.space == heaviest.space).collect();
        let (sum, weight) = inside.iter().fold((Vec3::ZERO, 0.0), |(sum, total), (weight, place)| {
            (sum + (place.position - heaviest.position) * *weight, total + weight)
        });
        // If all that is left has no weight, the original gets a place that is nowhere.
        let offset = if weight == 0.0 { Vec3::ZERO } else { sum * (1.0 / weight) };
        self.center = Place { position: offset + heaviest.position, ..heaviest };
        if let Some(height) = scene.ground(&self.center) {
            self.center.position.z = height;
        }

        let farthest = inside
            .iter()
            .map(|(_, place)| (place.position - self.center.position).length_squared())
            .fold(0.0, f32::max);
        let [min, max] = settings.radii(self.center.space);
        self.radius = match farthest.sqrt() + settings.margin {
            radius if radius > max => max,
            radius if radius < min => min,
            radius => radius,
        };
        // The heaviest place has to be inside.
        if offset.length_squared() > self.radius * self.radius {
            self.center.position = direction(offset) * self.radius + heaviest.position;
        }
    }

    /// The places of clues, with their points. Only those of the highest importance count; for the others it only
    /// matters how far away they are.
    fn weighted_clues(&self, settings: &HuntSettings, clock: Clock) -> Vec<(f32, Place)> {
        if self.clues.is_empty() {
            return Vec::new();
        }
        let highest = self.clues.iter().map(|clue| settings.importance(clue.kind)).max().flatten();
        let mut places: Vec<_> = (self.clues.iter())
            .filter_map(|clue| {
                let score = clue.score(settings, clock)?;
                let weight = if settings.importance(clue.kind) >= highest { score } else { 0.0 };
                (weight >= 0.0).then_some((weight, clue.place))
            })
            .collect();
        if self.center.space.is_some() {
            places.push((settings.center_score, self.center));
        }
        places
    }

    /// The middle and the size of the area changed enough to matter.
    fn has_moved(&self, center: &Place, radius: f32) -> bool {
        const LEAST_GROWTH: f32 = 128.0;
        const LEAST_DISTANCE: f32 = 64.0;

        radius > self.radius + LEAST_GROWTH
            || radius < self.radius - LEAST_GROWTH
            || center.distance_squared(&self.center).is_none_or(|it| it > LEAST_DISTANCE * LEAST_DISTANCE)
    }

    /// Works out the area again. Says whether it changed.
    fn refresh_area(
        &mut self,
        active: &[ActorKey],
        members: &[ActorKey],
        scene: &impl Scene,
        settings: &HuntSettings,
        clock: Clock,
    ) -> bool {
        self.update_clues(active, scene, settings, clock);
        let (center, radius) = (self.center, self.radius);
        self.update_area(members, scene, settings, clock);
        let has_moved = self.has_moved(&center, radius);
        if has_moved {
            self.add_doors(scene);
        }
        has_moved
    }
}

impl Squad {
    /// The same as [`hunt`](Self::hunt), to change it.
    pub fn hunt_mut(&mut self) -> Option<&mut Hunt> {
        self.hunt.as_mut()
    }

    /// Who is on the way to a place where a target could be.
    pub fn searcher(&self) -> Option<ActorKey> {
        self.searcher
    }

    /// Notes who is on the way to such a place.
    pub fn set_searcher(&mut self, member: Option<ActorKey>) {
        self.searcher = member;
    }

    /// Notes that somebody looked at a place.
    pub fn finish_place(&mut self, place: &Place, settings: &HuntSettings) {
        let is_there = |other: &Place| is_about(other, place, settings.investigate_distance);
        if let Some(hunt) = &mut self.hunt {
            for clue in hunt.clues.iter_mut().filter(|clue| is_there(&clue.place)) {
                clue.state = ClueState::Investigated;
            }
        }
        for target in self.targets.iter_mut().filter(|target| is_there(&target.last_trace().place)) {
            target.marks.insert(Marks::INVESTIGATED);
        }
    }

    /// Begins to search if all targets are lost, goes on with that, and ends it when one is found.
    pub(super) fn update_hunt(&mut self, moment: &mut Moment<'_, impl Scene>) {
        if self.counts.ready != 0 {
            let has_nothing_to_do = self.targets.is_empty() || self.counts.fleeing >= self.counts.ready;
            let is_lost = self.targets.iter().all(Target::is_lost);
            if self.hunt.is_some() {
                if has_nothing_to_do {
                    self.end_hunt(moment.scene);
                } else if !is_lost {
                    self.end_hunt(moment.scene);
                    for member in self.members().filter(|&member| moment.scene.is_there(member)).collect::<Vec<_>>() {
                        moment.scene.end_search(member);
                    }
                }
            } else if !has_nothing_to_do && is_lost && self.targets.iter().any(|target| target.attackers != 0) {
                self.begin_hunt(moment);
            }
        }
        if self.hunt.is_some() {
            let scene = &*moment.scene;
            self.searcher = self.searcher.filter(|&it| scene.is_there(it) && scene.is_waiting_for_path(it));
        }
        self.go_on_hunting(moment);
    }

    /// Ends the search, whatever is left of it.
    pub(super) fn end_hunt(&mut self, scene: &mut impl Scene) {
        if let Some(seen) = self.hunt.take().and_then(|hunt| hunt.seen) {
            scene.drop_seen(seen);
        }
    }

    fn begin_hunt(&mut self, moment: &mut Moment<'_, impl Scene>) {
        let &mut Moment { ref scene, settings, clock, .. } = moment;
        let hunting = &settings.hunt;
        let mut hunt = Hunt::new(hunting, clock);
        for target in self.targets.iter().filter(|target| scene.is_there(target.actor)) {
            first_clues(target, hunting, clock).for_each(|clue| {
                hunt.add_clue(target.actor, clue, None, hunting, clock);
            });
        }
        let members: Vec<_> = self.members().filter(|&member| scene.is_there(member)).collect();
        hunt.update_area(&members, *scene, hunting, clock);
        hunt.add_doors(*scene);
        self.hunt = Some(hunt);
        self.say_who_is_lost(moment);
        members.into_iter().for_each(|member| moment.scene.begin_search(member));
        // Nobody says anything about the search right at its beginning.
        for line in [Line::AlertIdle, Line::LostIdle] {
            line.keep_quiet(None, &mut self.board, &settings.lines, moment.random, clock);
        }
    }

    /// Somebody says that the target is lost that was the last one to be.
    fn say_who_is_lost(&mut self, moment: &mut Moment<'_, impl Scene>) {
        /// However far away somebody is, they can speak for the group.
        const ANYWHERE: f32 = 1_000_000.0;

        let mut last: Option<&Target> = None;
        for target in &self.targets {
            if is_later(target.lost_at, last.map_or(TimeStamp::NEVER, |last| last.lost_at)) {
                last = Some(target);
            }
        }
        let Some(target) = last.filter(|target| target.detected.is_any()).map(|target| target.actor) else { return };
        if !moment.scene.is_there(target) {
            return;
        }
        if let Some(speaker) = self.nearest_member(&moment.scene.place(target), ANYWHERE, moment.scene) {
            moment.scene.say(Line::CombatToLost, speaker, Some(target), &mut self.board);
        }
    }

    /// From time to time, works out the area again and notes what the group sees of it.
    fn go_on_hunting(&mut self, moment: &mut Moment<'_, impl Scene>) {
        /// The part of the area that counts as all of it.
        const EVERYTHING: f32 = 0.99;

        let members: Vec<_> = self.members().filter(|&member| moment.scene.is_there(member)).collect();
        let active: Vec<_> = self.living_members(None, &*moment.scene).collect();
        let &mut Moment { ref mut scene, settings: super::SquadSettings { hunt: settings, .. }, clock, .. } = moment;
        let Some(hunt) = self.hunt.as_mut().filter(|hunt| hunt.timer.is_over(clock)) else { return };
        if let Some(seen) = hunt.seen.filter(|&seen| scene.seen_part(seen) > EVERYTHING) {
            scene.forget_seen(seen);
            hunt.round = hunt.round.wrapping_add(1);
            hunt.area_timer = super::due_at_once(hunt.area_timer);
        }
        let mut has_moved = false;
        if hunt.area_timer.is_over(clock) {
            has_moved = hunt.refresh_area(&active, &members, *scene, settings, clock);
            hunt.area_timer = Timer::start(settings.area_interval, clock);
        }
        if scene.is_place_loaded(&hunt.center) {
            if hunt.seen.is_none() || has_moved {
                hunt.seen = scene.watch_area(hunt.seen, &hunt.center, hunt.radius, settings.sight);
            }
        } else if let Some(seen) = hunt.seen.take() {
            scene.drop_seen(seen);
        }
        if let Some(seen) = hunt.seen {
            let lookouts: Vec<_> =
                members.iter().filter_map(|&member| lookout(member, hunt.center.space, *scene)).collect();
            if !lookouts.is_empty() {
                scene.see(seen, &lookouts);
            }
        }
        hunt.timer = Timer::start(settings.interval, clock);
        self.talk_while_hunting(moment);
    }

    fn talk_while_hunting(&mut self, moment: &mut Moment<'_, impl Scene>) {
        let player = moment.scene.player();
        let Some(speaker) = self.random_member(Some(player), moment.scene, moment.random) else { return };
        let target = moment.scene.target(speaker).filter(|&target| moment.scene.is_there(target));
        if let Some(target) = target.and_then(|target| self.target(target)) {
            let line = if target.is_observed() { Line::LostIdle } else { Line::AlertIdle };
            moment.scene.say(line, speaker, Some(target.actor), &mut self.board);
        }
    }
}

/// What the group can begin with: the last attack of a target or where it was known, and a noise.
fn first_clues(target: &Target, settings: &HuntSettings, clock: Clock) -> impl Iterator<Item = NewClue> {
    let attack = || {
        let place = target.attacked.place_within(settings.start_attack_time, clock)?;
        Some(NewClue { place, kind: ClueKind::Attack, radius: settings.attack_start_radius })
    };
    let known = || {
        let place = target.known.place_within(settings.start_known_time, clock)?;
        let kind = if target.is_observed() { ClueKind::Lost } else { ClueKind::Alert };
        Some(NewClue { place, kind, radius: 0.0 })
    };
    let noise = target.heard.place_within(settings.start_event_time, clock).map(|place| NewClue {
        place,
        kind: ClueKind::Event,
        radius: settings.event_start_radius,
    });
    attack().or_else(known).into_iter().chain(noise)
}

/// From where a member looks for targets, if they are in the right room or world and on ground where one can walk.
/// Who aims out of cover sees what the gun can hit.
fn lookout(member: ActorKey, space: Option<Space>, scene: &impl Scene) -> Option<Lookout> {
    let place = scene.place(member);
    if place.space != space || !scene.is_walkable(&place) {
        return None;
    }
    let gun = scene.gun_out_of_cover(member).map(|position| Place { position, ..place });
    let place = gun.filter(|place| scene.is_walkable(place)).unwrap_or(place);
    Some(Lookout { place, heading: full_turn(scene.heading(member)) })
}

/// The same angle from 0 to a full turn.
fn full_turn(angle: f32) -> f32 {
    let angle = angle % std::f32::consts::TAU;
    if angle < 0.0 { angle + std::f32::consts::TAU } else { angle }
}

/// The places of members. Who is nearer to their own target counts more.
fn weighted_members(members: &[ActorKey], scene: &impl Scene, settings: &HuntSettings) -> Vec<(f32, Place)> {
    const LEAST: f32 = 0.01;

    let farthest = settings.member_distance * settings.member_distance;
    let weight = |member| {
        let target = scene.target(member).filter(|&target| scene.is_there(target));
        let distance = target.map_or(farthest, |target| squared_distance(member, target, scene).min(farthest));
        ((farthest - distance) / farthest).max(LEAST)
    };
    members.iter().map(|&member| (weight(member), scene.place(member))).collect()
}

/// Whether two places are about the same. Their height matters less.
fn is_about(one: &Place, other: &Place, distance: f32) -> bool {
    const FLATTENED: Vec3 = Vec3::new(1.0, 1.0, 0.25);
    one.space == other.space && ((other.position - one.position) * FLATTENED).length_squared() < distance * distance
}

/// Sorts places so that the heaviest comes last.
///
/// Which one of several equally heavy places that is, and so which room or world is searched, depends on the steps of
/// the original. Two targets that are lost at the same time are enough for that.
fn sort_by_weight(places: &mut [(f32, Place)]) {
    if places.len() < 2 {
        return;
    }
    let weight = places[0].0;
    let (mut left, mut right) = (0, places.len() - 1);
    while left < right {
        while left < right && places[right].0 > weight {
            right -= 1;
        }
        while left < right && places[left].0 <= weight {
            left += 1;
        }
        places.swap(left, right);
    }
    places.swap(0, right);
    let (before, after) = places.split_at_mut(right);
    sort_by_weight(before);
    sort_by_weight(&mut after[1..]);
}

#[cfg(test)]
mod tests {
    use f4_world::{ActorKey, time::Clock};
    use glam::Vec3;
    use slotmap::KeyData;

    use super::{ClueKind, ClueState, Hunt, HuntSettings, Importance, NewClue, Place, full_turn, sort_by_weight};

    fn at(seconds: f32) -> Clock {
        let mut clock = Clock::default();
        clock.advance(seconds);
        clock
    }

    fn actor(number: u64) -> ActorKey {
        KeyData::from_ffi(1 << 32 | number).into()
    }

    fn clue(x: f32, kind: ClueKind) -> NewClue {
        NewClue { place: Place { position: Vec3::X * x, space: None }, kind, radius: 0.0 }
    }

    #[test]
    fn some_clues_matter_more_than_others() {
        let settings = HuntSettings::default();
        let importance = [ClueKind::Alert, ClueKind::Event, ClueKind::Lost, ClueKind::Attack]
            .map(|kind| settings.importance(kind).unwrap());
        assert_eq!(
            importance,
            [Importance::Standard, Importance::Important, Importance::Critical, Importance::Critical]
        );
    }

    #[test]
    fn a_better_clue_takes_the_place_of_others() {
        let settings = HuntSettings::default();
        let mut hunt = Hunt::new(&settings, at(0.0));
        let mut add = |who, new, seconds| {
            hunt.add_clue(actor(who), new, None, &settings, at(seconds));
            hunt.clues().iter().filter(|clue| clue.opened_at().is_some()).count()
        };
        assert_eq!(add(1, clue(0.0, ClueKind::Event), 0.0), 1);
        // A noise has 35 points and an attack 60, so after 25 seconds both are worth the same.
        assert_eq!(add(2, clue(100.0, ClueKind::Attack), 0.0), 1);
        assert_eq!(add(1, clue(0.0, ClueKind::Event), 25.0), 1);
        assert_eq!(hunt.clues().last().unwrap().kind, ClueKind::Attack);
        hunt.add_clue(actor(1), clue(0.0, ClueKind::Event), None, &settings, at(25.5));
        assert_eq!(hunt.clues().last().unwrap().kind, ClueKind::Event);
        // Far apart, both stay, but each person has one of a kind.
        hunt.add_clue(actor(1), clue(128.0, ClueKind::Lost), None, &settings, at(26.0));
        hunt.add_clue(actor(1), clue(900.0, ClueKind::Event), None, &settings, at(26.0));
        let open: Vec<_> = hunt.clues().iter().filter(|clue| clue.state != ClueState::Replaced).collect();
        assert_eq!(open.iter().map(|clue| clue.kind).collect::<Vec<_>>(), [ClueKind::Lost, ClueKind::Event]);
        assert_eq!(open[1].radius, 64.0);
    }

    #[test]
    fn a_clue_is_good_until_it_has_no_points_left() {
        let settings = HuntSettings::default();
        let mut hunt = Hunt::new(&settings, at(0.0));
        hunt.add_clue(actor(1), clue(0.0, ClueKind::Attack), None, &settings, at(1.0));
        // An attack has 60 points, and loses one each second.
        assert!(hunt.has_good_clue(actor(1), &settings, at(60.5)));
        assert!(!hunt.has_good_clue(actor(1), &settings, at(61.5)));
        assert!(!hunt.has_good_clue(actor(2), &settings, at(2.0)));
        hunt.clues[0].is_out_of_reach = true;
        assert!(!hunt.has_good_clue(actor(1), &settings, at(2.0)));
        // Where somebody was who was never really noticed is no good clue.
        hunt.add_clue(actor(2), clue(900.0, ClueKind::Alert), None, &settings, at(1.0));
        assert!(!hunt.has_good_clue(actor(2), &settings, at(2.0)));
    }

    #[test]
    fn the_heaviest_place_comes_last() {
        let place = |x| Place { position: Vec3::X * x, space: None };
        let mut places: Vec<_> =
            [3.0, 1.0, 2.0, 9.0, 0.5].into_iter().zip([1.0, 2.0, 3.0, 4.0, 5.0].map(place)).collect();
        sort_by_weight(&mut places);
        assert_eq!(places.iter().map(|(weight, _)| *weight).collect::<Vec<_>>(), [0.5, 1.0, 2.0, 3.0, 9.0]);
        // Of two that are as heavy, the pivot goes to the end.
        let mut places = [(1.0, place(1.0)), (1.0, place(2.0))];
        sort_by_weight(&mut places);
        assert_eq!(places.map(|(_, place)| place.position.x), [2.0, 1.0]);
    }

    #[test]
    fn angles_are_never_negative() {
        assert!((full_turn(-1.0) - 5.283_185).abs() < 1e-5);
        assert!((full_turn(7.0) - 0.716_815).abs() < 1e-5);
    }
}
