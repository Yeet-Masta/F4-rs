//! Land, buildings and trees beyond the loaded cells.
//!
//! The editor makes simpler meshes of them, in blocks that cover 4, 8, 16 or 32 cells from side to side. [`Distant`]
//! chooses the blocks for a place. One moves, and a block makes room for the four smaller ones inside it, or the other
//! way around, as soon as the files of the new ones are loaded.
//!
//! It does not load or draw anything: it asks whether a file is there, and lists [the files](Distant::wanted) that it
//! needs and [the blocks](Distant::blocks) to draw. What of them lies within the loaded cells has to be left out, as the
//! real things stand there:
//!
//! - **Land**: whatever is inside of [`LoadedCells::bounds`].
//! - **Water and buildings**: the smallest blocks have a group of triangles for each of their cells, in the order of
//!   [`Square::cells`]. Larger ones are divided where cells are loaded.
//! - **Trees**: each has the number of its reference.
//!
//! Blocks of land have their south-western corner at 0, those of buildings are where they belong in the world.

mod changes;
mod groups;
mod squares;
mod tree_files;
mod trees;

use std::mem;

use f4_core::settings::settings;
use f4_formats::{
    nif::{self, Nif, shape::TriShape},
    terrain::DistantTerrain,
};
use f4_forms::cell::Cell;
use glam::Vec2;

pub use groups::left_triangles;
pub use tree_files::{DistantTree, TreeGroup, TreeLook, read_tree_looks, read_trees};

use changes::Layer;
use squares::Squares;
use trees::Trees;

settings! {
    /// How far away which blocks are, in game units.
    pub struct Distances {
        /// A block of land is divided if it is nearer than this times the distance from its middle to a corner.
        land_factor: f32 = Preferences("fSplitDistanceMult:TerrainManager", 0.75),
        /// Nearer than this, buildings are in blocks of 4 cells.
        small_blocks: f32 = Preferences("fBlockLevel0Distance:TerrainManager", 14336.0),
        /// Nearer than this, buildings are in blocks of at most 8 cells.
        medium_blocks: f32 = Preferences("fBlockLevel1Distance:TerrainManager", 27876.0),
        /// Nearer than this, buildings are in blocks of at most 16 cells.
        large_blocks: f32 = Preferences("fBlockLevel2Distance:TerrainManager", 83232.0),
        /// Farther than this, there are no buildings.
        all_blocks: f32 = Preferences("fBlockMaximumDistance:TerrainManager", 161232.0),
        /// Farther than this, there are no trees.
        trees: f32 = Preferences("fTreeLoadDistance:TerrainManager", 25000.0),
    }
}

settings! {
    /// How blocks of buildings appear and disappear.
    pub struct Crossfade {
        /// They fade. Otherwise they change at once.
        is_on: bool = Ini("bEnableCrossfading:TerrainManager", true),
        /// How long that takes, in seconds.
        duration: f32 = Ini("fFadeSeconds:TerrainManager", 1.0),
    }
}

/// What a block shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// The ground, with water.
    Land,
    /// Buildings, rocks and whatever else is large.
    Objects,
    /// Trees as pictures. No world of the game has any, but the original can show them.
    Trees,
}

/// A square of cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Square {
    /// The westernmost cells in it.
    pub west: i16,
    /// The southernmost cells in it.
    pub south: i16,
    /// How many cells its sides are long.
    pub size: u16,
}

/// A file with a part of what is far away.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Block {
    /// What it shows.
    pub kind: Kind,
    /// Where that is.
    pub square: Square,
}

/// A block to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShownBlock {
    /// Which one.
    pub block: Block,
    /// It can be seen from the cell that one is in. If not, it is only there for when one goes on.
    pub is_seen: bool,
    /// How much of it there is, from 0 to 1.
    pub amount: f32,
    /// It is appearing. Another one that disappears in its place has to show those points of the screen that this one
    /// leaves out.
    pub is_appearing: bool,
}

/// What is known about the file of a [`Block`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileState {
    /// There is no such file.
    Missing,
    /// It is not loaded yet.
    Waiting,
    /// It can be drawn.
    Ready,
}

/// The cells around the player whose real land and objects are there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadedCells {
    /// The cell in the south-west.
    pub first: [i32; 2],
    /// How many cells the sides are long.
    pub size: i32,
}

