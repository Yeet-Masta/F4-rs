//! Turning the arm with the mouse or a stick, to look at it from another side.

use std::f32::consts::{PI, TAU};

use f4_core::settings;

settings! {
    /// Settings for turning.
    pub struct Speeds {
        /// How fast the arm turns. What is set does not matter, as it is divided by itself again.
        turning: f32 = Ini("fPipboyRotateSpeed:Pipboy", 0.5),
        /// How closely the arm follows. Only what is behind the point counts: of 1.1, the arm goes a tenth in a frame.
        following: f32 = Ini("fPipboyRotateFollowSpeed:Pipboy", 1.1),
        /// How much a movement of the mouse counts.
        mouse: f32 = Ini("fPipboyMouseRotateSpeed:Pipboy", 0.000_125),
        /// How much a movement of the mouse that is as fast as it can be counts.
        mouse_limit: f32 = Ini("fPipboyMouseAdjust:Pipboy", 0.1),
        /// How far the animation turns the arm.
        reach: f32 = Game("fPipboyRoationInputScalar", 2.5),
    }
}

/// How the arm is turned: to the right and up, from -1 to 1.
#[derive(Clone, Copy, Debug, Default)]
pub struct Turn {
    /// How fast it turns.
    pub speeds: Speeds,
    /// Where the player wants to have it.
    pub wanted: [f32; 2],
    /// Where it is.
    now: [f32; 2],
}

/// What the animation of the arm gets to know.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Variables {
    /// `fPipboyInputMagnitude`: how far it is from the middle.
    pub distance: f32,
    /// `fPipboyInputX` and `fPipboyInputY`: where it is, from 0 to 1.
    pub place: [f32; 2],
    /// `fPipboyInputXScaled` and `fPipboyInputYScaled`: how far it is turned.
    pub turn: [f32; 2],
    /// `fZeroToOneAngle`: in which direction it is turned. Up is 0, and a quarter to the right 0.25.
    pub direction: f32,
}

impl Turn {
    /// Lets it stop in the middle.
    pub(super) fn stop(&mut self) {
        self.wanted = [0.0; 2];
        self.now = [0.0; 2];
    }

    /// Adds a movement of the mouse, in pixels.
    ///
    /// It counts more the longer the game has been running, as in the original.
    pub(super) fn add_mouse(&mut self, [right, down]: [i32; 2], milliseconds: u64) {
        let scale = milliseconds as f32 * 0.001 * self.speeds.mouse;
        let movement = [right as f32 * scale, down.wrapping_neg() as f32 * scale];
        let movement = within_circle(movement).map(|part| part * self.speeds.mouse_limit);
        let wanted = within_circle(self.wanted);
        self.wanted = within_circle([movement[0] + wanted[0], movement[1] + wanted[1]]);
    }

    /// Comes closer to where the player wants it, in a frame that is so many seconds long.
    pub(super) fn follow(&mut self, seconds: f32) -> Variables {
        /// Less than this is the middle.
        const SMALLEST: f64 = 0.01;

        let step = self.speeds.turning * seconds;
        let whole = self.speeds.following.floor();
        let (staying, going) = (whole * step, (self.speeds.following - whole) * step);
        let share = 1.0 / (self.speeds.following * step);
        let blend = |now: f32, wanted: f32| share * (now * staying + wanted * going);
        let now = [blend(self.now[0], self.wanted[0]), blend(self.now[1], self.wanted[1])];

        // A frame without any length gives no number.
        let is_turned = f64::from(length(now)) >= SMALLEST && !now[0].is_nan() && !now[1].is_nan();
        self.now = if is_turned { within_circle(now) } else { [0.0; 2] };
        self.variables()
    }

    fn variables(&self) -> Variables {
        let distance = length(self.now);
        Variables {
            distance,
            place: self.now.map(|part| (part + 1.0) * 0.5),
            turn: self.now.map(|part| self.speeds.reach * part),
            direction: if distance == 0.0 { 0.0 } else { direction(self.now.map(|part| part * (1.0 / distance))) },
        }
    }
}

/// How far a point is from the middle.
pub(super) fn length([x, y]: [f32; 2]) -> f32 {
    (x * x + y * y).sqrt()
}

/// The point, or the one in its direction that is 1 away from the middle.
fn within_circle(point: [f32; 2]) -> [f32; 2] {
    let length = length(point);
    if length > 1.0 { point.map(|part| part * (1.0 / length)) } else { point }
}

/// The direction of a point as a part of a full turn, from 0 to 1.
fn direction([right, up]: [f32; 2]) -> f32 {
    let turns = (right.atan2(up) + PI) * (1.0 / TAU) + 0.5;
    if turns > 1.0 { turns % 1.0 } else { turns }
}
