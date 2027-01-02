//! How large references are.

/// How large a reference is, in hundredths of the size of its model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Scale(u16);

impl Default for Scale {
    /// As large as its model.
    fn default() -> Self {
        Self(100)
    }
}

impl Scale {
    /// The smallest and the largest that the game makes something. Records can go beyond both.
    const LIMITS: [u16; 2] = [1, 1000];

    /// So many hundredths, as records have it, without a limit.
    pub fn from_hundredths(hundredths: u16) -> Self {
        Self(hundredths)
    }

    /// The nearest size to so many times that of the model.
    ///
    /// What is far out of range does not become the limit that is nearer: the original only keeps the low half of the
    /// number.
    pub fn from_factor(factor: f32) -> Self {
        // This is where whole numbers end. The original's conversion gives the least one for all that do not fit.
        const END: f32 = 2_147_483_648.0;
        let hundredths = factor * 100.0;
        let whole = if hundredths.abs() < END { hundredths as i32 } else { i32::MIN };
        let rounds_up = hundredths - whole as f32 >= 0.5;
        let [least, most] = Self::LIMITS;
        Self((whole as u16).wrapping_add(rounds_up.into()).clamp(least, most))
    }

    /// How many hundredths of its model's size it has.
    pub fn hundredths(self) -> u16 {
        self.0
    }

    /// How many times as large as its model it is. People also have a height, which belongs to who they are.
    pub fn factor(self) -> f32 {
        f32::from(self.0) * 0.01
    }
}

#[cfg(test)]
mod tests {
    use super::Scale;

    #[test]
    fn sizes_are_rounded_and_limited() {
        let hundredths = |factor| Scale::from_factor(factor).hundredths();
        assert_eq!([0.0, 0.004, 0.5, 1.0, 1.006, 10.0, 11.0].map(hundredths), [1, 1, 50, 100, 101, 1000, 1000]);
        // -100 is 65436 in 16 bits.
        assert_eq!(hundredths(-1.0), 1000);
        // 65536 is 0 in 16 bits.
        assert_eq!(hundredths(655.36), 1);
        assert_eq!([1e30, f32::NAN].map(hundredths), [1, 1]);
    }
}