/// What the editor found out about which squares can be seen from a cell: a bit for each number of a square.
/// [`LandCell::visible_land`](f4_forms::cell::LandCell::visible_land) has it.
#[derive(Clone, Copy, Debug, Default)]
pub enum Sight<'a> {
    /// All of them. That is so in a room with a view, and for a camera that is high above everything in its cell.
    #[default]
    Everything,
    /// It depends on the cell. What a cell does not know can be seen.
    FromCells {
        /// The cell that one is in.
        here: Option<&'a [u8]>,
        /// That one and the eight around it. What can be seen from one of them is loaded.
        around: [Option<&'a [u8]>; 9],
    },
}

/// Where one looks from.
#[derive(Clone, Copy, Debug)]
pub struct View<'a> {
    /// The place of the camera in the world with the blocks. For a room with a view, that is less than in the room by
    /// the offset of its [`FarView`](f4_forms::cell::FarView).
    pub position: Vec2,
    /// The loaded cells, if one is in that world.
    pub loaded: Option<LoadedCells>,
    /// What can be seen.
    pub sight: Sight<'a>,
    /// How much farther buildings are divided: [`World::distance_change`](f4_forms::world::World::distance_change)
    /// times what regions change.
    pub distance_change: f32,
}

/// The blocks of a world that are there.
#[derive(Clone, Debug)]
pub struct Distant {
    squares: Squares,
    distances: Distances,
    crossfade: Crossfade,
    land: Layer,
    objects: Layer,
    trees: Trees,
    /// Which of the largest squares is the next to look at, or `None` before the first time.
    next: Option<usize>,
    /// Squares to look at before it is their turn.
    hurried: Vec<usize>,
}

/// What a choice depends on.
#[derive(Clone, Copy)]
struct Surroundings<'a> {
    squares: &'a Squares,
    distances: &'a Distances,
    view: &'a View<'a>,
    files: &'a dyn Fn(Block) -> FileState,
    fades: bool,
}

impl Square {
    /// Its cells in the order in which the meshes of the smallest blocks have them: from south to north, and then the
    /// next ones to the east.
    pub fn cells(self) -> impl Iterator<Item = [i32; 2]> {
        let size = i32::from(self.size);
        let [west, south] = self.first();
        (0..size * size).map(move |cell| [west + cell / size, south + cell % size])
    }

    fn first(self) -> [i32; 2] {
        [self.west.into(), self.south.into()]
    }

    fn side(self) -> f32 {
        f32::from(self.size) * Cell::SIZE
    }

    /// The square of the distance from a place to the nearest point in it.
    fn distance_squared(self, place: Vec2) -> f32 {
        let least = corner(self.first());
        let most = least + self.side();
        (least - place).max(place - most).max(Vec2::ZERO).length_squared()
    }
}

impl Block {
    /// The path of its file, for a world with this editor ID.
    pub fn path(self, world: &str) -> String {
        let Self { kind, square: Square { west, south, size } } = self;
        let (folder, extension) = match kind {
            Kind::Land => ("", "btr"),
            Kind::Objects => (r"Objects\", "bto"),
            Kind::Trees => (r"Trees\", "btt"),
        };
        format!(r"Meshes\Terrain\{world}\{folder}{world}.{size}.{west}.{south}.{extension}")
    }
}

impl LoadedCells {
    /// The cells around one, where `size` is `uGridsToLoad`, an odd number.
    pub fn around(cell: [i32; 2], size: i32) -> Self {
        Self { first: cell.map(|place| place - size / 2), size }
    }

    /// The south-western and the north-eastern corner, in game units.
    pub fn bounds(self) -> [Vec2; 2] {
        [0, self.size].map(|size| corner(self.first.map(|place| place + size)))
    }

    /// Whether they reach into a square or lie right beside it.
    pub fn touch(self, square: Square) -> bool {
        let size = i32::from(square.size);
        self.first
            .iter()
            .zip(square.first())
            .all(|(&loaded, place)| loaded + self.size >= place && loaded <= place + size)
    }
}

/// The south-western corner of a cell, in game units.
fn corner(cell: [i32; 2]) -> Vec2 {
    Vec2::from(cell.map(|place| place as f32)) * Cell::SIZE
}

impl Sight<'_> {
    /// Whether a square can be seen from the cell that one is in.
    fn is_seen_here(&self, square: usize) -> bool {
        match self {
            Self::Everything => true,
            Self::FromCells { here, .. } => is_seen(*here, square),
        }
    }

    /// Whether it can be seen from that one or a cell beside it.
    fn is_seen_around(&self, square: usize) -> bool {
        match self {
            Self::Everything => true,
            Self::FromCells { around, .. } => around.iter().any(|cell| is_seen(*cell, square)),
        }
    }
}

/// The number of a reference that a shape in a block of buildings depends on, if there is one. While that is disabled,
/// the shape is hidden as well.
pub fn needed_reference(nif: &Nif, shape: &TriShape) -> Option<u32> {
    const NAME: &str = "ToggleRefID";
    shape.geometry.placed.object.extra_data.iter().find_map(|&data| match nif.get(data) {
        Some(nif::Block::NiIntegerExtraData(data)) if data.name.eq_ignore_ascii_case(NAME) => Some(data.value),
        _ => None,
    })
}

/// Whether the bit of a square is set, or nothing is known.
fn is_seen(squares: Option<&[u8]>, square: usize) -> bool {
    squares.is_none_or(|bits| bits.get(square / 8).is_some_and(|byte| byte >> (square % 8) & 1 != 0))
}

impl Distant {
    /// A world without any blocks yet. `None` if its squares have sizes that there are no blocks for.
    pub fn new(terrain: &DistantTerrain, distances: Distances, crossfade: Crossfade) -> Option<Self> {
        let squares = Squares::new(terrain)?;
        let count = squares.len();
        Some(Self {
            squares,
            distances,
            crossfade,
            land: Layer::new(Kind::Land, count),
            objects: Layer::new(Kind::Objects, count),
            trees: Trees::new(count),
            next: None,
            hurried: Vec::new(),
        })
    }

