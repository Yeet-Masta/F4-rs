//! Where things are worn and held, asked of any form.

use crate::{
    FormId, FormType, Forms, Link,
    body::slots::base_slots,
    combat::EquipSlot,
    equipment::{Armor, ArmorModel, Weapon},
    light::Light,
    magic::Spell,
    model::SwappedModel,
};

impl Forms {
    /// The base slots that something takes, such as both hands. `instead` is the slot that its parts give it.
    pub fn slots_taken(&self, id: FormId, instead: Option<Link<EquipSlot>>) -> Vec<Link<EquipSlot>> {
        let own = || self.parts(id)?.slot;
        instead.or_else(own).map_or_else(Vec::new, |slot| base_slots(slot, self))
    }

    /// Which of the base slots that something takes is this one. It is the first one as well if the thing takes this very
    /// slot, whatever that is made of, and if it takes none. It is nothing if the thing takes others.
    pub fn place_of_slot(&self, id: FormId, instead: Option<Link<EquipSlot>>, slot: Link<EquipSlot>) -> Option<usize> {
        let own = instead.or_else(|| self.parts(id)?.slot).filter(|&own| self.get(own).is_some());
        match own {
            Some(own) if own != slot => base_slots(own, self).iter().position(|&other| other == slot),
            _ => Some(0),
        }
    }

    /// The number that scripts and conditions have for how something is used: that of the [kind](super::WeaponKind) of a weapon,
    /// 24 for a spell, 25 for armor, 26 for a lamp, and 0 for anything else.
    pub fn use_number(&self, id: FormId) -> u16 {
        match self.type_of(id) {
            Some(Weapon::TAG) => {
                self.weapons.get(id).map_or(0, |weapon| weapon.data.stats.kind.unwrap_or_default() as u16)
            }
            Some(Spell::TAG) => 24,
            Some(Armor::TAG) => 25,
            Some(Light::TAG) => 26,
            _ => 0,
        }
    }

    /// The parts of the body that armor or a model of it covers, a bit for each. Nothing for other forms.
    pub fn body_parts_covered(&self, id: FormId) -> Option<u32> {
        match self.type_of(id)? {
            Armor::TAG => self.armor.get(id).map(|armor| armor.data.body_parts),
            ArmorModel::TAG => self.armor_models.get(id).map(|model| model.data.body_parts),
            _ => None,
        }
    }
}

impl Armor {
    /// What it looks like when it lies around after a man or a woman had it. Without one for women, it is that for men.
    pub fn model(&self, is_female: bool) -> &SwappedModel {
        let [male, female] = &self.models;
        let has_own = female.model.path.as_ref().is_some_and(|path| !path.is_empty());
        if is_female && has_own { female } else { male }
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        FormId, FormType, Link,
        combat::EquipSlot,
        equipment::Weapon,
        made_up::{forms, numbers, record},
    };

    #[test]
    fn a_slot_that_is_missing_is_like_none() {
        let forms = forms(&[
            record(EquipSlot::TAG, 1, &[]),
            record(EquipSlot::TAG, 2, &[]),
            record(Weapon::TAG, 3, &[(b"ETYP", numbers(&[1]))]),
            record(Weapon::TAG, 4, &[(b"ETYP", numbers(&[9]))]),
            record(Weapon::TAG, 5, &[]),
        ]);
        let place = |id, slot| forms.place_of_slot(FormId(id), None, Link::new(FormId(slot)));
        assert_eq!([place(3, 1), place(3, 2)], [Some(0), None]);
        // The original says the first place for what takes no slot.
        assert_eq!([place(4, 1), place(5, 1)], [Some(0); 2]);
    }
}
