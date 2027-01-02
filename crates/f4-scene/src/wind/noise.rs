//! Random numbers that go over into each other.

use f4_core::random::Random;

/// How many random numbers there are until they repeat.
const COUNT: usize = 256;

/// A curve that goes up and down at random, and through 0 at each whole number. It repeats after 256. Old screens flicker
/// with it.
#[derive(Clone, Debug)]
pub struct Noise {
    /// How steep the curve is at whole numbers.
    slopes: [f32; COUNT],
}

impl Noise {
    /// A new curve.
    pub fn new(dice: &mut Random) -> Self {
        let slopes: [f32; COUNT] = std::array::from_fn(|_| dice.between(-1.0, 1.0));
        let mut order: [usize; COUNT] = std::array::from_fn(|index| index);
        for index in (1..COUNT).rev() {
            order.swap(index, dice.below(COUNT as u32) as usize);
        }
        Self { slopes: order.map(|index| slopes[index]) }
    }

    /// The curve at a place, which has to be above -4096.
    pub fn at(&self, place: f32) -> f32 {
        const BEGIN: f32 = 4096.0;
        let place = place + BEGIN;
        let before = place as i32;
        let part = place - before as f32;
        let slope = |index: i32| self.slopes[index as usize % COUNT];
        let (from, to) = (part * slope(before), (part - 1.0) * slope(before.wrapping_add(1)));
        let cube = part * part * part;
        let fourth = cube * part;
        from + (6.0 * (fourth * part) - 15.0 * fourth + 10.0 * cube) * (to - from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_smooth_and_repeats() {
        let noise = Noise::new(&mut Random::new(5));
        for place in [0.0, 17.0, 255.0] {
            assert_eq!(noise.at(place), 0.0);
        }
        assert_eq!(noise.at(3.25), noise.at(259.25));
        let steps = (0..25_600).map(|step| step as f32 / 100.0);
        assert!(steps.clone().zip(steps.skip(1)).all(|(a, b)| (noise.at(a) - noise.at(b)).abs() < 0.03));
    }
}
