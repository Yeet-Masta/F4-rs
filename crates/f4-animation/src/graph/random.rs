//! Dice of graphs.

/// A simple source of numbers that look random.
#[derive(Clone, Debug)]
pub(super) struct Dice(u32);

impl Dice {
    /// The same seed always gives the same numbers.
    pub fn new(seed: u32) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(0x19660d).wrapping_add(0x3c6e_f35f);
        self.0
    }

    /// A number from 0 to 1.
    pub fn part(&mut self) -> f32 {
        const LARGEST: f32 = 4_294_967_296.0;
        self.next() as f32 / LARGEST
    }

    /// A number between two others.
    pub fn between(&mut self, low: f32, high: f32) -> f32 {
        low + self.part() * (high - low)
    }

    /// A whole number below `count`, which must not be 0.
    pub fn below(&mut self, count: u32) -> u32 {
        /// The lower bits repeat too soon.
        const WEAK_BITS: u32 = 13;
        (self.next() >> WEAK_BITS) % count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_follow_from_the_seed() {
        let expected = 1321_u64 * 1_664_525 + 1_013_904_223;
        assert_eq!(u64::from(Dice::new(1321).next()), expected % (1 << 32));
        // The first number is 1,015,568,748, of which 13 bits are left out: 123,970.
        assert_eq!(Dice::new(1).below(1000), 970);
        let mut dice = Dice::new(1);
        assert!((0..1000).map(|_| dice.between(2.0, 3.0)).all(|number| (2.0..=3.0).contains(&number)));
        assert!((0..1000).map(|_| dice.below(5)).all(|number| number < 5));
    }
}
