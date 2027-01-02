//! Worlds, which are made of cells side by side.

use std::{cmp::Ordering, collections::BTreeMap};

use f4_formats::plugin::Tag;
use glam::Vec3;

use crate::{
    Any, FormType, Link,
    cell::Cell,
    light::LightingTemplate,
    music::MusicType,
    record::Field,
    sky::Climate,
    water::Water,
    world_location::{WorldLocation, read_cell},
    zone::EncounterZone,
};

/// A world.
#[derive(Clone, Debug, PartialEq)]
pub struct World {
    /// Its name.
    pub title: Option<String>,
    /// The world that it takes things from. See [`uses_parent`](Self::uses_parent).
    pub parent: Option<Link<World>>,
    /// Bits for what it takes from its parent, by [`FromParent`].
    pub parent_uses: u16,
    /// Bits that say what it is like, such as [`IS_SMALL`](Self::IS_SMALL).
    pub flags: u8,
    /// The location that all of it belongs to.
    pub location: Option<Link<WorldLocation>>,
    /// Who and what is there.
    pub encounter_zone: Option<Link<EncounterZone>>,
    /// Its climate.
    pub climate: Option<Link<Climate>>,
    /// Its light, if it is like an inside.
    pub lighting: Option<Link<LightingTemplate>>,
    /// Its water.
    pub water: Option<Link<Water>>,
    /// Its water far away.
    pub far_water: Option<Link<Water>>,
    /// How high the water far away is.
    pub far_water_height: f32,
    /// How high its ground is where there is no land.
    pub land_height: f32,
    /// How high its water is where a cell does not say.
    pub water_height: f32,
    /// How much farther or nearer the game draws simpler objects.
    pub distance_change: f32,
    /// Its music.
    pub music: Option<Link<MusicType>>,
    /// The part of it that is on the map.
    pub map: WorldMap,
    /// The picture of its map.
    pub map_image: Option<String>,
    /// The texture for the shadows of its trees.
    pub tree_shadows: Option<String>,
    /// The texture for what its water mirrors.
    pub water_environment: Option<String>,
    /// The smallest and the greatest place that belongs to it, as x and y.
    ///
    /// Plugins only make it greater. If no record says it, the first is greater than the second.
    pub bounds: [[f32; 2]; 2],
    /// The cell in its middle, as x and y.
    pub center: [i16; 2],
    /// Large objects that reach into a cell, by the place of the cell as x and y.
    ///
    /// The original only has them if the setting `bDisableLargeRefs` in `General` is off, and it is on by default.
    pub large_references: BTreeMap<[i16; 2], Vec<LargeReference>>,
    /// The levels of its cells.
    pub levels: Option<CellLevels>,
    /// How high the highest things in its cells are.
    pub max_heights: Option<MaxHeights>,
    /// Its cells by their places, to the east and to the north.
    pub cells: BTreeMap<[i16; 2], Link<Cell>>,
    /// The cell with the objects that are always there.
    pub persistent_cell: Option<Link<Cell>>,
    /// Whether the next field has the levels themselves.
    has_levels_next: bool,
}

/// What a [`World`] can take from its parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FromParent {
    /// The land.
    Land,
    /// What it looks like far away.
    FarView,
    /// The map.
    Map,
    /// The water.
    Water,
    /// The climate.
    Climate,
    /// The cell for the sky.
    SkyCell = 6,
}

/// What a map shows of a [`World`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldMap {
    /// How wide and how high the part of the picture is that shows something.
    pub size: [u32; 2],
    /// The cell in its north-west corner, as x and y.
    pub north_west: [i16; 2],
    /// The cell in its south-east corner, as x and y.
    pub south_east: [i16; 2],
    /// How much greater or smaller it is.
    pub scale: f32,
    /// How far it is moved.
    pub offset: Vec3,
}

/// A large object that is also in another cell than its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LargeReference {
    /// The object.
    pub reference: Option<Link<Any>>,
    /// The place of its own cell, as x and y.
    pub cell: [i16; 2],
}

/// The levels of the cells of a [`World`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CellLevels {
    /// The first cell, as x and y.
    pub first: [i8; 2],
    /// How many there are in each direction.
    pub size: [u8; 2],
    /// The levels.
    pub levels: Vec<u8>,
}