    /// Goes on by a frame, which took `seconds`. `files` tells what is known about a file.
    ///
    /// This looks at one of the largest squares, each in its turn, and only the first time at all of them.
    pub fn update(&mut self, view: &View<'_>, seconds: f32, files: impl Fn(Block) -> FileState) {
        let Some(next) = self.next else {
            self.update_all(view, files);
            return;
        };
        self.objects.fade(seconds, &self.crossfade);
        let largest = self.squares.largest();
        let turn = largest[next];
        self.next = Some((next + 1) % largest.len());
        self.look_at(turn, view, &files);
        for square in mem::take(&mut self.hurried) {
            if square != turn {
                self.look_at(square, view, &files);
            }
        }
        self.finish(view, &files);
    }

    /// Looks at the whole world, such as after a journey to another place.
    pub fn update_all(&mut self, view: &View<'_>, files: impl Fn(Block) -> FileState) {
        self.next.get_or_insert(0);
        self.look_at(Squares::WORLD, view, &files);
        self.finish(view, &files);
    }

    /// Looks at all buildings, as other cells are loaded now. The real ones must not stand beside them for long.
    pub fn cells_changed(&mut self, view: &View<'_>, files: impl Fn(Block) -> FileState) {
        if self.next.is_none() {
            self.next = Some(0);
            self.look_at(Squares::WORLD, view, &files);
            return;
        }
        let (_, objects, _, surroundings) = self.parts(view, &files);
        objects.update(Squares::WORLD, &surroundings);
    }

    /// Looks at the largest square around a block in the next frame. Meant for when a file with land or trees was
    /// loaded: trees appear then.
    pub fn hurry(&mut self, block: Block) {
        let largest = self.squares.largest();
        let around = largest.iter().find(|&&large| self.squares.get(large).is_around(block.square));
        if let Some(&square) = around
            && !self.hurried.contains(&square)
        {
            self.hurried.push(square);
        }
    }

    /// The blocks that are there. Those of the same place can overlap while they fade.
    pub fn blocks(&self) -> impl Iterator<Item = ShownBlock> {
        let layers = [&self.land, &self.objects].into_iter();
        layers.flat_map(|layer| layer.blocks(&self.squares)).chain(self.trees.blocks(&self.squares))
    }

    /// The blocks whose files have to be loaded, or to stay so. Some can be there twice.
    pub fn wanted(&self) -> impl Iterator<Item = Block> {
        let layers = [&self.land, &self.objects].into_iter();
        layers.flat_map(|layer| layer.wanted(&self.squares)).chain(self.trees.wanted(&self.squares))
    }

    fn look_at(&mut self, square: usize, view: &View<'_>, files: &dyn Fn(Block) -> FileState) {
        let (land, objects, trees, surroundings) = self.parts(view, files);
        land.update(square, &surroundings);
        objects.update(square, &surroundings);
        trees.update(square, &surroundings);
    }

    fn finish(&mut self, view: &View<'_>, files: &dyn Fn(Block) -> FileState) {
        let (land, objects, _, surroundings) = self.parts(view, files);
        land.finish(&surroundings);
        objects.finish(&surroundings);
    }

