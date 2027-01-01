//! Takes a file apart. Its header and the headers of its tiles say where lists are.
//!
//! Much is said twice, so that the game finds it fast: the numbers of leaves, ways through the tree, sums. Here that is
//! compared and then left out.

mod gates;
mod tree;

use std::ops::Range;

use glam::Vec3;

use self::{
    gates::{Gates, NO_TILE, RawPortal},
    tree::{TreeHeader, check_paths},
};
use super::{
    Border, Bounds, Cell, Cut, Object, ObjectId, Passage, Place, Portal, Room, RoomList, ShownDistances, Side,
    StepBounds, Target, Tile, Tree, TreeNode, VisibilityMap, bits::Bits,
};
use crate::{
    Error, Result,
    reader::{Number, Reader, text},
};

/// The only version that the game reads.
const VERSION: u32 = 0xd600_0012;

/// Size of the header.
const HEADER: usize = 0x150;

/// Size of the header of a tile.
const TILE_HEADER: usize = 0x50;

/// All lists start at multiples of this.
const ALIGNMENT: usize = 16;

/// A passage, which leads to no cell but to a whole room.
const NO_CELL: u16 = u16::MAX;

/// In place of the distance for the detail of a tile that is not there.
const NO_DETAIL: f32 = -1.0;

impl VisibilityMap {
    /// Reads a `.uvd` file.
    ///
    /// # Errors
    ///
    /// If the data is no such file, or if something in it is not what the editor writes there.
    pub fn read(data: &[u8]) -> Result<Self> {
        let mut file = Sections { data, used: Vec::new() };
        let header = Header::read(&mut file)?;
        let tree = header.tree.read_tree(&mut file, 0)?;
        let tile_starts: Vec<u32> = file.list(header.tiles_at, header.tile_count)?;
        let details: Vec<f32> = file.list(header.details_at, header.tile_count)?;
        check_paths(&mut file, &header, &tree)?;

        let mut gates = Gates::new(&header);
        let mut tiles = Vec::with_capacity(tile_starts.len());
        for (number, bounds) in tree.boxes(header.bounds).into_iter().enumerate() {
            let (start, detail) = (tile_starts[number], details[number]);
            let is_leaf = tree.is_leaf(number);
            let is_missing = start == 0;
            expect(is_missing == (detail == NO_DETAIL) && !(is_missing && is_leaf), 0, "a tile is missing")?;
            tiles.push(if is_missing {
                None
            } else {
                let place = TilePlace { start: start as usize, bounds, is_leaf, detail };
                Some(read_tile(&mut file, place, &tree, &mut gates)?)
            });
        }

        let objects = read_objects(&mut file, &header)?;
        let object_runs = header.object_runs.read(&mut file, objects.len())?;
        let rooms = read_rooms(&mut file, &header)?;
        let room_runs = header.room_runs.read(&mut file, rooms.len())?;
        for cell in tiles.iter_mut().flatten().flat_map(|tile| &mut tile.cells) {
            cell.objects = run_range(&object_runs, &cell.objects)?;
            if let RoomList::Several(range) = &mut cell.rooms {
                *range = run_range(&room_runs, range)?;
            }
        }
        let passages = read_passages(&mut file, &header, &rooms, &mut gates)?;
        read_borders(&mut file, &header, &tree, &mut tiles)?;
        let doors: Vec<u32> = file.list(header.doors_at, header.door_count)?;
        expect(doors.iter().all(|door| door >> 24 == 0xfe), header.doors_at, "a door has an unknown kind of ID")?;
        let gates = gates.finish()?;
        let cell_starts: Vec<u32> = file.list(header.cell_starts_at, header.tile_count + 1)?;
        file.finish()?;

        let map = Self {
            made_with: header.made_with,
            bounds: header.bounds,
            tree,
            tiles,
            least_detail_distance: header.least_detail_distance,
            objects,
            object_runs,
            doors: doors.into_iter().map(|door| door & 0xff_ffff).collect(),
            gates,
            rooms,
            passages,
            room_runs,
        };
        map.check(&cell_starts)?;
        Ok(map)
    }

