//! What the picture says about who can be seen, from counting pixels.
//!
//! The renderer draws something twice, without what is in front of it and with that, and counts the pixels of both.

/// The pixels of something in the picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pixels {
    /// How many there would be if nothing were in front of it.
    pub all: u32,
    /// How many there are.
    pub seen: u32,
}

impl Pixels {
    /// Whether one sees enough of somebody to choose them as a target.
    fn show_somebody(self) -> bool {
        const ENOUGH: f32 = 0.1;
        self.seen as f32 > self.all as f32 * ENOUGH
    }

    /// Whether the player sees somebody who could be a target. `is_free` says whether nothing solid is between them and the
    /// camera, as far as that is known. From far away only this counts, as a few pixels say nothing then.
    pub fn show_target(self, is_free: Option<bool>, is_far: bool) -> bool {
        match is_free {
            Some(is_free) if is_far => is_free,
            _ => self.show_somebody() || is_free == Some(true),
        }
    }

    /// Which share of a part one sees, from 0 to 1.
    pub fn share(self) -> f32 {
        if self.all == 0 { 0.0 } else { (self.seen as f32 / self.all as f32).min(1.0) }
    }
}

#[cfg(test)]
mod tests {
    use super::Pixels;

    #[test]
    fn a_tenth_is_not_enough() {
        assert!(!Pixels { all: 100, seen: 10 }.show_somebody());
        assert!(Pixels { all: 100, seen: 11 }.show_somebody());
    }

    #[test]
    fn only_a_free_line_counts_from_far_away() {
        let pixels = Pixels { all: 100, seen: 90 };
        let hidden = Pixels { all: 100, seen: 0 };
        assert!(pixels.show_target(Some(false), false) && !pixels.show_target(Some(false), true));
        assert!(hidden.show_target(Some(true), false) && hidden.show_target(Some(true), true));
        assert!(pixels.show_target(None, true) && !hidden.show_target(None, false));
    }

    #[test]
    fn nothing_has_no_share() {
        let shares = [[0, 0], [0, 7], [8, 2], [8, 9]].map(|[all, seen]| Pixels { all, seen }.share());
        assert_eq!(shares, [0.0, 0.0, 0.25, 1.0]);
    }
}
