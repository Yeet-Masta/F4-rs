//! What saves keep of somebody who uses an object.

use f4_formats::{Error, Result};
use f4_save::{Reader, Writer};

use super::{Activation, Awaited, AwaitedEvent, Goal};
use crate::packages::places::{Area, Surroundings, saves::save_link};

/// Writes and reads ways that somebody asked for.
pub trait WayKeeper {
    /// A way that was asked for.
    type Way;

    /// Writes a way, or that there is none.
    fn save_way(&self, way: Option<&Self::Way>, writer: &mut Writer<'_>);

    /// Reads a way, if there is one.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_way(&self, reader: &mut Reader<'_>) -> Result<Option<Self::Way>>;
}

/// Stands for no input of the package.
const NO_INPUT: u8 = u8::MAX;

impl<W> Activation<W> {
    /// Writes what is remembered. `input` is the number of the input that says what they use, if one does.
    pub fn save<K: WayKeeper<Way = W> + Surroundings>(&self, input: Option<u8>, keeper: &K, writer: &mut Writer<'_>) {
        writer.bytes([input.unwrap_or(NO_INPUT)]);
        save_link(self.object, writer);
        Area::save(self.area.as_ref(), keeper, writer);
        writer.bytes(self.remaining.to_le_bytes());
        writer.bytes(self.seconds_left.to_le_bytes());
        writer.bytes([self.has_reached, self.is_exact, self.has_checked_approach, self.has_to_stop].map(u8::from));
        keeper.save_way(self.way.as_ref(), writer);
        writer.bytes([u8::from(self.awaited.is_some())]);
        if let Some(Awaited { event, person, target }) = self.awaited {
            for reference in [person, target] {
                writer.form(keeper.id(reference).unwrap_or_default());
            }
            writer.bytes((event as u32).to_le_bytes());
        }
    }

    /// Reads what is remembered. `goal` is what they use, which is not in this part of the save.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load<K: WayKeeper<Way = W> + Surroundings>(goal: Goal, keeper: &K, reader: &mut Reader<'_>) -> Result<Self> {
        let _input: u8 = reader.read()?;
        let object = reader.form()?.link();
        let area = Area::load(keeper, reader)?;
        let (remaining, seconds_left) = (reader.read()?, reader.read()?);
        let [has_reached, is_exact, has_checked_approach, has_to_stop] =
            reader.read::<[u8; 4]>()?.map(|switch| switch != 0);
        let way = keeper.load_way(reader)?;
        let awaited = if reader.read::<u8>()? == 0 {
            None
        } else {
            let [person, target] = [reader.form()?, reader.form()?];
            let event = match reader.read::<u32>()? {
                0 => AwaitedEvent::Fetched,
                1 => AwaitedEvent::Entered,
                _ => {
                    let problem = "unknown event that somebody waits for".into();
                    return Err(Error::Invalid { position: 0, problem });
                }
            };
            // Whoever is gone cannot do it any more.
            keeper.reference(person).zip(keeper.reference(target)).map(|(person, target)| Awaited {
                event,
                person,
                target,
            })
        };
        Ok(Self {
            goal,
            object,
            area,
            way,
            remaining,
            seconds_left,
            has_reached,
            is_exact,
            has_checked_approach,
            has_to_stop,
            has_failed: false,
            awaited,
        })
    }
}
