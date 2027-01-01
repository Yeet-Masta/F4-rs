//! A small map as the editor would write it: two rooms beside each other, each a tile, with a door between them.

use glam::Vec3;

use super::{HEADER, NO_TILE, Sections, VERSION, tree::TreeHeader};
use crate::{
    Error,
    reader::Reader,
    visibility::{
        Border, Bounds, Cell, Cut, Gate, Object, ObjectId, Opening, Passage, PassageGate, PassageOpening, Place,
        Portal, Room, RoomList, ShownDistances, Side, StepBounds, Target, Tile, Tree, TreeNode, VisibilityMap,
    },
};

const LOW: [f32; 3] = [-100.0, 0.0, 0.0];
const HIGH: [f32; 3] = [100.0, 50.0, 40.0];
/// The place where the box is cut into two tiles.
const MIDDLE: f32 = 10.0;

/// Bits of a portal behind the number of its tile: that one has less detail.
const COARSE: u32 = 1 << 26;
/// It has doors.
const GATE: u32 = 1 << 27;
/// It leads out of the map.
const EXIT: u32 = 1 << 28;
/// It leads to higher coordinates.
const UP: u32 = 1 << 29;

/// A file that grows.
struct Writer(Vec<u8>);

/// What can be written into a file.
trait Written {
    fn bytes(&self) -> Vec<u8>;
}

impl Written for [u32] {
    fn bytes(&self) -> Vec<u8> {
        self.iter().flat_map(|number| number.to_le_bytes()).collect()
    }
}

impl Written for [f32] {
    fn bytes(&self) -> Vec<u8> {
        self.iter().flat_map(|number| number.to_le_bytes()).collect()
    }
}

impl Written for [u16] {
    fn bytes(&self) -> Vec<u8> {
        self.iter().flat_map(|number| number.to_le_bytes()).collect()
    }
}

impl Writer {
    /// Adds a list, and says where it is.
    fn add<T>(&mut self, list: &[T]) -> u32
    where
        [T]: Written,
    {
        self.0.resize(self.0.len().next_multiple_of(16), 0);
        let start = self.0.len() as u32;
        self.0.extend(list.bytes());
        start
    }
}

/// The header of a tree without cuts.
fn tree(width: u32, count: u32, nodes_at: u32, map_at: u32) -> [u32; 5] {
    [count << 5 | width, nodes_at, map_at, 0, 0]
}

/// A tile with one cell. `lists` has the cell's objects and rooms, each as a start and a length.
struct RawTile<'a> {
    bounds: [[f32; 3]; 2],
    is_leaf: bool,
    lists: [u32; 4],
    portals: &'a [[u32; 4]],
    /// Two bits for the only place of a leaf: the number of a cell, or that of a plane with the higher bit.
    place: u32,
}

impl RawTile<'_> {
    fn write(&self, file: &mut Writer) -> u32 {
        // The header comes first, and has places from its own start on.
        let start = file.add(&[0_u32; 20]);
        let cells = [&[0, self.portals.len() as u32], &self.lists[..]].concat();
        let cells_at = file.add(&cells) - start;
        // A box of steps: the lowest y and x, the highest x, the lowest z, the highest z and y.
        file.0.extend([2_u16, 1, 0xffff, 3, 5, 6].bytes());
        let portals_at = file.add(&self.portals.concat()) - start;
        let (tree, cuts_at, planes_at) = if self.is_leaf {
            let tree = tree(2, 1, file.add(&[3_u32]) - start, file.add(&[self.place]) - start);
            // Behind the plane is a wall, and before it the cell.
            let cuts_at = file.add(&[1 << 30 | 1 << 31, 0x0000_ffff_u32]) - start;
            (tree, cuts_at, file.add(&[0.0_f32, 0.6, 0.8, -7.5]) - start)
        } else {
            ([0; 5], 0, 0)
        };
        let size = file.0.len() as u32 - start;
        let count = u32::from(self.is_leaf);
        // One cell, and for leaves one room.
        let counts = 1 | count << 16;
        let numbers = [
            &tree[..],
            &[size << 8 | count, 0.25_f32.to_bits(), counts, cells_at, portals_at, cuts_at, count, planes_at, count],
        ];
        let header = [self.bounds.as_flattened().bytes(), numbers.concat().bytes()].concat();
        file.0[start as usize..][..header.len()].copy_from_slice(&header);
        start
    }
}

/// Two numbers for where a gate is: the start and the length of its list of doors, and of corners.
fn gate(doors: [u32; 2], corners: [u32; 2]) -> [u32; 2] {
    [doors, corners].map(|[start, length]| start << 12 | length)
}

