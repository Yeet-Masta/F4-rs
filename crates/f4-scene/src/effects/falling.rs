//! Rain and snow that scripts and commands let fall. What the weather lets fall is not among these.

use f4_forms::{Link, effect::Precipitation};

/// Something that falls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Falling {
    /// What falls.
    pub precipitation: Link<Precipitation>,
    /// How long it takes to appear or to go, in seconds.
    pub fade_time: f32,
    /// How long it has been doing so, in seconds.
    pub faded: f32,
    /// Whether it appears.
    pub appears: bool,
}

impl Falling {
    /// Lets time go on, and says how much of it there is now, from 0 to 1. Nothing if it is gone.
    ///
    /// `alpha` is how well its drops or flakes cover what is behind them.
    fn update(&mut self, seconds: f32, alpha: f32) -> Option<f32> {
        let mut part = 1.0;
        // As in the original, what takes no time to go never goes.
        if self.faded < self.fade_time {
            self.faded += seconds;
            part = self.faded / self.fade_time;
            if !self.appears {
                part = 1.0 - part;
            }
        }
        Some(part * alpha).filter(|&seen| seen > 0.0)
    }
}

/// All that falls. Each kind is there once.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Showers {
    /// In the order in which they began.
    falling: Vec<Falling>,
}

impl Showers {
    /// Those that a save has.
    pub fn new(falling: impl IntoIterator<Item = Falling>) -> Self {
        Self { falling: falling.into_iter().collect() }
    }

    /// Lets something fall, and lets it appear in so many seconds. Nothing changes if it still falls, also if it is
    /// about to go.
    pub fn begin(&mut self, precipitation: Link<Precipitation>, fade_time: f32) {
        if self.find(precipitation).is_none() {
            self.falling.push(Falling { precipitation, fade_time, faded: 0.0, appears: true });
        }
    }

    /// Lets something go in so many seconds. It is seen in full at first, even if it was about to appear.
    pub fn end(&mut self, precipitation: Link<Precipitation>, fade_time: f32) {
        if let Some(falling) = self.find(precipitation) {
            *falling = Falling { precipitation, fade_time, faded: 0.0, appears: false };
        }
    }

    /// Lets time go on, and gives what there is and how much of it, from 0 to 1. `alpha` is that of a record.
    pub fn update(
        &mut self,
        seconds: f32,
        alpha: impl Fn(Link<Precipitation>) -> f32,
    ) -> Vec<(Link<Precipitation>, f32)> {
        let mut seen = Vec::new();
        self.falling.retain_mut(|falling| {
            let part = falling.update(seconds, alpha(falling.precipitation));
            seen.extend(part.map(|part| (falling.precipitation, part)));
            part.is_some()
        });
        seen
    }

    /// All that falls.
    pub fn iter(&self) -> impl Iterator<Item = &Falling> {
        self.falling.iter()
    }

    fn find(&mut self, precipitation: Link<Precipitation>) -> Option<&mut Falling> {
        self.falling.iter_mut().find(|falling| falling.precipitation == precipitation)
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;

    use super::*;

    #[test]
    fn rain_appears_and_goes() {
        let rain = Link::new(FormId(1));
        let mut showers = Showers::default();
        showers.begin(rain, 2.0);
        assert_eq!(showers.update(0.5, |_| 0.5), [(rain, 0.125)]);
        showers.begin(rain, 100.0);
        assert_eq!(showers.update(2.0, |_| 1.0), [(rain, 1.25)]);
        assert_eq!(showers.update(2.0, |_| 1.0), [(rain, 1.0)]);
        showers.end(rain, 4.0);
        assert_eq!(showers.update(1.0, |_| 1.0), [(rain, 0.75)]);
        assert_eq!(showers.update(3.0, |_| 1.0), []);
        assert_eq!(showers.iter().count(), 0);
    }
}