/// How high the highest things in the cells of a [`World`] are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MaxHeights {
    /// The first cell, as x and y.
    first: [i16; 2],
    /// The last cell.
    last: [i16; 2],
    /// Heights for the four quarters of each cell, one column of cells after the other.
    heights: Vec<[i8; 4]>,
}

impl Default for World {
    fn default() -> Self {
        Self {
            title: None,
            parent: None,
            parent_uses: 0,
            flags: Self::IS_SMALL,
            location: None,
            encounter_zone: None,
            climate: None,
            lighting: None,
            water: None,
            far_water: None,
            far_water_height: 0.0,
            land_height: -2048.0,
            water_height: 0.0,
            distance_change: 1.0,
            music: None,
            map: WorldMap::default(),
            map_image: None,
            tree_shadows: None,
            water_environment: None,
            bounds: [[f32::MAX; 2], [f32::MIN; 2]],
            center: [0; 2],
            large_references: BTreeMap::new(),
            levels: None,
            max_heights: None,
            cells: BTreeMap::new(),
            persistent_cell: None,
            has_levels_next: false,
        }
    }
}

impl Default for WorldMap {
    fn default() -> Self {
        Self { size: [0; 2], north_west: [0; 2], south_east: [0; 2], scale: 1.0, offset: Vec3::ZERO }
    }
}

impl World {
    /// The flag of a world that is all loaded at once.
    pub const IS_SMALL: u8 = 1 << 0;
    /// The flag of a world that has no water far away.
    pub const HAS_NO_FAR_WATER: u8 = 1 << 3;
    /// The flag of a world whose land is never shown.
    pub const HAS_NO_LAND: u8 = 1 << 4;
    /// The flag of a world without a sky.
    pub const HAS_NO_SKY: u8 = 1 << 5;

    /// Whether it takes something from its parent.
    pub fn uses_parent(&self, what: FromParent) -> bool {
        self.parent.is_some() && self.parent_uses & 1 << what as u16 != 0
    }

    /// Makes the world great enough for these places.
    fn read_bounds(&mut self, field: &mut Field<'_>) {
        let is_lowest = &field.tag.0 == b"NAM0";
        let bound = &mut self.bounds[usize::from(!is_lowest)];
        let mut place = *bound;
        field.set_all(&mut place);
        for (bound, new) in bound.iter_mut().zip(place) {
            // For the original, something that is not a number is a greatest place, but not a smallest one.
            let is_farther =
                if is_lowest { new < *bound } else { (*bound).partial_cmp(&new) != Some(Ordering::Greater) };
            if is_farther {
                *bound = new;
            }
        }
    }

    fn read_large_references(&mut self, field: &mut Field<'_>) {
        const SIZE: usize = 8;

        let (cell, count) = (read_cell(field), field.number::<u32>().unwrap_or(0) as usize);
        if field.left() == 0 || count > field.left() / SIZE {
            return field.reject();
        }
        // Only a list that was there before gets each object once.
        let is_new = !self.large_references.contains_key(&cell);
        let references = self.large_references.entry(cell).or_default();
        for _ in 0..count {
            let new = LargeReference { reference: field.link(), cell: read_cell(field) };
            match references.iter_mut().find(|old| !is_new && old.reference == new.reference) {
                Some(old) => *old = new,
                None => references.push(new),
            }
        }
    }

    /// Reads the levels of cells, which are in two fields.
    fn read_levels(&mut self, field: &mut Field<'_>) {
        if let Some(CellLevels { levels, .. }) = self.levels.as_mut().filter(|_| self.has_levels_next) {
            self.has_levels_next = false;
            let new = field.rest();
            let count = new.len().min(levels.len());
            levels[..count].copy_from_slice(&new[..count]);
            return;
        }
        let mut levels = CellLevels::default();
        field.set_all(&mut levels.first);
        field.set_all(&mut levels.size);
        levels.levels = vec![0; usize::from(levels.size[0]) * usize::from(levels.size[1])];
        self.levels = Some(levels);
        self.has_levels_next = true;
    }
}

impl MaxHeights {
    /// How wide a cell is.
    const CELL: f32 = 4096.0;

    fn read(field: &mut Field<'_>) -> Self {
        let mut heights = Self::default();
        field.set_all(&mut heights.first);
        field.set_all(&mut heights.last);
        heights.heights =
            field.rest().as_chunks().0.iter().map(|cell: &[u8; 4]| cell.map(|height| height as i8)).collect();
        heights
    }

