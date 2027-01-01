//! What changed about cells, and where the player is among them.

use bitflags::bitflags;
use f4_forms::FormId;

use crate::{
    Reader, Writer,
    fields::{Field, Result, Text, fields, read_part, write_part},
    reference::{FormFlags, flags},
};

bitflags! {
    /// What can change about a cell.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct CellChanges: u32 {
        /// The flags of the form.
        const FORM_FLAGS = 1;
        /// Its own flags.
        const FLAGS = 1 << 1;
        /// Its name.
        const NAME = 1 << 2;
        /// Whose it is.
        const OWNER = 1 << 3;
        /// Next to [`LEFT`](Self::LEFT): it is outdoors.
        const OUTDOORS_FAR = 1 << 28;
        /// The same, and its coordinates fit into a byte each.
        const OUTDOORS = 1 << 29;
        /// The player left it.
        const LEFT = 1 << 30;
        /// What the player saw of it, for the map.
        const SEEN = 1 << 31;

        const _ = !0;
    }

    /// The flags of a cell, of which a save has both those of its record and those of the running game. Other bits are
    /// kept.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct CellFlags: u16 {
        const _ = !0;
    }
}
flags!(CellFlags);

/// What a save says about a cell. Each part is there if its bit is, see [`CellChanges`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChangedCell {
    /// When the player left it, and where it is.
    pub left: Option<Left>,
    /// The flags of the form.
    pub form_flags: Option<FormFlags>,
    /// Its own flags.
    pub flags: Option<CellFlags>,
    /// What the player saw of it.
    pub seen: Option<Seen>,
    /// Its name.
    pub name: Option<Text>,
    /// Whose it is, a person or a faction.
    pub owner: Option<FormId>,
}

/// When the player left a cell, in hours since the game began. It is `FFFFFFFF` if the cell has to go back to how it was.
/// Cells outdoors say where they are, as they may have no record.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Left {
    /// A cell with coordinates that fit into a byte each.
    Outdoors(Outdoors<i8>),
    /// A cell that is farther out.
    OutdoorsFar(Outdoors<i16>),
    /// A cell indoors.
    Indoors {
        /// When the player left it.
        time: u32,
    },
}

/// A cell outdoors that the player left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outdoors<T> {
    /// The place of its world in the save's [list of worlds](f4_formats::save::Save::world_numbers), where the first one
    /// is 1.
    pub world: u16,
    /// Its coordinates.
    pub cell: [T; 2],
    /// When the player left it.
    pub time: u32,
}

impl<T: Field + Copy + Default> Field for Outdoors<T> {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { world: Field::read(reader)?, cell: Field::read(reader)?, time: Field::read(reader)? })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.world.write(writer);
        self.cell.write(writer);
        self.time.write(writer);
    }
}

/// Which parts of a cell the player saw: a grid of 16 by 16, with a bit for each.
pub type SeenGrid = [u32; 8];

/// What the player saw of a cell.
#[derive(Clone, Debug, PartialEq)]
pub enum Seen {
    /// Of one outdoors.
    Outdoors(SeenGrid),
    /// Of one indoors, which can be larger than one grid.
    Indoors(Vec<SeenSection>),
}

fields! {
    /// A part of a cell indoors, as large as a cell outdoors.
    pub struct SeenSection {
        /// Where it is, counted in such parts.
        pub place: [i8; 2],
        /// What was seen.
        pub seen: SeenGrid,
    }
}

