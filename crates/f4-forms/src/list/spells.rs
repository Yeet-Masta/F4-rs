//! Spells that people of a kind get while the game runs.

use crate::{Any, FormType, Forms, Link, leveled::LeveledSpell, person::Person};

impl Person {
    /// Adds a spell or a leveled list of spells to what everybody with this base has, and says whether it was added.
    ///
    /// Nothing is added twice. The player gets no leveled lists.
    pub fn teach(&mut self, spell: Link<Any>, is_player: bool, forms: &Forms) -> bool {
        let is_list = forms.type_of(spell.id) == Some(LeveledSpell::TAG);
        if self.spells.contains(&Some(spell)) || is_list && is_player {
            return false;
        }
        self.spells.push(Some(spell));
        true
    }
}
