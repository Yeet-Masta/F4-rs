//! Made-up things and a player without any perks, for tests.

use f4_forms::{
    Form, FormId, Link,
    actor_value::ActorValue,
    combat::DamageType,
    component::Component,
    equipment::{Ammo, Armor},
    instance::{MadeArmor, MadeWeapon},
    item::MiscItem,
    magic::{AppliedEffect, Enchantment, MagicEffect},
};
use f4_world::item::Item;

use super::{Judge, Object, Thing, Worn};

/// A player whose perks change nothing. They look for the component with the number 7.
pub struct Plain;

impl Judge for Plain {
    fn damage(&self, weapon: &MadeWeapon<'_>, _: Option<f32>) -> f32 {
        weapon.stats.damage.into()
    }

    fn rate(&self, _: &MadeWeapon<'_>) -> f32 {
        1.0
    }

    fn range(&self, _: &MadeWeapon<'_>) -> f32 {
        1.0
    }

    fn accuracy(&self, _: &MadeWeapon<'_>) -> f32 {
        1.0
    }

    fn added_damage_factor(&self, _: &MadeWeapon<'_>) -> f32 {
        1.0
    }

    fn damage_type_factor(&self, _: &MadeWeapon<'_>, _: Link<DamageType>) -> f32 {
        1.0
    }

    fn enchantment_strength(&self, _: Link<Enchantment>, magnitude: f32) -> f32 {
        magnitude
    }

    fn armor_factor(&self) -> f32 {
        0.0
    }

    fn armor_bonus(&self, _: &MadeArmor<'_>, _: f32) -> f32 {
        0.0
    }

    fn armor_rating(&self, _: &MadeArmor<'_>, rating: f32) -> f32 {
        rating
    }

    fn is_in_power_armor(&self) -> bool {
        false
    }

    fn shots(&self, _: Link<Ammo>) -> u32 {
        0
    }

    fn has_loaded_things(&self) -> bool {
        false
    }

    fn is_affected(&self, _: &AppliedEffect, _: &MagicEffect) -> bool {
        true
    }

    fn changed_value(&self, _: &AppliedEffect) -> Option<Link<ActorValue>> {
        None
    }

    fn effect(&self, _: FormId, _: &AppliedEffect, _: &MagicEffect) -> [f32; 2] {
        [0.0; 2]
    }

    fn description(&self, _: &AppliedEffect, _: [f32; 2]) -> String {
        String::new()
    }

    fn is_tagged(&self, component: Link<Component>) -> bool {
        component.id == FormId(7)
    }
}

/// The form of some junk, which is made of `components`.
pub fn junk(id: u32, title: &str, components: &[(u32, u32)]) -> Form<MiscItem> {
    let mut form = Form::<MiscItem> { id: FormId(id), ..Form::default() };
    form.data.item.title = Some(title.to_owned());
    form.data.components = components.iter().map(|&(id, count)| (Link::new(FormId(id)), count)).collect();
    form
}

/// The form of a piece of armor.
pub fn armor(id: u32, title: &str, rating: u16) -> Form<Armor> {
    let mut form = Form::<Armor> { id: FormId(id), ..Form::default() };
    form.data.equipment.title = Some(title.to_owned());
    form.data.rating = rating;
    form.data.body_parts = 1;
    form
}

/// A stack of things that nobody wears. One weighs 1 pound and costs 10 caps.
pub fn thing<'a>(object: Object<'a>, stack: u16, count: u32, item: &'a Item) -> Thing<'a> {
    Thing {
        object,
        stack,
        count,
        item,
        assembly: None,
        worn: Worn::empty(),
        is_worn_again: false,
        is_temporary: false,
        is_needed_by_quest: false,
        is_safe_from_thieves: false,
        has_reference: false,
        is_loose_part: false,
        name: object.title().into(),
        weight: 1.0,
        load: 1.0,
        price: 10,
    }
}
