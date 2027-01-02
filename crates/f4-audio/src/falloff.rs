//! How much quieter sounds are far away.

use f4_forms::sound::DistanceCurve;

use crate::loudness::SILENCE;

/// How loud a sound is at each distance, as a line through a few points.
#[derive(Clone, Debug, PartialEq)]
pub struct Falloff {
    points: Vec<Point>,
    reach: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Point {
    distance: f32,
    volume: f32,
}

impl Falloff {
    /// How far a sound can be heard that never becomes silent, in game units.
    const FARTHEST: f32 = 40_960.0;

    /// Works out the points of a curve.
    ///
    /// A sound that fades in has the first of its four volumes up to where that begins, and the others in equal
    /// steps behind it. The fourth step is full volume. One that fades out has them in reverse: full volume, and then
    /// the four.
    pub fn new(curve: &DistanceCurve) -> Self {
        const PERCENT: f32 = 0.01;
        let volume = |percent: u8| f32::from(percent) * PERCENT;
        let DistanceCurve { fade_in: [near, full], fade_out: [fading, far], fade_in_curve, fade_out_curve } = *curve;

        let mut points = vec![Point { distance: 0.0, volume: 1.0 }];
        let mut add = |distance, volume| points.push(Point { distance, volume });
        if full != 0.0 {
            let [first, rest @ ..] = fade_in_curve.map(volume);
            if near != 0.0 {
                add(near, first);
            }
            add_steps(near, full, rest, &mut add);
            add(full, 1.0);
        }
        if fading != full {
            add(fading, 1.0);
        }
        let [middle @ .., last] = fade_out_curve.map(volume);
        add_steps(fading, far, middle, &mut add);
        add(far, last);
        if last > 0.0 && Self::FARTHEST > far {
            add(Self::FARTHEST, last);
        }
        if full != 0.0 {
            points[0].volume = volume(fade_in_curve[0]);
        }
        Self { points, reach: if fade_out_curve[3] > 0 { Self::FARTHEST } else { far } }
    }

    /// The distance from which on nothing is heard.
    pub fn reach(&self) -> f32 {
        self.reach
    }

    /// The volume at a distance, from 0 to 1.
    pub fn volume_at(&self, distance: f32) -> f32 {
        let Some(next) = self.points.iter().skip(1).position(|point| point.distance >= distance) else {
            return self.points.last().map_or(SILENCE, |point| point.volume);
        };
        let (from, to) = (self.points[next], self.points[next + 1]);
        if distance <= from.distance {
            return from.volume;
        }
        if distance >= to.distance {
            return to.volume;
        }
        (distance - from.distance) / (to.distance - from.distance) * (to.volume - from.volume) + from.volume
    }
}

fn add_steps(from: f32, to: f32, volumes: [f32; 3], mut add: impl FnMut(f32, f32)) {
    let step = (to - from) * 0.25;
    let mut distance = from + step;
    for volume in volumes {
        add(distance, volume);
        distance += step;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CURVE: DistanceCurve = DistanceCurve {
        fade_in: [100.0, 500.0],
        fade_out: [1000.0, 2000.0],
        fade_in_curve: [10, 20, 40, 80],
        fade_out_curve: [50, 20, 5, 0],
    };

    #[test]
    fn a_sound_fades_in_and_out() {
        let falloff = Falloff::new(&CURVE);
        let at = [0.0, 100.0, 150.0, 200.0, 400.0, 500.0, 800.0, 1000.0, 1250.0, 1625.0, 2000.0, 9000.0];
        let expected = [0.1, 0.1, 0.15, 0.2, 0.8, 1.0, 1.0, 1.0, 0.5, 0.125, 0.0, 0.0];
        for (distance, expected) in at.into_iter().zip(expected) {
            let volume = falloff.volume_at(distance);
            assert!((volume - expected).abs() < 1e-6, "{volume} at {distance}");
        }
        assert_eq!(falloff.reach(), 2000.0);
    }

    #[test]
    fn a_sound_that_is_never_silent_is_heard_far_away() {
        let falloff = Falloff::new(&DistanceCurve { fade_in: [0.0; 2], fade_out_curve: [50, 20, 5, 1], ..CURVE });
        assert_eq!(falloff.reach(), 40_960.0);
        assert_eq!([0.0, 900.0, 2000.0, 30_000.0].map(|distance| falloff.volume_at(distance)), [1.0, 1.0, 0.01, 0.01]);
    }

    /// Where the fade begins and ends at one place, two points have the same distance.
    #[test]
    fn a_fade_without_length_has_no_volume_that_is_not_a_number() {
        let falloff = Falloff::new(&DistanceCurve { fade_in: [0.0; 2], fade_out: [500.0, 500.0], ..CURVE });
        assert!([0.0, 499.0, 500.0, 501.0].iter().all(|&distance| falloff.volume_at(distance).is_finite()));
    }
}