    /// Checks that everything that is named is there. `cell_starts` has the number of cells before each tile.
    fn check(&self, cell_starts: &[u32]) -> Result<()> {
        let cells_of = |tile: usize| self.tiles.get(tile).and_then(Option::as_ref).map_or(0, |tile| tile.cells.len());
        let is_cell = |target: Target| target.cell < cells_of(target.tile);
        let mut before = 0;
        for (number, &start) in cell_starts.iter().enumerate() {
            expect(start as usize == before, 0, "the cells are not counted right")?;
            before += cells_of(number);
        }
        for tile in self.tiles.iter().flatten() {
            expect(tile.portals.iter().filter_map(|portal| portal.target).all(is_cell), 0, "a portal leads nowhere")?;
            let is_room = tile.cells.iter().all(|cell| match cell.rooms {
                RoomList::One(room) => room < self.rooms.len(),
                RoomList::Several(_) => true,
            });
            expect(is_room, 0, "a cell is in no room")?;
        }
        expect(self.passages.iter().all(|passage| passage.room < self.rooms.len()), 0, "a passage leads nowhere")
    }
}

/// An error, unless what the editor always writes is there.
fn expect(is_right: bool, position: usize, problem: &str) -> Result<()> {
    if is_right { Ok(()) } else { Err(Error::Invalid { position, problem: problem.into() }) }
}

/// Places as numbers.
fn position(offset: u32) -> usize {
    offset as usize
}

/// A file whose parts are read in any order.
struct Sections<'a> {
    data: &'a [u8],
    /// Which parts were read.
    used: Vec<Range<usize>>,
}

impl<'a> Sections<'a> {
    /// The part from `start` on.
    fn section(&mut self, start: usize, size: usize) -> Result<&'a [u8]> {
        let left = self.data.len().saturating_sub(start);
        let part = self.data.get(start..).and_then(|data| data.get(..size));
        let part = part.ok_or(Error::EndOfData { position: start, wanted: size, left })?;
        self.used.push(start..start + size);
        Ok(part)
    }

    /// A list of numbers, or of arrays of them.
    fn list<T: Number>(&mut self, start: usize, count: usize) -> Result<Vec<T>> {
        // All numbers and arrays of them are as large in memory as they are in files.
        Reader::new(self.section(start, size_of::<T>().saturating_mul(count))?).list(count)
    }

    /// Numbers of `width` bits.
    fn bits(&mut self, start: usize, width: u32, count: usize) -> Result<Bits<'a>> {
        Ok(Bits::new(self.section(start, Bits::size(width, count))?))
    }

    /// Checks that everything was read, apart from zeros that fill up what comes before a list.
    fn finish(&mut self) -> Result<()> {
        self.used.sort_by_key(|part| (part.start, part.end));
        let mut end = 0;
        for part in self.used.iter().chain([&(self.data.len()..self.data.len())]) {
            let gap = self.data.get(end..part.start).unwrap_or_default();
            if gap.len() >= ALIGNMENT || gap.iter().any(|&byte| byte != 0) {
                return Err(Error::Unread { position: end, left: gap.len() });
            }
            end = end.max(part.end);
        }
        Ok(())
    }
}

struct Header {
    made_with: Box<str>,
    bounds: Bounds,
    least_detail_distance: f32,
    tree: TreeHeader,
    object_count: usize,
    object_bounds_at: usize,
    object_distances_at: usize,
    object_ids_at: usize,
    object_runs: RunsHeader,
    room_runs: RunsHeader,
    door_count: usize,
    doors_at: usize,
    gate_corners_at: usize,
    gate_corner_count: usize,
    gate_doors_at: usize,
    room_count: usize,
    rooms_at: usize,
    passages_at: usize,
    cell_starts_at: usize,
    leaf_count: usize,
    tile_count: usize,
    path_width: u32,
    paths_at: usize,
    details_at: usize,
    tiles_at: usize,
    border_lists_at: usize,
    borders_at: usize,
    border_count: usize,
}

