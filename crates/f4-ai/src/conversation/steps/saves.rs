//! What saves keep of the steps in which people talk.

use f4_formats::{Result, plugin::Tag};
use f4_forms::package::TopicChoice;
use f4_save::{Reader, Writer};
use f4_world::ReferenceKey;

use super::{SayStep, SeekTalk, TalkStep};
use crate::{
    conversation::occasions,
    packages::places::{Area, Surroundings},
};

fn save_flag(flag: bool, writer: &mut Writer<'_>) {
    writer.bytes([u8::from(flag)]);
}

fn load_flag(reader: &mut Reader<'_>) -> Result<bool> {
    Ok(reader.read::<u8>()? != 0)
}

fn save_person(who: Option<ReferenceKey>, world: &impl Surroundings, writer: &mut Writer<'_>) {
    writer.form(who.and_then(|who| world.id(who)).unwrap_or_default());
}

fn load_person(world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Option<ReferenceKey>> {
    Ok(world.reference(reader.form()?))
}

const TOPIC: u32 = 0;
const OCCASION: u32 = 1;
/// What the game takes for an occasion that it does not know.
const UNKNOWN: u32 = 0;

fn save_choice(choice: TopicChoice, writer: &mut Writer<'_>) {
    match choice {
        TopicChoice::Topic(topic) => {
            writer.bytes(TOPIC.to_le_bytes());
            writer.form(topic.map(|topic| topic.id).unwrap_or_default());
        }
        TopicChoice::Occasion(letters) => {
            writer.bytes(OCCASION.to_le_bytes());
            writer.bytes(occasions::number(Tag(letters)).unwrap_or(UNKNOWN).to_le_bytes());
        }
    }
}

fn load_choice(reader: &mut Reader<'_>) -> Result<TopicChoice> {
    Ok(match reader.read::<u32>()? {
        TOPIC => TopicChoice::Topic(reader.form()?.link()),
        _ => occasions::by_number(reader.read()?)
            .map_or_else(TopicChoice::default, |letters| TopicChoice::Occasion(letters.0)),
    })
}

impl TalkStep {
    /// Writes it.
    pub fn save(&self, world: &impl Surroundings, writer: &mut Writer<'_>) {
        writer.bytes(self.until_scene.to_le_bytes());
        save_person(self.first, world, writer);
        save_person(self.second, world, writer);
        save_choice(self.wanted, writer);
        save_flag(self.is_done, writer);
    }

    /// Reads it.
    ///
    /// # Errors
    ///
    /// If the data ends too early.
    pub fn load(world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            until_scene: reader.read()?,
            first: load_person(world, reader)?,
            second: load_person(world, reader)?,
            wanted: load_choice(reader)?,
            is_done: load_flag(reader)?,
        })
    }
}

impl SeekTalk {
    /// Writes it, but for the way, which the caller has to write behind it.
    ///
    /// Whether there is a scene, and how long it was waited for, is not in saves.
    pub fn save(&self, world: &impl Surroundings, writer: &mut Writer<'_>) {
        Area::save(self.place.as_ref(), world, writer);
        Area::save(self.trigger.as_ref(), world, writer);
        save_person(self.with, world, writer);
        save_choice(self.wanted, writer);
        save_flag(self.talk.is_some(), writer);
        if let Some(talk) = &self.talk {
            talk.save(world, writer);
        }
        save_flag(self.looks, writer);
    }

    /// Reads what [`save`](Self::save) writes. The way comes next. Nothing depends on it, as people look for another one
    /// if they need it.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            place: Area::load(world, reader)?,
            trigger: Area::load(world, reader)?,
            with: load_person(world, reader)?,
            wanted: load_choice(reader)?,
            talk: if load_flag(reader)? { Some(TalkStep::load(world, reader)?) } else { None },
            looks: load_flag(reader)?,
            ..Self::default()
        })
    }
}

impl SayStep {
    /// Writes it.
    pub fn save(self, writer: &mut Writer<'_>) {
        save_flag(self.has_begun, writer);
    }

    /// Reads it.
    ///
    /// # Errors
    ///
    /// If the data ends too early.
    pub fn load(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { has_begun: load_flag(reader)? })
    }
}
