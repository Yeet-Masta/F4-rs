//! Which parts of skin, clothes and armor are shown for what somebody wears.

use super::segments::{ShownSegments, Slot};

/// What decides about the parts of a shape that somebody wears. Skin counts as worn too.
#[derive(Clone, Copy, Debug)]
pub struct Outfit<'a> {
    /// The model that is worn at each place of the body, by the path of its file. Places are counted from 0.
    pub models: [Option<&'a str>; 32],
    /// The place for the Pip-Boy, if there is one on this kind of body.
    pub pip_boy: Option<u32>,
    /// Whether a Pip-Boy is worn there.
    pub has_pip_boy: bool,
    /// For the arms that players see of themselves: the places that are shown, as bits.
    pub first_person: Option<u32>,
}

impl Outfit<'_> {
    /// Hides what is covered by something else from a shape that is worn at a place, and what belongs to a lost limb.
    ///
    /// Gore is hidden too: who calls this shows that of crippled limbs again. `is_lost` says whether the limb of a
    /// segment is off.
    pub fn dress(&self, shape: &mut ShownSegments, place: u32, is_lost: impl Fn(usize) -> bool) {
        for segment in 0..shape.len() {
            let slots: Vec<_> = shape.slots(segment).collect();
            for (part, &slot) in slots.iter().enumerate() {
                let is_shown = match slot.place() {
                    Some(own) => self.shows(own, place) && !is_lost(segment),
                    None if slot.is_gore() => false,
                    None => continue,
                };
                set_shown(shape, segment, part, is_shown);
            }
            let with_pip_boy = |at| slots.iter().position(|&slot| slot == Slot::with_pip_boy_at(at));
            if let Some(part) = self.pip_boy.and_then(with_pip_boy) {
                set_shown(shape, segment, part, self.has_pip_boy);
            }
        }
    }

    /// Whether a part for the place `own` is shown, if it is of a shape that is worn at `place`.
    fn shows(&self, own: u32, place: u32) -> bool {
        if self.pip_boy == Some(own) {
            return !self.has_pip_boy;
        }
        if self.first_person.is_some_and(|places| places >> own & 1 == 0) {
            return false;
        }
        let model = |place: u32| self.models.get(place as usize).copied().flatten();
        own == place || model(own).zip(model(place)).is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
    }
}

fn set_shown(shape: &mut ShownSegments, segment: usize, part: usize, is_shown: bool) {
    if is_shown {
        shape.show_part(segment, part);
    } else {
        shape.hide_part(segment, part);
    }
}

#[cfg(test)]
#[expect(clippy::single_range_in_vec_init, reason = "a list of ranges can have one")]
mod tests {
    use super::Outfit;
    use crate::limbs::segments::{
        ShownSegments,
        tests::{body, segments},
    };

    const NAKED: Outfit<'_> = Outfit { models: [None; 32], pip_boy: None, has_pip_boy: false, first_person: None };
    /// Places for hair and for the body.
    const HAIR: u32 = 0;
    const BODY: u32 = 3;

    fn dressed(outfit: &Outfit<'_>, place: u32, lost: Option<usize>) -> Vec<std::ops::Range<usize>> {
        let mut shape = body();
        outfit.dress(&mut shape, place, |segment| lost == Some(segment));
        shape.ranges()
    }

    #[test]
    fn skin_shows_where_it_is_worn() {
        assert_eq!(dressed(&NAKED, BODY, None), [12..32]);
        assert_eq!(dressed(&NAKED, HAIR, None), [0..10]);
        assert_eq!(dressed(&NAKED, BODY, Some(1)), []);
        // A suit with a hood is one model at two places.
        let mut suit = NAKED;
        suit.models[HAIR as usize] = Some(r"Clothes\Suit.nif");
        suit.models[BODY as usize] = Some(r"clothes\suit.nif");
        assert_eq!(dressed(&suit, BODY, None), [0..10, 12..32]);
        // One does not see the own hair.
        let first_person = Outfit { first_person: Some(1 << BODY), ..suit };
        assert_eq!(dressed(&first_person, BODY, None), [12..32]);
    }

    #[test]
    fn a_pip_boy_has_its_own_hole() {
        const PIP_BOY: u32 = 30;
        let arm = ShownSegments::new(&segments(&[&[(33, 5, &[]), (60, 2, &[]), (160, 3, &[])]]), 10);
        let shown = |has_pip_boy| {
            let mut arm = arm.clone();
            Outfit { pip_boy: Some(PIP_BOY), has_pip_boy, ..NAKED }.dress(&mut arm, BODY, |_| false);
            arm.ranges()
        };
        assert_eq!(shown(false), [0..7]);
        assert_eq!(shown(true), [0..5, 7..10]);
    }
}
