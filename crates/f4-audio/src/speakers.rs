//! Loudspeakers, and how loud a sound is from each.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};

use f4_forms::sound::SoundOutput;

/// The most loudspeakers that there can be.
pub const MAX_SPEAKERS: usize = 8;

/// The loudspeakers that one has. Their samples follow each other in the order that Windows and most programs use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Speakers {
    /// A single one.
    Mono,
    /// Left and right, or headphones.
    #[default]
    Stereo,
    /// Left and right, in front and behind.
    Quad,
    /// Left, right, center, deep sounds, and left and right at the side.
    FivePointOne,
    /// Left, right, center, deep sounds, and left and right behind and at the side.
    SevenPointOne,
}

/// Where a loudspeaker stands.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Place {
    /// In radians, clockwise from the front.
    pub angle: f32,
    /// Which one it is in the order of the samples.
    pub index: usize,
}

impl Speakers {
    /// How many there are.
    pub fn count(self) -> usize {
        match self {
            Self::Mono => 1,
            Self::Stereo => 2,
            Self::Quad => 4,
            Self::FivePointOne => 6,
            Self::SevenPointOne => 8,
        }
    }

    /// The kind with this many loudspeakers.
    pub fn with_count(count: usize) -> Option<Self> {
        [Self::Mono, Self::Stereo, Self::Quad, Self::FivePointOne, Self::SevenPointOne]
            .into_iter()
            .find(|speakers| speakers.count() == count)
    }

    /// Those that sounds come from, clockwise. The one for deep sounds is not among them. Two alone count as if they
    /// stood at the sides.
    pub(crate) fn places(self) -> &'static [Place] {
        const fn at(angle: f32, index: usize) -> Place {
            Place { angle, index }
        }
        const BACK: f32 = 3.0 * FRAC_PI_4;
        match self {
            Self::Mono => const { &[at(0.0, 0)] },
            Self::Stereo => const { &[at(FRAC_PI_2, 1), at(PI + FRAC_PI_2, 0)] },
            Self::Quad => const { &[at(FRAC_PI_4, 1), at(BACK, 3), at(PI + FRAC_PI_4, 2), at(PI + BACK, 0)] },
            Self::FivePointOne => {
                const { &[at(0.0, 2), at(FRAC_PI_4, 1), at(FRAC_PI_2, 5), at(PI + FRAC_PI_2, 4), at(PI + BACK, 0)] }
            }
            Self::SevenPointOne => {
                const {
                    &[
                        at(0.0, 2),
                        at(FRAC_PI_4, 1),
                        at(FRAC_PI_2, 7),
                        at(BACK, 5),
                        at(PI + FRAC_PI_4, 4),
                        at(PI + FRAC_PI_2, 6),
                        at(PI + BACK, 0),
                    ]
                }
            }
        }
    }

    /// Puts volumes for eight loudspeakers on those that there are.
    ///
    /// The eight are in the order of [`Self::SevenPointOne`].
    pub fn fit(self, [left, right, center, deep, back_left, back_right, side_left, side_right]: [f32; 8]) -> Levels {
        /// What is left of the center on two loudspeakers.
        const SPLIT: f32 = 0.708;

        let mut levels = [0.0; MAX_SPEAKERS];
        let fitted: &[f32] = match self {
            Self::SevenPointOne => &[left, right, center, deep, back_left, back_right, side_left, side_right],
            Self::FivePointOne => &[left, right, center, deep, side_left, side_right],
            Self::Quad | Self::Stereo => {
                let center = center * SPLIT;
                let front = [center + left, center + right].map(|level| level.min(1.0));
                &[front[0], front[1], back_left, back_right][..self.count()]
            }
            Self::Mono if left == 0.0 && right == 0.0 && center != 0.0 => &[center],
            Self::Mono => &[(left + right) * 0.5],
        };
        levels[..fitted.len()].copy_from_slice(fitted);
        levels
    }

    /// How loud each channel of a sound is from each loudspeaker if nothing says so. The sound has one or two channels.
    pub fn usual(self, channels: usize) -> Matrix {
        const MONO: [f32; 8] = [1.0, 1.0, 0.0, 0.0, 0.5, 0.5, 0.5, 0.5];
        const LEFT: [f32; 8] = [1.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.5, 0.0];
        const RIGHT: [f32; 8] = [0.0, 1.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.5];
        if channels == 2 { [self.fit(LEFT), self.fit(RIGHT)] } else { [self.fit(MONO), [0.0; MAX_SPEAKERS]] }
    }

    /// How loud each channel of a sound is from each loudspeaker if an output says so. One without volumes is silent.
    pub(crate) fn chosen(self, channels: usize, output: &SoundOutput) -> Matrix {
        const PERCENT: f32 = 0.01;
        let [mono, left, right] =
            output.speakers.unwrap_or_default().map(|levels| self.fit(levels.map(|level| f32::from(level) * PERCENT)));
        if channels == 2 { [left, right] } else { [mono, [0.0; MAX_SPEAKERS]] }
    }
}

/// The volume of a channel from each loudspeaker. Those that do not exist have 0.
pub type Levels = [f32; MAX_SPEAKERS];

/// The volumes of the one or two channels of a sound. With one channel, the second has only zeros.
pub type Matrix = [Levels; 2];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_center_alone_is_heard_from_all_kinds() {
        let center = [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        assert_eq!(Speakers::Mono.fit(center)[0], 1.0);
        assert_eq!(Speakers::Stereo.fit(center)[..3], [0.708, 0.708, 0.0]);
        assert_eq!(Speakers::FivePointOne.fit(center)[..3], [0.0, 0.0, 1.0]);
    }

    #[test]
    fn each_kind_has_as_many_loudspeakers_as_it_says() {
        for count in 0..=9 {
            let Some(speakers) = Speakers::with_count(count) else { continue };
            assert_eq!(speakers.count(), count);
            let all: Vec<_> = speakers.fit([1.0; 8]).into_iter().take_while(|&level| level != 0.0).collect();
            assert_eq!(all.len(), count);
            let places = speakers.places();
            assert!(places.is_sorted_by(|one, next| one.angle < next.angle));
            assert_eq!(places.len(), if count > 4 { count - 1 } else { count });
            assert!(places.iter().all(|place| place.index < count));
        }
    }
}