impl Header {
    fn read(file: &mut Sections) -> Result<Self> {
        let mut reader = Reader::new(file.section(0, HEADER)?);
        if reader.read::<u32>()? != VERSION {
            return Err(reader.invalid("this is not visibility of the version that the game reads"));
        }
        // The game does not look at the checksum (CRC-32C of what follows) either.
        let _checksum: u32 = reader.read()?;
        let size: u32 = reader.read()?;
        expect(size as usize == file.data.len(), 8, "the file does not have the size that it names")?;
        let least_detail_distance = reader.read()?;
        let limits: u32 = reader.read()?;
        let bounds = read_bounds(&mut reader)?;
        let tree = TreeHeader::read(&mut reader)?;
        let [object_count, object_bounds_at, object_distances_at, id_lists_at, object_ids_at] = reader.read()?;
        let widths: u32 = reader.read()?;
        let [objects_at, object_run_count, rooms_in_cells_at, room_run_count] = reader.read()?;
        let [door_count, doors_at, gate_corners_at, gate_corner_count, gate_doors_at] = reader.read()?;
        let [room_count, rooms_at, passages_at, cell_starts_at] = reader.read()?;
        let [leaf_count, tile_count, path_width, paths_at, details_at, tiles_at] = reader.read()?;
        let [border_lists_at, borders_at, border_count] = reader.read()?;
        let joined: [u32; 3] = reader.read()?;
        let made_with = text(reader.bytes(128)?).into();
        let limit_lists: [u32; 5] = reader.read()?;
        reader.finish()?;

        // Umbra can also limit the distance for each direction, give objects several IDs and join maps. The editor uses
        // none of that.
        let unused = [limits, id_lists_at, widths >> 20];
        let is_unused = unused.iter().chain(&joined).chain(&limit_lists).all(|&field| field == 0);
        expect(is_unused, 0, "it has parts that the editor does not write")?;
        expect(tree.map_at == 0, 0x34, "the tree of tiles has a map")?;
        expect(tree.node_count == tile_count as usize, 0x90, "there are not as many tiles as boxes")?;
        Ok(Self {
            made_with,
            bounds,
            least_detail_distance,
            tree,
            object_count: object_count as usize,
            object_bounds_at: position(object_bounds_at),
            object_distances_at: position(object_distances_at),
            object_ids_at: position(object_ids_at),
            object_runs: RunsHeader::new(objects_at, object_run_count, widths),
            room_runs: RunsHeader::new(rooms_in_cells_at, room_run_count, widths >> 10),
            door_count: door_count as usize,
            doors_at: position(doors_at),
            gate_corners_at: position(gate_corners_at),
            gate_corner_count: gate_corner_count as usize,
            gate_doors_at: position(gate_doors_at),
            room_count: room_count as usize,
            rooms_at: position(rooms_at),
            passages_at: position(passages_at),
            cell_starts_at: position(cell_starts_at),
            leaf_count: leaf_count as usize,
            tile_count: tile_count as usize,
            path_width,
            paths_at: position(paths_at),
            details_at: position(details_at),
            tiles_at: position(tiles_at),
            border_lists_at: position(border_lists_at),
            borders_at: position(borders_at),
            border_count: border_count as usize,
        })
    }
}

fn read_bounds(reader: &mut Reader) -> Result<Bounds> {
    let [low, high]: [[f32; 3]; 2] = reader.read()?;
    Ok(Bounds { low: low.into(), high: high.into() })
}

/// The box around something, in steps of a larger one.
fn read_step_bounds(reader: &mut Reader) -> Result<StepBounds> {
    let [low_y, low_x, high_x, low_z, high_z, high_y] = reader.read()?;
    Ok(StepBounds { low: [low_x, low_y, low_z], high: [high_x, high_y, high_z] })
}

/// Where a list of runs is.
struct RunsHeader {
    at: usize,
    count: usize,
    /// How many bits the first number of a run has.
    start_width: u32,
    /// How many bits its length has.
    length_width: u32,
}

impl RunsHeader {
    fn new(at: u32, count: u32, widths: u32) -> Self {
        let [start_width, length_width] = [widths & 0x1f, widths >> 5 & 0x1f];
        Self { at: position(at), count: count as usize, start_width, length_width }
    }