    fn parts<'a>(
        &'a mut self,
        view: &'a View<'a>,
        files: &'a dyn Fn(Block) -> FileState,
    ) -> (&'a mut Layer, &'a mut Layer, &'a mut Trees, Surroundings<'a>) {
        let Self { squares, distances, crossfade, land, objects, trees, .. } = self;
        (land, objects, trees, Surroundings { squares, distances, view, files, fades: crossfade.is_on })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashSet};

    use super::*;

    const WORLD: DistantTerrain = DistantTerrain { west: 0, south: 0, size: 64, smallest: 4, largest: 32 };

    fn distant() -> Distant {
        Distant::new(&WORLD, Distances::default(), Crossfade::default()).unwrap()
    }

    fn view(cells_east: f32) -> View<'static> {
        let position = Vec2::new(cells_east, 2.0) * Cell::SIZE;
        View { position, loaded: None, sight: Sight::Everything, distance_change: 1.0 }
    }

    /// Stands somewhere until nothing changes any more.
    fn stand(distant: &mut Distant, cells_east: f32) {
        for _ in 0..200 {
            distant.update(&view(cells_east), 0.05, |block| match block.kind {
                Kind::Trees => FileState::Missing,
                Kind::Land | Kind::Objects => FileState::Ready,
            });
        }
    }

    fn overlaps(distant: &Distant) -> Vec<(Block, Block)> {
        let blocks: Vec<_> = distant.blocks().map(|shown| shown.block).collect();
        let pairs = blocks.iter().flat_map(|large| blocks.iter().map(move |small| (*large, *small)));
        pairs
            .filter(|(large, small)| large.kind == small.kind && large != small && large.square.is_around(small.square))
            .collect()
    }

    #[test]
    fn a_block_fades_once() {
        let mut distant = distant();
        stand(&mut distant, 60.0);
        let large = Block { kind: Kind::Objects, square: Square { west: 0, south: 0, size: 32 } };
        let amount = |distant: &Distant| distant.blocks().find(|shown| shown.block == large).map(|shown| shown.amount);
        assert_eq!(amount(&distant), Some(1.0));
        // It is too far away now, and is looked at in every fourth frame. In the original, it would begin anew each
        // time: 0.95, 0.9, 0.85, 1.0, 0.9, ...
        let mut before = 1.0;
        for frame in 0..24 {
            distant.update(&view(100.0), 0.05, |_| FileState::Ready);
            let now = amount(&distant).unwrap_or(0.0);
            assert!(now <= before, "{before}, then {now}");
            if frame >= 4 {
                assert!(now < before || now == 0.0, "it stays at {now}");
            }
            before = now;
        }
        assert_eq!(before, 0.0);
    }

    #[test]
    fn it_lists_all_files_that_it_needs() {
        let mut distant = distant();
        let mut loaded = HashSet::new();
        for cells_east in [2.0, 60.0, 2.0] {
            for _ in 0..300 {
                distant.update(&view(cells_east), 0.05, |block| {
                    if loaded.contains(&block) { FileState::Ready } else { FileState::Waiting }
                });
                // Nothing else is ever loaded, and the rest is forgotten.
                loaded = distant.wanted().collect();
            }
            let sizes = |kind| {
                let sizes = distant.blocks().filter(|shown| shown.block.kind == kind);
                sizes.map(|shown| shown.block.square.size).collect::<BTreeSet<_>>()
            };
            // The other half of the world begins 28 or 30 cells away.
            assert_eq!(sizes(Kind::Land), [4, 8, 16, 32].into(), "at {cells_east}");
            assert_eq!(sizes(Kind::Objects), [4, 8, 16, 32].into(), "at {cells_east}");
            assert_eq!(sizes(Kind::Trees), [4].into(), "at {cells_east}");
        }
    }

    #[test]
    fn worlds_with_other_sizes_are_refused() {
        let with = |size, smallest, largest| {
            let world = DistantTerrain { size, smallest, largest, ..WORLD };
            Distant::new(&world, Distances::default(), Crossfade::default()).is_some()
        };
        assert!(with(512, 4, 32) && with(4, 4, 4));
        assert!(!with(1024, 4, 32) && !with(0, 4, 32) && !with(64, 2, 32) && !with(64, 4, 64));
        assert!(!with(16, 4, 32) && !with(64, 32, 16) && !with(65, 4, 32));
    }

    #[test]
    fn blocks_never_stay_in_the_same_place() {
        let mut distant = distant();
        for cells_east in [2.0, 30.0, 2.0, 60.0, 2.0, 35.0, 12.0] {
            stand(&mut distant, cells_east);
            assert_eq!(overlaps(&distant), [], "at {cells_east}");
        }
    }
}
