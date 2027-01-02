//! When debris moves, which is not in every frame.

/// Turns frames into steps of the solver.
///
/// Steps are as long as the last 128 frames were on average, so that debris does not jerk when a single frame takes
/// longer. They are never shorter than [`SHORTEST`](Self::SHORTEST). Where frames are, pieces are shown between two steps.
#[derive(Clone, Debug, Default)]
pub struct Clock {
    /// The length of the last frames, in no particular order.
    frames: Vec<f32>,
    /// Which of them is the oldest.
    oldest: usize,
    /// How much of the last step was shown, if frames are shorter than steps.
    shown: Option<f32>,
}

/// What to do in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tick {
    /// How long the step is that the solver should take, if any.
    pub step: Option<f32>,
    /// Which part of the way of the last step is to be seen. Without it, all of it is.
    pub part: Option<f32>,
}

impl Clock {
    /// The shortest step, in seconds.
    pub const SHORTEST: f32 = 0.01;
    /// No frame counts as longer.
    const LONGEST_FRAME: f32 = 1.0 / 30.0;
    const FRAMES: usize = 128;

    /// Lets a frame pass.
    pub fn tick(&mut self, seconds: f32) -> Tick {
        let seconds = seconds.min(Self::LONGEST_FRAME);
        if self.frames.len() < Self::FRAMES {
            self.frames.push(seconds);
        } else {
            self.frames[self.oldest] = seconds;
            self.oldest = (self.oldest + 1) % Self::FRAMES;
        }
        let frame = self.frames.iter().sum::<f32>() / self.frames.len() as f32;
        if frame >= Self::SHORTEST {
            self.shown = None;
            return Tick { step: Some(frame), part: None };
        }
        let shown = self.shown.unwrap_or(Self::SHORTEST) + frame;
        let has_ended = shown >= Self::SHORTEST;
        let shown = if has_ended { shown - Self::SHORTEST } else { shown };
        self.shown = Some(shown);
        Tick { step: has_ended.then_some(Self::SHORTEST), part: Some(shown / Self::SHORTEST) }
    }

    /// Forgets how long frames were, as when time begins to go slower.
    pub fn forget(&mut self) {
        self.frames.clear();
        self.oldest = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::{Clock, Tick};

    #[test]
    fn long_frames_are_steps() {
        let mut clock = Clock::default();
        assert_eq!(clock.tick(0.02), Tick { step: Some(0.02), part: None });
        // One that takes long counts little, and as a thirtieth of a second at the most.
        let Tick { step: Some(step), part: None } = clock.tick(5.0) else { panic!("no step") };
        assert!((step - (0.02 + 1.0 / 30.0) / 2.0).abs() < 1e-6);
        clock.forget();
        assert_eq!(clock.tick(0.012).step, Some(0.012));
    }

    #[test]
    fn short_frames_are_between_steps() {
        let mut clock = Clock::default();
        let ticks: Vec<_> = (0..6).map(|_| clock.tick(0.0045)).collect();
        let steps: Vec<_> = ticks.iter().map(|tick| tick.step.is_some()).collect();
        assert_eq!(steps, [true, false, true, false, true, false]);
        for (tick, part) in ticks.iter().zip([0.45, 0.9, 0.35, 0.8, 0.25, 0.7]) {
            assert!((tick.part.unwrap() - part).abs() < 1e-3, "{ticks:?}");
        }
    }
}