    /// Reads runs of numbers below `end`.
    fn read(&self, file: &mut Sections, end: usize) -> Result<Vec<Range<u32>>> {
        let mut bits = file.bits(self.at, self.start_width + self.length_width, self.count)?;
        let run = |_| {
            let (start, length) = (bits.next(self.start_width), bits.next(self.length_width));
            start..start + length
        };
        let runs: Vec<_> = (0..self.count).map(run).collect();
        let are_right = runs.iter().all(|run| !run.is_empty() && run.end as usize <= end);
        expect(are_right, self.at, "a list names what is not there")?;
        Ok(runs)
    }
}

/// Which runs have the `wanted.len()` numbers from run `wanted.start` on.
fn run_range(runs: &[Range<u32>], wanted: &Range<usize>) -> Result<Range<usize>> {
    let mut left = wanted.len();
    let mut end = wanted.start;
    while left > 0 {
        let run = runs.get(end).filter(|run| run.len() <= left);
        let run = run.ok_or_else(|| Error::Invalid { position: 0, problem: "a list ends within a run".into() })?;
        left -= run.len();
        end += 1;
    }
    Ok(wanted.start.min(end)..end)
}

/// What the rest of the file says about a tile.
struct TilePlace {
    start: usize,
    bounds: Bounds,
    is_leaf: bool,
    detail: f32,
}

/// Reads a tile, but for what is at the sides of the map.
fn read_tile(file: &mut Sections, place: TilePlace, tree_of_tiles: &Tree, gates: &mut Gates) -> Result<Tile> {
    let TilePlace { start, bounds, is_leaf, detail } = place;
    let mut header = Reader::new(file.section(start, TILE_HEADER)?);
    let own_bounds = read_bounds(&mut header)?;
    let tree_header = TreeHeader::read(&mut header)?;
    let size: u32 = header.read()?;
    let margin = header.read()?;
    let [cell_count, room_count]: [u16; 2] = header.read()?;
    let [cells_at, portals_at] = header.read::<[u32; 2]>()?.map(|at| start + position(at));
    let [cuts_at, cut_count, planes_at, plane_count] = header.read::<[u32; 4]>()?.map(|field| field as usize);
    header.finish()?;
    expect(own_bounds == bounds, start, "a tile is not where the tree says")?;
    expect(size & 0xff == u32::from(is_leaf), start, "only leaves have all details")?;
    expect(start + (size >> 8) as usize <= file.data.len(), start, "a tile is too large")?;

    let mut cells = Vec::with_capacity(cell_count.into());
    let mut portal_count = 0;
    let mut one_room = Vec::new();
    let mut reader = Reader::new(file.section(cells_at, usize::from(cell_count) * 36)?);
    for _ in 0..cell_count {
        let [first_portal, portals, first_run, objects, room, rooms] = reader.read::<[u32; 6]>()?.map(|n| n as usize);
        expect(first_portal == portal_count, cells_at, "the portals of cells are not in their order")?;
        portal_count += portals;
        let rooms = if rooms == 0 {
            one_room.push(room);
            RoomList::One(room)
        } else {
            RoomList::Several(room..room + rooms)
        };
        cells.push(Cell {
            portals: first_portal..portal_count,
            objects: first_run..first_run + objects,
            rooms,
            bounds: read_step_bounds(&mut reader)?,
        });
    }
    one_room.sort_unstable();
    one_room.dedup();
    let is_counted = usize::from(room_count) == one_room.len() || (!is_leaf && room_count == 0);
    expect(is_counted, start, "the rooms of a tile are not counted right")?;

    let mut reader = Reader::new(file.section(portals_at, portal_count.saturating_mul(16))?);
    let mut portals = Vec::with_capacity(portal_count);
    for _ in 0..portal_count {
        let portal = RawPortal::read(&mut reader)?;
        let target = Target { tile: portal.target as usize, cell: portal.cell.into() };
        let is_right = if portal.is_exit {
            (portal.target, portal.cell, portal.is_gate, portal.is_coarse) == (NO_TILE, 0, false, false)
        } else {
            portal.is_coarse != tree_of_tiles.is_leaf(target.tile)
        };
        expect(is_right, portals_at, "a portal does not say right where it leads to")?;
        let opening = gates.read_opening(file, &portal)?;
        portals.push(Portal { target: (!portal.is_exit).then_some(target), side: portal.side, opening });
    }

    let places = PlaceReader { cells: cells.len(), cuts: cut_count };
    let cuts = places.read_cuts(file, start + cuts_at, start + planes_at, plane_count)?;
    let tree = tree_header.read_tree(file, start)?;
    let map = tree_header.read_map(file, start)?;
    Ok(Tile {
        bounds,
        places: map.into_iter().map(|number| places.in_map(number, tree_header.width)).collect::<Result<_>>()?,
        tree,
        cuts,
        margin,
        detail,
        cells,
        portals,
        coarse_cells: Vec::new(),
        borders: Vec::new(),
    })
}

