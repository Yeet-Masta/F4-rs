//! Places in saves.

use f4_formats::{Error, Result};
use f4_forms::{
    Any, FormId, Link,
    package::{PackagePlace, PlaceChoice},
};
use f4_save::{Part, Reader, Saved, Writer};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{Area, Around, Fixed, Space, Surroundings, Trigger};

/// Writes which form is meant, if any.
pub(crate) fn save_link(link: Option<Link<Any>>, writer: &mut Writer<'_>) {
    writer.form(link.map_or(FormId(0), |link| link.id));
}

/// Reads which form is meant, if any.
pub(crate) fn load_link(reader: &mut Reader<'_>) -> Result<Option<Link<Any>>> {
    Ok(reader.form()?.link())
}

/// Writes how many things follow, in one, two or four bytes. The two lowest bits say in how many.
pub(crate) fn save_count(count: usize, writer: &mut Writer<'_>) {
    const MOST: u32 = (1 << 30) - 1;
    // Nobody has that many things.
    let count = u32::try_from(count).unwrap_or(MOST).min(MOST);
    match count {
        0..0x40 => writer.bytes([(count << 2) as u8]),
        0x40..0x4000 => writer.bytes(((count << 2) as u16 | 1).to_le_bytes()),
        _ => writer.bytes((count << 2 | 2).to_le_bytes()),
    }
}

/// Reads how many things follow.
pub(crate) fn load_count(reader: &mut Reader<'_>) -> Result<u32> {
    let first: u8 = reader.read()?;
    let count = match first & 3 {
        0 => u32::from(first),
        1 => u32::from(u16::from_le_bytes([first, reader.read()?])),
        2 => {
            let [second, third, fourth] = reader.read()?;
            u32::from_le_bytes([first, second, third, fourth])
        }
        _ => return Err(invalid("a count has a size that no count has")),
    };
    Ok(count >> 2)
}

fn invalid(problem: impl Into<String>) -> Error {
    // The reader of saves does not say where it is.
    Error::Invalid { position: 0, problem: problem.into() }
}

/// Writes a place of a package.
pub fn save_place(place: &PackagePlace, writer: &mut Writer<'_>) {
    let kind: i8 = match place.at {
        PlaceChoice::Nowhere => -1,
        PlaceChoice::Reference(_) => 0,
        PlaceChoice::Cell(_) => 1,
        PlaceChoice::Here => 2,
        PlaceChoice::Start => 3,
        PlaceChoice::Object(_) => 4,
        PlaceChoice::Kind(_) => 5,
        PlaceChoice::Linked(_) => 6,
        PlaceChoice::First => 7,
        PlaceChoice::Alias(_) => 8,
        PlaceChoice::PlaceAlias(_) => 9,
        PlaceChoice::Interrupt(_) => 10,
        PlaceChoice::Input(_) => 11,
        PlaceChoice::Myself => 12,
        PlaceChoice::StartCell => 13,
        PlaceChoice::Aliases(_) => 14,
    };
    writer.bytes(kind.to_le_bytes());
    writer.bytes(place.radius.to_le_bytes());
    match place.at {
        PlaceChoice::Reference(link) | PlaceChoice::Cell(link) | PlaceChoice::Object(link) => save_link(link, writer),
        // The original has room for a form here, which these never have.
        PlaceChoice::Here | PlaceChoice::Start | PlaceChoice::StartCell => save_link(None, writer),
        PlaceChoice::Kind(number)
        | PlaceChoice::Interrupt(number)
        | PlaceChoice::Alias(number)
        | PlaceChoice::PlaceAlias(number) => writer.bytes(number.to_le_bytes()),
        PlaceChoice::Aliases(number) => {
            writer.bytes(number.to_le_bytes());
            writer.bytes(place.place_in_collection.to_le_bytes());
        }
        PlaceChoice::Input(input) => writer.bytes([input]),
        PlaceChoice::Linked(_) | PlaceChoice::First | PlaceChoice::Myself | PlaceChoice::Nowhere => {}
    }
}

/// Reads a place of a package.
///
/// A save does not have the keyword of a link, so that stays as it is in `old`, the place that the package had before.
///
/// # Errors
///
/// If the data ends too early or names a form that the save does not know.
pub fn load_place(old: &PackagePlace, reader: &mut Reader<'_>) -> Result<PackagePlace> {
    let kind: i8 = reader.read()?;
    let radius = reader.read()?;
    let mut place_in_collection = 0;
    let at = match kind {
        0 => PlaceChoice::Reference(load_link(reader)?),
        1 => PlaceChoice::Cell(load_link(reader)?),
        4 => PlaceChoice::Object(load_link(reader)?),
        2 | 3 | 13 => {
            load_link(reader)?;
            match kind {
                2 => PlaceChoice::Here,
                3 => PlaceChoice::Start,
                _ => PlaceChoice::StartCell,
            }
        }
        5 => PlaceChoice::Kind(reader.read()?),
        6 => PlaceChoice::Linked(if let PlaceChoice::Linked(keyword) = old.at { keyword } else { None }),
        7 => PlaceChoice::First,
        8 => PlaceChoice::Alias(reader.read()?),
        9 => PlaceChoice::PlaceAlias(reader.read()?),
        10 => PlaceChoice::Interrupt(reader.read()?),
        11 => PlaceChoice::Input(reader.read()?),
        12 => PlaceChoice::Myself,
        14 => {
            let alias = reader.read()?;
            place_in_collection = reader.read()?;
            PlaceChoice::Aliases(alias)
        }
        _ => PlaceChoice::Nowhere,
    };
    Ok(PackagePlace { at, radius, place_in_collection })
}

