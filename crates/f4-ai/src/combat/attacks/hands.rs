//! Taking things into the hands.

use f4_forms::{Link, equipment::WeaponKind};
use f4_world::time::Clock;

use super::{Combatant, Turn};
use crate::combat::{
    controller::KeptKey,
    tree::{Next, outline},
    weapons::{Gun, Shot, Use},
};

/// What belongs into one place of somebody's hands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandContext {
    /// The place.
    pub place: usize,
    /// The item that they want there. Nothing if it should stay empty.
    pub item: Option<KeptKey>,
    /// Whether they have taken it.
    pub is_taken: bool,
}

impl HandContext {
    /// Looks what should be in a place.
    pub(super) fn new(place: usize, who: &impl Combatant) -> Self {
        Self { place, item: who.item_for(place), is_taken: false }
    }

    /// Whether something else should be there by now, or the item that they had taken is gone. Takes that in.
    pub(super) fn has_changed(&mut self, who: &impl Combatant, clock: Clock) -> bool {
        let item = who.item_for(self.place);
        let is_new = item != self.item && who.can_equip(item, self.place, clock);
        let is_gone = || self.is_taken && self.item.is_some_and(|item| !who.is_noted(item));
        if !is_new && !is_gone() {
            return false;
        }
        (self.item, self.is_taken) = (item, false);
        true
    }

    /// Whether it is time to take it.
    pub(super) fn can_take(&self, who: &impl Combatant, clock: Clock) -> bool {
        who.can_equip(self.item, self.place, clock)
    }

    /// Notes that it is there, without doing anything for that.
    pub(super) fn note(&mut self, turn: &mut Turn<'_, impl Combatant>) {
        turn.who.note_equipped(self.item, self.place, turn.clock);
        self.is_taken = true;
    }

    /// What kind of thing it is in this place, as a number of [`outline::item`].
    pub(super) fn role(&self, who: &impl Combatant) -> u32 {
        let item = self.item.and_then(|item| who.item(item));
        let role = item.zip(who.slot_of_place(self.place)).and_then(|(item, slot)| item.role_in(slot, who.forms()));
        role.map_or(outline::item::NONE, |role| role as u32)
    }

    /// What kind of weapon it is, as a number of [`outline::weapon`]. Nothing of these is 0.
    pub(super) fn weapon_kind(&self, who: &impl Combatant) -> u32 {
        let Some(item) = self.item.and_then(|item| who.item(item)) else { return 0 };
        let kind = || who.stats(item.object?)?.kind;
        match &item.usage {
            Use::Far(Gun { shot: Shot::Thrown, .. }) => outline::weapon::THROWN,
            Use::Far(Gun { shot: Shot::Grenade, .. }) => outline::weapon::GRENADE,
            _ => match kind() {
                Some(WeaponKind::Bow) => outline::weapon::BOW,
                Some(WeaponKind::Gun) => outline::weapon::GUN,
                _ => 0,
            },
        }
    }

    /// Takes the item into the hands, if it is not there yet.
    pub(super) fn take(&mut self, turn: &mut Turn<'_, impl Combatant>) -> Next {
        if turn.who.is_attacking(None) || !self.put_in_hands(turn.who) {
            return Next::Fail;
        }
        self.note(turn);
        Next::Stay
    }

    fn put_in_hands(&self, who: &mut impl Combatant) -> bool {
        let Some(item) = self.item.and_then(|item| who.item(item)) else { return false };
        let slot = item.place.slot;
        let wanted = item.object.filter(|object| !who.is_bare_hand(*object));
        if wanted == who.held_in(slot) {
            return true;
        }
        match wanted {
            None => who.lay_down(slot),
            // What is in the other hand already can only be here too if there is another one.
            Some(object) => (!who.notes_object(object) || who.count(object) > 1) && who.take(object, slot),
        }
    }

    /// Gets a spell ready.
    pub(super) fn ready_spell(&mut self, turn: &mut Turn<'_, impl Combatant>) -> Next {
        let item = self.item.and_then(|item| turn.who.item(item));
        if let Some((slot, spell)) = item.and_then(|item| Some((item.place.slot, item.object?)))
            && turn.who.held_in(slot).map(|held| held.form) != Some(spell.form)
        {
            turn.who.ready_spell(Link::new(spell.form.id), slot);
        }
        self.note(turn);
        turn.who.draw();
        Next::Stay
    }
}

/// Waits until somebody has drawn what they took.
pub(super) fn update_taking(turn: &mut Turn<'_, impl Combatant>) -> Next {
    if turn.who.is_equipping() {
        return Next::Stay;
    }
    turn.who.draw();
    update_spell(turn)
}

/// Waits until somebody has raised their hands.
pub(super) fn update_spell(turn: &Turn<'_, impl Combatant>) -> Next {
    if turn.who.has_drawn() { Next::Ascend } else { Next::Stay }
}
