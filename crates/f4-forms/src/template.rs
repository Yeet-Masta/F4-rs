//! Object templates: ways to put an object together from parts, such as the kinds of a weapon.

pub mod extra;

use crate::{Any, Link, keyword::Keyword, part::Part, record::Field};

/// One way to put an object together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Template {
    /// Its name.
    pub title: Option<String>,
    /// Whether only the editor shows the name.
    pub is_title_internal: bool,
    /// The least and the largest level of people who have it. 0 if it is that of `parent`.
    pub levels: [u8; 2],
    /// The place of the template that this one adds to.
    pub parent: Option<u16>,
    /// Whether an object has this one if nothing says which.
    pub is_default: bool,
    /// Labels, of which the name of the object is made.
    pub keywords: Vec<Option<Link<Keyword>>>,
    /// The level at which better parts begin.
    pub tier_start_level: u8,
    /// How many levels there are until parts are better again.
    pub levels_per_tier: u8,
    /// Its parts and what they change.
    pub modifications: Modifications,
}

/// Parts of an object and what they change.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Modifications {
    /// The parts.
    pub attachments: Vec<Attachment>,
    /// What is changed besides.
    pub changes: Vec<PropertyChange>,
}

/// A part of an object.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attachment {
    /// The part.
    pub part: Option<Link<Part>>,
    /// Which of several places with the same label it is at. For parts that a collection chooses from, it is their least
    /// level instead.
    pub index: u8,
    /// Whether the object can also be without it.
    pub is_optional: bool,
    /// Whether only one of the parts that belong to it is chosen.
    pub is_exclusive: bool,
}

/// A change of a property of an object.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PropertyChange {
    /// The number of the property. What it means depends on the type of the object.
    pub property: u16,
    /// How it changes.
    pub operation: Operation,
    /// What it changes by, or to.
    pub value: Value,
    /// How much it grows with each level, in hundredths.
    pub step: i16,
}

/// How a property changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    /// The value replaces it.
    Set,
    /// It is multiplied by the value. For flags, only those stay that are in both. Forms are taken out.
    Multiply,
    /// The value is added. For flags, those of the value are added.
    Add,
    /// Not known to the game.
    Other,
}

/// What a property changes by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    /// The least and the largest whole number.
    Int([i32; 2]),
    /// The least and the largest number.
    Float([f32; 2]),
    /// Flags.
    Bool([bool; 2]),
    /// A form.
    Form(Option<Link<Any>>),
    /// One of several choices.
    Enum(u32),
    /// A form with a number.
    Pair(Option<Link<Any>>, f32),
    /// Of a kind that is not in the files.
    Other,
}

/// What is known about the templates while the fields of a record are read.
#[derive(Debug, Default)]
pub(crate) struct Reader {
    /// How many are still to come.
    left: u32,
    /// The parts of the next one that are in fields of their own.
    next: Template,
}

impl Reader {
    /// Takes what a field says if it is about templates, and says whether it is.
    pub(crate) fn read(&mut self, templates: &mut Vec<Template>, field: &mut Field<'_>) -> bool {
        match &field.tag.0 {
            b"OBTE" => self.left = field.number().unwrap_or(0),
            // The end of the list.
            b"STOP" => field.skip(),
            _ if self.left == 0 => return false,
            b"OBTF" => {
                self.next.is_title_internal = true;
                field.skip();
            }
            b"FULL" => self.next.title = Some(field.translated()),
            b"OBTS" => {
                self.left -= 1;
                let template = std::mem::take(&mut self.next);
                match template.read(field) {
                    Some(template) => templates.push(template),
                    None => field.reject(),
                }
            }
            _ => return false,
        }
        true
    }
}

/// Gives templates without levels those of the template that they add to.
pub(crate) fn take_levels_of_parents(templates: &mut [Template]) {
    for place in 0..templates.len() {
        for end in 0..2 {
            let mut from = place;
            // Templates in a circle have no levels. They would keep the original busy forever.
            for _ in 0..templates.len() {
                match templates[from].parent {
                    Some(parent) if templates[from].levels[end] == 0 => from = parent.into(),
                    _ => break,
                }
            }
            templates[place].levels[end] = templates[from].levels[end];
        }
    }
}

