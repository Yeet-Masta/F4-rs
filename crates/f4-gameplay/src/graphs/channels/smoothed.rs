//! Numbers that follow others without jumping.

use std::f32::consts::TAU;

use f4_navigation::walk::smoothing::{Following, Target};

use super::{Axis, ChannelSettings, Looking, steps::wrapped};

/// How fast a number follows another one.
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    fastest: f32,
    acceleration: f32,
    /// In how many seconds it gets to 0.
    fade_out: f32,
}

/// The pace of everything but what the player sees of their own speed.
pub fn usual(settings: &ChannelSettings) -> Pace {
    Pace { fastest: settings.fastest, acceleration: settings.acceleration, fade_out: settings.fade_out }
}

/// The pace of the speed that the player sees of themselves.
pub fn own(settings: &ChannelSettings) -> Pace {
    Pace { fastest: settings.own_fastest, acceleration: settings.own_acceleration, fade_out: settings.own_fade_out }
}

/// A number that follows another one, and fades out when that is 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Smoothed {
    last: f32,
    /// What it was when it began to fade out.
    faded_from: f32,
    /// For how many seconds it has been fading out.
    faded_for: f32,
    /// By what a speed is multiplied, for large and small people.
    pub scale: f32,
}

impl Smoothed {
    pub const NEW: Self = Self { last: 0.0, faded_from: 0.0, faded_for: 0.0, scale: 1.0 };
    /// What is smaller counts as 0.
    const SMALLEST: f32 = 1.0;

    /// The number after a frame, in which it should become `wanted`.
    pub fn next(&mut self, wanted: f32, pace: Pace, seconds: f32) -> f32 {
        let next = if wanted.abs() >= Self::SMALLEST {
            self.faded_for = 0.0;
            self.follow(wanted, pace, seconds)
        } else if self.last.abs() >= Self::SMALLEST {
            self.fade(pace, seconds)
        } else {
            wanted
        };
        self.last = if next.abs() >= Self::SMALLEST { next } else { 0.0 };
        self.last
    }

    pub fn restart(&mut self, wanted: f32) {
        *self = Self { last: wanted, scale: self.scale, ..Self::NEW };
    }

    /// Where the player would look to if the stick stayed as it is, in degrees. It only counts while they look at the
    /// Pip-Boy.
    pub fn look(&self, input: f32, pip_boy_is_up: bool) -> f32 {
        const MOST: f32 = 180.0;
        let input = input * MOST;
        if pip_boy_is_up && input.abs() > Self::SMALLEST { (input + self.last).clamp(-MOST, MOST) } else { 0.0 }
    }

    fn follow(&self, wanted: f32, pace: Pace, seconds: f32) -> f32 {
        let following = Following {
            acceleration: pace.acceleration,
            fastest: pace.fastest,
            near: 1.0,
            similar: pace.fastest * 0.01,
        };
        let target = Target { position: wanted, speed: 0.0 };
        following.next(self.last, speed_to(self.last, wanted, seconds), target, seconds)
    }

    fn fade(&mut self, pace: Pace, seconds: f32) -> f32 {
        if self.faded_for <= f32::EPSILON {
            self.faded_from = self.last;
        }
        self.faded_for += seconds;
        let part = if pace.fade_out > 0.0 { (self.faded_for / pace.fade_out).clamp(0.0, 1.0) } else { 0.0 };
        // Slow at the start and at the end.
        let square = part * part;
        let gone = (square * 3.0 - square * part * 2.0).clamp(0.0, 1.0);
        (1.0 - gone) * self.faded_from
    }
}

/// How fast a number would be to get to another one in this frame.
fn speed_to(from: f32, to: f32, seconds: f32) -> f32 {
    if seconds > f32::EPSILON { (to - from) / seconds } else { 0.0 }
}

/// A direction that follows another one the short way around, as a part of a whole turn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circling {
    last: f32,
}

impl Circling {
    pub const NEW: Self = Self { last: 0.0 };

