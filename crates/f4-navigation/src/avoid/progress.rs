//! Whether somebody gets ahead as they should.
//!
//! In each frame, where they are is compared with where they wanted to be. Who stays behind too much has something in
//! the way that the meshes do not know of. Another path then goes around that place.

use f4_core::settings::settings;
use glam::Vec3;

use super::{Hazard, HazardKind, Mover, Trouble, Verdict, bounds::direction_and_length};
use crate::walk::speed::{self, Change};

settings! {
    /// When somebody does not get ahead.
    pub struct ProgressSettings {
        /// Whether somebody says that they are blocked when they give up, so that others can do something about it. Who gets
        /// the [`Verdict`] does that.
        tells_others: bool = Ini("bStaticAvoidanceTriggerMovementBlocked:Pathfinding", false),
        /// Nobody gives up in the first seconds of a path.
        patience: f32 = Ini("fTotalTimeThreshold:Pathfinding", 1.0),
        /// For how much longer than that somebody remembers how they got ahead, in seconds.
        memory: f32 = Ini("fTotalTimePadding:Pathfinding", 0.5),
        /// After how much of their radius somebody can give up.
        shortest: f32 = Ini("fTotalDisplacementThresholdRadiusMult:Pathfinding", 0.66),
        /// Which part of the way somebody can miss.
        tolerance: f32 = Ini("fAcceptableErrorRatio:Pathfinding", 0.9),
        /// What it costs to go through the place, as [`Hazard::cost`].
        hazard_cost: f32 = Ini("fDefaultAvoidNodeCost:Pathfinding", 32.0),
        /// How far the place reaches where somebody gave up.
        trouble_radius: f32 = Ini("fDefaultStaticAvoidNodeRadius:Pathfinding", 32.0),
    }
}

/// Where somebody was in a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Mark {
    /// Where they wanted to be.
    pub(super) wanted: Vec3,
    /// Where they were.
    pub(super) actual: Vec3,
    /// The way that they wanted to go in this frame.
    pub(super) wanted_way: Vec3,
    /// The way that they went.
    pub(super) actual_way: Vec3,
    /// How long the frame took.
    pub(super) seconds: f32,
}

/// The sums over all marks that are remembered.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Totals {
    /// How long the frames took.
    pub(super) seconds: f32,
    /// How far somebody was from where they wanted to be.
    pub(super) missed: f32,
    /// The same as seen from above.
    pub(super) missed_level: f32,
    /// How far they wanted to go.
    pub(super) wanted: f32,
    /// How far they went.
    pub(super) actual: f32,
}

impl Totals {
    /// Adds a mark, or takes it away with a `sign` of -1.
    fn add(&mut self, mark: &Mark, sign: f32) {
        let miss = mark.wanted - mark.actual;
        self.seconds += sign * mark.seconds;
        self.missed += sign * miss.length();
        self.missed_level += sign * miss.truncate().length();
        self.wanted += sign * mark.wanted_way.length();
        self.actual += sign * mark.actual_way.length();
    }
}

/// How somebody got ahead in the last seconds.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct History {
    /// The marks. Once there is no more room, the oldest one gets replaced.
    pub(super) marks: Vec<Mark>,
    /// The place of the newest one.
    pub(super) newest: usize,
    /// Whether there is no more room.
    pub(super) is_full: bool,
    /// How many seconds it remembers.
    pub(super) window: f32,
    pub(super) totals: Totals,
}

impl History {
    /// How many marks it has room for, in a game with 30 frames per second.
    pub(super) fn room(window: f32) -> usize {
        const MARKS_PER_SECOND: f32 = 30.0;
        // Only the lowest 16 bits count in the original.
        usize::from((window * MARKS_PER_SECOND) as i64 as u16)
    }

    fn new(position: Vec3, window: f32) -> Self {
        const SHORTEST: f32 = 2.0;
        let mark = Mark { wanted: position, actual: position, ..Mark::default() };
        let window = if window > SHORTEST { window } else { SHORTEST };
        Self { marks: vec![mark], window, ..Self::default() }
    }

    fn add(&mut self, wanted: Vec3, actual: Vec3, seconds: f32) {
        let before = self.marks.get(self.newest).map_or(actual, |mark| mark.actual);
        let mark = Mark { wanted, actual, wanted_way: wanted - before, actual_way: actual - before, seconds };
        self.totals.add(&mark, 1.0);
        self.newest += 1;
        if self.newest >= Self::room(self.window) {
            (self.is_full, self.newest) = (true, 0);
        }
        match self.marks.get_mut(self.newest).filter(|_| self.is_full) {
            Some(oldest) => {
                self.totals.add(oldest, -1.0);
                *oldest = mark;
            }
            None => self.marks.push(mark),
        }
    }

