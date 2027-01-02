//! Things that talk and have no face, such as a speaker with a flap. An animation with the name `Talking` moves them.

use std::time::Duration;

use f4_formats::voice::Lips;

use super::{Origin, Pronunciation, in_seconds, show};
use crate::faces::EXPRESSIONS;

/// How far a thing is open when this much of the sound was heard, mostly from 0 to 1: as far as the strongest movement
/// in the file. The animation has to be at this part of its length.
///
/// The original always takes the `pronunciation` of men.
pub fn opening(lips: &Lips, position: Duration, pronunciation: &Pronunciation) -> f32 {
    let mut shape = [0.0; EXPRESSIONS];
    show(lips, Origin::of(lips), in_seconds(position), pronunciation, &mut shape);
    shape.into_iter().take(lips.mouth_shapes).fold(0.0, f32::max)
}

/// How a thing moves if there is no file for its line: open and shut, again and again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Swing {
    shuts: bool,
}

impl Swing {
    /// The new time in an animation that is `length` seconds long and was at `time`.
    pub fn update(&mut self, time: f32, length: f32, seconds: f32) -> f32 {
        if self.shuts {
            let time = time - seconds;
            self.shuts = time >= 0.0;
            time.max(0.0)
        } else {
            let time = time + seconds;
            self.shuts = time >= length;
            time.min(length)
        }
    }
}
