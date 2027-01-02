//! Which way somebody goes who would run into others: a bit to the side, or more slowly.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

use f4_core::settings::settings;
use glam::Vec3;

use super::{
    Mover,
    outline::{MovingBall, Outline},
};
use crate::walk::{
    Motion,
    speed::{self, Change, SLOWEST},
};

settings! {
    /// How far ahead somebody looks for others.
    pub struct ChoiceSettings {
        /// At least so many seconds, if they look for edges.
        soonest: f32 = Ini("fMinCollisionTime:Pathfinding", 0.25),
        /// What is later than this does not matter yet, in seconds.
        latest: f32 = Ini("fMaxCollisionTime:Pathfinding", 1.0),
        /// How fast somebody goes who slows down, as a part of the speed that they want.
        slower: f32 = Ini("fSlowDownMultiplier:Pathfinding", 0.5),
    }
}

/// What somebody must not run into.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Obstacles<'a> {
    /// Others, as [`Others::balls`](super::others::Others::balls) gives them.
    pub balls: &'a [MovingBall],
    /// Edges, as [`Bounds::outlines`](super::bounds::Bounds::outlines) gives them.
    pub outlines: &'a [Outline],
}

impl Obstacles<'_> {
    /// In how many seconds somebody first hits one of the others, or nothing if they do not.
    ///
    /// Who overlaps with another one already only hits them if they do not both move away. For that the original adds
    /// both velocities, where the difference would be right.
    pub fn until_ball(&self, position: Vec3, velocity: Vec3, moving_only: bool) -> Option<f32> {
        let mut first: Option<f32> = None;
        for ball in self.balls {
            if moving_only && ball.velocity.length_squared() < SLOWEST * SLOWEST {
                continue;
            }
            let Some(impact) = ball.impact(position, velocity) else { continue };
            if impact.start <= 0.0 {
                if (ball.velocity + velocity).dot(ball.center - position) > 0.0 {
                    return Some(0.0);
                }
            } else if first.is_none_or(|first| impact.start < first) {
                first = Some(impact.start);
            }
        }
        first
    }

    /// In how many seconds somebody first crosses an edge, if that is sooner than `within`.
    pub fn until_edge(&self, position: Vec3, velocity: Vec3, within: f32) -> Option<f32> {
        let impacts = self.outlines.iter().filter_map(|outline| outline.impact(position, velocity));
        impacts.map(|impact| impact.start).filter(|&start| start < within).reduce(f32::min)
    }
}

/// The goal of somebody, which others can stand on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goal {
    /// Where it is.
    pub position: Vec3,
    /// It is enough to get this close.
    pub radius: f32,
}

/// What somebody wants who goes along a path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wanted {
    /// How they would go if nobody was in the way.
    pub motion: Motion,
    /// The heading of the path where they are.
    pub path_heading: f32,
    /// How fast they can get slower, in game units per second.
    pub deceleration: f32,
    /// Where they are to go now.
    pub goal: Option<Goal>,
}

/// Steers somebody around others.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Evasion {
    /// For how many seconds they have not got ahead.
    pub blocked: f32,
}

impl Evasion {
    /// How somebody goes in this frame. They stand still if all that they try leads into something.
    pub fn next(
        &mut self,
        wanted: &Wanted,
        mover: &Mover<'_>,
        obstacles: &Obstacles<'_>,
        settings: &ChoiceSettings,
    ) -> Motion {
        if let Some(motion) = choose(wanted, mover, obstacles, settings) {
            self.blocked = 0.0;
            return motion;
        }
        self.blocked += mover.seconds;
        Motion { speed: 0.0, ..wanted.motion }
    }
}

/// The best motion that does not lead into anything. Nothing if there is none, or if somebody stands on the goal.
///
/// What somebody wants comes first, then the direction of the path, then directions beside it, to the right before the
/// left, and then to go more slowly.
pub fn choose(
    wanted: &Wanted,
    mover: &Mover<'_>,
    obstacles: &Obstacles<'_>,
    settings: &ChoiceSettings,
) -> Option<Motion> {
    /// Directions from that of the path.
    const SIDES: [f32; 5] = [0.0, FRAC_PI_4, FRAC_PI_2, -FRAC_PI_4, -FRAC_PI_2];
    let position = mover.body.position;
    let Motion { direction, speed } = wanted.motion;
    if is_goal_taken(wanted, position, obstacles.balls, settings) {
        return None;
    }
    let is_late = |seconds: f32| seconds >= settings.latest;
    if obstacles.until_ball(position, level_velocity(direction.z, speed), false).is_none_or(is_late) {
        return Some(wanted.motion);
    }
    let stop = (wanted.deceleration > 0.0).then(|| Change::to_stop(speed, wanted.deceleration)).flatten();
    let stop = stop.map_or(0.0, |stop| stop.seconds);
    let soon = if stop > settings.latest { settings.latest } else { stop.max(settings.soonest) };
    let is_free = |heading: f32, speed: f32, looks_for_edges: bool| {
        let velocity = level_velocity(heading, speed);
        let ball = obstacles.until_ball(position, velocity, true);
        let edge = looks_for_edges.then(|| obstacles.until_edge(position, velocity, soon)).flatten();
        // The edge counts if there are both, also where somebody is hit before.
        edge.or(ball).is_none_or(is_late)
    };
    let motion = |heading: f32, speed: f32| Motion { direction: Vec3::new(0.0, 0.0, heading), speed };
    let aside = SIDES.iter().map(|side| wanted.path_heading + side).find(|&heading| is_free(heading, speed, true));
    let slow = settings.slower * speed;
    aside.map(|heading| motion(heading, speed)).or_else(|| {
        let can_go = slow > speed::walking(&mover.body.speeds) && is_free(direction.z, slow, false);
        can_go.then(|| motion(direction.z, slow))
    })
}