    /// The marks in the order in which saves have them: the oldest one first, or the newest one before it once there is no
    /// more room.
    pub(super) fn in_saved_order(&self) -> impl Iterator<Item = &Mark> {
        let first = if self.is_full { self.newest } else { 0 };
        let (behind, before) = self.marks.split_at(first.min(self.marks.len()));
        before.iter().chain(behind)
    }

    /// Whether somebody went back and forth: they are not half as far from where they were as they walked.
    fn goes_nowhere(&self) -> bool {
        const PART_SQUARED: f32 = 0.25;
        let mut marks = self.in_saved_order();
        let (Some(newest), Some(oldest)) = (marks.next(), marks.next()) else { return false };
        let walked = self.totals.actual;
        self.is_full && walked * walked * PART_SQUARED > (oldest.actual - newest.actual).length_squared()
    }
}

/// How somebody wants to go along a path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drive {
    /// How fast, where 1 is walking and 2 is running.
    pub pace: f32,
    /// How fast they get faster, in parts of their running speed per second.
    pub acceleration: f32,
    /// How fast they get slower.
    pub deceleration: f32,
}

/// Notices when somebody does not get ahead.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    pub(super) history: History,
    /// Places that the next path has to go around.
    pub(super) hazards: Vec<Hazard>,
    /// How much room somebody needs on their path. Nothing without one.
    pub(super) radius: Option<f32>,
    /// How far they have to want to go before they give up.
    pub(super) least_distance: f32,
    /// For how long they try at least, in seconds.
    pub(super) least_seconds: f32,
    /// Whether it does not matter now.
    pub(super) is_ignored: bool,
}

impl Progress {
    /// Goes along a path from now on that was made for somebody with this radius.
    ///
    /// Nobody gives up before they could have got as fast as they want to go.
    pub fn set_path(&mut self, radius: f32, drive: Option<Drive>, mover: &Mover<'_>, settings: &ProgressSettings) {
        self.radius = Some(radius);
        let shortest = settings.shortest * mover.size.path_radius;
        let speeds = &mover.body.speeds;
        let change = drive.and_then(|Drive { pace, acceleration, deceleration }| {
            let [faster, slower] = [acceleration, deceleration].map(|part| speed::acceleration(speeds, part));
            let can_change = faster > 0.0 && slower > 0.0;
            let wanted = speed::at_pace(speeds, pace);
            can_change.then(|| Change::of_speed(mover.body.motion.speed, wanted, faster, slower)).flatten()
        });
        (self.least_distance, self.least_seconds) = change.map_or((shortest, settings.patience), |change| {
            (change.distance.max(shortest), change.seconds.max(settings.patience))
        });
        self.restart(mover, settings);
    }

    /// Forgets the path, but not what the next one has to go around.
    pub fn clear_path(&mut self) {
        self.radius = None;
    }

    /// Begins anew from where somebody is, such as after they were put there.
    pub fn restart(&mut self, mover: &Mover<'_>, settings: &ProgressSettings) {
        self.history = History::new(mover.body.position, settings.memory + self.least_seconds);
        self.is_ignored = false;
    }

    /// Lets somebody stand where they are without giving up, such as while they open a door, or ends that.
    pub fn set_ignored(&mut self, is_ignored: bool, mover: &Mover<'_>, settings: &ProgressSettings) {
        if is_ignored != self.is_ignored {
            self.restart(mover, settings);
            self.is_ignored = is_ignored;
        }
    }

    /// Looks after the path in a frame. `wanted` is where somebody should be now, if they have moved.
    pub fn next(&mut self, mover: &Mover<'_>, wanted: Option<Vec3>, settings: &ProgressSettings) -> Verdict {
        let position = mover.body.position;
        let wanted = wanted.unwrap_or(position);
        self.history.add(wanted, position, mover.seconds);
        if self.is_ignored || !self.is_blocked(settings) {
            return Verdict::Continue;
        }
        let Some(radius) = self.radius else { return Verdict::Continue };
        if self.history.totals.wanted <= self.least_distance && !self.history.goes_nowhere() {
            return Verdict::Stop;
        }
        let (way, _) = direction_and_length(wanted - position);
        let place = wanted + way * radius;
        self.hazards.push(Hazard { position: place, radius, cost: settings.hazard_cost, kind: HazardKind::Sphere });
        Verdict::Fail(Some(Trouble { position: place, radius: settings.trouble_radius }))
    }

    /// Whether somebody has not got ahead for long enough.
    pub fn is_blocked(&self, settings: &ProgressSettings) -> bool {
        let Totals { seconds, missed, wanted, .. } = self.history.totals;
        seconds > self.least_seconds && missed > wanted * settings.tolerance
    }

    /// Whether somebody is on their way for so long that one would know if they did not get ahead.
    pub fn had_time(&self) -> bool {
        self.history.is_full
    }

    /// The places that the next path has to go around. They are forgotten then.
    pub fn take_hazards(&mut self) -> Vec<Hazard> {
        std::mem::take(&mut self.hazards)
    }
}
