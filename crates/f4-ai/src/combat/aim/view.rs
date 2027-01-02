//! Where a fighter looks: at their target, along their way, or at something for a moment.

use bitflags::bitflags;
use f4_core::{random::Random, settings::settings};
use f4_world::{
    ReferenceKey,
    time::{Clock, TimeStamp, Timer},
};
use glam::Vec3;

use super::{Aim, Moment, Surroundings};
use crate::{
    combat::{events::PathState, state::VisibilitySettings},
    detection::cones,
};

settings! {
    /// Where those look who fight.
    pub struct ViewSettings {
        /// For so many seconds fighters look to where they saw the target last.
        memory: f32 = Game("fCombatViewTargetLastSeenTimeLimit", 5.0),
        /// They only begin to do so within a cone of so many degrees,
        begin_cone: f32 = Game("fCombatViewAngleThresholdMin", 90.0),
        /// and go on within this one.
        keep_cone: f32 = Game("fCombatViewAngleThresholdMax", 180.0),
        /// They look into the face of a target that is not farther away than this.
        face_distance: f32 = Game("fCombatViewDistanceThreshold", 384.0),
        /// The least number of seconds of a short look at something.
        min_glance: f32 = Game("fCombatViewGlanceTimeMin", 0.25),
        /// The greatest number of seconds of a short look at something.
        max_glance: f32 = Game("fCombatViewGlanceTimeMax", 0.4),
        /// The least number of seconds until they look at their way again.
        min_way_pause: f32 = Game("fCombatViewPathWaitTimeMin", 2.5),
        /// The greatest number of seconds until they look at their way again.
        max_way_pause: f32 = Game("fCombatViewPathWaitTimeMax", 5.0),
        /// On their way they look at least so far ahead.
        min_way_distance: f32 = Game("fCombatViewPathDistanceMin", 128.0),
        /// On their way they look at most so far ahead.
        max_way_distance: f32 = Game("fCombatViewPathDistanceMax", 256.0),
        /// They look to where they will be after so many seconds.
        way_seconds: f32 = Game("fCombatViewPathLookAheadTime", 1.0),
        /// Seconds until they try again if there is nothing to look at.
        way_interval: f32 = Game("fCombatViewPathUpdateTime", 0.1),
    }
}

/// How much a view matters. Of several, the one with the highest rank counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ViewRank {
    /// It does not count.
    #[default]
    None,
    /// The lowest one.
    Low,
    /// As most are.
    Medium,
    /// Who looks at something with this rank does not look elsewhere.
    High,
    /// Above most others.
    VeryHigh,
    /// The highest one.
    Critical,
}

bitflags! {
    /// How a view is at the moment.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub(super) struct ViewFlags: u32 {
        /// There is something to look at.
        const ACTIVE = 1;
        /// It does not count and is not kept up to date.
        const DISABLED = 1 << 1;
        // Saves may have others.
        const _ = !0;
    }
}

/// Says where a fighter looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// The place, if there is [any](Self::rank).
    pub place: Vec3,
    pub(super) rank: ViewRank,
    pub(super) flags: ViewFlags,
    /// How the place is found.
    pub gaze: Gaze,
}

/// How a view finds its place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gaze {
    /// The target, or where the fighter aims.
    Target,
    /// A short look at somebody or something.
    Glance {
        /// At whom or what.
        at: Option<ReferenceKey>,
        /// Runs until the look begins, and then until it ends.
        timer: Timer,
    },
    /// Now and then along the way.
    Way {
        /// Runs until the next look begins or ends.
        timer: Timer,
    },
}

impl ViewSettings {
    /// For how many seconds somebody has a short look at something.
    fn glance(&self, random: &mut Random) -> f32 {
        random.between(self.min_glance, self.max_glance)
    }
}

impl View {
    /// One of the target. Every fighter has it.
    pub fn of_target(rank: ViewRank) -> Self {
        Self { place: Vec3::ZERO, rank, flags: ViewFlags::empty(), gaze: Gaze::Target }
    }

    /// One of the way. Every fighter has it. It does not count until they [walk](Self::change_way).
    pub fn of_way(rank: ViewRank) -> Self {
        Self { flags: ViewFlags::DISABLED, gaze: Gaze::Way { timer: Timer::STOPPED }, ..Self::of_target(rank) }
    }

    /// A short look at something that begins after `delay` seconds. Without `seconds`, chance decides how long it is.
    pub fn glance(
        at: ReferenceKey,
        delay: f32,
        seconds: Option<f32>,
        rank: ViewRank,
        settings: &ViewSettings,
        random: &mut Random,
        clock: Clock,
    ) -> Self {
        let seconds = seconds.filter(|&seconds| seconds > 0.0).unwrap_or_else(|| settings.glance(random));
        // Before the look, the timer is over when it begins. After that it runs for as long as the look takes.
        let timer = Timer::from_saved([delay - seconds, seconds], clock);
        Self { gaze: Gaze::Glance { at: Some(at), timer }, ..Self::of_target(rank) }
    }

