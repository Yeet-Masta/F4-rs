//! More questions about references, and changes of what only some of them have.

use f4_formats::plugin::Tag;
use f4_forms::{
    Any, FormType, Forms, Link, acoustics::AcousticSpace, added::can_be_in, furnishing::Container,
    leveled::LeveledItem, person::Person, placed::Radio, sound::PlacedSound,
};
use f4_save::ReferenceChanges;

use super::{Reference, ReferenceKey, References};

/// As what light treats a thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lit {
    /// A part of the place, such as a wall, a door or a switch.
    Building,
    /// A container, furniture or a terminal.
    Furnishing,
    /// Somebody.
    Person,
    /// A weapon, armor or ammunition.
    Gear,
    /// Another thing that one can take.
    Item,
    /// Something else.
    Other,
}

impl Lit {
    /// As what light treats things whose base has this type.
    pub fn of(base: Tag) -> Self {
        match &base.0 {
            b"ACTI" | b"DOOR" | b"STAT" | b"SCOL" => Self::Building,
            b"CONT" | b"FURN" | b"TERM" => Self::Furnishing,
            b"NPC_" => Self::Person,
            b"ARMO" | b"WEAP" | b"AMMO" => Self::Gear,
            b"INGR" | b"MISC" | b"KEYM" | b"COBJ" => Self::Item,
            _ => Self::Other,
        }
    }
}

impl References {
    /// Whether something is outside, in a world. What was deleted is nowhere.
    pub fn is_outside(&self, key: ReferenceKey, forms: &Forms) -> bool {
        const DELETED: u32 = 1 << 5;
        /// What nothing is known about but that such things do not count.
        const IGNORED: u32 = 1 << 14;
        let place = self.get(key).filter(|place| place.flags & (DELETED | IGNORED) == 0);
        let cell = place.and_then(|reference| forms.get(reference.cell?));
        cell.is_some_and(|cell| !cell.data.is_room() && cell.data.world.is_some())
    }

    /// How much the enchantment of a thing can still do: as much as it says itself, or as much as a new one.
    pub fn charge(&self, key: ReferenceKey, forms: &Forms) -> f32 {
        /// This stands for a new one too.
        const NEW: f32 = -1.0;
        let own = self.extra.items.get(key).and_then(|item| item.charge);
        own.filter(|&charge| charge != NEW).unwrap_or_else(|| f32::from(self.full_charge(key, forms)))
    }

    /// Leaves it so much that the enchantment can do. Nothing happens to what cannot be enchanted.
    pub fn set_charge(&mut self, key: ReferenceKey, charge: f32, forms: &Forms) {
        if self.enchantable(key, forms).is_some() {
            let full = f32::from(self.full_charge(key, forms));
            self.set_own(key, charge, full, |item| &mut item.charge);
        }
    }

    /// How much the enchantment of a new one can do. That of its base counts before its own one.
    fn full_charge(&self, key: ReferenceKey, forms: &Forms) -> u16 {
        let of_base = self.enchantable(key, forms).filter(|&charge| charge != 0);
        let own = || self.extra.items.get(key)?.enchantment.map(|(_, charge)| charge);
        of_base.or_else(own).unwrap_or(0)
    }

    /// How much the enchantment of the base can do, if such things can have one.
    fn enchantable(&self, key: ReferenceKey, forms: &Forms) -> Option<u16> {
        let base = self.get(key)?.base?.id;
        let weapon = forms.weapons.get(base).map(|weapon| &weapon.data.equipment);
        let equipment = weapon.or_else(|| forms.armor.get(base).map(|armor| &armor.data.equipment));
        equipment.map(|equipment| equipment.enchantment_amount).or_else(|| forms.explosions.get(base).map(|_| 0))
    }

    /// For how many more seconds something burns. Nothing for what is no light, and -1 for what burns for ever.
    pub fn time_left(&self, key: ReferenceKey, forms: &Forms) -> Option<f32> {
        let full = self.burning_time(key, forms)?;
        Some(self.extra.items.get(key).and_then(|item| item.time_left).unwrap_or(full))
    }

