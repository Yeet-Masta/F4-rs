//! How physics keeps up with the time of play.

use super::Moment;

/// How long steps are, and how much time is left over for the next frame.
///
/// Steps are not as long as frames. If frames take longer than usual, steps get longer little by little, so that fewer of them
/// are needed, and then shorter again much more slowly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    /// How long a step is at the usual speed of time, in seconds. There is none before the first frame.
    step: Option<f32>,
    /// What of the last frame no step was done for, in seconds.
    left: f32,
    /// Whether physics went on in the last frame.
    has_gone_on: bool,
    /// What cloth has not done yet, in seconds.
    left_of_cloth: f32,
}

/// The steps of a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Steps {
    /// How many there are. Often there is none.
    pub count: u32,
    /// How long each is, in seconds.
    pub seconds: f32,
    /// How long the frame is, with what was left over from the one before.
    pub time: f32,
}

/// The steps of cloth in a frame, of which there is always at least one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClothSteps {
    /// How many there are, and how long each is.
    pub steps: Steps,
    /// How long the frame is for cloth, in seconds. A short one counts as long enough for a step.
    pub length: f32,
    /// The time that was not done yet before this frame, and after it, in seconds.
    pub left: [f32; 2],
    /// How many times slower than usual time passes.
    pub slowdown: f32,
}

/// No frame has more steps than this. What is missing then comes later.
const MOST_STEPS: u32 = 6;

impl Default for Pace {
    fn default() -> Self {
        Self { step: None, left: 0.0, has_gone_on: false, left_of_cloth: 0.0 }
    }
}

impl Pace {
    /// How long a step is at first, and never longer, in seconds.
    const LONGEST: f32 = 1.0 / 30.0;
    /// The shortest step, in seconds.
    const SHORTEST: f32 = 1.0 / 60.0;
    /// Steps get longer if a frame takes longer than this.
    const SLOW_FRAME: f32 = 1.0 / 28.0;

    /// Says which steps a frame has that took `seconds` of the time of play, which passes `speed` times as fast as usual.
    pub fn begin_frame(&mut self, seconds: f32, speed: f32) -> Steps {
        /// By what steps get longer, and which part of that they get shorter by.
        const LONGER: f32 = 1.05;
        const SHORTER: [f32; 2] = [0.05, 0.1];

        let left = std::mem::take(&mut self.left);
        let time = left + seconds;
        let length = match self.step {
            // The original does not look at the speed of time in the first frame.
            None => {
                self.step = Some(Self::LONGEST);
                Self::LONGEST
            }
            Some(step) if std::mem::take(&mut self.has_gone_on) => {
                let is_slow = seconds > speed * Self::SLOW_FRAME || left > step;
                let step = if is_slow { step * LONGER } else { step - step * SHORTER[0] * SHORTER[1] };
                let step = step.clamp(Self::SHORTEST, Self::LONGEST);
                self.step = Some(step);
                step * speed
            }
            Some(step) => speed * step,
        };
        let steps = Steps { count: count(time, length), seconds: length, time };
        // While time stands still, the next frame is like the first one.
        if length == 0.0 {
            self.step = None;
        }
        steps
    }

    /// Remembers what is left over of a frame, after its steps were done. Without this, its time is lost, as while a menu stops
    /// the game.
    pub(super) fn went_on(&mut self, steps: &Steps) {
        self.left += steps.time - steps.done();
        self.has_gone_on = true;
    }

    /// The time for which no step was done yet, in seconds. So much later than the last step is the picture of this frame.
    pub fn left(&self) -> f32 {
        self.left
    }

    /// Says which steps cloth has in a frame with such steps, whose time is `seconds` without what was left over.
    pub fn cloth(&mut self, steps: &Steps, seconds: f32, speed: f32) -> Option<ClothSteps> {
        if steps.seconds <= 0.0 {
            return None;
        }
        let before = self.left_of_cloth;
        let is_long = before + seconds >= steps.seconds;
        let (length, time) =
            if is_long { (seconds, before + seconds) } else { (steps.seconds - before, steps.seconds) };
        let steps = Steps { count: count(time, steps.seconds), time, ..*steps };
        self.left_of_cloth = time - steps.done();
        Some(ClothSteps { steps, length, left: [before, self.left_of_cloth], slowdown: speed.recip() })
    }
}

/// How many whole steps are in some time.
fn count(time: f32, step: f32) -> u32 {
    let steps = time / step;
    // Without a length there is no number, which the original takes for 0. No frame has so many steps that it matters which of
    // the higher numbers it is.
    if steps.is_finite() { (steps as u32).min(MOST_STEPS) } else { 0 }
}

impl Steps {
    /// How much of the time is done by these steps, in seconds.
    pub fn done(&self) -> f32 {
        self.count as f32 * self.seconds
    }

    /// When each of them is.
    pub(super) fn moments(self) -> impl Iterator<Item = Moment> {
        (1..=self.count).map(move |step| Moment {
            part: (step as f32 * self.seconds / self.time).clamp(0.0, 1.0),
            seconds: self.seconds,
        })
    }
}
