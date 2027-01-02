//! Speed, direction and turning, and when somebody starts, stops, or changes them.

use std::f32::consts::TAU;

use f4_animation::graph::Graph;

use super::{DEGREES_PER_RADIAN, Frame, Moment, Moving, Told, says, scale_of};

/// Somebody who is slower than this, in units in a second, stands.
const SLOWEST: f32 = 5.0;

/// The direction somebody goes, and what the graph was told last.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Direction {
    last: f32,
    /// Whether the graph wanted to keep its direction.
    was_kept: bool,
}

impl Direction {
    pub const NEW: Self = Self { last: 0.0, was_kept: false };
    const IS_KEPT: &'static str = "bFreezeDirectionUpdate";

    /// The direction as a part of a whole turn to the right, from 0 to 1.
    pub fn part_of_turn(&mut self, moving: &Moving, graph: &Graph, told: &mut Told) -> f32 {
        if self.keeps(moving, graph) {
            return self.last;
        }
        let part = wrapped(moving.direction, TAU) / TAU;
        tell_ahead(part, moving, graph, told);
        let is_right = |part: f32| part > 0.0 && part <= 0.5;
        if is_right(self.last) != is_right(part) {
            told.moments.push(if is_right(part) { Moment::Right } else { Moment::Left });
        }
        self.last = part;
        part
    }

    /// The direction in degrees to the left, from -180 to 180.
    pub fn degrees(&mut self, moving: &Moving, graph: &Graph) -> f32 {
        const HALF: f32 = 180.0;
        if self.keeps(moving, graph) {
            return self.last;
        }
        let degrees = -(moving.direction * DEGREES_PER_RADIAN);
        self.last = if degrees > HALF {
            (degrees + HALF) % (2.0 * HALF) - HALF
        } else if degrees >= -HALF {
            degrees
        } else {
            (degrees + HALF) % (2.0 * HALF) + HALF
        };
        self.last
    }

    pub fn restart(&mut self, graph: &Graph) {
        self.last = graph.real("Direction").unwrap_or(self.last);
        if let Some(is_kept) = graph.integer(Self::IS_KEPT) {
            self.was_kept = is_kept != 0;
        }
    }

    /// Whether the last direction counts. What the graph wants only does after the first frame, so that it has the
    /// direction of the moment in which it began.
    fn keeps(&mut self, moving: &Moving, graph: &Graph) -> bool {
        let is_kept = says(graph, Self::IS_KEPT);
        let was_kept = std::mem::replace(&mut self.was_kept, is_kept);
        if is_kept { was_kept } else { moving.keeps_moving }
    }
}

/// Says when somebody goes ahead who went back, or the other way round. What they do already goes on a bit beyond a right
/// angle, so that it does not change all the time.
fn tell_ahead(part: f32, moving: &Moving, graph: &Graph, told: &mut Told) {
    const BEYOND: f32 = 0.025;
    let Some(state) = graph.integer("iSyncForwardState") else { return };
    let was_ahead = state == 0;
    let beyond = if !was_ahead && moving.speed > SLOWEST { -BEYOND } else { BEYOND };
    // The original adds the smallest difference on one side only.
    let is_back = part >= beyond + 0.25 && part + f32::EPSILON < 0.75 - beyond;
    if was_ahead == is_back {
        told.moments.push(if is_back { Moment::Backward } else { Moment::Forward });
    }
}

/// How fast somebody goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speed {
    last: f32,
    /// How large they are. Large people have slower animations.
    scale: f32,
}

impl Speed {
    pub const NEW: Self = Self { last: 0.0, scale: 1.0 };

    pub fn next(&mut self, moving: &Moving, graph: &Graph, frame: &Frame, told: &mut Told) -> f32 {
        if moving.keeps_moving || says(graph, "bFreezeSpeedUpdate") {
            return self.last;
        }
        let mut speed = moving.speed / self.scale;
        if speed >= SLOWEST
            && frame.settings.uses_contours
            && let Some(contour) = frame.contour
        {
            let answer = contour.answer(frame.limits, speed, moving.direction, frame.last_changes);
            if let Some(reached) = answer.speed {
                told.changes.extend(answer.changes);
                speed = reached.speed();
            }
        }
        if self.last < SLOWEST && speed >= SLOWEST {
            told.moments.push(Moment::Start);
        } else if self.last >= SLOWEST && speed < SLOWEST && !moving.stops_quietly {
            told.moments.push(Moment::Stop);
        }
        self.last = speed;
        speed
    }

    pub fn restart(&mut self, moving: &Moving, graph: &Graph) {
        self.last = graph.real("Speed").unwrap_or(self.last);
        self.scale = scale_of(moving);
    }
}

/// How fast somebody turns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    last: f32,
}

impl Turn {
    pub const NEW: Self = Self { last: 0.0 };

    /// In degrees in a second, to the left.
    pub fn next(&mut self, moving: &Moving, graph: &Graph, told: &mut Told) -> f32 {
        /// A degree in a second, in radians. As a number of degrees it is the limit below which a turn counts as 0.
        const SLOWEST_TURN: f32 = 1.0_f32.to_radians();

        if moving.keeps_moving || says(graph, "bFreezeRotationUpdate") {
            return self.last;
        }
        let mut turn = moving.degrees_turned();
        if turn.abs() < SLOWEST_TURN {
            turn = 0.0;
        }
        let [turned, turns] = [self.last, turn].map(|turn| turn.abs().to_radians() >= SLOWEST_TURN);
        if turned && !turns {
            told.moments.push(Moment::TurnStop);
        } else if turns && (!turned || self.last * turn < 0.0) {
            told.moments.push(if turn > 0.0 { Moment::TurnLeft } else { Moment::TurnRight });
        }
        self.last = turn;
        turn
    }

    pub fn restart(&mut self, graph: &Graph) {
        self.last = graph.real("TurnDelta").unwrap_or(self.last);
    }
}

/// An angle or a part of a turn, brought to between 0 and `whole`.
pub fn wrapped(angle: f32, whole: f32) -> f32 {
    if angle > whole {
        angle % whole
    } else if angle >= 0.0 {
        angle
    } else {
        angle % whole + whole
    }
}
