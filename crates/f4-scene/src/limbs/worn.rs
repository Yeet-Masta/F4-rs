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
