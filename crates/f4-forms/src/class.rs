//! What actors are good at.

use f4_formats::plugin::Tag;

use crate::{FormType, Link, actor_value::ActorValue, record::Field};

/// What an actor is good at.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Class {
    /// The name that players see.
    pub title: Option<String>,
    /// What players read about it.
    pub description: Option<String>,
    /// Actor values of its members.
    pub properties: Properties,
    /// What its members do for others.
    pub services: u32,
    /// The share of health at which members fall down and wait for help. 0 means that of the setting
    /// `fBleedoutDefault`.
    pub bleedout: f32,
}

impl FormType for Class {
    const TAG: Tag = Tag(*b"CLAS");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"DESC" => self.description = Some(field.description()),
            b"PRPS" => self.properties = Properties::read(field),
            b"DATA" => {
                /// The size of the field in old versions, which had skills in it.
                const OLD: usize = 0x24;
                let is_old = field.left() == OLD;
                field.set(&mut self.services);
                if is_old {
                    let _skills: Option<[u8; 20]> = field.number();
                }
                field.set(&mut self.bleedout);
                if is_old {
                    field.skip();
                }
            }
            _ => {}
        }
    }
}

/// Actor values that an object or a kind of actor has. None is there twice.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Properties(pub Vec<(Link<ActorValue>, f32)>);

impl Properties {
    /// Before this version of the editor's format, properties are whole numbers.
    const REAL_NUMBERS: u16 = 0x5e;

    /// Reads them up to the end of the field. If a value is there again, the last one counts.
    pub fn read(field: &mut Field<'_>) -> Self {
        let mut values: Vec<(Link<ActorValue>, f32)> = Vec::new();
        while field.left() >= 8 {
            let link = field.link();
            let value = if field.version < Self::REAL_NUMBERS {
                let [value, _]: [u16; 2] = field.number().unwrap_or_default();
                value.into()
            } else {
                field.number().unwrap_or(0.0)
            };
            let Some(link) = link else { continue };
            match values.iter_mut().find(|(other, _)| *other == link) {
                Some((_, old)) => *old = value,
                None => values.push((link, value)),
            }
        }
        Self(values)
    }
}
