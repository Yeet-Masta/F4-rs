//! Files about terrain in the distance.

use crate::{Result, reader::Reader};

/// Which squares of simplified terrain a world has (`.lod`). The sides of a square are 4, 8, 16 or 32 cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DistantTerrain {
    /// The westernmost cell.
    pub west: i16,
    /// The southernmost cell.
    pub south: i16,
    /// How many cells it has from west to east, and from south to north.
    pub size: u32,
    /// Sides of the smallest squares.
    pub smallest: u32,
    /// Sides of the largest squares.
    pub largest: u32,
}

impl DistantTerrain {
    /// Reads a `.lod` file.
    ///
    /// # Errors
    ///
    /// If the data is no such file.
    pub fn read(data: &[u8]) -> Result<Self> {
        let mut reader = Reader::new(data);
        let [west, south] = reader.read()?;
        let [size, smallest, largest] = reader.read()?;
        reader.finish()?;
        Ok(Self { west, south, size, smallest, largest })
    }
}
