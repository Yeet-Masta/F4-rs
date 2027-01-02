//! What people carry, and what they keep it in.

use f4_formats::plugin::Tag;

use crate::{
    Any, FormId, FormType, Forms, Link,
    actor_value::ActorValue,
    component::Component,
    destructible::Destructible,
    faction::Faction,
    finish::OBJECTS,
    furnishing::Static,
    global::Global,
    keyword::Keywords,
    magic::Spell,
    message::Message,
    model::{Model, SwappedModel},
    perk::Perk,
    record::Field,
    sound::Sound,
};

/// What most items have in common.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    /// The name that players see.
    pub title: Option<String>,
    /// What it looks like.
    pub model: SwappedModel,
    /// What it costs and weighs.
    pub worth: Worth,
    /// How it breaks.
    pub destructible: Option<Destructible>,
    /// What is heard when somebody takes it or puts it down.
    pub sounds: ItemSounds,
    /// Its labels.
    pub keywords: Keywords,
    /// The message that is shown when the player finds it for the first time.
    pub found_message: Option<Link<Any>>,
}

/// What an item costs and weighs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Worth {
    /// The price in caps.
    pub price: i32,
    /// The weight.
    pub weight: f32,
}

/// What is heard when somebody takes an item or puts it down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ItemSounds {
    /// For taking it.
    pub pick_up: Option<Link<Sound>>,
    /// For putting it down.
    pub put_down: Option<Link<Sound>>,
}

impl ItemSounds {
    pub(crate) fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"YNAM" => self.pick_up = field.link(),
            b"ZNAM" => self.put_down = field.link(),
            _ => {}
        }
    }

    /// Lets both lead to what is heard.
    pub(crate) fn link(&mut self, forms: &Forms) {
        forms.link_sound(&mut self.pick_up);
        forms.link_sound(&mut self.put_down);
    }
}

impl Worth {
    pub(crate) fn read(&mut self, field: &mut Field<'_>) {
        field.set(&mut self.price);
        field.set(&mut self.weight);
    }
}

impl Item {
    /// Puts right what only shows when all plugins are read.
    pub(crate) fn link(&mut self, forms: &Forms) {
        self.keywords.link(forms);
        if let Some(destructible) = &mut self.destructible {
            destructible.link(forms);
        }
        self.sounds.link(forms);
        forms.only(&mut self.found_message, &[Message::TAG]);
    }

    /// Takes what a field says if it is about what most items have.
    pub fn read(&mut self, field: &mut Field<'_>) {
        if Destructible::read(&mut self.destructible, field) {
            return;
        }
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"DATA" => self.worth.read(field),
            b"FIMD" => self.found_message = field.link(),
            b"KSIZ" | b"KWDA" => self.keywords.read(field),
            b"YNAM" | b"ZNAM" => self.sounds.read(field),
            _ => self.model.read(field),
        }
    }
}

/// An item without a use of its own, such as junk.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MiscItem {
    /// What most items have.
    pub item: Item,
    /// What it can be taken apart into, and how many of each.
    pub components: Vec<(Link<Component>, u32)>,
    /// For each of the components, one byte that nothing is known to use yet.
    pub component_order: Vec<u8>,
}

impl MiscItem {
    /// The flag of a record whose item has the price of its components.
    pub const IS_WORTH_ITS_COMPONENTS: u32 = 1 << 11;
}

impl FormType for MiscItem {
    const TAG: Tag = Tag(*b"MISC");

    fn read(&mut self, field: &mut Field<'_>) {
        if Destructible::read(&mut self.item.destructible, field) {
            return;
        }
        match &field.tag.0 {
            b"CVPA" => self.components = field.links_with_numbers(),
            b"CDIX" => {
                let order = field.rest();
                self.component_order = order[..order.len().min(self.components.len())].to_vec();
            }
            _ => self.item.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.item.link(forms);
        self.components.retain(|&(component, _)| forms.exists(component));
    }
}

/// A key.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Key(pub MiscItem);

impl FormType for Key {
    const TAG: Tag = Tag(*b"KEYM");