fn small_map() -> Vec<u8> {
    let mut file = Writer(vec![0; HEADER]);
    // The root is cut across the first axis, and has two leaves.
    let nodes_at = file.add(&[0b11_11_00_u32]);
    let cuts_at = file.add(&[MIDDLE]);
    // The ways to the root, to the lower and to the upper half.
    let paths_at = file.add(&[0b01_11_10_u32]);
    let details_at = file.add(&[2.5_f32, 1.0, 1.0]);

    let [doors, [low, high]] = [gate([0, 1], [0, 2]), [0x0001_0002, 0x0003_0004]];
    let coarse = RawTile { bounds: [LOW, HIGH], is_leaf: false, lists: [0, 3, 0, 2], portals: &[], place: 0 };
    let left = RawTile {
        bounds: [LOW, [MIDDLE, HIGH[1], HIGH[2]]],
        is_leaf: true,
        lists: [0, 2, 0, 0],
        portals: &[[2 | GATE | UP, 0, doors[0], doors[1]], [NO_TILE | EXIT | 1 << 30, 9, low, high]],
        place: 0b10,
    };
    let right = RawTile {
        bounds: [[MIDDLE, LOW[1], LOW[2]], HIGH],
        is_leaf: true,
        lists: [1, 1, 1, 0],
        portals: &[[1 | GATE, 0, doors[0], doors[1]], [COARSE | UP | 2 << 30, 0xfffe, low, high]],
        place: 0,
    };
    let tiles = [coarse, left, right].map(|tile| tile.write(&mut file));
    let tiles_at = file.add(&tiles);

    let object_bounds_at = file.add(&[[1.0_f32, 2.0, 3.0, 4.0, 5.0, 6.0]; 3].concat());
    let object_distances_at = file.add(&[[1.0_f32, 2.0, 3.0, 16.0, 4.0, 5.0, 6.0, 25.0]; 3].concat());
    let ids_at = file.add(&[0x0012_3456_u32, 0xfdff_ffff, 0x0200_0abc]);
    // Objects 0 and 1, and object 2, with two bits for each number.
    let objects_at = file.add(&[0b01_10_10_00_u32]);
    // Rooms 0 and 1, with one bit for the first and two for how many.
    let rooms_in_cells_at = file.add(&[0b10_0_u32]);
    let widths = 2 | 2 << 5 | 1 << 10 | 2 << 15;
    let doors_at = file.add(&[0xfe00_0123_u32]);
    let corners: [[f32; 3]; 8] = [
        [9.0, 10.0, 0.0],
        [11.0, 20.0, 30.0],
        // The middle of a passage, its direction, its plane and two lengths, then corners.
        [10.0, 15.0, 15.0],
        [1.0, 0.0, 0.0],
        [-10.0, 8.0, 28.0],
        [10.0, 10.0, 0.0],
        [10.0, 20.0, 0.0],
        [10.0, 20.0, 30.0],
    ];
    let corners_at = file.add(corners.as_flattened());
    let gate_doors_at = file.add(&[0_u32]);
    let rooms_at = file.add(&[0_u32, 1]);
    file.0.extend([0_u16, 1, 2, 3, 4, 5].bytes());
    file.0.extend([1_u32, 1].bytes());
    file.0.extend([0_u16, 0, 0xffff, 0, 0xffff, 0xffff].bytes());
    let passage = gate([0, 1], [2, 6]);
    let passages_at = file.add(&[1 | GATE | UP, 0xffff_0000, passage[0], passage[1], 0, 0xffff_0007, low, high]);
    let cell_starts_at = file.add(&[0_u32, 1, 2, 3]);

    // One place at each side, with the cell or with a wall.
    let leaf_at = file.add(&[3_u32]);
    let [cell, wall] = [0_u32, 1].map(|number| tree(1, 1, leaf_at, file.add(&[number])));
    let mut sides = [cell; 10];
    sides[1] = wall;
    let borders_at = file.add(&sides.concat());
    let coarse_cells_at = file.add(&[0_u32]);
    // Each tile is at five sides of the map, and in one with less detail.
    let border_lists_at = file.add(&[5, coarse_cells_at, 1, 1, 5 << 3 | 5, coarse_cells_at, 1, 1]);

    let size = file.0.len() as u32;
    let mut made_with = [0; 128];
    made_with[..4].copy_from_slice(b"test");
    let header = [
        [VERSION, 0, size].bytes(),
        300.0_f32.to_le_bytes().to_vec(),
        0_u32.to_le_bytes().to_vec(),
        [LOW, HIGH].as_flattened().bytes(),
        [3 << 5, nodes_at, 0, 1, cuts_at].bytes(),
        [3, object_bounds_at, object_distances_at, 0, ids_at, widths].bytes(),
        [objects_at, 2, rooms_in_cells_at, 1].bytes(),
        [1, doors_at, corners_at, corners.len() as u32, gate_doors_at].bytes(),
        [2, rooms_at, passages_at, cell_starts_at].bytes(),
        [2, 3, 2, paths_at, details_at, tiles_at].bytes(),
        [border_lists_at, borders_at, 10, 0, 0, 0].bytes(),
        made_with.to_vec(),
        [0_u32; 5].bytes(),
    ]
    .concat();
    assert_eq!(header.len(), HEADER);
    file.0[..HEADER].copy_from_slice(&header);
    file.0
}

