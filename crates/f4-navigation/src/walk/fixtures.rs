//! Somebody who walks, for tests without the game.

use f4_forms::movement::Speeds;
use glam::Vec3;

use super::{
    Body,
    choice::{Animations, Candidate},
    correction::{Correction, Movement, Window},
    transitions::Request,
};

/// Speeds of somebody who can go to all sides.
pub const SPEEDS: Speeds = [
    [0.0, 80.0, 200.0, 200.0],
    [0.0, 90.0, 210.0, 210.0],
    [0.0, 100.0, 300.0, 500.0],
    [0.0, 60.0, 150.0, 150.0],
    [0.0; 4],
    [0.0; 4],
    [1.0, 2.0, 3.0, 4.0],
];

/// Somebody who stands and looks north.
pub fn body() -> Body {
    Body { speeds: SPEEDS, can_turn: true, ..Body::default() }
}

/// The only animation that somebody has, if any, and what happened to it.
#[derive(Clone, Debug, Default)]
pub struct OneAnimation {
    /// How it moves them.
    pub movement: Option<Movement>,
    /// Whether it was chosen and has not begun.
    pub waits: bool,
    /// Whether it plays.
    pub plays: bool,
    /// What was asked for.
    pub asked: Vec<Request>,
}

impl OneAnimation {
    /// One that gets somebody from standing to running in a second.
    pub fn for_starting() -> Self {
        let window = Window { start: 0.0, end: 0.9 };
        let movement = Movement {
            translation: Vec3::Y * 150.0,
            end_velocity: Vec3::Y * 300.0,
            duration: 1.0,
            window,
            turn_window: window,
            ..Movement::default()
        };
        Self { movement: Some(movement), ..Self::default() }
    }
}

impl Animations for OneAnimation {
    type Animation = ();

    fn candidates(&mut self, request: &Request) -> Vec<Candidate<()>> {
        self.asked.push(*request);
        let candidate =
            |movement| Candidate { animation: (), movement, average_turn: Vec3::ZERO, release: None, steps: [None; 4] };
        self.movement.map(candidate).into_iter().collect()
    }

    fn play(&mut self, (): (), _: Correction) {
        self.waits = true;
    }

    fn forget(&mut self) {
        (self.waits, self.plays) = (false, false);
    }

    fn is_waiting(&self) -> bool {
        self.waits
    }

    fn is_playing(&self) -> bool {
        self.plays
    }

    fn stop(&mut self, _: f32) {
        self.plays = false;
    }
}