    /// The original forgets to reset the message of a key.
    fn again(&self) -> Self {
        let mut new = Self::default();
        new.0.item.found_message = self.0.item.found_message;
        new
    }

    fn read(&mut self, field: &mut Field<'_>) {
        self.0.read(field);
    }

    fn link(&mut self, forms: &Forms) {
        self.0.link(forms);
    }
}

/// Something to read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Book {
    /// What most items have.
    pub item: Item,
    /// What it says.
    pub text: Option<String>,
    /// What its card in the menu says.
    pub card_text: Option<String>,
    /// See the constants.
    pub flags: u8,
    /// What somebody gains who reads it.
    pub teaches: Teaches,
    /// Where on the page the text begins.
    pub text_offset: [u32; 2],
    /// What it looks like in the menu.
    pub menu_model: Option<Link<Any>>,
}

/// What somebody gains who reads a book.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Teaches {
    /// Nothing.
    #[default]
    Nothing,
    /// A higher actor value.
    Value(Option<Link<ActorValue>>),
    /// A spell.
    Spell(Option<Link<Any>>),
    /// A perk.
    Perk(Option<Link<Any>>),
}

impl Book {
    /// The flag of one that makes an actor value higher.
    pub const TEACHES_VALUE: u8 = 1;
    /// The flag of one that cannot be taken.
    pub const CANNOT_BE_TAKEN: u8 = 1 << 1;
    /// The flag of one that teaches a spell.
    pub const TEACHES_SPELL: u8 = 1 << 2;
    /// The flag of one that somebody has read.
    pub const HAS_BEEN_READ: u8 = 1 << 3;
    /// The flag of one that gives a perk.
    pub const TEACHES_PERK: u8 = 1 << 4;

    /// The first version of the editor's format that has the number of a form for an actor value.
    const NEW_DATA: u16 = 0x4e;
    /// The first version with a place for the text.
    const HAS_TEXT_OFFSET: u16 = 0x81;
}

impl FormType for Book {
    const TAG: Tag = Tag(*b"BOOK");

    fn read(&mut self, field: &mut Field<'_>) {
        if Destructible::read(&mut self.item.destructible, field) {
            return;
        }
        match &field.tag.0 {
            // What it teaches was here.
            b"DATA" if field.version < Field::NO_OLD_DATA => {}
            b"DESC" => self.text = Some(field.description()),
            b"CNAM" => self.card_text = Some(field.description()),
            b"INAM" => self.menu_model = field.link(),
            b"DNAM" => {
                self.flags = field.number().unwrap_or(0);
                let has = |flag| self.flags & flag != 0;
                let form = if field.version >= Self::NEW_DATA {
                    field.link()
                } else if has(Self::TEACHES_VALUE) {
                    ActorValue::from_old_number(field.number().unwrap_or(0)).map(|value| Link::new(value.id))
                } else {
                    // Old books teach no perks.
                    field.link().filter(|_| has(Self::TEACHES_SPELL))
                };
                self.teaches = if has(Self::TEACHES_SPELL) {
                    Teaches::Spell(form)
                } else if has(Self::TEACHES_VALUE) {
                    Teaches::Value(form.map(|form| Link::new(form.id)))
                } else if has(Self::TEACHES_PERK) {
                    Teaches::Perk(form)
                } else {
                    Teaches::Nothing
                };
                if field.version >= Self::HAS_TEXT_OFFSET {
                    field.set_all(&mut self.text_offset);
                }
            }
            _ => self.item.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.item.link(forms);
        match &mut self.teaches {
            Teaches::Nothing | Teaches::Value(_) => {}
            Teaches::Spell(spell) => forms.only(spell, &[Spell::TAG]),
            Teaches::Perk(perk) => forms.only(perk, &[Perk::TAG]),
        }
        forms.only(&mut self.menu_model, &[Static::TAG]);
    }
}

/// A holotape.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Holotape {
    /// The name that players see.
    pub title: Option<String>,
    /// What it looks like.
    pub model: Model,
    /// What it costs and weighs.
    pub worth: Worth,
    /// What is heard when somebody takes it or puts it down.
    pub sounds: ItemSounds,
    /// What is on it.
    pub content: Content,
}