    /// The direction after a frame, in which it should become `direction`, in radians.
    pub fn next(&mut self, direction: f32, settings: &ChannelSettings, seconds: f32) -> f32 {
        let mut wanted = wrapped(direction, TAU) / TAU;
        if (wanted - self.last).abs() > 0.5 {
            wanted += if self.last < wanted { -1.0 } else { 1.0 };
        }
        // The original takes the setting for the acceleration as the highest speed, and has a fixed acceleration.
        let following = Following {
            acceleration: 0.1,
            fastest: settings.direction_acceleration,
            near: 0.001,
            similar: settings.direction_fastest * 0.01,
        };
        let target = Target { position: wanted, speed: 0.0 };
        let next = following.next(self.last, speed_to(self.last, wanted, seconds), target, seconds);
        self.last = wrapped(next, 1.0);
        self.last
    }

    /// The original asks for the direction of somebody, but then divides what it had by a whole turn instead.
    pub fn restart(&mut self) {
        self.last /= TAU;
    }
}

/// How far looking around has moved the Pip-Boy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sum(f32);

impl Sum {
    pub const NEW: Self = Self(0.0);

    /// The place of the Pip-Boy after a frame.
    pub fn next(
        &mut self,
        axis: Axis,
        looking: Looking,
        pip_boy_is_up: bool,
        settings: &ChannelSettings,
        seconds: f32,
    ) -> f32 {
        let (rest, most) = match axis {
            Axis::Aside => (settings.aside_rest, settings.aside_most),
            Axis::Up => (settings.up_rest, settings.up_most),
        };
        if !pip_boy_is_up {
            self.0 = 0.0;
            return rest;
        }
        let mut pace = match axis {
            Axis::Aside => seconds * settings.aside_speed,
            Axis::Up => seconds * settings.up_speed * settings.pitch_factor,
        };
        if looking.is_aiming {
            pace *= settings.aiming_factor;
        }
        let change = pace * axis.of(looking.input);
        let sum = if axis == Axis::Aside { self.0 + change } else { self.0 - change };
        // The highest value counts first, should a setting be negative.
        self.0 = if sum > most {
            most
        } else if sum < -most {
            -most
        } else {
            sum
        };
        rest + self.0
    }
}

#[cfg(test)]
mod tests {
    use super::{Axis, ChannelSettings, Circling, Looking, Smoothed, Sum, usual};

    #[test]
    fn numbers_fade_out_when_somebody_stops() {
        let settings = ChannelSettings::default();
        let mut turn = Smoothed::NEW;
        turn.restart(100.0);
        // Half of the time of 1.5 seconds: slow at the start and at the end, and half of it gone in the middle.
        let half = turn.next(0.0, usual(&settings), 0.75);
        assert_eq!(half, 50.0);
        assert_eq!(turn.next(0.0, usual(&settings), 0.75), 0.0);
        assert_eq!(turn.next(0.5, usual(&settings), 0.1), 0.0, "less than 1 is nothing");
    }

    #[test]
    fn directions_go_the_short_way_around() {
        let settings = ChannelSettings::default();
        let mut direction = Circling::NEW;
        // Nearly a whole turn to the right is a bit to the left.
        let next = direction.next(6.0, &settings, 0.1);
        assert!(next > 0.9 && next <= 1.0, "{next}");
    }

    #[test]
    fn the_pip_boy_follows_only_while_one_looks_at_it() {
        let settings = ChannelSettings::default();
        let looking = Looking { input: [1.0, 1.0], ..Looking::default() };
        let mut sum = Sum::NEW;
        let aside = sum.next(Axis::Aside, looking, true, &settings, 0.1);
        assert!((aside - 0.59).abs() < 1e-6, "{aside}");
        assert_eq!(sum.next(Axis::Aside, looking, true, &settings, 9.0), 1.0, "it has a limit");
        assert_eq!(sum.next(Axis::Aside, looking, false, &settings, 0.1), 0.5);
        let mut sum = Sum::NEW;
        let up = sum.next(Axis::Up, looking, true, &settings, 0.1);
        assert!((up - 0.443_75).abs() < 1e-6, "looking up moves it the other way: {up}");
    }
}