    /// How high the highest thing around a place is, or nothing for a cell that is not known.
    ///
    /// In the original, a cell knows it more exactly, and only for others this counts.
    pub fn at(&self, [x, y]: [f32; 2]) -> Option<f32> {
        /// The height for 0, and the difference to the next one.
        const LOWEST: i32 = -16_384;
        const STEP: i32 = 256;

        let cell = [x, y].map(|place| (place / Self::CELL).floor() as i16);
        let is_inside = |axis: usize| (self.first[axis]..=self.last[axis]).contains(&cell[axis]);
        if !is_inside(0) || !is_inside(1) {
            return None;
        }
        let place = |axis: usize| (i32::from(cell[axis]) - i32::from(self.first[axis])) as usize;
        let column = (i32::from(self.last[1]) - i32::from(self.first[1]) + 1) as usize;
        let half = |place: f32| usize::from(place.rem_euclid(Self::CELL) >= Self::CELL / 2.0);
        let cell = self.heights.get(place(0) * column + place(1))?;
        Some((i32::from(cell[half(y) * 2 + half(x)]) * STEP + LOWEST) as f32)
    }
}

impl FormType for World {
    const TAG: Tag = Tag(*b"WRLD");

    fn again(&self) -> Self {
        Self {
            bounds: self.bounds,
            center: self.center,
            large_references: self.large_references.clone(),
            cells: self.cells.clone(),
            persistent_cell: self.persistent_cell,
            ..Self::default()
        }
    }

    fn part(&self) -> Option<Self> {
        Some(self.clone())
    }

    fn read(&mut self, field: &mut Field<'_>) {
        if &field.tag.0 != b"WLEV" {
            self.has_levels_next = false;
        }
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"WNAM" => {
                self.parent = field.link();
                self.parent_uses = u16::MAX;
            }
            b"PNAM" => field.set(&mut self.parent_uses),
            // It was longer once.
            b"DATA" => {
                field.set(&mut self.flags);
                field.skip();
            }
            b"XLCN" => self.location = field.link(),
            b"XEZN" => self.encounter_zone = field.link(),
            b"CNAM" => self.climate = field.link(),
            b"LTMP" => self.lighting = field.link(),
            b"NAM2" => self.water = field.link(),
            b"NAM3" => self.far_water = field.link(),
            b"NAM4" => self.far_water_height = field.number().unwrap_or(0.0),
            b"DNAM" => {
                field.set(&mut self.land_height);
                field.set(&mut self.water_height);
            }
            b"NAMA" => field.set(&mut self.distance_change),
            b"ZNAM" => self.music = field.link(),
            b"MNAM" => {
                field.set_all(&mut self.map.size);
                field.set_all(&mut self.map.north_west);
                field.set_all(&mut self.map.south_east);
            }
            b"ONAM" => {
                field.set(&mut self.map.scale);
                field.set_all(self.map.offset.as_mut());
            }
            b"ICON" => self.map_image = Some(field.text()),
            b"NNAM" => self.tree_shadows = Some(field.text()),
            b"XWEM" => self.water_environment = Some(field.text()),
            b"NAM0" | b"NAM9" => self.read_bounds(field),
            b"WCTR" => field.set_all(&mut self.center),
            b"RNAM" => self.read_large_references(field),
            b"WLEV" => self.read_levels(field),
            b"MHDT" => self.max_heights = Some(MaxHeights::read(field)),
            // Where cells are in the plugin, and how long they are. The port reads all of them at once.
            b"OFST" | b"CLSZ" => field.skip(),
            _ => {}
        }
    }

    fn read_part(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"NAM0" | b"NAM9" => self.read_bounds(field),
            // The original only looks at these two.
            _ => field.skip(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_of_cells_are_where_they_are() {
        let heights = MaxHeights { first: [-1, 0], last: [0, 0], heights: vec![[0, 1, 2, 3], [4, 5, 6, 7]] };
        let at = |x, y| heights.at([x, y]).map(|height| (height + 16_384.0) / 256.0);
        // The original has 1 and 0 for the first two.
        let found = [at(-4000.0, 9.0), at(-9.0, 9.0), at(-9.0, 4000.0), at(9.0, 9.0), at(4000.0, 9.0), at(4096.0, 9.0)];
        assert_eq!(found, [Some(0.0), Some(1.0), Some(3.0), Some(4.0), Some(5.0), None]);
    }
}