impl Template {
    /// The first version of the editor's format in which `is_default` counts.
    const HAS_DEFAULT: u16 = 0x3e;
    /// The first version of the editor's format with tiers.
    const HAS_TIERS: u16 = 0x5b;
    /// Stands for no other template.
    const NO_PARENT: u16 = 0xffff;

    /// Reads the main field. Gives nothing if it ends too early.
    fn read(mut self, field: &mut Field<'_>) -> Option<Self> {
        let [attachments, changes] = Modifications::read_counts(field)?;
        // The original has room for one byte only.
        self.levels = field.number::<[u16; 2]>()?.map(|level| level as u8);
        self.parent = field.number().filter(|&parent| parent != Self::NO_PARENT);
        self.is_default = field.number::<u8>()? & 1 != 0 && field.version >= Self::HAS_DEFAULT;
        for _ in 0..field.number::<u8>()? {
            self.keywords.push(field.link());
        }
        if field.version >= Self::HAS_TIERS {
            self.tier_start_level = field.number()?;
            self.levels_per_tier = field.number()?;
        }
        self.modifications = Modifications::read(field, attachments, changes)?;
        Some(self)
    }
}

impl Modifications {
    /// The first version of the editor's format that says how many there are.
    const HAS_COUNTS: u16 = 0x30;

    /// Reads how many attachments and changes follow later.
    pub(crate) fn read_counts(field: &mut Field<'_>) -> Option<[u32; 2]> {
        if field.version < Self::HAS_COUNTS { Some([0; 2]) } else { field.number() }
    }

    /// Reads as many as [`Self::read_counts`] said.
    pub(crate) fn read(field: &mut Field<'_>, attachments: u32, changes: u32) -> Option<Self> {
        Some(Self {
            attachments: (0..attachments).map(|_| Attachment::read(field)).collect::<Option<_>>()?,
            changes: (0..changes).map(|_| PropertyChange::read(field)).collect::<Option<_>>()?,
        })
    }
}

impl Attachment {
    /// The last version of the editor's format that has only the part.
    const ONLY_PART: u16 = 0x30;

    fn read(field: &mut Field<'_>) -> Option<Self> {
        let part = (field.left() >= size_of::<u32>()).then(|| field.link())?;
        if field.version <= Self::ONLY_PART {
            return Some(Self { part, index: 0, is_optional: true, is_exclusive: true });
        }
        let [index, is_optional, is_exclusive]: [u8; 3] = field.number()?;
        Some(Self { part, index, is_optional: is_optional & 1 != 0, is_exclusive: is_exclusive & 1 != 0 })
    }
}

impl PropertyChange {
    /// The first version of the editor's format with `step`.
    const HAS_STEP: u16 = 0x58;
    /// The bits of a number that the game keeps for the property.
    const PROPERTY: u32 = 0x7ff;

    fn read(field: &mut Field<'_>) -> Option<Self> {
        let [kind, operation, property]: [u32; 3] = field.number()?;
        if field.left() < 8 {
            return None;
        }
        let value = match kind & 7 {
            0 => Value::Int(field.number()?),
            1 => Value::Float(field.number()?),
            2 => Value::Bool(field.number::<[u32; 2]>()?.map(|flag| flag != 0)),
            kind @ (4 | 6) => {
                let form = field.link();
                let number = field.number()?;
                if kind == 4 { Value::Form(form) } else { Value::Pair(form, number) }
            }
            5 => Value::Enum(field.number::<[u32; 2]>()?[0]),
            _ => {
                field.number::<[u32; 2]>()?;
                Value::Other
            }
        };
        let step = if field.version >= Self::HAS_STEP { field.number()? } else { 0.0 };
        let operation = match operation & 3 {
            0 => Operation::Set,
            1 => Operation::Multiply,
            2 => Operation::Add,
            _ => Operation::Other,
        };
        Some(Self { property: (property & Self::PROPERTY) as u16, operation, value, step: hundredths(step) })
    }
}

/// The hundredths in a number, of which the original keeps the lower half. It has 0 for numbers that are too large.
fn hundredths(number: f32) -> i16 {
    let number = number * 100.0;
    if number.abs() < i32::MAX as f32 { number as i32 as i16 } else { 0 }
}
