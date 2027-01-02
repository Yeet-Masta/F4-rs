//! Which slots for equipment cover which others.
//!
//! A slot without [parents](EquipSlot::parents) is a base slot, such as the right hand. The others are made of them:
//! something for both hands takes both, and something for either hand takes one.

use crate::{Form, Forms, Link, body::BodyPart, body::BodyParts, combat::EquipSlot};

/// Goes through a slot and what it is made of.
///
/// A parent that does not exist is left out. So is one that is made of itself, for which the original never ends.
struct Walk<'a> {
    forms: &'a Forms,
    /// The slots that the walk is in.
    path: Vec<Link<EquipSlot>>,
}

impl<'a> Walk<'a> {
    fn new(forms: &'a Forms) -> Self {
        Self { forms, path: Vec::new() }
    }

    /// Whether `test` is true for a slot or for something that it is made of. What `skips` is true for does not count,
    /// and neither does what that is made of.
    fn any(
        &mut self,
        slot: Link<EquipSlot>,
        test: &mut impl FnMut(&Form<EquipSlot>) -> bool,
        skips: &impl Fn(&Form<EquipSlot>) -> bool,
    ) -> bool {
        let Some(form) = self.forms.get(slot).filter(|_| !self.path.contains(&slot)) else { return false };
        if skips(form) {
            return false;
        }
        if test(form) {
            return true;
        }
        self.path.push(slot);
        let found = form.data.parents.iter().flatten().any(|&parent| self.any(parent, test, skips));
        self.path.pop();
        found
    }

    /// Adds the slots at which the walk ends to `ends`: those without parents, and those for which `ends_at` is true.
    fn ends(&mut self, slot: Link<EquipSlot>, ends_at: &impl Fn(&EquipSlot) -> bool, ends: &mut Vec<Link<EquipSlot>>) {
        let Some(form) = self.forms.get(slot).filter(|_| !self.path.contains(&slot)) else { return };
        let mut parents = form.data.parents.iter().flatten().filter(|parent| self.forms.get(**parent).is_some());
        if ends_at(&form.data) || parents.clone().next().is_none() {
            ends.push(slot);
            return;
        }
        self.path.push(slot);
        parents.by_ref().for_each(|&parent| self.ends(parent, ends_at, ends));
        self.path.pop();
    }
}

/// The base slots that a slot covers, such as both hands. A base slot covers itself.
///
/// One that is there in several ways is there as often.
pub fn base_slots(slot: Link<EquipSlot>, forms: &Forms) -> Vec<Link<EquipSlot>> {
    let mut slots = Vec::new();
    Walk::new(forms).ends(slot, &|_| false, &mut slots);
    slots
}

/// The slots of which something takes one: each hand for what goes into either hand, but one slot for what needs both.
pub fn choices(slot: Link<EquipSlot>, forms: &Forms) -> Vec<Link<EquipSlot>> {
    let mut slots = Vec::new();
    Walk::new(forms).ends(slot, &|slot| slot.uses_all_parents, &mut slots);
    slots
}

/// Whether a slot is `other`, or is made of it.
pub fn uses(slot: Link<EquipSlot>, other: Link<EquipSlot>, forms: &Forms) -> bool {
    Walk::new(forms).any(slot, &mut |form| form.id == other.id, &|_| false)
}

/// Whether a slot is `other`, or cannot do without it.
///
/// Some slots take their parents only if these are free, such as the shield of a robot that has no left hand.
/// `has_optional_parents` says which ones do. The original then does not ask whether the slot itself is `other`.
pub fn needs(
    slot: Link<EquipSlot>,
    other: Link<EquipSlot>,
    forms: &Forms,
    has_optional_parents: impl Fn(Link<EquipSlot>) -> bool,
) -> bool {
    Walk::new(forms).any(slot, &mut |form| form.id == other.id, &|form| has_optional_parents(Link::new(form.id)))
}

/// Whether things in two slots cannot be equipped together: one slot uses the other, or something that `slot` is made
/// of.
///
/// This is not the same in both directions. For slots that only share a parent, it is true.
pub fn conflict(slot: Link<EquipSlot>, other: Link<EquipSlot>, forms: &Forms) -> bool {
    Walk::new(forms).any(slot, &mut |form| uses(other, Link::new(form.id), forms), &|_| false)
}

