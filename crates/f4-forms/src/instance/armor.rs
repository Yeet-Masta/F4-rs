//! What armor is with its parts.

use std::borrow::Cow;

use super::{
    Assembly,
    change::{Addition, Additions, Block, Change, NO_COLOR, Number, Numbers, numbers, whole_values},
};
use crate::{
    Form, Forms, Link, actor_value::ActorValue, combat::DamageType, equipment::Armor, keyword::Keyword,
    naming::Described,
};

/// A piece of armor with its parts.
#[derive(Clone, Debug)]
pub struct MadeArmor<'a> {
    /// The form, which has all that no part can change.
    pub form: &'a Form<Armor>,
    /// Labels, magic and materials.
    pub additions: Additions<'a>,
    /// The weight.
    pub weight: f32,
    /// The price in caps.
    pub price: u32,
    /// How much it can take.
    pub health: u32,
    /// How much damage it stops.
    pub rating: u16,
    /// Which of the models in [`Armor::worn`] one sees.
    pub index: u16,
    /// What happens where something hits it while it blocks.
    pub block: Block,
    /// Kinds of damage besides the usual one, and how much of each it stops.
    pub damage_types: Cow<'a, [(Link<DamageType>, u32)]>,
    /// Actor values that it changes, in whole numbers.
    pub actor_values: Cow<'a, [(Link<ActorValue>, u32)]>,
}

numbers!(MadeArmor<'_> {
    4 => (weight),
    5 => (price),
    6 => (rating),
    7 => (index),
    11 => (health),
});

impl<'a> MadeArmor<'a> {
    /// Applies what the parts change.
    pub fn new(form: &'a Form<Armor>, assembly: &Assembly, forms: &Forms) -> Self {
        let original = Self::without_parts(form);
        let mut made = original.clone();
        for change in assembly.changes(form.into(), forms) {
            made.apply(&change, &original, forms);
        }
        made
    }

    /// The armor as its form says.
    pub(super) fn without_parts(form: &'a Form<Armor>) -> Self {
        let Armor { equipment, weight, price, health, rating, index, .. } = &form.data;
        Self {
            form,
            additions: Additions::new(&equipment.keywords.0),
            weight: *weight,
            price: *price,
            health: *health,
            rating: *rating,
            index: *index,
            block: Block::new(equipment),
            damage_types: Cow::Borrowed(&equipment.damage_types),
            actor_values: whole_values(&equipment.properties),
        }
    }

    pub(super) fn apply(&mut self, change: &Change, original: &Self, forms: &Forms) {
        match change.property {
            0 => self.additions.apply(Addition::Enchantment, change, forms),
            1 => self.block.set_impacts(change.form(forms)),
            2 => self.block.set_material(change.form(forms)),
            3 => self.additions.apply(Addition::Keyword, change, forms),
            9 => change.apply_to_amounts(&mut self.damage_types, &original.damage_types, forms),
            10 => change.apply_to_amounts(&mut self.actor_values, &original.actor_values, forms),
            12 => self.additions.apply(Addition::Color { original: NO_COLOR }, change, forms),
            13 => self.additions.apply(Addition::MaterialSwap, change, forms),
            // One more is for a part of the body, and the game does nothing with it.
            _ => change.apply_to_one_of(self, original),
        }
    }
}

impl Described for MadeArmor<'_> {
    /// The original's number for armor.
    const OBJECT_TYPE: u32 = 29;
    const PROPERTY_COUNT: u8 = 14;

    fn title(&self) -> &str {
        self.form.data.equipment.title.as_deref().unwrap_or_default()
    }

    fn keywords(&self) -> &[Link<Keyword>] {
        self.additions.keywords.as_slice()
    }

    fn property(&self, property: u8) -> Option<f32> {
        match property {
            12 => Some(self.additions.color.unwrap_or(NO_COLOR)),
            _ => self.number(property.into()).map(Number::float),
        }
    }
}