/// What is on a holotape.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    /// A sound.
    Sound(Option<Link<Sound>>),
    /// A scene, in which people speak.
    Scene(Option<Link<Any>>),
    /// A program, by the name of its file.
    Program(String),
    /// What a terminal shows.
    Terminal(Option<Link<Any>>),
    /// Something else, as a number.
    Unknown(u8),
}

impl Default for Content {
    fn default() -> Self {
        Self::Scene(None)
    }
}

impl FormType for Holotape {
    const TAG: Tag = Tag(*b"NOTE");

    fn read(&mut self, field: &mut Field<'_>) {
        /// The first version of the editor's format with the price and the weight in `DATA`.
        const HAS_WORTH: u16 = 0x41;
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"DATA" if field.version >= HAS_WORTH => self.worth.read(field),
            // Old records had the kind in `DATA`. The original damages it if the field is longer.
            b"DNAM" | b"DATA" => {
                let is_whole = field.left() == 1;
                self.content = match field.number().filter(|_| is_whole).unwrap_or(0) {
                    0 => Content::Sound(None),
                    1 => Content::Scene(None),
                    2 => Content::Program(String::new()),
                    3 => Content::Terminal(None),
                    kind => Content::Unknown(kind),
                };
                self.worth = Worth::default();
            }
            b"YNAM" | b"ZNAM" => self.sounds.read(field),
            b"SNAM" => match &mut self.content {
                Content::Sound(sound) => *sound = field.link(),
                Content::Scene(scene) => *scene = field.link(),
                Content::Terminal(terminal) => *terminal = field.link(),
                Content::Program(_) | Content::Unknown(_) => field.skip(),
            },
            b"PNAM" => match &mut self.content {
                Content::Program(file) => *file = field.text(),
                _ => field.skip(),
            },
            _ => self.model.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.sounds.link(forms);
    }
}

/// What is in a container, or what somebody has.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contents {
    /// The items.
    pub items: Vec<ContainedItem>,
    /// Whether the last of `items` can still get an owner.
    is_open: bool,
}

/// Items of one kind in a container.
#[derive(Clone, Debug, PartialEq)]
pub struct ContainedItem {
    /// The item, or a list of which some are taken.
    pub item: Option<Link<Any>>,
    /// How many there are.
    pub count: i32,
    /// Whose they are.
    pub ownership: Option<Ownership>,
}

/// Whose something is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ownership {
    /// The person or the faction.
    pub owner: Option<Link<Any>>,
    /// Who else may take it, as a number.
    ///
    /// It is a global if the owner is a person, or else the rank that members of the faction must have.
    pub condition: u32,
    /// How whole the items are, from 0 to 1.
    pub health: f32,
}

impl Ownership {
    /// Reads `COED`.
    pub(crate) fn read(field: &mut Field<'_>) -> Self {
        let (owner, condition) = (field.link(), field.number().unwrap_or(0));
        Self { owner, condition, health: field.number().unwrap_or(0.0) }
    }
}

impl Ownership {
    /// [`Ownership::condition`] for an owner that is a person.
    pub fn global(&self) -> Option<Link<Global>> {
        FormId(self.condition).link()
    }

    /// The owner as a faction.
    pub fn faction(&self) -> Option<Link<Faction>> {
        self.owner.map(|owner| Link::new(owner.id))
    }
}

impl Contents {
    /// Leaves out what does not exist.
    pub(crate) fn link(&mut self, forms: &Forms) {
        self.items.retain_mut(|item| {
            forms.only(&mut item.item, &OBJECTS);
            item.item.is_some()
        });
    }

    /// Takes what a field says if it is about the contents.
    pub fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            // How many there are, which the next fields show too.
            b"COCT" => field.skip(),
            b"CNTO" => {
                let item = field.link();
                self.items.push(ContainedItem { item, count: field.number().unwrap_or(0), ownership: None });
                self.is_open = true;
            }
            b"COED" => match self.items.last_mut() {
                Some(item) if self.is_open => {
                    item.ownership = Some(Ownership::read(field));
                    self.is_open = false;
                }
                _ => field.skip(),
            },
            _ => {}
        }
    }
}