/// Whether a slot is for items that are held, such as weapons.
///
/// Records say this of base slots, which `is_marked` tells. Other slots are if one of their base slots is.
pub fn is_for_items(slot: Link<EquipSlot>, forms: &Forms, is_marked: impl Fn(Link<EquipSlot>) -> bool) -> bool {
    base_slots(slot, forms).into_iter().any(is_marked)
}

impl BodyParts {
    /// The part that holds things in a slot: the one whose condition belongs to the first base slot.
    pub fn part_for_slot(&self, slot: Link<EquipSlot>, forms: &Forms) -> Option<&BodyPart> {
        let first = *base_slots(slot, forms).first()?;
        let condition = forms.get(first)?.data.condition.filter(|condition| forms.get(*condition).is_some())?;
        self.part_with_condition(condition)
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        FormId, FormType, Forms, Link,
        combat::EquipSlot,
        made_up::{forms, numbers, record},
    };

    use super::{base_slots, choices, conflict, is_for_items, needs, uses};

    const RIGHT: u32 = 1;
    const LEFT: u32 = 2;
    const BOTH: u32 = 3;
    const EITHER: u32 = 4;
    const SHIELD: u32 = 5;
    const LOOP: u32 = 6;
    const GONE: u32 = 99;

    fn slots() -> Forms {
        let slot = |id, parents: &[u32], flags: u32| {
            let fields = [(b"PNAM", numbers(parents)), (b"DATA", numbers(&[flags]))];
            record(EquipSlot::TAG, id, if parents.is_empty() { &fields[1..] } else { &fields })
        };
        forms(&[
            slot(RIGHT, &[], 4),
            slot(LEFT, &[], 4),
            slot(BOTH, &[RIGHT, LEFT], 1),
            slot(EITHER, &[RIGHT, LEFT], 0),
            slot(SHIELD, &[LEFT, GONE], 1),
            slot(LOOP, &[RIGHT, LOOP], 0),
        ])
    }

    fn link(id: u32) -> Link<EquipSlot> {
        Link::new(FormId(id))
    }

    #[test]
    fn hands_are_taken_together_or_one_by_one() {
        let forms = slots();
        let ids = |slots: Vec<Link<EquipSlot>>| slots.into_iter().map(|slot| slot.id.0).collect::<Vec<_>>();
        assert_eq!(ids(base_slots(link(BOTH), &forms)), [RIGHT, LEFT]);
        assert_eq!(ids(choices(link(BOTH), &forms)), [BOTH]);
        assert_eq!(ids(choices(link(EITHER), &forms)), [RIGHT, LEFT]);
        assert_eq!(ids(base_slots(link(SHIELD), &forms)), [LEFT]);
        assert!(base_slots(link(GONE), &forms).is_empty());
    }

    #[test]
    fn slots_conflict_over_the_hands() {
        let forms = slots();
        assert!(uses(link(BOTH), link(LEFT), &forms) && !uses(link(LEFT), link(BOTH), &forms));
        assert!(conflict(link(SHIELD), link(BOTH), &forms) && conflict(link(LEFT), link(SHIELD), &forms));
        assert!(!conflict(link(SHIELD), link(RIGHT), &forms));
        let is_optional = |slot| slot == link(BOTH);
        assert!(
            !needs(link(BOTH), link(LEFT), &forms, is_optional) && needs(link(SHIELD), link(LEFT), &forms, is_optional)
        );
        assert!(is_for_items(link(SHIELD), &forms, |slot| slot == link(LEFT)));
        assert!(!is_for_items(link(SHIELD), &forms, |slot| slot == link(RIGHT)));
    }

    /// The original never ends for a slot that is made of itself.
    #[test]
    fn a_slot_made_of_itself_ends() {
        let forms = slots();
        assert_eq!(base_slots(link(LOOP), &forms), [link(RIGHT)]);
        assert!(!uses(link(LOOP), link(LEFT), &forms) && conflict(link(LOOP), link(BOTH), &forms));
    }
}
