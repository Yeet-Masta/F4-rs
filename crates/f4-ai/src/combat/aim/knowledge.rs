//! What a fighter knows of whom they aim at.
//!
//! Of their target, they know it already. Of anybody else, their own senses and their group have to be asked. Things
//! that are no people do not hide.

use f4_world::{
    ActorKey, ReferenceKey,
    time::{Clock, TimeStamp},
};
use glam::Vec3;

use super::{Aim, Moment, Surroundings};
use crate::{
    combat::state::{Trace, Traces},
    detection::{Awareness, Priority},
};

/// Where the group of a fighter had somebody, and when.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GroupTraces {
    /// Whether the group knows where they are.
    pub is_known: bool,
    /// Where they were and from where they attacked.
    pub traces: Traces,
    /// Where the group noticed something that had to do with them.
    pub hint: Trace,
}

impl GroupTraces {
    /// How many seconds ago the group knew where they were.
    fn known_ago(&self, clock: Clock) -> f32 {
        if self.is_known { 0.0 } else { self.traces.known.at.elapsed(clock) }
    }

    /// The same, or how many seconds ago they attacked if that is less.
    fn suspected_ago(&self, clock: Clock) -> f32 {
        let (known, attacked) = (self.known_ago(clock), self.traces.attacked.at.elapsed(clock));
        if known >= attacked { attacked } else { known }
    }
}

/// The place of a trace that is not as old as `limit` seconds.
fn recent(trace: Trace, limit: f32, clock: Clock) -> Option<Vec3> {
    (trace.at.elapsed(clock) < limit).then_some(trace.place)
}

impl Aim {
    /// Whom or what it is for.
    pub fn target<W: Surroundings>(&self, moment: &Moment<'_, W>) -> Option<ReferenceKey> {
        self.target
            .or_else(|| moment.aimer.target.map(ReferenceKey::from))
            .filter(|&target| moment.world.place(target).is_some())
    }

    /// Whom or what it is for, if that is somebody or something else than the target of the fighter. Nothing in it if
    /// that is gone.
    fn other<W: Surroundings>(&self, moment: &Moment<'_, W>) -> Option<Option<Other>> {
        let target = self.target.filter(|&target| moment.aimer.target.map(ReferenceKey::from) != Some(target))?;
        let place = moment.world.place(target);
        Some(place.map(|place| Other { place, person: moment.world.person(target) }))
    }

    /// Whether nothing is between the fighter and the target.
    pub(super) fn is_unobstructed(&self, moment: &mut Moment<'_, impl Surroundings>) -> bool {
        match self.other(moment) {
            None => moment.aimer.sight.is_unobstructed,
            Some(other) => is_in_view(other, Priority::High, moment),
        }
    }

    /// Whether nothing was between the fighter and the target at some moment of the last seconds.
    pub(super) fn was_unobstructed(&self, seconds: f32, moment: &mut Moment<'_, impl Surroundings>) -> bool {
        let clock = moment.clock;
        match self.other(moment) {
            None => {
                let sight = moment.aimer.sight;
                sight.is_unobstructed || sight.seen_at.elapsed(clock) <= seconds
            }
            Some(None) => false,
            Some(Some(Other { person: None, .. })) => true,
            Some(Some(Other { person: Some(person), .. })) => moment
                .world
                .look(person, Priority::High)
                .is_some_and(|known| known.unobstructed || known.unobstructed_at.elapsed(clock) <= seconds),
        }
    }

    /// Whether something is between the fighter and the target.
    pub(super) fn is_obstructed(&self, moment: &mut Moment<'_, impl Surroundings>) -> bool {
        match self.other(moment) {
            None => moment.aimer.sight.is_obstructed,
            Some(other) => !is_in_view(other, Priority::Normal, moment),
        }
    }

    /// Whether the group knows where the target is, or knew it less than so many seconds ago.
    pub(super) fn is_known(&self, seconds: f32, moment: &mut Moment<'_, impl Surroundings>) -> bool {
        self.is_noticed(moment, |moment, target| {
            let report = moment.aimer.sight.report;
            report.is_known || ago(moment, target, GroupTraces::known_ago) < seconds
        })
    }

    /// Whether the group has an idea of where the target is, or had one less than so many seconds ago.
    pub(super) fn is_suspected(&self, seconds: f32, moment: &mut Moment<'_, impl Surroundings>) -> bool {
        self.is_noticed(moment, |moment, target| {
            let report = moment.aimer.sight.report;
            report.is_suspected || seconds > 0.0 && ago(moment, target, GroupTraces::suspected_ago) < seconds
        })
    }

