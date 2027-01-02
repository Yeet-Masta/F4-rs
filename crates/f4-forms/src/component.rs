//! What things are made of, for crafting.

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Forms, Link,
    global::Global,
    item::{Key, MiscItem},
    record::Field,
};

/// What things are made of, for crafting, such as steel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Component {
    /// The name that players see.
    pub title: Option<String>,
    /// What one is worth.
    pub value: i32,
    /// The sound of crafting with it.
    pub sound: Option<Link<Any>>,
    /// What players get if they take something apart.
    pub scrap: Option<Link<Any>>,
    /// How much of it they get back from changes to a weapon or armor.
    pub scrap_factor: Option<Link<Global>>,
}

impl FormType for Component {
    const TAG: Tag = Tag(*b"CMPO");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"DATA" => field.set(&mut self.value),
            b"CUSD" => self.sound = field.link(),
            b"MNAM" => self.scrap = field.link(),
            b"GNAM" => self.scrap_factor = field.link(),
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        forms.link_sound(&mut self.sound);
        forms.only(&mut self.scrap, &[MiscItem::TAG, Key::TAG]);
    }
}