#[test]
fn everything_in_a_map_is_read() {
    let map = VisibilityMap::read(&small_map()).unwrap();

    let [low, high] = [LOW, HIGH].map(Vec3::from);
    let bounds = Bounds { low, high };
    let [left, right] = bounds.split(0, Some(MIDDLE));
    let leaf = Tree { nodes: vec![TreeNode::Leaf(0)] };
    let [x, y, z] = [0, 1, 2].map(|axis| [false, true].map(|is_up| Side { axis, is_up }));
    let cell = |portals, objects, rooms| Cell {
        portals,
        objects,
        rooms,
        bounds: StepBounds { low: [1, 2, 3], high: [0xffff, 6, 5] },
    };
    let cut = Cut { normal: Vec3::new(0.0, 0.6, 0.8), offset: -7.5, behind: Place::Solid, front: Place::Cell(0) };
    let borders = |sides: [Side; 5], wall| {
        let border =
            |(number, side)| Border { side, tree: leaf.clone(), cells: vec![(wall != Some(number)).then_some(0)] };
        sides.into_iter().enumerate().map(border).collect()
    };
    let coarse = Tile {
        bounds,
        tree: Tree::default(),
        places: Vec::new(),
        cuts: Vec::new(),
        margin: 0.25,
        detail: 2.5,
        cells: vec![cell(0..0, 0..2, RoomList::Several(0..1))],
        portals: Vec::new(),
        coarse_cells: Vec::new(),
        borders: Vec::new(),
    };
    let tiles = [
        Tile {
            bounds: left,
            tree: leaf.clone(),
            places: vec![Place::Cut(0)],
            cuts: vec![cut],
            detail: 1.0,
            cells: vec![cell(0..2, 0..1, RoomList::One(0))],
            portals: vec![
                Portal { target: Some(Target { tile: 2, cell: 0 }), side: x[1], opening: Opening::Gate(0) },
                Portal {
                    target: None,
                    side: y[0],
                    opening: Opening::Rectangle(StepBounds { low: [3, 9, 1], high: [4, 9, 2] }),
                },
            ],
            coarse_cells: vec![0],
            borders: borders([x[0], y[0], y[1], z[0], z[1]], Some(1)),
            ..coarse.clone()
        },
        Tile {
            bounds: right,
            tree: leaf.clone(),
            places: vec![Place::Cell(0)],
            cuts: vec![cut],
            detail: 1.0,
            cells: vec![cell(0..2, 1..2, RoomList::One(1))],
            portals: vec![
                Portal { target: Some(Target { tile: 1, cell: 0 }), side: x[0], opening: Opening::Gate(0) },
                Portal {
                    target: Some(Target { tile: 0, cell: 0 }),
                    side: z[1],
                    opening: Opening::Rectangle(StepBounds { low: [1, 3, 0xfffe], high: [2, 4, 0xfffe] }),
                },
            ],
            coarse_cells: vec![0],
            borders: borders([x[1], y[0], y[1], z[0], z[1]], None),
            ..coarse.clone()
        },
    ];
    let [left, right] = tiles;
    let object_bounds = Bounds { low: Vec3::new(1.0, 2.0, 3.0), high: Vec3::new(4.0, 5.0, 6.0) };
    let distances = ShownDistances { bounds: object_bounds, near_squared: 16.0, far_squared: 25.0 };
    let ids = [
        ObjectId::Placed(0x12_3456),
        ObjectId::Combined { cell: [31, 31], number: 0x3fff },
        ObjectId::PlacedElsewhere(0xabc),
    ];
    let expected = VisibilityMap {
        made_with: "test".into(),
        bounds,
        tree: Tree {
            nodes: vec![
                TreeNode::Split { axis: 0, at: Some(MIDDLE), children: 1 },
                TreeNode::Leaf(0),
                TreeNode::Leaf(1),
            ],
        },
        tiles: vec![Some(coarse), Some(left), Some(right)],
        least_detail_distance: 300.0,
        objects: ids.map(|id| Object { bounds: object_bounds, id, distances: Some(distances) }).to_vec(),
        object_runs: vec![0..2, 2..3],
        doors: vec![0x123],
        gates: vec![Gate {
            doors: vec![0],
            bounds: Bounds { low: Vec3::new(9.0, 10.0, 0.0), high: Vec3::new(11.0, 20.0, 30.0) },
        }],
        rooms: vec![
            Room { passages: 0..1, bounds: StepBounds { low: [1, 0, 3], high: [2, 5, 4] } },
            Room { passages: 1..2, bounds: StepBounds { low: [0; 3], high: [0xffff; 3] } },
        ],
        passages: vec![
            Passage {
                room: 1,
                side: x[1],
                opening: PassageOpening::Gate(Box::new(PassageGate {
                    doors: vec![0],
                    center: Vec3::new(10.0, 15.0, 15.0),
                    normal: Vec3::X,
                    offset: -10.0,
                    unknown_lengths: [8.0, 28.0],
                    corners: vec![Vec3::new(10.0, 10.0, 0.0), Vec3::new(10.0, 20.0, 0.0), Vec3::new(10.0, 20.0, 30.0)],
                })),
            },
            Passage {
                room: 0,
                side: x[0],
                opening: PassageOpening::Rectangle(StepBounds { low: [7, 1, 3], high: [7, 2, 4] }),
            },
        ],
        room_runs: vec![0..2],
    };
    assert_eq!(map, expected);
}