fn level_velocity(heading: f32, speed: f32) -> Vec3 {
    Vec3::new(heading.sin(), heading.cos(), 0.0) * speed
}

/// Whether somebody will soon be at their goal, and another one who is closer to it covers all of it.
fn is_goal_taken(wanted: &Wanted, position: Vec3, balls: &[MovingBall], settings: &ChoiceSettings) -> bool {
    let speed = wanted.motion.speed;
    let Some(goal) = wanted.goal.filter(|_| speed > 0.0) else { return false };
    let distance = (position - goal.position).length();
    distance / speed < settings.latest
        && balls.iter().any(|ball| {
            let to_ball = (ball.center - goal.position).length();
            ball.radius > goal.radius
                && ball.impact(goal.position, Vec3::ZERO).is_some()
                && to_ball + goal.radius - ball.radius <= 0.0
                && distance > to_ball
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        avoid::{Size, outline::Side},
        walk::Body,
    };

    const SPEEDS: f4_forms::movement::Speeds =
        [[0.0; 4], [0.0; 4], [0.0, 80.0, 300.0, 500.0], [0.0; 4], [0.0; 4], [0.0; 4], [0.0; 4]];

    /// Goes north at 200, past or into these.
    fn go(balls: &[MovingBall], outlines: &[Outline], goal: Option<Goal>) -> Option<Motion> {
        let body = Body { speeds: SPEEDS, ..Body::default() };
        let mover = Mover { body: &body, direction: Vec3::Y, size: Size::default(), seconds: 0.5 };
        let motion = Motion { direction: Vec3::ZERO, speed: 200.0 };
        let wanted = Wanted { motion, path_heading: 0.0, deceleration: 400.0, goal };
        choose(&wanted, &mover, &Obstacles { balls, outlines }, &ChoiceSettings::default())
    }

    fn ball(x: f32, y: f32, speed: f32) -> MovingBall {
        MovingBall { center: Vec3::new(x, y, 0.0), radius: 50.0, velocity: Vec3::Y * speed }
    }

    #[test]
    fn somebody_goes_around_who_comes_closer() {
        assert_eq!(go(&[ball(0.0, 900.0, -100.0)], &[], None).unwrap().direction.z, 0.0);
        assert_eq!(go(&[ball(0.0, 200.0, -100.0)], &[], None).unwrap().direction.z, FRAC_PI_4);
        // With an edge to the right, they go to the left.
        let points = [[20.0, -900.0], [20.0, 900.0]].map(|[x, y]| Vec3::new(x, y, 0.0)).to_vec();
        let edge = [Outline { points, side: Side::Right }];
        assert_eq!(go(&[ball(0.0, 200.0, -100.0)], &edge, None).unwrap().direction.z, -FRAC_PI_4);
    }

    #[test]
    fn who_stands_is_left_to_the_path() {
        // Nobody goes around those who stand here: the search for a path does.
        assert_eq!(go(&[ball(0.0, 200.0, 0.0)], &[], None).unwrap().direction.z, 0.0);
    }

    #[test]
    fn a_goal_can_be_taken() {
        let goal = Some(Goal { position: Vec3::Y * 150.0, radius: 20.0 });
        assert_eq!(go(&[ball(0.0, 160.0, 0.0)], &[], goal), None);
        assert!(go(&[ball(0.0, 185.0, 0.0)], &[], goal).is_some());
    }

    #[test]
    fn time_goes_by_while_nobody_gets_ahead() {
        let body = Body { speeds: SPEEDS, ..Body::default() };
        let mover = Mover { body: &body, direction: Vec3::Y, size: Size::default(), seconds: 0.5 };
        let motion = Motion { direction: Vec3::Z, speed: 200.0 };
        let goal = Some(Goal { position: Vec3::ZERO, radius: 0.0 });
        let mut wanted = Wanted { motion, path_heading: 0.0, deceleration: 0.0, goal };
        wanted.goal = goal.map(|goal| Goal { position: Vec3::Y * 10.0, ..goal });
        let (mut evasion, settings) = (Evasion::default(), ChoiceSettings::default());
        let balls = [MovingBall { center: Vec3::Y * 9.0, radius: 5.0, velocity: Vec3::ZERO }];
        let taken = Obstacles { balls: &balls, outlines: &[] };
        for blocked in [0.5, 1.0] {
            assert_eq!(evasion.next(&wanted, &mover, &taken, &settings), Motion { speed: 0.0, ..motion });
            assert_eq!(evasion.blocked, blocked);
        }
        assert_eq!(evasion.next(&wanted, &mover, &Obstacles::default(), &settings), motion);
        assert_eq!(evasion.blocked, 0.0);
    }
}
