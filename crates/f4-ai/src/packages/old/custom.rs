//! People do a package that has steps of its own, for [`Custom`](super::steps::Step::Custom). All packages of files are such.

use f4_core::settings;

use super::deeds::Deed;

settings! {
    /// How often people look at the conditions of steps.
    pub struct Recheck {
        /// After so many seconds they look at them again.
        interval: f32 = Game("fEvaluateProcedureTimer", 3.0),
    }
}

/// What came of [going on](Stepper::go_on) with the steps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Progress {
    /// Whether all of them are done.
    pub is_done: bool,
    /// Whether the person should not slow down where their way ends, because the next step leads on.
    pub passes_goal: bool,
}

/// Somebody who does the steps of a package.
pub trait Stepper {
    /// Goes on with the [tree](crate::packages::tree) of the package. `checks` says whether to look at the conditions of
    /// its steps again.
    fn go_on(&mut self, checks: bool) -> Progress;

    /// Whether they are on a way that leads anywhere, and do not only stop or turn.
    fn is_on_way(&self) -> bool;

    /// Whether they still do the package with which they began the frame.
    fn has_same_package(&self) -> bool;

    /// Does something.
    fn act(&mut self, deed: Deed);
}

/// What matters for a package with steps in a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Situation {
    /// Whether they have just begun with it.
    pub is_new: bool,
    /// Whether it ends with this frame, so that they only clean up.
    pub ends: bool,
    /// Whether the player is being put somewhere else, or travels over the map.
    pub is_player_away: bool,
    /// Whether the package wants the conditions looked at in every frame. This only counts for those whom the player sees.
    pub always_checks: bool,
    /// Whether they are not put to their place yet. Then the steps have to wait.
    pub is_being_placed: bool,
    /// Whether it is done once a day, at an hour without an end. Then they remember the day.
    pub is_daily: bool,
}

/// Does a package with steps for a frame.
///
/// `until_check` is how many seconds it takes until they look at the conditions again. Only those have it whom the player
/// sees. For all others it is 0, and they look at them whenever they have their turn.
pub fn do_steps(situation: &Situation, until_check: &mut f32, recheck: &Recheck, stepper: &mut impl Stepper) {
    let is_time = situation.is_new || *until_check <= 0.0 || situation.is_player_away;
    if is_time {
        *until_check = recheck.interval;
    }
    let progress =
        if situation.is_being_placed { Progress::default() } else { stepper.go_on(is_time || situation.always_checks) };
    if progress.passes_goal && stepper.is_on_way() {
        stepper.act(Deed::PassGoal);
    }
    if progress.is_done && !situation.ends && stepper.has_same_package() {
        if situation.is_daily {
            stepper.act(Deed::RememberDay);
        }
        stepper.act(Deed::GoOn(1));
    }
}