/// What a tile can have at a place.
struct PlaceReader {
    cells: usize,
    cuts: usize,
}

impl PlaceReader {
    fn cell(&self, number: usize) -> Result<Place> {
        expect(number < self.cells, 0, "there is no such cell in a tile")?;
        Ok(Place::Cell(number))
    }

    fn cut(&self, number: usize) -> Result<Place> {
        expect(number < self.cuts, 0, "there is no such plane in a tile")?;
        Ok(Place::Cut(number))
    }

    /// The highest of `width` bits says that a place is cut by planes.
    fn in_map(&self, number: Option<u32>, width: u32) -> Result<Place> {
        let Some(number) = number else { return Ok(Place::Solid) };
        let is_cut = 1 << (width - 1);
        if number & is_cut == 0 { self.cell(number as usize) } else { self.cut((number & !is_cut) as usize) }
    }

    fn read_cuts(&self, file: &mut Sections, start: usize, planes_at: usize, plane_count: usize) -> Result<Vec<Cut>> {
        const SOLID: u16 = u16::MAX;

        let planes: Vec<[f32; 4]> = file.list(planes_at, plane_count)?;
        let mut reader = Reader::new(file.section(start, self.cuts.saturating_mul(8))?);
        let mut cuts = Vec::with_capacity(self.cuts);
        for _ in 0..self.cuts {
            let plane: u32 = reader.read()?;
            let sides: [u16; 2] = reader.read()?;
            let side = |number: u16, is_cell: bool| match number {
                SOLID if is_cell => Ok(Place::Solid),
                _ if is_cell => self.cell(number.into()),
                _ => self.cut(number.into()),
            };
            let [x, y, z, offset] = *planes
                .get((plane & 0x3fff_ffff) as usize)
                .ok_or_else(|| reader.invalid("there is no such plane in a tile"))?;
            cuts.push(Cut {
                normal: Vec3::new(x, y, z),
                offset,
                behind: side(sides[0], plane >> 30 & 1 == 1)?,
                front: side(sides[1], plane >> 31 == 1)?,
            });
        }
        Ok(cuts)
    }
}

fn read_objects(file: &mut Sections, header: &Header) -> Result<Vec<Object>> {
    let count = header.object_count;
    let ids: Vec<u32> = file.list(header.object_ids_at, count)?;
    let mut bounds = Reader::new(file.section(header.object_bounds_at, count.saturating_mul(24))?);
    let has_distances = header.object_distances_at != 0;
    let distances_size = if has_distances { count.saturating_mul(32) } else { 0 };
    let mut distances = Reader::new(file.section(header.object_distances_at, distances_size)?);
    let mut read_distances = || -> Result<_> {
        let [[x, y, z, near_squared], high]: [[f32; 4]; 2] = distances.read()?;
        let bounds = Bounds { low: Vec3::new(x, y, z), high: Vec3::new(high[0], high[1], high[2]) };
        Ok(ShownDistances { bounds, near_squared, far_squared: high[3] })
    };
    ids.into_iter()
        .map(|id| {
            let distances = has_distances.then(&mut read_distances).transpose()?;
            Ok(Object { bounds: read_bounds(&mut bounds)?, id: ObjectId::new(id), distances })
        })
        .collect()
}

fn read_rooms(file: &mut Sections, header: &Header) -> Result<Vec<Room>> {
    let mut reader = Reader::new(file.section(header.rooms_at, header.room_count.saturating_mul(20))?);
    let mut end = 0;
    let mut rooms = Vec::with_capacity(header.room_count);
    for _ in 0..header.room_count {
        let [first, count] = reader.read::<[u32; 2]>()?.map(|number| number as usize);
        expect(first == end, header.rooms_at, "the passages of rooms are not in their order")?;
        end += count;
        rooms.push(Room { passages: first..end, bounds: read_step_bounds(&mut reader)? });
    }
    Ok(rooms)
}

