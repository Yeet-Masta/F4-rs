//! Walls that somebody makes with a spell.

use f4_core::settings::settings;

settings! {
    /// How walls are put together.
    pub struct Barriers {
        /// How many units are between the middles of two pieces.
        spacing: f32 = Game("fMagicBarrierSpacing", 25.0),
    }
}

impl Barriers {
    /// How far to the right each piece of a wall is, which all have the same model. The first one is in the middle, and
    /// the others follow on both sides, the left one first, until the wall is `width` units wide.
    pub fn pieces(&self, width: f32) -> impl Iterator<Item = f32> {
        /// More than any spell makes: the original goes on without an end if the setting is 0.
        const MOST: u32 = 10_000;

        let spacing = self.spacing;
        let mut reach = 0.0;
        (0..MOST)
            .take_while(move |&index| {
                if index > 0 {
                    reach += spacing;
                }
                index == 0 || (spacing > 0.0 && reach < width)
            })
            .map(move |index| {
                let steps = index.div_ceil(2) as f32;
                if index % 2 == 1 { -spacing * steps } else { spacing * steps }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::Barriers;

    #[test]
    fn walls_grow_to_both_sides() {
        let walls = Barriers { spacing: 10.0 };
        assert_eq!(walls.pieces(35.0).collect::<Vec<_>>(), [0.0, -10.0, 10.0, -20.0]);
        assert_eq!(walls.pieces(0.0).collect::<Vec<_>>(), [0.0]);
        assert_eq!(Barriers { spacing: 0.0 }.pieces(35.0).count(), 1);
    }
}