    /// Lets a light burn for so many more seconds.
    pub fn set_time_left(&mut self, key: ReferenceKey, seconds: f32, forms: &Forms) {
        if let Some(full) = self.burning_time(key, forms) {
            self.set_own(key, seconds, full, |item| &mut item.time_left);
        }
    }

    fn burning_time(&self, key: ReferenceKey, forms: &Forms) -> Option<f32> {
        Some(forms.lights.get(self.get(key)?.base?.id)?.data.time as f32)
    }

    /// Notes a number that only some items have of their own. One that is as in a new item is forgotten.
    fn set_own(
        &mut self,
        key: ReferenceKey,
        value: f32,
        of_new: f32,
        part: impl Fn(&mut crate::item::Item) -> &mut Option<f32>,
    ) {
        let own = (value != of_new).then_some(value);
        if let Some(item) = self.extra.items.get_mut(key) {
            *part(item) = own;
        } else if own.is_some()
            && self.get(key).is_some()
            && let Some(entry) = self.extra.items.entry(key)
        {
            *part(entry.or_default()) = own;
        }
    }

    /// Lets members of the faction that owns something use it from this rank on. With nothing, it does not say so.
    ///
    /// Of two doors, only this one has a rank then.
    pub fn set_owner_rank(&mut self, key: ReferenceKey, rank: Option<i32>) {
        for (key, rank) in [(Some(key), rank), (self.other_door(key), None)] {
            let Some((key, reference)) = key.and_then(|key| Some((key, self.get_mut(key)?))) else { continue };
            reference.changes |= ReferenceChanges::OWNER;
            if let Some(ownership) = self.extra.ownerships.get_mut(key) {
                ownership.rank = rank;
            } else if let Some(entry) = self.extra.ownerships.entry(key).filter(|_| rank.is_some()) {
                entry.or_default().rank = rank;
            }
        }
    }

    /// Says from which container an item comes that the game put into the world. Nothing happens to what cannot be in
    /// one, and what is no container counts as none.
    pub fn set_spawn_container(&mut self, key: ReferenceKey, container: Option<ReferenceKey>, forms: &Forms) {
        if self.kind(key, forms).is_some_and(|kind| can_be_in(kind, LeveledItem::TAG)) {
            let container = container.filter(|&container| {
                self.kind(container, forms).is_some_and(|kind| [Container::TAG, Person::TAG].contains(&kind))
            });
            let container = container.and_then(|container| self.get(container)).map(Reference::id);
            self.extra.set_link(key, container.map(Link::new), |extra| &mut extra.spawn_containers);
        }
    }

    /// Lets a marker for sounds belong to the place of another thing, which says what it sounds like there. Nothing
    /// happens to other things.
    pub fn set_acoustic_parent(&mut self, key: ReferenceKey, parent: Option<ReferenceKey>, forms: &Forms) {
        if self.kind(key, forms) == Some(PlacedSound::TAG) {
            let parent = parent.filter(|&parent| self.kind(parent, forms) == Some(AcousticSpace::TAG));
            let parent = parent.and_then(|parent| self.get(parent)).map(Reference::id);
            self.extra.set_link(key, parent.map(Link::new), |extra| &mut extra.acoustic_parents);
        }
    }

    /// The type of the base of a thing.
    fn kind(&self, key: ReferenceKey, forms: &Forms) -> Option<Tag> {
        forms.type_of(self.get(key)?.base?.id)
    }

    /// What a thing sends as a radio station, to change it. It becomes one, without a place on the dial.
    pub fn station_mut(&mut self, key: ReferenceKey) -> Option<&mut Radio> {
        self.get(key)?;
        Some(self.extra.stations.entry(key)?.or_default())
    }
}

impl crate::Extra {
    /// Notes what something belongs to, or that it belongs to nothing.
    fn set_link(
        &mut self,
        key: ReferenceKey,
        link: Option<Link<Any>>,
        table: impl Fn(&mut Self) -> &mut slotmap::SecondaryMap<ReferenceKey, Link<Any>>,
    ) {
        match link {
            Some(link) => table(self).insert(key, link),
            None => table(self).remove(key),
        };
    }
}
