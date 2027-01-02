//! What heads are made of.

use f4_formats::plugin::Tag;

use crate::{
    FormType, Link, color::ColorForm, condition::Conditions, list::FormList, material::TextureSet, model::SwappedModel,
    record::Field,
};

/// A part of a head, such as hair or eyes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeadPart {
    /// The name that players see.
    pub title: Option<String>,
    /// What it looks like.
    pub model: SwappedModel,
    /// See the constants. 1 is for what players can choose.
    pub flags: u8,
    /// What it is: 0 for others, 1 for a face, 2 for eyes, 3 for hair, 4 for a beard, 5 for a scar, 6 for eyebrows, 7
    /// for what is inside a neck, 8 for teeth, 9 for the back of a head.
    pub kind: u32,
    /// Parts that belong to it, the last one of the file first.
    pub extra_parts: Vec<Option<Link<HeadPart>>>,
    /// Pictures instead of those of the model.
    pub textures: Option<Link<TextureSet>>,
    /// Files with its other shapes: for races, for faces that move and for what players can choose.
    pub shapes: [Option<String>; 3],
    /// Its color.
    pub color: Option<Link<ColorForm>>,
    /// The races that can have it.
    pub races: Option<Link<FormList>>,
    /// When players can choose it.
    pub conditions: Conditions,
    /// Which one of `shapes` comes next.
    shape: u32,
}

impl HeadPart {
    /// The flag of parts for men.
    pub const FOR_MEN: u8 = 1 << 1;
    /// The flag of parts for women.
    pub const FOR_WOMEN: u8 = 1 << 2;
    /// The flag of parts that only come with others.
    pub const IS_EXTRA: u8 = 1 << 3;
}

impl FormType for HeadPart {
    const TAG: Tag = Tag(*b"HDPT");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"DATA" => field.set(&mut self.flags),
            b"PNAM" => field.set(&mut self.kind),
            b"HNAM" => self.extra_parts.insert(0, field.link()),
            b"TNAM" => self.textures = field.link(),
            b"NAM0" => field.set(&mut self.shape),
            b"NAM1" => match self.shapes.get_mut(self.shape as usize) {
                Some(shape) => *shape = Some(field.text()),
                // The original writes behind its form.
                None => field.reject(),
            },
            b"CNAM" => self.color = field.link(),
            b"RNAM" => self.races = field.link(),
            b"CTDA" | b"CIS1" | b"CIS2" => self.conditions.read(field),
            _ => self.model.read(field),
        }
    }
}
