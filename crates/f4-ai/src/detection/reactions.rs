//! What somebody does when they notice somebody else.

use super::{Levels, Priority};

/// The questions that an observer asks themselves about somebody they know of, and what they can do about them.
///
/// The rules behind the questions belong to crimes, factions and combat.
pub trait Mind {
    /// Whether the observer is there, alive, and near enough to do something, and the target is there.
    fn can_react(&mut self) -> bool;
    /// Whether they are a guard who has to arrest the target.
    fn should_arrest(&mut self) -> bool;
    /// Whether they should attack the target.
    fn should_attack(&mut self) -> bool;
    /// Whether they should help the target.
    fn should_help(&mut self) -> bool;
    /// Whether the target is nearer than they let anybody come.
    fn is_too_near(&mut self) -> bool;
    /// Whether the target is so near that they attack without a warning.
    fn is_near_enough_to_attack(&mut self) -> bool;
    /// Whether they should watch the fight of the target.
    fn should_watch_fight(&mut self) -> bool;
    /// Whether they should tell the target to leave.
    fn should_warn_to_leave(&mut self) -> bool;
    /// Whether they should call for help because the target trespasses.
    fn should_report_trespass(&mut self) -> bool;
    /// Whether they should keep away from the target.
    fn should_avoid(&mut self) -> bool;
    /// Whether they should react to the target's dead body.
    fn should_react_to_body(&mut self) -> bool;

    /// Whether they fight.
    fn is_fighting(&mut self) -> bool;
    /// Whether the target fights.
    fn is_target_fighting(&mut self) -> bool;
    /// Whether somebody killed the target who is still there.
    fn has_killer(&mut self) -> bool;
    /// Whether they fight the killer of the target.
    fn is_fighting_killer(&mut self) -> bool;
    /// What they do about running away.
    fn flight(&mut self) -> Flight;

    /// Lets them attack somebody, or join a fight. Gives whether they do.
    fn fight(&mut self, whom: Opponent) -> bool;
    /// Lets them do something else.
    fn act(&mut self, action: Action);
}

/// Against whom somebody begins to fight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opponent {
    /// The target.
    Target,
    /// Whomever the target fights.
    OpponentOfTarget,
    /// Who killed the target.
    KillerOfTarget,
}

/// How somebody runs away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flight {
    /// They do not.
    None,
    /// They do, and would fight if they had to.
    Retreat,
    /// They do, and are neither aggressive nor brave at all.
    Panic,
}

/// What somebody does when they notice somebody else, besides fighting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// A guard calls an alarm and goes for the player. The original always means the player here.
    Arrest,
    /// They tell their group that the target was killed.
    ReportKiller,
    /// They keep away from the target too while they run away.
    AvoidWhileFleeing,
    /// They turn to the target and threaten them.
    Threaten,
    /// They watch the fight.
    WatchFight,
    /// They tell the target to leave the cell.
    WarnToLeave,
    /// They call for help.
    ReportTrespass,
    /// They run away from the target. If they already run, they keep away from the target too.
    Flee,
    /// They go to the body.
    InspectBody,
}

/// Whether there is a reason to listen for somebody: whether the observer would do something about them.
///
/// The questions are those of [`react`], but the cheap ones are not first. This is the order of the original.
pub fn is_of_interest(mind: &mut impl Mind) -> bool {
    mind.should_watch_fight()
        || mind.is_too_near()
        || mind.should_attack()
        || mind.should_help()
        || mind.should_avoid()
        || mind.should_warn_to_leave()
        || mind.should_report_trespass()
        || mind.should_arrest()
        || mind.should_react_to_body()
}

/// What the listener of an observer does when it [hears](super::Hearers::hear) of a target: lets them react if they
/// noticed at least something. Gives when it wants to hear again, or nothing if they did something about it.
pub fn hear(levels: Option<Levels>, mind: &mut impl Mind) -> Option<Priority> {
    let is_noticed = levels.is_some_and(|levels| levels.highest() >= 0);
    (!is_noticed || react(mind)).then_some(Priority::Normal)
}

/// Lets somebody react to a target that they noticed. Gives whether they still have to listen for the target: who does
/// something stops, and begins again later if there is still a reason.
pub fn react(mind: &mut impl Mind) -> bool {
    if !mind.can_react() {
        return false;
    }
    if mind.should_arrest() {
        mind.act(Action::Arrest);
        return false;
    }
    if mind.should_attack() && mind.fight(Opponent::Target) {
        return false;
    }
    if mind.should_help() && help(mind) {
        return false;
    }
    if mind.is_too_near() && defend_ground(mind) {
        return false;
    }

    let action = if mind.should_watch_fight() {
        Action::WatchFight
    } else if mind.should_warn_to_leave() {
        Action::WarnToLeave
    } else if mind.should_report_trespass() {
        Action::ReportTrespass
    } else if mind.should_avoid() {
        Action::Flee
    } else if mind.should_react_to_body() {
        Action::InspectBody
    } else {
        return true;
    };
    mind.act(action);
    false
}

/// Helps the target in their fight, or avenges them.
fn help(mind: &mut impl Mind) -> bool {
    if mind.is_target_fighting() && mind.fight(Opponent::OpponentOfTarget) {
        return true;
    }
    let avenges = mind.has_killer() && (mind.is_fighting_killer() || mind.fight(Opponent::KillerOfTarget));
    if avenges {
        mind.act(Action::ReportKiller);
    }
    avenges
}

/// Does something about a target that came too near.
fn defend_ground(mind: &mut impl Mind) -> bool {
    if mind.is_fighting() {
        return mind.fight(Opponent::Target);
    }
    if mind.flight() == Flight::Panic {
        mind.act(Action::AvoidWhileFleeing);
    } else if !mind.is_near_enough_to_attack() || !mind.fight(Opponent::Target) {
        mind.act(Action::Threaten);
    }
    true
}
