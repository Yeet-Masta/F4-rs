//! The ways that somebody asked for, on one of the two sides.

use std::collections::HashMap;

use f4_ai::packages::tree::{
    walk::order::{OnWay, WayKey},
    whole::Journey,
};
use slotmap::{Key, KeyData};

use crate::scene::{STAGES, Scene, WAITS};

/// The ways of somebody.
#[derive(Clone, Debug, Default)]
pub struct Ways {
    /// The number of the way that they are on, from 1, or 0.
    pub current: u32,
    /// What was asked for, for each way. Nothing for those that others have asked for.
    pub journeys: Vec<Option<Journey>>,
    /// The way that they have asked for in this frame. They wait for it until the next one.
    pub new: u32,
    /// The way that they look for while they go another one.
    pub late: u32,
    /// How fast they are to go on the ways for which that was said.
    pub paces: HashMap<u32, f32>,
    /// How often something was asked in this frame.
    pub questions: u32,
}

impl Ways {
    pub fn begin_frame(&mut self) {
        (self.new, self.questions) = (0, 0);
    }

    /// How far they are with their way, as a place in [`STAGES`].
    pub fn stage(&self, scene: &Scene) -> usize {
        if self.new == self.current { WAITS } else { scene.stage_of(self.current) }
    }

    pub fn on_way(&self, scene: &Scene) -> OnWay {
        if self.current == 0 { OnWay::default() } else { STAGES[self.stage(scene)] }
    }

    /// Answers a question that has another answer each time.
    pub fn ask_again(&mut self, scene: &Scene, what: &str, one_in: u32) -> bool {
        self.questions += 1;
        scene.is(what, &[self.questions], one_in)
    }

    /// Adds a way, and gives its number.
    pub fn add(&mut self, journey: Option<Journey>) -> u32 {
        self.journeys.push(journey);
        self.journeys.len() as u32
    }

    /// Lets them set out.
    pub fn go(&mut self, journey: Option<Journey>) -> u32 {
        self.current = self.add(journey);
        self.new = self.current;
        self.current
    }
}

pub fn key(number: u32) -> WayKey {
    KeyData::from_ffi(1 << 32 | u64::from(number)).into()
}

pub fn number(key: WayKey) -> u32 {
    key.data().as_ffi() as u32
}