/// What saves call the four kinds of an [`Area`].
mod names {
    pub(super) const AROUND: &str = "BGSAIWorldLocationRefRadius";
    pub(super) const FIXED: &str = "BGSAIWorldLocationPointRadius";
    pub(super) const CELL: &str = "BGSAIWorldLocationInteriorCell";
    pub(super) const TRIGGER: &str = "BGSAIWorldLocationPrimitive";
}

impl Area {
    /// Writes an area, or that there is none.
    pub fn save(area: Option<&Self>, world: &impl Surroundings, writer: &mut Writer<'_>) {
        writer.bytes([u8::from(area.is_some())]);
        let Some(area) = area else { return };
        let name = match area {
            Self::Around(_) => names::AROUND,
            Self::Fixed(_) => names::FIXED,
            Self::Cell { .. } => names::CELL,
            Self::Trigger(_) => names::TRIGGER,
        };
        writer.bytes((name.len() as u16).to_le_bytes());
        writer.bytes(name);
        let id = |reference| world.id(reference).unwrap_or_default();
        match area {
            Self::Around(around) => {
                writer.form(id(around.reference));
                save_numbers(&[around.radius, around.height, around.angle_tolerance], writer);
                writer.bytes([u8::from(around.prefers_soft_path)]);
            }
            Self::Fixed(fixed) => {
                save_numbers(&fixed.position.to_array(), writer);
                let (cell, land) = match fixed.space {
                    Some(Space::Room(cell)) => (cell.id, FormId(0)),
                    Some(Space::World(world)) => (FormId(0), world.id),
                    None => (FormId(0), FormId(0)),
                };
                writer.form(cell);
                writer.form(land);
                save_numbers(&[fixed.radius, fixed.heading.unwrap_or(0.0)], writer);
                writer.bytes([fixed.heading.is_some(), fixed.prefers_soft_path].map(u8::from));
            }
            Self::Cell { cell, entrance } => {
                writer.form(cell.id);
                save_numbers(&entrance.to_array(), writer);
            }
            Self::Trigger(trigger) => {
                writer.form(id(trigger.reference));
                writer.bytes([u8::from(trigger.is_on_ground)]);
            }
        }
    }

    /// Reads an area, or that there is none. If its reference is not in the world, it is not [valid](Self::is_valid).
    ///
    /// # Errors
    ///
    /// If the data ends too early, names a form that the save does not know, or has a kind that there is not.
    pub fn load(world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Option<Self>> {
        if reader.read::<u8>()? == 0 {
            return Ok(None);
        }
        let length: u16 = reader.read()?;
        let name = String::from_utf8_lossy(reader.bytes(length.into())?);
        // The key that no reference has stands for one that is gone.
        let load_reference = |reader: &mut Reader<'_>| -> Result<ReferenceKey> {
            Ok(world.reference(reader.form()?).unwrap_or_default())
        };
        Ok(Some(match &*name {
            names::AROUND => {
                let reference = load_reference(reader)?;
                let [radius, height, angle_tolerance] = reader.read()?;
                let prefers_soft_path = reader.read::<u8>()? != 0;
                Self::Around(Around { reference, radius, height, angle_tolerance, prefers_soft_path })
            }
            names::FIXED => {
                let position = Vec3::from_array(reader.read()?);
                let (room, land) = (reader.form()?.link(), reader.form()?.link());
                let space = room.map(Space::Room).or(land.map(Space::World));
                let [radius, heading] = reader.read()?;
                let [turns, prefers_soft_path] = reader.read::<[u8; 2]>()?.map(|flag| flag != 0);
                Self::Fixed(Fixed { position, space, radius, heading: turns.then_some(heading), prefers_soft_path })
            }
            names::CELL => {
                let cell = reader.form()?.link().ok_or_else(|| invalid("an area in no cell"))?;
                Self::Cell { cell, entrance: Vec3::from_array(reader.read()?) }
            }
            names::TRIGGER => {
                let reference = load_reference(reader)?;
                // Whether the ground was looked for. That is done again.
                let _: u8 = reader.read()?;
                Self::Trigger(Trigger::new(reference, world))
            }
            other => return Err(invalid(format!("there is no kind of area called {other}"))),
        }))
    }
}

fn save_numbers(numbers: &[f32], writer: &mut Writer<'_>) {
    for number in numbers {
        writer.bytes(number.to_le_bytes());
    }
}

/// People who stand around to fill a scene, and would be put elsewhere while nobody looks.
///
/// The original can do that, but never adds anybody: what should do so is empty. So saves have a list without entries,
/// and entries in a save are skipped, as in the original.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SceneFillers;

impl Saved for SceneFillers {
    fn parts(&self) -> &'static [Part] {
        &[Part::SceneFillers]
    }

    fn save(&self, _: Part, writer: &mut Writer<'_>) {
        save_count(0, writer);
    }

    fn load(&mut self, _: Part, reader: &mut Reader<'_>) -> Result<()> {
        for _ in 0..load_count(reader)? {
            reader.form()?;
            // When they were last seen, and whether they wait to be put elsewhere.
            let (_, _): (f32, u8) = (reader.read()?, reader.read()?);
        }
        Ok(())
    }

    fn revert(&mut self) {}
}
