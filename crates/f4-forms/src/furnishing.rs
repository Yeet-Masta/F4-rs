//! What stands in the world and does something, such as doors and containers.

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Link,
    class::Properties,
    destructible::Destructible,
    item::Contents,
    keyword::{Keywords, LocationRefType},
    list::FormList,
    model::SwappedModel,
    record::Field,
    sound::Sound,
};

/// A door.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Door {
    /// The name that players see.
    pub title: Option<String>,
    /// What it looks like.
    pub model: SwappedModel,
    /// How it breaks.
    pub destructible: Option<Destructible>,
    /// Its labels.
    pub keywords: Keywords,
    /// The terminal that belongs to it.
    pub terminal: Option<Link<Any>>,
    /// The word for opening it, if it is not the usual one.
    pub open_text: Option<String>,
    /// The word for closing it, if it is not the usual one.
    pub close_text: Option<String>,
    /// What is heard when it opens.
    pub open_sound: Option<Link<Sound>>,
    /// What is heard when it closes.
    pub close_sound: Option<Link<Sound>>,
    /// What is heard while it moves.
    pub loop_sound: Option<Link<Sound>>,
    /// See [`Door::SLIDES`]. The other bits are not known yet.
    pub flags: u8,
    /// Places that it can lead to, of which one is chosen.
    pub destinations: Vec<Option<Link<Any>>>,
}

impl Door {
    /// The flag of one that slides.
    pub const SLIDES: u8 = 1 << 4;
}

impl FormType for Door {
    const TAG: Tag = Tag(*b"DOOR");

    fn read(&mut self, field: &mut Field<'_>) {
        if Destructible::read(&mut self.destructible, field) {
            return;
        }
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"KSIZ" | b"KWDA" => self.keywords.read(field),
            b"NTRM" => self.terminal = field.link(),
            b"ONAM" => self.open_text = Some(field.translated()),
            b"CNAM" => self.close_text = Some(field.translated()),
            b"SNAM" => self.open_sound = field.link(),
            b"ANAM" => self.close_sound = field.link(),
            b"BNAM" => self.loop_sound = field.link(),
            b"FNAM" => field.set(&mut self.flags),
            b"TNAM" => self.destinations.push(field.link()),
            _ => self.model.read(field),
        }
    }
}

/// Something with items in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Container {
    /// The name that players see.
    pub title: Option<String>,
    /// What it looks like.
    pub model: SwappedModel,
    /// What is in it.
    pub contents: Contents,
    /// See the constants. The other bits are not known yet.
    pub flags: u8,
    /// The weight.
    pub weight: f32,
    /// How it breaks.
    pub destructible: Option<Destructible>,
    /// Its labels.
    pub keywords: Keywords,
    /// What it is for the place where it stands.
    pub location_type: Option<Link<LocationRefType>>,
    /// Its actor values.
    pub properties: Properties,
    /// The terminal that belongs to it.
    pub terminal: Option<Link<Any>>,
    /// What is heard when it opens.
    pub open_sound: Option<Link<Sound>>,
    /// What is heard when it closes.
    pub close_sound: Option<Link<Sound>>,
    /// What is heard when all is taken out.
    pub take_all_sound: Option<Link<Sound>>,
    /// The only items that can be put into it.
    pub only: Option<Link<FormList>>,
}

impl Container {
    /// The flag of one that is filled again after some time.
    pub const RESPAWNS: u8 = 1 << 1;
    /// The flag of one whose owner is shown.
    pub const SHOWS_OWNER: u8 = 1 << 2;
}

impl FormType for Container {
    const TAG: Tag = Tag(*b"CONT");

    fn read(&mut self, field: &mut Field<'_>) {
        if Destructible::read(&mut self.destructible, field) {
            return;
        }
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"COCT" | b"CNTO" | b"COED" => self.contents.read(field),
            b"DATA" => {
                field.set(&mut self.flags);
                field.set(&mut self.weight);
            }
            b"KSIZ" | b"KWDA" => self.keywords.read(field),
            b"FTYP" => self.location_type = field.link(),
            b"PRPS" => self.properties = Properties::read(field),
            b"NTRM" => self.terminal = field.link(),
            b"SNAM" => self.open_sound = field.link(),
            b"QNAM" => self.close_sound = field.link(),
            b"TNAM" => self.take_all_sound = field.link(),
            b"ONAM" => self.only = field.link(),
            _ => self.model.read(field),
        }
    }
}

/// Something that physics can move, but that nobody carries.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MovableStatic {
    /// The name that players see.
    pub title: Option<String>,
    /// What it looks like.
    pub model: SwappedModel,
    /// How it breaks.
    pub destructible: Option<Destructible>,
    /// Its labels.
    pub keywords: Keywords,
    /// Its actor values.
    pub properties: Properties,
    /// What is heard all the time.
    pub sound: Option<Link<Sound>>,
    /// What nothing is known to use yet.
    pub flags: u8,
}

impl FormType for MovableStatic {
    const TAG: Tag = Tag(*b"MSTT");

    fn read(&mut self, field: &mut Field<'_>) {
        if Destructible::read(&mut self.destructible, field) {
            return;
        }
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"DATA" => field.set(&mut self.flags),
            b"KSIZ" | b"KWDA" => self.keywords.read(field),
            b"PRPS" => self.properties = Properties::read(field),
            b"SNAM" => self.sound = field.link(),
            _ => self.model.read(field),
        }
    }
}