    fn is_noticed<W: Surroundings>(
        &self,
        moment: &mut Moment<'_, W>,
        by_group: impl FnOnce(&Moment<'_, W>, ActorKey) -> bool,
    ) -> bool {
        match (self.other(moment), moment.aimer.target) {
            (None, Some(target)) if moment.world.place(target.into()).is_some() => {
                !moment.aimer.sight.report.is_investigated && by_group(moment, target)
            }
            (other, _) => is_in_view(other.flatten(), Priority::High, moment),
        }
    }

    /// Whether the fighter saw the target not long ago.
    pub(super) fn is_seen(&self, moment: &mut Moment<'_, impl Surroundings>) -> bool {
        let (limit, clock) = (moment.settings.seen, moment.clock);
        match self.other(moment) {
            None => moment.aimer.sight.seen_at.elapsed(clock) < limit,
            Some(Some(Other { person: Some(person), .. })) => {
                moment.world.look(person, Priority::High).is_some_and(|it| it.unobstructed_at.elapsed(clock) < limit)
            }
            // Things are always there.
            Some(_) => true,
        }
    }

    /// Where the target was when the fighter saw it last, if that is not too long ago.
    pub(super) fn seen_place(&self, moment: &mut Moment<'_, impl Surroundings>) -> Option<Vec3> {
        self.place_in_sight(moment, |it| it.seen_place, |known| known.unobstructed_place)
    }

    /// Where the visible part of the target was at that time.
    pub(super) fn visible_place(&self, moment: &mut Moment<'_, impl Surroundings>) -> Option<Vec3> {
        self.place_in_sight(moment, |it| it.visible_place, |known| known.visible_place)
    }

    fn place_in_sight(
        &self,
        moment: &mut Moment<'_, impl Surroundings>,
        of_target: impl FnOnce(&crate::combat::state::TargetSight) -> Vec3,
        of_other: impl FnOnce(&Awareness) -> Vec3,
    ) -> Option<Vec3> {
        let (limit, clock) = (moment.settings.seen, moment.clock);
        let is_recent = |at: TimeStamp| at.elapsed(clock) < limit;
        match self.other(moment) {
            None => {
                let sight = moment.aimer.sight;
                is_recent(sight.seen_at).then(|| of_target(sight))
            }
            Some(other) => {
                let Other { place, person } = other?;
                let Some(person) = person else { return Some(place) };
                let known = moment.world.look(person, Priority::High)?;
                is_recent(known.unobstructed_at).then(|| of_other(&known))
            }
        }
    }

    /// From where the target attacked last, if that is not too long ago.
    pub(super) fn attack_place<W: Surroundings>(&self, moment: &Moment<'_, W>) -> Option<Vec3> {
        self.group_place(moment, |group| recent(group.traces.attacked, moment.settings.attacked, moment.clock))
    }

    /// Where the group noticed something that had to do with the target, if that is not too long ago.
    pub(super) fn hint_place<W: Surroundings>(&self, moment: &Moment<'_, W>) -> Option<Vec3> {
        const LIMIT: f32 = 10.0;
        self.group_place(moment, |group| recent(group.hint, LIMIT, moment.clock))
    }

    /// Where the group had the target last. Of anybody but the target of the fighter, they forget it after a while.
    pub(super) fn known_place<W: Surroundings>(&self, moment: &Moment<'_, W>) -> Option<Vec3> {
        if self.other(moment).is_some() {
            return self.group_place(moment, |group| recent(group.traces.known, moment.settings.known, moment.clock));
        }
        let (target, place) = fighters_target(moment)?;
        let known = moment.world.traces(target).map(|group| group.traces.known);
        moment.aimer.sight.known_place(place, known.and_then(|known| recent(known, f32::MAX, moment.clock)))
    }

    /// Where the target could be: where the group had it or from where it attacked, whichever was later. Of anybody but
    /// the target of the fighter, they forget it after a while.
    pub(super) fn suspected_place<W: Surroundings>(&self, moment: &Moment<'_, W>) -> Option<Vec3> {
        if self.other(moment).is_some() {
            return self.group_place(moment, |group| {
                let Traces { known, attacked } = group.traces;
                let ago = [known, attacked].map(|trace| trace.at.elapsed(moment.clock));
                let later = if ago[1] < ago[0] { attacked } else { known };
                recent(later, moment.settings.known, moment.clock)
            });
        }
        suspected_target_place(moment)
    }

    /// Asks the group for a place of somebody. Things are where they are.
    fn group_place<W: Surroundings>(
        &self,
        moment: &Moment<'_, W>,
        place: impl FnOnce(&GroupTraces) -> Option<Vec3>,
    ) -> Option<Vec3> {
        let target = self.target(moment)?;
        match moment.world.person(target) {
            Some(person) => place(&moment.world.traces(person)?),
            None => moment.world.place(target),
        }
    }
}

/// Somebody or something that the fighter aims at beside their target.
#[derive(Clone, Copy, Debug)]
struct Other {
    place: Vec3,
    person: Option<ActorKey>,
}

/// Whether nothing is between the fighter and somebody. Things and those who are gone are always in view.
fn is_in_view(other: Option<Other>, priority: Priority, moment: &mut Moment<'_, impl Surroundings>) -> bool {
    other.and_then(|other| other.person).is_none_or(|person| moment.world.is_unobstructed(person, priority))
}

/// The target of the fighter and where it is.
fn fighters_target<W: Surroundings>(moment: &Moment<'_, W>) -> Option<(ActorKey, Vec3)> {
    let target = moment.aimer.target?;
    Some((target, moment.world.place(target.into())?))
}

/// Where the target of the fighter could be.
pub(super) fn suspected_target_place<W: Surroundings>(moment: &Moment<'_, W>) -> Option<Vec3> {
    let (target, place) = fighters_target(moment)?;
    let traces = moment.world.traces(target).map(|group| group.traces);
    moment.aimer.sight.suspected_place(place, traces.as_ref())
}

/// How many seconds ago the group noticed a target in some way.
fn ago<W: Surroundings>(
    moment: &Moment<'_, W>,
    target: ActorKey,
    since: impl FnOnce(&GroupTraces, Clock) -> f32,
) -> f32 {
    moment.world.traces(target).map_or(f32::MAX, |group| since(&group, moment.clock))
}