fn read_passages(file: &mut Sections, header: &Header, rooms: &[Room], gates: &mut Gates) -> Result<Vec<Passage>> {
    let count = rooms.last().map_or(0, |room| room.passages.end);
    let mut reader = Reader::new(file.section(header.passages_at, count.saturating_mul(16))?);
    let passage = |_| {
        let portal = RawPortal::read(&mut reader)?;
        let is_passage = (portal.cell, portal.is_coarse, portal.is_exit) == (NO_CELL, false, false);
        expect(is_passage, header.passages_at, "a passage does not lead to a room")?;
        let opening = gates.read_passage(file, &portal)?;
        Ok(Passage { room: portal.target as usize, side: portal.side, opening })
    };
    (0..count).map(passage).collect()
}

/// Reads what is at the sides of the map.
fn read_borders(file: &mut Sections, header: &Header, tree: &Tree, tiles: &mut [Option<Tile>]) -> Result<()> {
    let lists: Vec<[u32; 4]> = file.list(header.border_lists_at, header.leaf_count)?;
    let mut borders = Reader::new(file.section(header.borders_at, header.border_count.saturating_mul(20))?);
    let coarser = count_coarser(tree, tiles);
    let mut count = 0;
    let leaves = tiles.iter_mut().zip(coarser).enumerate().filter(|&(number, _)| tree.is_leaf(number));
    let mut lists = lists.into_iter();
    for (tile, coarser) in leaves.filter_map(|(_, (tile, coarser))| Some((tile.as_mut()?, coarser))) {
        let [first, cells_at, width, levels] = lists
            .next()
            .ok_or_else(|| Error::Invalid { position: header.border_lists_at, problem: "too few leaves".into() })?;
        let sides = sides_within(tile.bounds, header.bounds);
        let has_sides = !sides.is_empty();
        let is_right = (first & 7) as usize == sides.len() && first >> 3 == if has_sides { count } else { 0 };
        expect(is_right, header.border_lists_at, "the sides of the map are not in their order")?;
        count += first & 7;
        let expected = if has_sides { coarser } else { 0 };
        expect(levels as usize == expected && width <= 32, header.border_lists_at, "too few tiles with less detail")?;
        let numbers = tile.cells.len() * levels as usize;
        let mut coarse_cells = file.bits(position(cells_at), width, numbers)?;
        tile.coarse_cells = (0..numbers).map(|_| coarse_cells.next(width)).collect();
        for side in sides {
            let tree_header = TreeHeader::read(&mut borders)?;
            let tree = tree_header.read_tree(file, 0)?;
            let cells = tree_header.read_map(file, 0)?;
            let cells: Vec<_> = cells.into_iter().map(|cell| cell.map(|cell| cell as usize)).collect();
            let are_right = cells.iter().flatten().all(|&cell| cell < tile.cells.len());
            expect(are_right, tree_header.map_at, "there is no such cell at the side of a tile")?;
            tile.borders.push(Border { side, tree, cells });
        }
    }
    expect(lists.next().is_none(), header.border_lists_at, "too many leaves")?;
    borders.finish()
}

/// Which sides of a box are also sides of the one around it.
fn sides_within(inner: Bounds, outer: Bounds) -> Vec<Side> {
    let mut sides = Vec::new();
    for axis in 0..3 {
        if inner.low[axis] == outer.low[axis] {
            sides.push(Side { axis, is_up: false });
        }
        if inner.high[axis] == outer.high[axis] {
            sides.push(Side { axis, is_up: true });
        }
    }
    sides
}

/// How many tiles with less detail are around each one.
fn count_coarser(tree: &Tree, tiles: &[Option<Tile>]) -> Vec<usize> {
    let mut counts = vec![0; tree.nodes.len()];
    for (number, node) in tree.nodes.iter().enumerate() {
        if let TreeNode::Split { children, .. } = *node {
            let count = counts[number] + usize::from(tiles[number].is_some());
            counts[children..children + 2].fill(count);
        }
    }
    counts
}

#[cfg(test)]
mod tests;
