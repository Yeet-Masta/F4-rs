//! Forms about fighting: kinds of damage and what hands can hold.

use f4_formats::plugin::Tag;

use crate::{Any, FormType, Link, actor_value::ActorValue, record::Field};

/// A kind of damage, such as that of fire.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DamageType {
    /// The value that protects against it.
    pub resistance: Option<Link<ActorValue>>,
    /// The spell that hits do as well.
    pub spell: Option<Link<Any>>,
}

impl FormType for DamageType {
    const TAG: Tag = Tag(*b"DMGT");

    fn read(&mut self, field: &mut Field<'_>) {
        if field.tag.0 == *b"DNAM" {
            self.resistance = field.actor_value();
            self.spell = field.link();
        }
    }
}

/// A place where actors hold what they use, such as the right hand.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EquipSlot {
    /// The slots that it is made of.
    pub parents: Vec<Option<Link<EquipSlot>>>,
    /// Whether things in it take all of its parents, and not one of them.
    pub uses_all_parents: bool,
    /// The value for the state of what is held there.
    pub condition: Option<Link<ActorValue>>,
}

impl FormType for EquipSlot {
    const TAG: Tag = Tag(*b"EQUP");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"PNAM" => self.parents = field.links(),
            b"DATA" => self.uses_all_parents = field.number::<u32>().unwrap_or(0) & 1 != 0,
            b"ANAM" => self.condition = field.actor_value(),
            _ => {}
        }
    }
}
