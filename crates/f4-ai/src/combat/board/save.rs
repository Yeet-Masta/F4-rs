//! Boards in saves: each value with its name and its length, so that one of an unknown name can be skipped.

use f4_core::name::Name;
use f4_formats::Result;
use f4_forms::FormId;
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::time::{Clock, TimeStamp, Timer};

use super::{Board, Flags, FleeDoor, Value, keys};
use crate::{
    combat::controller::{Loaded, Saved, Thing, Things},
    packages::places::saves::{load_count, save_count},
};

impl Board {
    /// Writes all values and the flags.
    pub fn save(&self, things: &dyn Things, saved: &mut Saved, clock: Clock, writer: &mut Writer<'_>) {
        save_count(self.values.len(), writer);
        for (name, value) in &self.values {
            writer.text(name.as_bytes());
            save_sized(writer, saved, |saved, writer| value.save(things, saved, clock, writer));
        }
        writer.bytes(self.flags.bits().to_le_bytes());
    }

    /// Reads what [`save`](Self::save) wrote. Values of unknown names are skipped.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(things: &mut dyn Things, loaded: &mut Loaded, clock: Clock, reader: &mut Reader<'_>) -> Result<Self> {
        let mut board = Self::default();
        for _ in 0..load_count(reader)? {
            let name = Name::new(&String::from_utf8_lossy(reader.text()?));
            load_sized(reader, |reader| {
                if let Some(&(name, first)) = keys::ALL.iter().find(|(known, _)| Name::new(known) == name) {
                    board.put(name, first().load(things, loaded, clock, reader)?);
                }
                Ok(())
            })?;
        }
        board.flags = Flags::from_bits_retain(reader.read()?);
        Ok(board)
    }
}

impl Value {
    fn save(&self, things: &dyn Things, saved: &mut Saved, clock: Clock, writer: &mut Writer<'_>) {
        match self {
            Self::Timer(timer) => save_timer(*timer, clock, writer),
            Self::Time(time) => save_time(*time, clock, writer),
            Self::References(references) => {
                save_count(references.len(), writer);
                references.iter().for_each(|&reference| writer.form(things.id(reference)));
            }
            Self::Actors(actors) => {
                save_count(actors.len(), writer);
                actors.iter().for_each(|&actor| writer.form(things.id(actor.into())));
            }
            Self::FleeDoor(FleeDoor { door, used_at }) => {
                writer.form(door.map_or(FormId(0), |door| things.id(door)));
                save_time(*used_at, clock, writer);
            }
            Self::Cover(cover) => saved.save(cover.map(Thing::Cover), things, clock, writer),
            Self::Suppression(suppression) => {
                saved.save(suppression.map(Thing::Suppression), things, clock, writer);
            }
        }
    }

    /// Reads a value of the same type as this one.
    fn load(self, things: &mut dyn Things, loaded: &mut Loaded, clock: Clock, reader: &mut Reader<'_>) -> Result<Self> {
        Ok(match self {
            Self::Timer(_) => Self::Timer(load_timer(clock, reader)?),
            Self::Time(_) => Self::Time(load_time(clock, reader)?),
            Self::References(mut references) => {
                for _ in 0..load_count(reader)? {
                    references.extend(things.reference(reader.form()?));
                }
                Self::References(references)
            }
            Self::Actors(mut actors) => {
                for _ in 0..load_count(reader)? {
                    actors.extend(things.actor(reader.form()?));
                }
                Self::Actors(actors)
            }
            Self::FleeDoor(_) => {
                let door = things.reference(reader.form()?);
                Self::FleeDoor(FleeDoor { door, used_at: load_time(clock, reader)? })
            }
            Self::Cover(_) => Self::Cover(match loaded.load(things, clock, reader)? {
                Some(Thing::Cover(cover)) => Some(cover),
                _ => None,
            }),
            Self::Suppression(_) => Self::Suppression(match loaded.load_shared(things, clock, reader)? {
                Some(Thing::Suppression(suppression)) => Some(suppression),
                _ => None,
            }),
        })
    }
}

/// Writes timers by name, as contexts of trees do that have a small board of their own.
pub fn save_timers(timers: &[(&str, Timer)], clock: Clock, writer: &mut Writer<'_>) {
    /// A timer takes as many bytes.
    const LENGTH: usize = 8;

    save_count(timers.len(), writer);
    for (name, timer) in timers {
        writer.text(name.as_bytes());
        save_count(LENGTH, writer);
        save_timer(*timer, clock, writer);
    }
}

/// Reads what [`save_timers`] wrote, for each name that is among `timers`. The others stay as they are.
///
/// # Errors
///
/// If the data is broken.
pub fn load_timers(timers: &mut [(&str, &mut Timer)], clock: Clock, reader: &mut Reader<'_>) -> Result<()> {
    for _ in 0..load_count(reader)? {
        let name = Name::new(&String::from_utf8_lossy(reader.text()?));
        load_sized(reader, |reader| {
            if let Some((_, timer)) = timers.iter_mut().find(|(known, _)| Name::new(known) == name) {
                **timer = load_timer(clock, reader)?;
            }
            Ok(())
        })?;
    }
    Ok(())
}

/// Writes something with its length in front.
fn save_sized(writer: &mut Writer<'_>, saved: &mut Saved, save: impl Fn(&mut Saved, &mut Writer<'_>)) {
    // The length comes first and depends on all the rest, so everything is written twice. Which numbers forms get does
    // not change it, as each takes three bytes.
    let mut forms = FormNumbers::default();
    let mut trial = Writer::new(&mut forms);
    save(&mut saved.clone(), &mut trial);
    save_count(trial.finish().len(), writer);
    save(saved, writer);
}

/// Reads something with its length in front, and goes on behind it, however much `load` has read.
fn load_sized(reader: &mut Reader<'_>, load: impl FnOnce(&mut Reader<'_>) -> Result<()>) -> Result<()> {
    let length = load_count(reader)? as usize;
    let before = reader.left();
    load(reader)?;
    let rest = length.saturating_sub(before - reader.left());
    reader.bytes(rest)?;
    Ok(())
}

pub(in crate::combat) fn save_time(time: TimeStamp, clock: Clock, writer: &mut Writer<'_>) {
    writer.bytes(time.saved(clock).to_le_bytes());
}

pub(in crate::combat) fn load_time(clock: Clock, reader: &mut Reader<'_>) -> Result<TimeStamp> {
    Ok(TimeStamp::from_saved(reader.read()?, clock))
}

pub(in crate::combat) fn save_timer(timer: Timer, clock: Clock, writer: &mut Writer<'_>) {
    timer.saved(clock).iter().for_each(|number| writer.bytes(number.to_le_bytes()));
}

pub(in crate::combat) fn load_timer(clock: Clock, reader: &mut Reader<'_>) -> Result<Timer> {
    Ok(Timer::from_saved(reader.read()?, clock))
}
