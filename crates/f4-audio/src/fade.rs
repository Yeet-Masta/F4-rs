//! Volumes that change with time.

use std::time::Duration;

/// A volume that goes to another one. It can stay there for a time and come back, as when one sound makes room for
/// another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VolumeFade {
    from: f32,
    to: f32,
    duration: Duration,
    stay: Option<Stay>,
    elapsed: Duration,
}

/// How a volume comes back.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stay {
    /// When it begins to come back, and when it is there.
    from: Duration,
    until: Duration,
    volume: f32,
}

impl VolumeFade {
    /// Goes from one volume to another.
    pub fn new(from: f32, to: f32, duration: Duration) -> Self {
        Self { from, to, duration, stay: None, elapsed: Duration::ZERO }
    }

    /// Goes to a volume, stays there for a time, and goes to `back` in the time `returning`.
    ///
    /// As in the original, a return that takes no time takes as long as the fade did.
    #[must_use]
    pub fn and_back(self, stay: Duration, returning: Duration, back: f32) -> Self {
        let from = self.duration + stay;
        let returning = if returning.is_zero() { self.duration } else { returning };
        Self { stay: Some(Stay { from, until: from + returning, volume: back }), ..self }
    }

    /// Lets time go by.
    pub fn advance(&mut self, time: Duration) {
        self.elapsed += time;
    }

    /// The volume now.
    pub fn volume(&self) -> f32 {
        if self.elapsed < self.duration {
            return between(self.from, self.to, share(self.elapsed, self.duration));
        }
        match self.stay {
            Some(stay) if self.elapsed > stay.from => {
                if self.elapsed >= stay.until {
                    return stay.volume;
                }
                let share = (milliseconds(self.elapsed) - milliseconds(stay.from))
                    / (milliseconds(stay.until) - milliseconds(stay.from));
                between(self.to, stay.volume, share)
            }
            _ => self.to,
        }
    }

    /// The volume that it has in the end.
    pub fn last_volume(&self) -> f32 {
        self.stay.map_or(self.to, |stay| stay.volume)
    }

    /// Whether nothing changes any more.
    pub fn is_over(&self) -> bool {
        // One that comes back in no time is back right behind the end of its stay.
        self.stay.map_or(self.elapsed >= self.duration, |stay| self.elapsed > stay.until)
    }
}

/// An attenuation that goes to another one, in hundredths of a decibel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttenuationFade {
    from: u16,
    to: u16,
    duration: Duration,
    elapsed: Duration,
}

impl AttenuationFade {
    /// Goes from one attenuation to another.
    pub fn new(from: u16, to: u16, duration: Duration) -> Self {
        Self { from, to, duration, elapsed: Duration::ZERO }
    }

    /// Lets time go by.
    pub fn advance(&mut self, time: Duration) {
        self.elapsed += time;
    }

    /// The attenuation now.
    pub fn attenuation(&self) -> u16 {
        if self.is_over() {
            return self.to;
        }
        between(self.from.into(), self.to.into(), share(self.elapsed, self.duration)) as u16
    }

    /// Whether nothing changes any more.
    pub fn is_over(&self) -> bool {
        self.elapsed >= self.duration
    }
}

/// The value at a share of the way from one to another.
pub(crate) fn between(from: f32, to: f32, share: f32) -> f32 {
    (to - from) * share + from
}

fn share(elapsed: Duration, duration: Duration) -> f32 {
    milliseconds(elapsed) / milliseconds(duration)
}

/// The original counts whole milliseconds.
fn milliseconds(time: Duration) -> f32 {
    time.as_millis() as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ms(time: u64) -> Duration {
        Duration::from_millis(time)
    }

    #[test]
    fn a_volume_goes_there_stays_and_comes_back() {
        let fade = VolumeFade::new(1.0, 0.5, ms(100)).and_back(ms(200), ms(400), 0.7);
        let at = |time| VolumeFade { elapsed: ms(time), ..fade };
        let volumes = [0, 50, 100, 300, 500, 700, 900].map(|time| at(time).volume());
        assert_eq!(volumes, [1.0, 0.75, 0.5, 0.5, 0.6, 0.7, 0.7]);
        assert_eq!([700, 701].map(|time| at(time).is_over()), [false, true]);
        assert_eq!(fade.last_volume(), 0.7);
    }

    #[test]
    fn a_fade_without_time_is_over_at_once() {
        let fade = VolumeFade::new(1.0, 0.5, ms(0));
        assert_eq!((fade.volume(), fade.is_over()), (0.5, true));
        let fade = AttenuationFade::new(0, 4000, ms(0));
        assert_eq!((fade.attenuation(), fade.is_over()), (4000, true));
    }

    #[test]
    fn attenuations_are_whole_numbers() {
        let mut fade = AttenuationFade::new(4000, 1, ms(3));
        fade.advance(ms(1));
        assert_eq!(fade.attenuation(), 2667);
        fade.advance(ms(1));
        assert_eq!(fade.attenuation(), 1334);
        fade.advance(ms(1));
        assert_eq!((fade.attenuation(), fade.is_over()), (1, true));
    }
}