#[test]
fn a_byte_that_nothing_explains_is_an_error() {
    let mut file = small_map();
    let size = file.len() + 16;
    file.resize(size, 0);
    file[8..12].copy_from_slice(&(size as u32).to_le_bytes());
    assert!(matches!(VisibilityMap::read(&file), Err(Error::Unread { .. })));
}

#[test]
fn broken_maps_are_errors() {
    let file = small_map();
    for end in 0..file.len() {
        assert!(VisibilityMap::read(&file[..end]).is_err(), "only {end} bytes");
    }
    // Not every change can be noticed, but none may make the reader panic.
    let mut noticed = 0;
    for position in 0..file.len() {
        for change in [1, 0x20, 0x80, 0xff] {
            let mut file = file.clone();
            file[position] ^= change;
            noticed += usize::from(VisibilityMap::read(&file).is_err());
        }
    }
    assert!(noticed > file.len() * 2, "{noticed} of {} noticed", file.len() * 4);
}

/// Reads a tree that is the whole file.
fn read_tree(kinds_and_ranks: &[u8], count: u32) -> crate::Result<Tree> {
    let header = tree(0, count, 0, 0).bytes();
    let mut file = Sections { data: kinds_and_ranks, used: Vec::new() };
    let tree = TreeHeader::read(&mut Reader::new(&header))?.read_tree(&mut file, 0)?;
    file.finish()?;
    Ok(tree)
}

#[test]
fn large_trees_count_the_cuts_before_each_block() {
    // 256 boxes that are cut across the second axis, then 257 leaves. The latter start with the second block of 256.
    let mut file = [vec![0x55; 64], vec![0xff; 64], vec![3, 0, 0, 0]].concat();
    // From the start to blocks 1 and 2 of 256.
    file.extend([256_u16, 256].bytes());
    // From there to each block of 16, without the first. The last byte is full.
    file.extend((1..16).map(|block| block * 16));
    file.extend([0; 15 + 2]);

    let tree = read_tree(&file, 513).unwrap();
    assert_eq!(tree.nodes[255], TreeNode::Split { axis: 1, at: None, children: 511 });
    assert_eq!([256, 512].map(|number| tree.nodes[number]), [TreeNode::Leaf(0), TreeNode::Leaf(256)]);

    file[0x84 + 4] += 1;
    assert!(read_tree(&file, 513).is_err());
}

#[test]
fn a_tree_with_boxes_in_no_other_is_an_error() {
    // A leaf, then a box that would be cut into itself and the next one.
    assert!(read_tree(&[0b11_00_11, 0, 0, 0], 3).is_err());
    assert!(read_tree(&[0b11_11_00, 0, 0, 0], 3).is_ok());
    assert!(read_tree(&[0b11_00, 0, 0, 0], 2).is_err());
    assert_eq!(read_tree(&[], 0).unwrap(), Tree::default());
}