    /// How much it matters at the moment. Nothing if it does not count.
    pub fn rank(&self) -> Option<ViewRank> {
        (self.flags.contains(ViewFlags::ACTIVE) && !self.has_ended()).then_some(self.rank)
    }

    /// Whether it does not count any more. A short look is over then and can be taken away. That of the way begins again
    /// with the next way.
    pub fn has_ended(&self) -> bool {
        self.flags.contains(ViewFlags::DISABLED)
    }

    /// Brings it up to date. `aim` is what the body of the fighter turns to.
    pub fn update(
        &mut self,
        aim: Option<&Aim>,
        settings: &ViewSettings,
        visibility: &VisibilitySettings,
        moment: &mut Moment<'_, impl Surroundings>,
    ) {
        if self.has_ended() {
            return;
        }
        match self.gaze {
            Gaze::Target => {
                let was_active = self.flags.contains(ViewFlags::ACTIVE);
                let place = target_view(was_active, aim, settings, visibility, moment);
                self.show(place);
            }
            Gaze::Glance { at, timer } => self.update_glance(at, timer, moment),
            Gaze::Way { timer } if timer.is_over(moment.clock) => self.update_way(settings, moment),
            Gaze::Way { .. } => {}
        }
    }

    fn show(&mut self, place: Option<Vec3>) {
        self.flags.set(ViewFlags::ACTIVE, place.is_some());
        self.place = place.unwrap_or(self.place);
    }

    fn update_glance(&mut self, at: Option<ReferenceKey>, timer: Timer, moment: &Moment<'_, impl Surroundings>) {
        let (clock, is_over) = (moment.clock, timer.is_over(moment.clock));
        let is_looking = self.flags.contains(ViewFlags::ACTIVE);
        if is_looking && is_over {
            self.flags.insert(ViewFlags::DISABLED);
            return;
        }
        if is_looking || is_over {
            if let Some(face) = at.and_then(|at| moment.world.face(at)) {
                self.place = face;
            }
            self.flags.insert(ViewFlags::ACTIVE);
        }
        if !is_looking && is_over {
            let [_, seconds] = timer.saved(clock);
            self.gaze = Gaze::Glance { at, timer: Timer::start(seconds, clock) };
        }
    }

    fn update_way(&mut self, settings: &ViewSettings, moment: &mut Moment<'_, impl Surroundings>) {
        let seconds = if self.flags.contains(ViewFlags::ACTIVE) {
            self.show(None);
            moment.random.between(settings.min_way_pause, settings.max_way_pause)
        } else {
            let distances = [settings.min_way_distance, settings.max_way_distance];
            self.show(moment.world.place_ahead(distances, settings.way_seconds));
            if self.flags.contains(ViewFlags::ACTIVE) { settings.glance(moment.random) } else { settings.way_interval }
        };
        self.gaze = Gaze::Way { timer: Timer::start(seconds, moment.clock) };
    }

    /// Notes that something changed about the way of the fighter. They only look along it while they walk.
    pub fn change_way(&mut self, from: PathState, to: PathState) {
        let Gaze::Way { timer } = &mut self.gaze else { return };
        let is_searched_or_walked = |state| match state {
            PathState::Building | PathState::Following | PathState::Retrying | PathState::Paused => true,
            PathState::None
            | PathState::Completed
            | PathState::Failed
            | PathState::Queued
            | PathState::Built
            | PathState::Requeuing => false,
        };
        if to == PathState::Following {
            self.flags.remove(ViewFlags::DISABLED);
        } else if is_searched_or_walked(from) && !is_searched_or_walked(to) && to != PathState::None {
            *timer = Timer::STOPPED;
            self.flags.insert(ViewFlags::DISABLED);
        }
    }
}

/// Where a fighter looks because of their target: into its face if it is near, or else to where they aim. Without an
/// aim, they look to where they saw it last, unless that is near or behind them.
fn target_view<W: Surroundings>(
    was_active: bool,
    aim: Option<&Aim>,
    settings: &ViewSettings,
    visibility: &VisibilitySettings,
    moment: &Moment<'_, W>,
) -> Option<Vec3> {
    let world = &*moment.world;
    let sight = moment.aimer.sight;
    let near = settings.face_distance * settings.face_distance;
    let target = moment.aimer.target.map(ReferenceKey::from);
    if let Some(target) = target
        && sight.is_in_sight
        && world.distance_squared(target) <= near
    {
        return world.face(target);
    }
    if let Some(aim) = aim {
        return aim.has_aim().then_some(aim.place);
    }
    let since_seen = TimeStamp::elapsed(sight.seen_at, moment.clock);
    if since_seen >= settings.memory {
        return None;
    }
    let visible_now = |part| target.and_then(|target| Some(world.place(target)? + world.spot(target, part)));
    let place = sight.last_visible_place(visible_now, visibility, moment.clock)?;
    let own_place = world.place(moment.aimer.actor.into())?;
    if (own_place - place).length_squared() <= near {
        return None;
    }
    let cone = if was_active { settings.keep_cone } else { settings.begin_cone };
    let turn = cones::turn_to(own_place, world.heading(), place);
    cones::is_within(turn, cone.to_radians()).then_some(place)
}
