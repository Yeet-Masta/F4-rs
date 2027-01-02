//! Which of the places where somebody can hold things an item takes.

use bitflags::bitflags;
use f4_forms::{Forms, Link, body::slots::base_slots, combat::EquipSlot};

bitflags! {
    /// Some of the [places](super::Wielder::slots) where somebody can hold things, by their order.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Slots: u16 {
        const _ = !0;
    }
}

impl Slots {
    /// The place with a number. Only the first 16 count, as in saves.
    pub fn at(place: usize) -> Self {
        u32::try_from(place)
            .ok()
            .and_then(|place| 1_u16.checked_shl(place))
            .map_or(Self::empty(), Self::from_bits_retain)
    }
}

/// Where an item is held.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    /// The slot. Nothing if it does not exist any more.
    pub slot: Option<Link<EquipSlot>>,
    /// All that it takes.
    pub used: Slots,
    /// Those of them that have to be healthy. If none has to, one that is left is enough.
    pub required: Slots,
}

/// The places where somebody can hold things.
#[derive(Clone, Copy, Debug)]
pub struct Hands<'a> {
    /// The slots of their race, in its order.
    pub slots: &'a [Link<EquipSlot>],
    /// The slots that can do without what they are made of.
    pub optional: &'a [Link<EquipSlot>],
    /// All forms.
    pub forms: &'a Forms,
}

/// A slot that is made of itself would never end. No slot of the game goes deeper than this.
const DEEPEST: u32 = 16;

impl Hands<'_> {
    /// Whether somebody has a slot, or what it is made of.
    pub fn have(&self, slot: Link<EquipSlot>) -> bool {
        self.have_within(slot, DEEPEST)
    }

    fn have_within(&self, slot: Link<EquipSlot>, depth: u32) -> bool {
        let Some(form) = self.forms.get(slot).filter(|_| depth > 0) else { return false };
        let mut parents = self.parents(slot).peekable();
        if parents.peek().is_none() {
            return self.slots.contains(&slot);
        }
        let mut has = |parent| self.have_within(parent, depth - 1);
        if form.data.uses_all_parents { parents.all(&mut has) } else { parents.any(&mut has) }
    }

    /// What something in a slot takes.
    pub fn place(&self, slot: Link<EquipSlot>) -> Place {
        self.place_within(slot, DEEPEST)
    }

    fn place_within(&self, slot: Link<EquipSlot>, depth: u32) -> Place {
        let mut place = Place { slot: Some(slot), ..Place::default() };
        if depth == 0 {
            return place;
        }
        let mut parents = self.parents(slot).peekable();
        if parents.peek().is_none() {
            let own = self.slots.iter().position(|&other| other == slot).map_or(Slots::empty(), Slots::at);
            return Place { used: own, required: own, ..place };
        }
        for parent in parents {
            let part = self.place_within(parent, depth - 1);
            place.used |= part.used;
            if !self.optional.contains(&slot) {
                place.required |= part.required;
            }
        }
        place
    }

    /// The slots of which something takes one: itself, or each that it is made of if one of them is enough.
    pub fn choices(&self, slot: Link<EquipSlot>) -> Vec<Link<EquipSlot>> {
        let mut choices = Vec::new();
        self.add_choices(slot, DEEPEST, &mut choices);
        choices
    }

    fn add_choices(&self, slot: Link<EquipSlot>, depth: u32, choices: &mut Vec<Link<EquipSlot>>) {
        let Some(form) = self.forms.get(slot).filter(|_| depth > 0) else { return };
        if form.data.uses_all_parents || self.parents(slot).count() <= 1 {
            choices.push(slot);
        } else {
            self.parents(slot).for_each(|parent| self.add_choices(parent, depth - 1, choices));
        }
    }

    /// Whether something can be held while only the `healthy` slots are left.
    pub fn can_hold(&self, place: &Place, healthy: Slots) -> bool {
        if place.required.is_empty() {
            place.used.intersects(healthy) || place.slot.is_some_and(|slot| base_slots(slot, self.forms).len() == 1)
        } else {
            healthy.contains(place.required)
        }
    }

    /// Whether something in a slot takes all that the slot is made of.
    pub fn needs_all(&self, slot: Link<EquipSlot>) -> bool {
        self.forms.get(slot).is_some_and(|form| form.data.uses_all_parents)
    }

    /// Whether a slot is one of the base slots, such as the right hand.
    pub fn is_base(&self, slot: Link<EquipSlot>) -> bool {
        self.parents(slot).next().is_none()
    }

    fn parents(&self, slot: Link<EquipSlot>) -> impl Iterator<Item = Link<EquipSlot>> {
        let form = self.forms.get(slot);
        let parents = form.into_iter().flat_map(|form| form.data.parents.iter().flatten().copied());
        parents.filter(|parent| self.forms.get(*parent).is_some())
    }
}
