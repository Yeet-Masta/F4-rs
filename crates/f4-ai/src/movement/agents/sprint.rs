//! When the people of the AI sprint.

use f4_core::{maths::heading, settings::settings};
use f4_navigation::walk::{
    Body, Plan,
    angles::wrapped,
    choice::Path,
    saved::{Archive, Saved},
    speed::{SLOWEST, sprinting},
};
use glam::Vec3;

settings! {
    /// When people sprint.
    pub struct SprintSettings {
        /// How far from their path somebody can be to begin, in parts of their width.
        path_distance: f32 = Ini("fSprintDistToPathThresholdRadiusMult:Pathfinding", 0.5),
        /// How many degrees beside their path they can look to begin.
        path_angle: f32 = Ini("fSprintAngleToPathThreshold:Pathfinding", 5.0),
        /// How many times their fastest turn they turn faster in each second while they sprint.
        turn_acceleration: f32 = Ini("fSprintAccelerationMult:Pathfinding", 10.0),
    }
}

/// What somebody would be like who sprints on a path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sprinter {
    /// How fast they sprint.
    pub speed: f32,
    /// How fast they turn now.
    pub turn: f32,
    /// How fast they turn at most while they sprint.
    pub fastest_turn: f32,
    /// How much faster they can turn in each second.
    pub turn_acceleration: f32,
    /// How quickly they get slower.
    pub deceleration: f32,
    /// How far it is to the end of the path.
    pub distance: f32,
}

/// A path that somebody can sprint on.
pub trait SprintPath: Path {
    /// How fast somebody can go along the path from here, as it turns and ends. Nothing if that is not known.
    fn speed_for(&self, sprinter: &Sprinter) -> Option<f32>;
}

/// What is known about somebody who could sprint.
#[derive(Clone, Copy)]
pub struct Runner<'a> {
    /// How they move.
    pub body: &'a Body,
    /// How wide they are.
    pub width: f32,
    /// Whether they run now.
    pub is_running: bool,
    /// Whether they can run, with what they carry and how their legs are.
    pub can_run: bool,
    /// Whether their legs are too bad for starting to sprint.
    pub is_lame: bool,
    /// The path that they follow. Nothing while an animation moves them.
    pub path: Option<&'a dyn SprintPath>,
}

/// What somebody does about sprinting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Change {
    /// They try to begin.
    Start,
    /// They stop.
    Stop,
}

/// Whether somebody is to sprint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sprint {
    /// Whether the AI wants them to.
    pub is_wanted: bool,
    /// Whether they cannot, as the AI knows it. This only stops those who sprint already.
    pub is_crippled: bool,
    /// Whether this does nothing. Who runs the controls of somebody decides that, if something else lets them sprint.
    pub is_off: bool,
}

impl Sprint {
    /// Whether they want to and can.
    pub fn is_possible(&self) -> bool {
        self.is_wanted && !self.is_crippled
    }

    /// Decides in a frame whether somebody begins or stops, and lets those who sprint turn as they can then.
    pub fn next(&self, plan: &mut Plan, runner: &Runner<'_>, settings: &SprintSettings) -> Option<Change> {
        let body = runner.body;
        if self.is_off || !(body.is_sprinting || self.is_wanted) {
            return None;
        }
        if !body.is_sprinting {
            let starts = runner.path.is_some_and(|path| can_start(path, plan, runner, settings)) && !runner.is_lame;
            return starts.then_some(Change::Start);
        }
        if !(self.is_possible() && runner.can_run) {
            return Some(Change::Stop);
        }
        let goes_on = runner.path.is_some() && plan.motion.speed + SLOWEST >= sprinting(&body.speeds);
        let fastest = body.fastest_turn();
        plan.limits.turn = Vec3::new(fastest.x, 0.0, fastest.z);
        plan.limits.turn_acceleration = settings.turn_acceleration * fastest.z;
        (!goes_on).then_some(Change::Stop)
    }
}

/// Whether the path lets somebody sprint, and they are on it and look along it.
fn can_start(path: &dyn SprintPath, plan: &Plan, runner: &Runner<'_>, settings: &SprintSettings) -> bool {
    let body = runner.body;
    let sprinter = Sprinter {
        speed: sprinting(&body.speeds),
        turn: body.turn.z,
        fastest_turn: Body { is_sprinting: true, ..*body }.fastest_turn().z,
        turn_acceleration: plan.limits.turn_acceleration,
        deceleration: plan.limits.deceleration,
        distance: plan.goal.unwrap_or_default().distance,
    };
    if path.speed_for(&sprinter).is_none_or(|speed| speed < sprinter.speed) {
        return false;
    }
    // Without a place or a direction on the path, there is nothing that speaks against it.
    let Some((closest, _)) = path.closest(body.position) else { return true };
    let Some(along) = heading(closest.direction) else { return true };
    let farthest = runner.width * settings.path_distance;
    runner.is_running
        && closest.position.distance_squared(body.position) < farthest * farthest
        && wrapped(along - body.angles.z).abs() < settings.path_angle.to_radians()
}

impl Saved for Sprint {
    fn visit(&mut self, archive: &mut impl Archive) {
        /// Older saves have another flag, which nothing needs any more.
        const WITHOUT_OLD_FLAG: u32 = 36;
        let mut number = u32::from(self.is_off);
        archive.whole(&mut number);
        self.is_off = number != 0;
        archive.flag(&mut self.is_wanted);
        if archive.version() < WITHOUT_OLD_FLAG {
            archive.flag(&mut false);
        }
        archive.flag(&mut self.is_crippled);
    }
}
