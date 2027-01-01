//! Which grass grows where on the land outside.
//!
//! Each sort of ground names the sorts of grass that grow on it. [`grow`] goes over the land of a cell in square
//! [`Bed`]s, looks at how much of each ground is there, and puts plants into rows that are a little untidy. The places,
//! turns, sizes and colors come from a fixed list of random numbers, so they are the same each time. Only whether a place
//! stays empty is decided anew, as in the original.
//!
//! [`Visibility`] says from how far away grass is seen and which cells lose theirs.

mod bed;
mod surface;
mod visibility;

use f4_core::{random::Random, settings::settings};
use f4_forms::{
    cell::{Cell, CellKind},
    form::{Form, Link},
    land::Land,
    landscape::{Grass, GroundTexture},
    world::World,
};
use glam::{Vec2, Vec3};
use half::f16;

use bed::Bed;
pub use visibility::Visibility;

settings! {
    /// How densely grass may grow.
    pub struct Planting {
        /// Whether any grows.
        is_on: bool = Ini("bAllowCreateGrass:Grass", true),
        /// The least distance between two rows of plants, in game units.
        least_distance: i32 = Ini("iMinGrassSize:Grass", 20),
        /// How much of a sort of ground a point needs to have its grass, where 1 is all.
        least_cover: f32 = Ini("fTexturePctThreshold:Grass", 0.005),
        /// A sort of ground has one more sort of grass than this at most.
        sorts_after_first: i32 = Ini("iMaxGrassTypesPerTexure:Grass", 2),
    }
}

/// The land on which grass can grow.
#[derive(Clone, Copy, Debug)]
pub struct Site<'a> {
    /// Where its cell is, in cells to the east and to the north.
    pub cell: [i32; 2],
    /// Its ground.
    pub land: &'a Land,
    /// How high the ground is if it does not say so itself.
    pub height: f32,
    /// How high the water is, or [`f32::MIN`] without any.
    pub water: f32,
    /// One bit for each quarter whose ground is hidden. Nothing grows there.
    pub hidden_quarters: u8,
}

/// All plants of one sort in a cell.
#[derive(Clone, Debug)]
pub struct Growth<'a> {
    /// The sort.
    pub grass: &'a Form<Grass>,
    /// Its plants, for each quarter of the cell that has some.
    pub patches: Vec<Patch>,
}

/// Plants of one sort that are near each other.
#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    /// The plants.
    pub plants: Vec<Plant>,
    /// The middle of the box around them, in the world.
    pub middle: Vec3,
    /// How far the box goes from its middle to each side.
    pub half_size: Vec3,
}

/// One plant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plant {
    /// Where it is, from the [`origin`] for its cell.
    pub place: [f16; 3],
    /// How bright it is, from 0 to 0.99.
    pub brightness: f16,
    /// Where its own axes point.
    pub axes: [[f16; 3]; 3],
    /// How much larger it is than its model, where 0 is not at all. It is only higher if its sort does not have
    /// [`UNIFORM_SCALE`](Self::UNIFORM_SCALE).
    pub stretch: f16,
}

impl<'a> Site<'a> {
    /// The land of a cell, or nothing for a room. `world` is the one that the heights of land and water come from, which
    /// may be a parent of the cell's own.
    pub fn new(cell: &Cell, land: &'a Land, world: &World) -> Option<Self> {
        /// Cells with a height above this say that they have that of the world.
        const NO_HEIGHT: f32 = 2_147_483_648.0;
        let Some(CellKind::Land(own)) = &cell.kind else { return None };
        let water = match cell.water_height {
            _ if cell.flags & Cell::HAS_WATER == 0 => f32::MIN,
            height if height < NO_HEIGHT => height,
            _ => world.water_height,
        };
        let (height, hidden_quarters) = (world.land_height, own.hidden_quarters);
        Some(Self { cell: own.position, land, height, water, hidden_quarters })
    }
}

impl Patch {
    /// The box around plants whose places count from `origin`.
    fn new(plants: Vec<Plant>, origin: Vec2) -> Self {
        /// Room for the plants themselves, whatever their size.
        const ROOM: f32 = 30.0;
        let places = plants.iter().map(|plant| Vec3::from(plant.place.map(f16::to_f32)) + origin.extend(0.0));
        let (low, high) = places.fold((Vec3::MAX, Vec3::MIN), |(low, high), place| (low.min(place), high.max(place)));
        let (low, high) = (low - ROOM, high + ROOM);
        let middle = (high - low) * 0.5 + low;
        Self { plants, middle, half_size: high - middle }
    }
}

impl Plant {
    /// Bit in [`Grass::flags`]: light is computed for corners only.
    pub const VERTEX_LIGHTING: u8 = 1 << 0;
    /// Bit in [`Grass::flags`]: larger plants are larger in all directions.
    pub const UNIFORM_SCALE: u8 = 1 << 1;
    /// Bit in [`Grass::flags`]: plants stand at a right angle to the ground.
    pub const FITS_SLOPE: u8 = 1 << 2;

    /// Its numbers in the order in which the game's shaders take them.
    pub fn numbers(&self) -> [f16; 16] {
        let [x, y, z] = self.place;
        let [east, north, up] = self.axes;
        #[rustfmt::skip]
        let numbers = [
            x, y, z, self.brightness,
            east[0], north[0], up[0], north[2],
            east[1], north[1], up[1], up[2],
            east[2], self.stretch, f16::ZERO, f16::ZERO,
        ];
        numbers
    }
}

/// The point from which places of plants count. It is the same for 12 by 12 cells, or for 23 where they meet at 0.
pub fn origin(cell: [i32; 2]) -> Vec2 {
    const CELLS: i32 = 12;
    Vec2::from(cell.map(|place| (place / CELLS * CELLS) as f32)) * Cell::SIZE
}

/// Lets grass grow in a cell. `grasses` gives what grows on a sort of ground, in the order of its record and without
/// what is missing or has no model. `random` decides which places stay empty.
pub fn grow<'a, G>(
    site: &Site<'_>,
    planting: &Planting,
    grasses: impl Fn(Link<GroundTexture>) -> G,
    random: &mut Random,
) -> Vec<Growth<'a>>
where
    G: IntoIterator<Item = &'a Form<Grass>>,
{
    /// The original has no room for more plants of a sort in a quarter. It leaves out beds that do not fit.
    const MOST: usize = 8191;

    if !planting.is_on {
        return Vec::new();
    }
    let origin = origin(site.cell);
    let mut growths: Vec<Growth<'a>> = Vec::new();
    for quarter in (0..4).filter(|quarter| site.hidden_quarters & 1 << quarter == 0) {
        // For each of the growths.
        let mut grown: Vec<Vec<Plant>> = vec![Vec::new(); growths.len()];
        for bed in Bed::all(quarter) {
            for cover in bed.covers(site.land, planting, &grasses) {
                let known = growths.iter().position(|growth| growth.grass.id == cover.grass.id);
                let sort = known.unwrap_or_else(|| {
                    growths.push(Growth { grass: cover.grass, patches: Vec::new() });
                    grown.push(Vec::new());
                    growths.len() - 1
                });
                let plants = bed.plants(site, planting, &cover, random);
                if grown[sort].len() + plants.len() <= MOST {
                    grown[sort].extend(plants);
                }
            }
        }
        for (growth, plants) in growths.iter_mut().zip(grown).filter(|(_, plants)| !plants.is_empty()) {
            growth.patches.push(Patch::new(plants, origin));
        }
    }
    growths.retain(|growth| !growth.patches.is_empty());
    growths
}
