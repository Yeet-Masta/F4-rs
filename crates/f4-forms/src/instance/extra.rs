//! Changes of single objects that no part makes.
//!
//! Each change is applied after those that came before it, in the order in which they are given. What it multiplies is
//! the number of the form.

use f4_core::random::Random;

use super::{MadeArmor, MadePerson, MadeWeapon, change::Change};
use crate::{Forms, draw::Draw, template::PropertyChange};

/// The rank of a part that is as good as its changes say.
const USUAL_RANK: u8 = 1;

impl<'a> MadeWeapon<'a> {
    /// Changes this weapon.
    pub fn change(&mut self, changes: &[PropertyChange], forms: &'a Forms) {
        let original = Self::without_parts(self.form, forms);
        for change in changes {
            self.apply(&Change::new(change, USUAL_RANK), &original, forms);
        }
    }
}

impl MadeArmor<'_> {
    /// Changes this piece of armor.
    pub fn change(&mut self, changes: &[PropertyChange], forms: &Forms) {
        let original = MadeArmor::without_parts(self.form);
        for change in changes {
            self.apply(&Change::new(change, USUAL_RANK), &original, forms);
        }
    }
}

impl<'a> MadePerson<'a> {
    /// Changes this person. The dice choose what they get from leveled lists.
    pub fn change(&mut self, changes: &[PropertyChange], draw: &Draw<'a>, random: &mut Random) {
        for change in changes {
            self.apply(&Change::new(change, USUAL_RANK), draw, random);
        }
    }
}