impl ChangedCell {
    pub(crate) fn read(changes: CellChanges, reader: &mut Reader<'_>) -> Result<Self> {
        let is_outdoors = changes.intersects(CellChanges::OUTDOORS | CellChanges::OUTDOORS_FAR);
        let left = if !changes.contains(CellChanges::LEFT) {
            None
        } else if changes.contains(CellChanges::OUTDOORS) {
            Some(Left::Outdoors(Field::read(reader)?))
        } else if changes.contains(CellChanges::OUTDOORS_FAR) {
            Some(Left::OutdoorsFar(Field::read(reader)?))
        } else {
            Some(Left::Indoors { time: Field::read(reader)? })
        };
        let form_flags = read_part(reader, changes.contains(CellChanges::FORM_FLAGS))?;
        let flags = read_part(reader, changes.contains(CellChanges::FLAGS))?;
        let mut this = Self { left, form_flags, flags, ..Self::default() };
        if changes.contains(CellChanges::SEEN) {
            // If the cell was never left, only its record says whether it is outdoors. Then the one is right that reads
            // everything.
            let start = reader.clone();
            if !is_outdoors {
                let seen = Field::read(reader).map(Seen::Indoors);
                if let Ok(seen) = seen
                    && let Ok(read) = this.clone().with_rest(seen, changes, reader)
                    && (left.is_some() || reader.left() == 0)
                {
                    return Ok(read);
                }
                *reader = start;
            }
            let seen = Seen::Outdoors(Field::read(reader)?);
            return this.with_rest(seen, changes, reader);
        }
        this.read_rest(changes, reader)?;
        Ok(this)
    }

    fn with_rest(mut self, seen: Seen, changes: CellChanges, reader: &mut Reader<'_>) -> Result<Self> {
        self.seen = Some(seen);
        self.read_rest(changes, reader)?;
        Ok(self)
    }

    /// Reads what stands behind what was seen.
    fn read_rest(&mut self, changes: CellChanges, reader: &mut Reader<'_>) -> Result<()> {
        self.name = read_part(reader, changes.contains(CellChanges::NAME))?;
        self.owner = read_part(reader, changes.contains(CellChanges::OWNER))?;
        Ok(())
    }

    pub(crate) fn write(&self, writer: &mut Writer<'_>) {
        match &self.left {
            Some(Left::Outdoors(left)) => left.write(writer),
            Some(Left::OutdoorsFar(left)) => left.write(writer),
            Some(Left::Indoors { time }) => time.write(writer),
            None => {}
        }
        write_part(&self.form_flags, writer);
        write_part(&self.flags, writer);
        match &self.seen {
            Some(Seen::Outdoors(grid)) => grid.write(writer),
            Some(Seen::Indoors(sections)) => sections.write(writer),
            None => {}
        }
        write_part(&self.name, writer);
        write_part(&self.owner, writer);
    }
}

fields! {
    /// Where the player is ([`Part::PlayerLocation`](crate::Part::PlayerLocation)).
    pub struct PlayerPlace {
        /// The number of the next form that the game makes.
        pub next_form: u32,
        /// The world whose cells are loaded, if they are outdoors.
        pub world: FormId,
        /// The cell in the middle of those that are loaded.
        pub middle: [i32; 2],
        /// The world or the cell in which the player is.
        pub location: FormId,
        /// In game units.
        pub position: [f32; 3],
    }

    /// How many actors with a base died.
    pub struct Deaths {
        /// The base.
        pub base: FormId,
        /// How many.
        pub count: u16,
    }

    /// The cell for what is in the sky of a world.
    pub struct SkyCell {
        /// The world.
        pub world: FormId,
        /// The cell, which the game made.
        pub cell: FormId,
    }
}

/// Which cells are loaded ([`Part::Cells`](crate::Part::Cells)).
#[derive(Clone, Debug, PartialEq)]
pub struct LoadedCells {
    /// How many actors of each base died.
    pub deaths: Vec<Deaths>,
    /// How many cells are loaded along each side.
    pub side: u32,
    /// Those of the loaded cells that the game made, by column and then row. The others are 0.
    pub created: Vec<FormId>,
    /// References whose models were still being loaded.
    pub waiting: Vec<FormId>,
}

impl Field for LoadedCells {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let deaths = Field::read(reader)?;
        let side: u32 = Field::read(reader)?;
        let count = side.checked_mul(side).map_or(usize::MAX, |count| count as usize);
        // Each takes more than a byte, so a broken number ends here and reserves nothing.
        if count > reader.left() {
            return Err(reader.invalid(format!("{side} loaded cells along each side")).into());
        }
        let created = (0..count).map(|_| Field::read(reader)).collect::<Result<_>>()?;
        Ok(Self { deaths, side, created, waiting: Field::read(reader)? })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.deaths.write(writer);
        self.side.write(writer);
        self.created.iter().for_each(|cell| cell.write(writer));
        self.waiting.write(writer);
    }
}
