//! Things as a menu lists them.
//!
//! - [`list`] makes the entries: which stacks count as one, which are shown, and where each new one goes.
//! - [`order`] says which of two comes first.
//! - [`shown`] is what the movie gets of an entry for its line in the list.
//! - [`card`] is the card that says what a thing is worth and does, compared with what the player wears.
//!
//! A menu sees each stack as a [`Thing`]. What the player makes of it, with their values and perks, comes from a
//! [`Judge`], as this crate does not know the rules of the game.

pub mod card;
pub mod extra;
pub mod extra_worn;
pub mod figures;
pub mod list;
pub mod order;
pub mod shown;
#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
mod tests;

use std::borrow::Cow;

use bitflags::bitflags;
use f4_core::name::Name;
use f4_forms::{
    Form, FormId, Forms, Link,
    actor_value::ActorValue,
    combat::DamageType,
    component::Component,
    equipment::{Ammo, Armor, Weapon},
    instance::{Assembly, MadeArmor, MadeWeapon},
    item::{Book, Holotape, Key, MiscItem},
    keyword::Keyword,
    light::Light,
    magic::{AppliedEffect, Enchantment, Ingestible, Ingredient, MagicEffect},
    part::Part,
    store::Stored,
};
use f4_world::item::Item;

/// The form of a thing that a menu can list.
#[derive(Clone, Copy, Debug)]
pub enum Object<'a> {
    /// Bullets and other ammunition.
    Ammo(&'a Form<Ammo>),
    /// Clothes and armor.
    Armor(&'a Form<Armor>),
    /// Something to read.
    Book(&'a Form<Book>),
    /// A tape.
    Holotape(&'a Form<Holotape>),
    /// Food, drinks and drugs.
    Ingestible(&'a Form<Ingestible>),
    /// An ingredient.
    Ingredient(&'a Form<Ingredient>),
    /// A key.
    Key(&'a Form<Key>),
    /// A lamp or a torch.
    Light(&'a Form<Light>),
    /// Junk, loose parts and caps.
    Misc(&'a Form<MiscItem>),
    /// A weapon.
    Weapon(&'a Form<Weapon>),
}

/// Does the same with the form of whatever it is.
macro_rules! of_any {
    ($object:expr, $form:ident => $result:expr) => {
        match $object {
            Object::Ammo($form) => $result,
            Object::Armor($form) => $result,
            Object::Book($form) => $result,
            Object::Holotape($form) => $result,
            Object::Ingestible($form) => $result,
            Object::Ingredient($form) => $result,
            Object::Key($form) => $result,
            Object::Light($form) => $result,
            Object::Misc($form) => $result,
            Object::Weapon($form) => $result,
        }
    };
}

impl<'a> Object<'a> {
    /// The form with this number, if somebody can carry such a thing.
    pub fn find(forms: &'a Forms, id: FormId) -> Option<Self> {
        None.or_else(|| forms.misc_items.get(id).map(Self::Misc))
            .or_else(|| forms.ammo.get(id).map(Self::Ammo))
            .or_else(|| forms.armor.get(id).map(Self::Armor))
            .or_else(|| forms.weapons.get(id).map(Self::Weapon))
            .or_else(|| forms.ingestibles.get(id).map(Self::Ingestible))
            .or_else(|| forms.books.get(id).map(Self::Book))
            .or_else(|| forms.holotapes.get(id).map(Self::Holotape))
            .or_else(|| forms.keys.get(id).map(Self::Key))
            .or_else(|| forms.ingredients.get(id).map(Self::Ingredient))
            .or_else(|| forms.lights.get(id).map(Self::Light))
    }

    /// The number of the form.
    pub fn id(self) -> FormId {
        of_any!(self, form => form.id)
    }

    /// The name in the form. It is empty if there is none.
    pub fn title(self) -> &'a str {
        let title = match self {
            Self::Ammo(form) => &form.data.item.title,
            Self::Armor(form) => &form.data.equipment.title,
            Self::Book(form) => &form.data.item.title,
            Self::Holotape(form) => &form.data.title,
            Self::Ingestible(form) => &form.data.magic.title,
            Self::Ingredient(form) => &form.data.magic.title,
            Self::Key(form) => &form.data.0.item.title,
            Self::Light(form) => &form.data.title,
            Self::Misc(form) => &form.data.item.title,
            Self::Weapon(form) => &form.data.equipment.title,
        };
        title.as_deref().unwrap_or_default()
    }

    /// The labels in the form.
    pub fn labels(self) -> &'a [Link<Keyword>] {
        match self {
            Self::Ammo(form) => &form.data.item.keywords.0,
            Self::Armor(form) => &form.data.equipment.keywords.0,
            Self::Book(form) => &form.data.item.keywords.0,
            Self::Holotape(_) => &[],
            Self::Ingestible(form) => &form.data.magic.keywords.0,
            Self::Ingredient(form) => &form.data.magic.keywords.0,
            Self::Key(form) => &form.data.0.item.keywords.0,
            Self::Light(form) => &form.data.keywords.0,
            Self::Misc(form) => &form.data.item.keywords.0,
            Self::Weapon(form) => &form.data.equipment.keywords.0,
        }
    }

    /// The flags of the record.
    fn flags(self) -> u32 {
        of_any!(self, form => form.flags)
    }

    /// The parts of the body that armor is on, a bit for each.
    fn body_parts(self) -> u32 {
        if let Self::Armor(form) = self { form.data.body_parts } else { 0 }
    }

    /// Whether it is worn below armor.
    pub fn is_underwear(self) -> bool {
        /// The torso, arms and legs, without what is worn over them.
        const UNDER_ARMOR: u32 = 0b1_1111 << 6;
        self.body_parts() & UNDER_ARMOR != 0
    }

    /// Whether these are caps.
    pub fn is_money(self) -> bool {
        const CAPS: FormId = FormId(0xf);
        self.id() == CAPS
    }

    /// What junk is made of. Nothing else has any.
    pub fn components(self) -> &'a [(Link<Component>, u32)] {
        if let Self::Misc(form) = self { &form.data.components } else { &[] }
    }
}

bitflags! {
    /// Where a thing is worn or held, among the places that its kind has.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Worn: u8 {
        /// The first place. Most things have only this one.
        const FIRST = 1;
        /// The second place.
        const SECOND = 1 << 1;
        /// The third place.
        const THIRD = 1 << 2;
    }
}

/// A stack of things that are alike, with what a menu wants to know of it.
#[derive(Clone, Debug)]
pub struct Thing<'a> {
    /// The form.
    pub object: Object<'a>,
    /// Its place among the stacks of the same form, from 0.
    pub stack: u16,
    /// How many there are.
    pub count: u32,
    /// Health, name and the like.
    pub item: &'a Item,
    /// The parts.
    pub assembly: Option<&'a Assembly>,
    /// Where it is worn.
    pub worn: Worn,
    /// Whether it was taken off only for now.
    pub is_worn_again: bool,
    /// Whether it is only there as long as the menu is open.
    pub is_temporary: bool,
    /// Whether a quest needs it.
    pub is_needed_by_quest: bool,
    /// Whether a name in a quest keeps it from being stolen out of pockets, by its flag `1 << 21`.
    pub is_safe_from_thieves: bool,
    /// Whether it is kept for a single thing that is in the world too, and is not to be used up.
    pub has_reference: bool,
    /// Whether it is a loose part of a weapon or armor, as some part names it. Its own form does not say so.
    pub is_loose_part: bool,
    /// The name that the player sees.
    pub name: Cow<'a, str>,
    /// What one of them weighs.
    pub weight: f32,
    /// What one of them weighs for the player, who carries some things without effort.
    pub load: f32,
    /// What one of them costs, in caps.
    pub price: i32,
}

impl<'a> Thing<'a> {
    /// Whether somebody wears or holds it.
    pub fn is_worn(&self) -> bool {
        !self.worn.is_empty()
    }

    /// Whether it is a favorite of the player, with a key or without.
    pub fn is_favorite(&self) -> bool {
        self.item.favorite_key.is_some()
    }

    /// The weapon with its parts, if it is one.
    pub fn weapon(&self, forms: &'a Forms) -> Option<MadeWeapon<'a>> {
        let Object::Weapon(form) = self.object else { return None };
        Some(MadeWeapon::new(form, self.assembly.unwrap_or(&Assembly::default()), forms))
    }

    /// The armor with its parts, if it is some.
    pub fn armor(&self, forms: &'a Forms) -> Option<MadeArmor<'a>> {
        let Object::Armor(form) = self.object else { return None };
        Some(MadeArmor::new(form, self.assembly.unwrap_or(&Assembly::default()), forms))
    }

    /// Whether it has a label, from its form or from a part.
    pub fn has_label(&self, label: Option<Link<Keyword>>, forms: &Forms) -> bool {
        let Some(label) = label else { return false };
        match (self.object, self.assembly) {
            (Object::Weapon(form), Some(assembly)) => {
                MadeWeapon::new(form, assembly, forms).additions.keywords.as_slice().contains(&label)
            }
            (Object::Armor(form), Some(assembly)) => {
                MadeArmor::new(form, assembly, forms).additions.keywords.as_slice().contains(&label)
            }
            _ => self.object.labels().contains(&label),
        }
    }

    /// The first of its parts that makes it legendary.
    pub fn legendary_part(&self, forms: &'a Forms) -> Option<&'a Form<Part>> {
        /// The flags of the record of a part: that it is such a one, and that it only stands for others.
        const IS_LEGENDARY: u32 = 1 << 4;
        const IS_COLLECTION: u32 = 1 << 7;
        let parts = self.assembly?.parts.iter().filter_map(|attached| forms.get(attached.part));
        parts.into_iter().find(|part| part.flags & (IS_LEGENDARY | IS_COLLECTION) == IS_LEGENDARY)
    }
}

/// The player, who looks at things. Their values and perks decide about many numbers that menus show.
///
/// The health of a thing is the part that is left of it, if it ever was anything but whole.
pub trait Judge {
    /// How much damage a weapon does with its usual ammunition, without what its parts and magic add in other kinds.
    fn damage(&self, weapon: &MadeWeapon<'_>, health: Option<f32>) -> f32;

    /// How fast a weapon shoots, as menus show it.
    fn rate(&self, weapon: &MadeWeapon<'_>) -> f32;

    /// How far a weapon shoots, as menus show it.
    fn range(&self, weapon: &MadeWeapon<'_>) -> f32;

    /// How exactly a weapon shoots, as menus show it.
    fn accuracy(&self, weapon: &MadeWeapon<'_>) -> f32;

    /// What perks multiply all kinds of damage of a weapon by that its parts and its form add.
    fn added_damage_factor(&self, weapon: &MadeWeapon<'_>) -> f32;

    /// What perks multiply one of those kinds by.
    fn damage_type_factor(&self, weapon: &MadeWeapon<'_>, kind: Link<DamageType>) -> f32;

    /// What perks make of the strength of an effect of magic that is on a weapon.
    fn enchantment_strength(&self, enchantment: Link<Enchantment>, magnitude: f32) -> f32;

    /// The actor value that multiplies how much armor stops. 0 counts as 1.
    fn armor_factor(&self) -> f32;

    /// How much more armor stops because it is in a better condition than usual. 1 is the usual one.
    fn armor_bonus(&self, armor: &MadeArmor<'_>, health: f32) -> f32;

    /// What perks make of how much armor stops.
    fn armor_rating(&self, armor: &MadeArmor<'_>, rating: f32) -> f32;

    /// Whether the player is in power armor.
    fn is_in_power_armor(&self) -> bool;

    /// How much of some ammunition the player has.
    fn shots(&self, ammo: Link<Ammo>) -> u32;

    /// Whether the weapon in the player's hands is loaded with things, as a Junk Jet is.
    fn has_loaded_things(&self) -> bool;

    /// Whether the conditions of an effect are true for the player.
    fn is_affected(&self, effect: &AppliedEffect, base: &MagicEffect) -> bool;

    /// The actor value that an effect changes. Some archetypes have one for effects that name none, such as stimpaks.
    fn changed_value(&self, effect: &AppliedEffect) -> Option<Link<ActorValue>>;

    /// How strong an effect of some magic is for the player, and how many seconds it lasts.
    fn effect(&self, magic: FormId, effect: &AppliedEffect, base: &MagicEffect) -> [f32; 2];

    /// What the description of an effect says with this strength and duration.
    fn description(&self, effect: &AppliedEffect, strength: [f32; 2]) -> String;

    /// Whether the player looks for a component.
    fn is_tagged(&self, component: Link<Component>) -> bool;
}

/// The labels and other forms that decide how things are listed. The game finds them by the names of default objects.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KnownForms {
    /// Armor that is worn on the frame of power armor: `PowerArmorArmorKeyword_DO`.
    pub power_armor: Option<Link<Keyword>>,
    /// Fusion cores: `PowerArmorBatteryKeyword_DO`.
    pub battery: Option<Link<Keyword>>,
    /// Drugs for the Syringer: `ObjectTypeSyringerAmmo_DO`.
    pub syringer_ammo: Option<Link<Keyword>>,
    /// Junk that does not fit into the Junk Jet: `NotJunkJetAmmo_DO`.
    pub not_junk_jet_ammo: Option<Link<Keyword>>,
    /// What the Junk Jet and the Syringer shoot, which are things and no bullets: `AmmoJunkJet_DO`, `AmmoSyringer_DO`.
    pub loaded_ammo: [Option<Link<Ammo>>; 2],
    /// Ammunition that magic makes, which no menu shows. The list of default objects has it, and plugins of Fallout 4
    /// have none.
    pub bound_ammo: Option<Link<Keyword>>,
    /// Things that the player looks at when they find them: `FeaturedItem_DO`.
    pub featured: Option<Link<Keyword>>,
    /// What the player cannot wear or hold: `PlayerCannotEquipKeyword_DO`.
    pub not_for_player: Option<Link<Keyword>>,
    /// Companions whose clothes the player can take too: `ShowWornItemsKeyword_DO`.
    pub shows_worn: Option<Link<Keyword>>,
}

impl KnownForms {
    /// Looks them up. What a plugin does not say, or says with a form of another type, is missing.
    pub fn find(forms: &Forms) -> Self {
        /// The key of ammunition that magic makes.
        const BOUND_AMMO: &[u8; 4] = b"WTBA";

        fn find<T: Stored>(name: &str, forms: &Forms) -> Option<Link<T>> {
            let object = forms.default_objects.get(forms.named(Name::new(name))?)?.data.form?;
            forms.get(Link::<T>::new(object.id)).map(|form| Link::new(form.id))
        }
        let keyed = forms.default_object_lists.iter().filter_map(|list| *list.data.forms.get(BOUND_AMMO)?).next_back();
        Self {
            power_armor: find("PowerArmorArmorKeyword_DO", forms),
            battery: find("PowerArmorBatteryKeyword_DO", forms),
            syringer_ammo: find("ObjectTypeSyringerAmmo_DO", forms),
            not_junk_jet_ammo: find("NotJunkJetAmmo_DO", forms),
            loaded_ammo: ["AmmoJunkJet_DO", "AmmoSyringer_DO"].map(|name| find(name, forms)),
            bound_ammo: keyed.and_then(|label| forms.keywords.get(label.id)).map(|label| Link::new(label.id)),
            featured: find("FeaturedItem_DO", forms),
            not_for_player: find("PlayerCannotEquipKeyword_DO", forms),
            shows_worn: find("ShowWornItemsKeyword_DO", forms),
        }
    }
}
