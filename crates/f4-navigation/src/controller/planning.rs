//! One plan out of what several parts want.

use glam::Vec3;

use crate::{
    avoid::{
        Mover,
        choice::{ChoiceSettings, Evasion, Goal, Obstacles, Wanted},
    },
    follow::{Going, Look, Wish},
    walk::{
        Ahead, Body, Motion, Plan,
        angles::heading,
        saved::{Archive, Saved},
        smoothing::Limits,
        speed,
    },
};

/// How quickly somebody changes how they move, as parts of the fastest that they can.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vigor {
    /// How much faster they get in each second, in parts of their running speed.
    pub acceleration: f32,
    /// How much slower they get in each second, in parts of their running speed.
    pub deceleration: f32,
    /// How fast they turn around each axis, in parts of their fastest turn.
    pub turn: Vec3,
    /// How much faster they turn in each second, in parts of their fastest turn.
    pub turn_acceleration: f32,
}

impl Default for Vigor {
    /// As the original has it for who has nothing else.
    fn default() -> Self {
        Self { acceleration: 1.0, deceleration: 1.0, turn: Vec3::ONE, turn_acceleration: 1.0 }
    }
}

impl Vigor {
    /// The limits for somebody who wants to go at a speed.
    fn limits(&self, body: &Body, wanted: f32) -> Limits {
        let running = speed::running(&body.speeds);
        // Who is faster than they can run, as when they fall, also gets slower faster.
        let speed = if body.motion.speed > running { body.motion.speed } else { running };
        let fastest_turn = speed::fastest_turn(&body.speeds, speed::pace(&body.speeds, wanted));
        let turn = body.turn.z.abs();
        let turn = if turn > fastest_turn.z { turn } else { fastest_turn.z };
        Limits {
            acceleration: self.acceleration * speed,
            deceleration: self.deceleration * speed,
            turn: fastest_turn * self.turn,
            turn_acceleration: self.turn_acceleration * turn,
        }
    }
}

/// Something that counts more or less than what others say about the same.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Weighted<T> {
    /// How much it counts. With 0 it does not count at all.
    pub weight: f32,
    /// What it is.
    pub value: T,
}

impl<T> Weighted<T> {
    /// Something that counts fully.
    pub fn fully(value: T) -> Self {
        Self { weight: 1.0, value }
    }
}

/// What one part wants somebody to do in a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Proposal {
    /// How they go.
    pub going: Option<Weighted<Going>>,
    /// Where they look.
    pub look: Option<Weighted<Look>>,
    /// How quickly they change.
    pub vigor: Option<Weighted<Vigor>>,
    /// The end of their way.
    pub goal: Option<Ahead>,
    /// The next place on the way where they do something.
    pub action: Option<Ahead>,
}

impl From<Wish> for Proposal {
    /// What somebody on a path wants. Where they look only counts half, so that they can look at something else.
    fn from(wish: Wish) -> Self {
        const LOOK: f32 = 0.5;
        let Wish { going, look, goal, action } = wish;
        let look = look.map(|value| Weighted { weight: LOOK, value });
        Self { going: going.map(Weighted::fully), look, vigor: None, goal, action }
    }
}

/// The one that counts most, and the first of those that count as much. Nothing if none counts.
fn weightiest<T: Copy>(all: impl Iterator<Item = Weighted<T>>) -> Option<T> {
    let most = all.reduce(|most, other| if other.weight > most.weight { other } else { most })?;
    (most.weight > 0.0).then_some(most.value)
}

/// Where somebody goes, out of all that is wanted. Everything that counts at all is added, however much it counts.
fn joined(all: impl Iterator<Item = Weighted<Going>> + Clone) -> Option<Going> {
    let sum: Vec3 = all
        .clone()
        .filter(|going| going.weight != 0.0)
        .map(|Weighted { value: Going { direction, pace }, .. }| Motion { direction, speed: pace }.velocity())
        .fold(Vec3::ZERO, |sum, way| sum + way);
    if sum == Vec3::ZERO {
        return weightiest(all);
    }
    let Motion { direction, speed } = Motion::of(sum);
    Some(Going { direction, pace: speed })
}

/// What surrounds somebody for whom a plan is made.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scene<'a> {
    /// How quickly they usually change.
    pub vigor: Vigor,
    /// Whether they look out for others and for edges.
    pub evades: bool,
    /// Where their path leads at the place where they are, if they follow one.
    pub path: Option<Vec3>,
    /// Where their path leads in the end.
    pub goal: Option<Goal>,
    /// What is in the way.
    pub obstacles: Obstacles<'a>,
}

/// Makes plans for somebody.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Planner {
    /// Gets them around others.
    pub evasion: Evasion,
    /// Whether they stand still in the next frame, whatever they want. They wait for a door, for example.
    pub pauses: bool,
}

impl Planner {
    /// The plan for a frame. With no proposals at all, they stand and keep their limits at 0.
    pub fn next(
        &mut self,
        proposals: &[Proposal],
        mover: &Mover<'_>,
        scene: &Scene<'_>,
        settings: &ChoiceSettings,
    ) -> Plan {
        let Mover { body, seconds, .. } = *mover;
        if proposals.is_empty() {
            let motion = Motion { speed: 0.0, ..Motion::of(mover.direction) };
            return Plan { motion, facing: body.angles, seconds, ..Plan::default() };
        }
        if std::mem::take(&mut self.pauses) {
            let motion = Motion { direction: body.angles, speed: 0.0 };
            let limits = scene.vigor.limits(body, 0.0);
            return Plan { motion, facing: body.angles, limits, seconds, ..Plan::default() };
        }

        let look = weightiest(proposals.iter().filter_map(|proposal| proposal.look)).unwrap_or(Look::At(body.angles));
        let going = joined(proposals.iter().filter_map(|proposal| proposal.going));
        let mut motion = match (going, look) {
            (Some(going), _) => Motion { direction: going.direction, speed: body.at_pace(going.pace) },
            (None, Look::At(angles)) => Motion { direction: angles, speed: 0.0 },
            (None, Look::Ahead) => Motion { direction: body.angles, speed: 0.0 },
        };
        let vigor = weightiest(proposals.iter().filter_map(|proposal| proposal.vigor)).unwrap_or(scene.vigor);
        let limits = vigor.limits(body, motion.speed);
        if scene.evades {
            let wanted = Wanted {
                motion,
                path_heading: scene.path.map_or(motion.direction.z, heading),
                deceleration: limits.deceleration,
                goal: scene.goal,
            };
            motion = self.evasion.next(&wanted, mover, &scene.obstacles, settings);
        }
        let facing = match look {
            Look::At(angles) => angles,
            Look::Ahead => motion.direction,
        };
        // What the last part says counts.
        let goal = proposals.iter().rev().find_map(|proposal| proposal.goal);
        let action = proposals.iter().rev().find_map(|proposal| proposal.action);
        Plan { motion, facing, goal, action, limits, seconds }
    }
}

impl Saved for Planner {
    fn visit(&mut self, archive: &mut impl Archive) {
        let mut goes_on = !self.pauses;
        archive.flag(&mut goes_on);
        self.pauses = !goes_on;
        archive.number(&mut self.evasion.blocked);
    }
}
