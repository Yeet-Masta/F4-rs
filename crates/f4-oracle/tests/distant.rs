//! What is beyond the loaded cells, compared with the game.

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet, HashMap},
    ffi::{CStr, c_char, c_void},
    mem,
    ops::Range,
    ptr, slice,
    sync::atomic::{AtomicUsize, Ordering},
};

use f4_core::random::Random;
use f4_formats::{
    nif::{self, Nif, shape::VertexPart},
    plugin::Tag,
    reader::Reader,
    terrain::DistantTerrain,
};
use f4_oracle::{
    data::{self, check_archived},
    game::{Game, game},
    records::GameForm,
    shading::{Memory, nothing},
};
use f4_scene::distant::{
    Block, Crossfade, Distances, Distant, DistantTree, FileState, Kind, LoadedCells, ShownBlock, Sight, Square,
    TreeGroup, TreeLook, View, needed_reference, read_tree_looks, read_trees,
};
use glam::Vec2;

const CELL: f32 = 4096.0;
const COMMONWEALTH: DistantTerrain = DistantTerrain { west: -96, south: -96, size: 256, smallest: 4, largest: 32 };
/// Large enough for a square that is too large for a block.
const SMALL_WORLD: DistantTerrain = DistantTerrain { west: -40, south: -24, size: 64, smallest: 4, largest: 32 };
const DIAMOND_CITY: DistantTerrain = DistantTerrain { west: -2, south: -2, size: 32, smallest: 4, largest: 32 };

/// A loaded file in the game's memory: the entry in its table of files, what it keeps for a block, and the mesh.
#[repr(C)]
struct File {
    entry: [u32; 8],
    block_address: *const u32,
    block: [u32; 40],
    mesh: Mesh,
}

/// Stands for an `NiAVObject`, as far as it can be hidden.
#[repr(C)]
struct Mesh {
    functions: *const usize,
    _a: [u32; 64],
    flags: u32,
}

const ENTRY_STATE: usize = 3;
const IS_LOADING: u32 = 0x1000_0000;
const IS_LOADED: u32 = 0x3000_0000;
/// Where a block of trees says that it is there. Here the others do so as well.
const IS_ATTACHED: usize = 0x81;
const IS_HIDDEN: u32 = 1;

/// The files that both sides see.
#[derive(Default)]
struct Files {
    /// Those that are there. The value is how many frames loading takes.
    times: HashMap<Block, u32>,
    /// Those that the game has asked for. They stay in memory, as the game can have their address.
    asked: BTreeMap<Block, (Box<File>, Option<u32>)>,
}

thread_local! {
    static FILES: RefCell<Files> = RefCell::default();
    static CELLS: RefCell<HashMap<u32, usize>> = RefCell::default();
    static HIGHEST: Cell<Option<f32>> = const { Cell::new(None) };
    static LOADED_BOUNDS: Cell<[i32; 4]> = const { Cell::new([0; 4]) };
}

impl Files {
    fn state(&self, block: Block) -> FileState {
        match self.asked.get(&block) {
            _ if !self.times.contains_key(&block) => FileState::Missing,
            Some((_, None)) => FileState::Ready,
            _ => FileState::Waiting,
        }
    }

    /// Goes on by a frame, and gives the files that are loaded now.
    fn load(&mut self) -> Vec<Block> {
        let mut loaded = Vec::new();
        for (block, (file, time)) in &mut self.asked {
            match time {
                Some(0) => {
                    *time = None;
                    file.entry[ENTRY_STATE] = IS_LOADED;
                    loaded.push(*block);
                }
                Some(time) => *time -= 1,
                None => {}
            }
        }
        loaded
    }

    /// Forgets the contents of files. If the game still needed one, it would show something else from now on.
    fn unload(&mut self, is_unused: impl Fn(&Block) -> bool) {
        for (block, (file, time)) in self.asked.iter_mut().filter(|(block, _)| is_unused(block)) {
            *time = Some(self.times[block]);
            file.entry[ENTRY_STATE] = IS_LOADING;
        }
    }
}

/// Stands for the three functions `Request`, which look for a file and begin to load it.
unsafe fn ask(kind: Kind, handle: *mut *const File, [west, south]: [i16; 2], size: i32) -> i32 {
    const MISSING: i32 = 1;
    const LATER: i32 = 6;
    static FUNCTIONS: [extern "win64" fn(*mut Mesh, bool); 64] = [hide; 64];

    let block = Block { kind, square: Square { west, south, size: size as u16 } };
    FILES.with_borrow_mut(|files| {
        let Some(&time) = files.times.get(&block) else {
            // SAFETY: the game passes a place for the address.
            unsafe { *handle = ptr::null() };
            return MISSING;
        };
        let (file, _) = files.asked.entry(block).or_insert_with(|| {
            let mesh = Mesh { functions: FUNCTIONS.as_ptr().cast(), _a: [0; 64], flags: 0 };
            let mut file = Box::new(File { entry: [0; 8], block_address: ptr::null(), block: [0; 40], mesh });
            file.entry[ENTRY_STATE] = IS_LOADING;
            file.block_address = file.block.as_ptr();
            // The mesh is the second thing that a block of land or of buildings has.
            let mesh = (&raw const file.mesh) as usize;
            file.block[2..4].copy_from_slice(&[mesh as u32, (mesh >> 32) as u32]);
            (file, Some(time))
        });
        // SAFETY: as above.
        unsafe { *handle = &raw const **file };
        LATER
    })
}

unsafe extern "win64" fn ask_for_land(handle: *mut *const File, _: usize, size: i32, x: i16, y: i16) -> i32 {
    // SAFETY: the game passes a handle.
    unsafe { ask(Kind::Land, handle, [x, y], size) }
}

unsafe extern "win64" fn ask_for_objects(handle: *mut *const File, _: usize, size: i32, x: i16, y: i16) -> i32 {
    // SAFETY: the game passes a handle.
    unsafe { ask(Kind::Objects, handle, [x, y], size) }
}

unsafe extern "win64" fn ask_for_trees(handle: *mut *const File, _: usize, size: i32, x: i16, y: i16) -> i32 {
    // SAFETY: the game passes a handle.
    unsafe { ask(Kind::Trees, handle, [x, y], size) }
}

/// Stands for `NiAVObject::SetAppCulled`.
extern "win64" fn hide(mesh: *mut Mesh, is_hidden: bool) {
    // SAFETY: only our own meshes have this function.
    unsafe { (*mesh).flags = u32::from(is_hidden) };
}

/// Stand for `BGSTerrainChunk::Show` and `Hide`.
unsafe extern "win64" fn show_land(block: *const *mut Mesh) {
    // SAFETY: the game passes a block, whose second field is the mesh.
    hide(unsafe { *block.add(1) }, false);
}

unsafe extern "win64" fn hide_land(block: *const *mut Mesh) {
    // SAFETY: as above.
    hide(unsafe { *block.add(1) }, true);
}

/// Stands for the functions `Attach` and `Detach` of all blocks. What was not there can be seen again.
unsafe extern "win64" fn attach(block: *mut u8) {
    // SAFETY: the game passes a block, which is large enough and has a mesh.
    unsafe {
        if block.add(IS_ATTACHED).replace(1) == 0 {
            hide(*block.cast::<*mut Mesh>().add(1), false);
        }
    }
}

unsafe extern "win64" fn detach(block: *mut u8) {
    // SAFETY: as above.
    unsafe { *block.add(IS_ATTACHED) = 0 };
}

/// Stands for `BGSTerrainNode::StartFade`, without what the port does not do either, see `CHANGES.md`: a block that
/// fades already does not begin anew, and does not fade twice as fast from then on. A square that is left is not divided
/// any more.
unsafe extern "win64" fn start_fade(node: *mut Node, fading: u32) {
    const ACTIVE: *const usize = 0x145a54488 as *const usize;
    const FADES: *const bool = Original::FADES as *const bool;
    const OBJECTS: u32 = 2;
    // SAFETY: the game passes one of its nodes, has a manager, and these are the types of the setting, of `UnloadData`
    // and of `AddFadeNode`.
    unsafe {
        let node = &mut *node;
        if node.state & Node::HAS_OBJECTS == 0 {
            if fading == Node::IS_LEAVING && node.state & Node::HAS_DIVIDED_OBJECTS != 0 {
                node.state = node.state & !Node::HAS_DIVIDED_OBJECTS | Node::HAS_NO_OBJECTS;
            }
        } else if *FADES {
            let before = node.state & Node::IS_FADING;
            if before != fading {
                node.state = node.state & !Node::IS_FADING | fading;
                node.fade = if fading == Node::IS_APPEARING { 0.0 } else { 1.0 };
                if before == 0 {
                    let add: unsafe extern "win64" fn(usize, *mut Node) = mem::transmute(0x1407c7ef0_usize);
                    add(*ACTIVE, node);
                }
            }
        } else if fading != Node::IS_APPEARING {
            let unload: unsafe extern "win64" fn(*mut Node, u32) = mem::transmute(0x1407c5d30_usize);
            unload(node, OBJECTS);
            if fading == Node::IS_DIVIDING {
                node.state = node.state & !Node::HAS_NO_OBJECTS | Node::HAS_DIVIDED_OBJECTS;
            }
        }
    }
}

/// Stands for `BGSQueuedObjectInitialLoad::CheckValid`. Here a block does not appear if it is there already.
unsafe extern "win64" fn can_appear(update: *const *const Node) -> bool {
    // SAFETY: the second field of an update is its node. A node has four children or none, and maybe a parent.
    unsafe {
        let node = &**update.add(1);
        let has_objects = |node: &Node| node.state & Node::HAS_OBJECTS != 0;
        let is_empty = |node: &Node| node.state & (Node::HAS_NO_OBJECTS | Node::HAS_NO_FILE) != 0;
        let children = if node.children.is_null() { &[] } else { slice::from_raw_parts(node.children, 4) };
        !has_objects(node) && !node.parent.as_ref().is_some_and(has_objects) && children.iter().all(is_empty)
    }
}

/// Stands for `TESWorldSpace::GetCellFromKey`.
extern "win64" fn find_cell(_: usize, key: u32) -> usize {
    CELLS.with_borrow(|cells| cells.get(&key).copied().unwrap_or(0))
}

/// Stands for `TESObjectCELL::GetMaxHeightAtPoint`.
unsafe extern "win64" fn highest_thing(_: usize, _: usize, height: *mut f32) -> bool {
    HIGHEST.get().is_some_and(|highest| {
        // SAFETY: the game passes a place for the height.
        unsafe { *height = highest };
        true
    })
}

/// Stands for `BSShaderManager::SetLoadedRange`.
unsafe extern "win64" fn keep_bounds(bounds: *const [i32; 4]) {
    // SAFETY: the game passes a `RECT`.
    LOADED_BOUNDS.set(unsafe { *bounds });
}

/// Stands for `BGSTerrainUtils::ReadSettingsFile`. The world of the test is in `TERRAIN`.
unsafe extern "win64" fn read_settings(settings: *mut u8, _: usize) -> *mut u8 {
    let DistantTerrain { west, south, size, smallest, largest } = TERRAIN.get();
    // SAFETY: the game passes a place for the result, which has these fields.
    unsafe {
        settings.write(1);
        settings.add(2).cast::<[i16; 2]>().write([west, south]);
        settings.add(8).cast::<[u32; 3]>().write_unaligned([size, smallest, largest]);
    }
    settings
}

thread_local! {
    static TERRAIN: Cell<DistantTerrain> = const { Cell::new(COMMONWEALTH) };
}

/// The game's own choice, in a world without anything else.
struct Original<'a> {
    game: &'a Game,
    manager: Box<Memory>,
    world: GameForm,
    /// Stand for `TES`, the player, and what regions change.
    surroundings: Box<Memory>,
    player: Box<Memory>,
    regions: Box<Memory>,
    _others: [Box<Memory>; 3],
}

/// What happens in a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Nothing = 0,
    Journey = 2,
    CellsChanged = 3,
}

impl<'a> Original<'a> {
    const ROOT: usize = 0x10;
    /// The values of `uGridsToLoad` and `bEnableCrossfading`.
    const GRIDS: usize = 0x1436d9b50;
    const FADES: usize = 0x143749948;

    fn prepare(game: &mut Game) {
        const REPLACED: [(usize, *const c_void); 29] = [
            (0x1407b8e10, ask_for_land as *const c_void),
            (0x1407a7490, ask_for_objects as *const c_void),
            (0x1407af880, ask_for_trees as *const c_void),
            (0x1407b9c80, show_land as *const c_void),
            (0x1407b9c30, hide_land as *const c_void),
            (0x1407b00b0, attach as *const c_void),
            (0x1407b03a0, detach as *const c_void),
            (0x140066950, find_cell as *const c_void),
            (0x1403b6930, highest_thing as *const c_void),
            (0x1427d6ef0, keep_bounds as *const c_void),
            (0x1407caf30, read_settings as *const c_void),
            (0x1407b9510, attach as *const c_void),
            (0x1407b9780, detach as *const c_void),
            (0x1407a7ae0, attach as *const c_void),
            (0x1407a79a0, detach as *const c_void),
            // How buildings look while they fade, and which triangles are hidden.
            (0x1407a7f20, nothing as *const c_void),
            (0x1407c65a0, nothing as *const c_void),
            // How trees are drawn.
            (0x1407b09c0, nothing as *const c_void),
            (0x1407b0940, nothing as *const c_void),
            (0x1407b0cf0, nothing as *const c_void),
            // Textures of land, the scene, and the tables of files, whose release says that nothing is to do.
            (0x1407b9cd0, nothing as *const c_void),
            (0x1407c2690, nothing as *const c_void),
            (0x1407c3a80, nothing as *const c_void),
            (0x1400feb60, nothing as *const c_void),
            (0x1407c7a80, nothing as *const c_void),
            (0x141b6e100, nothing as *const c_void),
            // What the port repairs.
            (0x1407c5ad0, start_fade as *const c_void),
            (0x1407ca6d0, can_appear as *const c_void),
            // Whether the camera is the free one.
            (0x14124e7f0, nothing as *const c_void),
        ];
        for (address, function) in REPLACED {
            // SAFETY: the replacements have the signatures of the originals, or do not look at what they get.
            unsafe { game.replace(address, function) };
        }
    }

    fn new(game: &'a Game, distance_change: f32) -> Self {
        /// The pointers to `TES`, the player, `PlayerRegionState`, and the manager that is in use.
        const SURROUNDINGS: usize = 0x145aa4288;
        const PLAYER: usize = 0x145aa4388;
        const REGIONS: usize = 0x1458d3300;
        const ACTIVE: usize = 0x145a54488;
        const LOD_ROOT: usize = 0x145a544c8;
        /// What is waiting for files. The game makes a new list if there is none.
        const WAITING: usize = 0x145a54490;
        /// The tables of files with land, trees and buildings.
        const TABLES: [usize; 3] = [0x145a40070, 0x145a1cc18, 0x145a077c8];
        static FUNCTIONS: [extern "win64" fn() -> usize; 16] = [nothing; 16];

        let field = [b"NAMA".as_slice(), &4_u16.to_le_bytes(), &distance_change.to_le_bytes()].concat();
        let world = game.load_form(Tag(*b"WRLD"), 131, &field);
        let [manager, mut surroundings, player, mut regions] = [(); 4].map(|()| Memory::new());
        let [mut root, place, mut table] = [(); 3].map(|()| Memory::new());
        surroundings.set(0xd8, world.address);
        regions.set(0x5c, 1.0_f32);
        root.set(0x28, place.address());
        table.set(0, FUNCTIONS.as_ptr());
        // SAFETY: the types of the globals, and the signature of the constructor of `BGSTerrainManager`. Without a
        // scene, it does not make nodes in it.
        unsafe {
            game.global::<usize>(SURROUNDINGS).write(surroundings.address());
            game.global::<usize>(PLAYER).write(player.address());
            game.global::<usize>(REGIONS).write(regions.address());
            game.global::<usize>(ACTIVE).write(0);
            game.global::<usize>(LOD_ROOT).write(0);
            game.global::<usize>(WAITING).write(0);
            for address in TABLES {
                game.global::<usize>(address).write(table.address());
            }
            let construct: unsafe extern "win64" fn(*const Memory, usize) = game.function(0x1407c0ec0);
            construct(&raw const *manager, world.address);
            game.global::<usize>(LOD_ROOT).write(root.address());
        }
        Self { game, manager, world, surroundings, player, regions, _others: [root, place, table] }
    }

    fn update(&mut self, [x, y, z]: [f32; 3], event: Event, seconds: f32) {
        // SAFETY: the time of a frame, and the signature of `BGSTerrainManager::Update`.
        unsafe {
            self.game.global::<f32>(0x146721b9c).write(seconds);
            let update: unsafe extern "win64" fn(*const Memory, *const [f32; 3], *const i32, bool) =
                self.game.function(0x1407c1800);
            update(&raw const *self.manager, &[x, y, z], &(event as i32), false);
        }
    }

    /// Tells the game that a file was loaded.
    fn hurry(&self, Square { west, south, .. }: Square) {
        // SAFETY: the signature of `BGSTerrainManager::SetNeedsImmediateUpdate`.
        unsafe {
            let hurry: unsafe extern "win64" fn(*const Memory, *const i32, *const i32) =
                self.game.function(0x1407c1fe0);
            hurry(&raw const *self.manager, &west.into(), &south.into());
        }
    }

    /// The blocks that the game shows.
    fn blocks(&self, fades: bool) -> Vec<ShownBlock> {
        let mut blocks = Vec::new();
        let mut nodes: Vec<*const Node> = vec![self.manager.get(Self::ROOT)];
        while let Some(node) = nodes.pop() {
            // SAFETY: the nodes are those of the game, which has made them.
            let node = unsafe { &*node };
            if !node.children.is_null() {
                // SAFETY: there are four next to each other.
                nodes.extend((0..4).map(|child| unsafe { node.children.add(child) }));
            }
            let size = node.state >> 23 & 0xff;
            let square = Square { west: node.cell[0], south: node.cell[1], size: size as u16 * 4 };
            let shown = |kind, file: *const File| {
                // SAFETY: the game has the addresses of our files, which stay.
                let file = unsafe { &*file };
                let is_seen = file.mesh.flags & IS_HIDDEN == 0;
                ShownBlock { block: Block { kind, square }, is_seen, amount: 1.0, is_appearing: false }
            };
            if node.state & Node::HAS_LAND != 0 {
                blocks.push(shown(Kind::Land, node.land));
            }
            if node.state & Node::HAS_OBJECTS != 0 {
                let amount = if fades { node.fade } else { 1.0 };
                let is_appearing = node.state & Node::IS_APPEARING != 0;
                blocks.push(ShownBlock { amount, is_appearing, ..shown(Kind::Objects, node.objects) });
            }
            if !node.trees.is_null() {
                let trees = shown(Kind::Trees, node.trees);
                // SAFETY: as above.
                let is_attached = unsafe { *(*node.trees).block.as_ptr().cast::<u8>().add(IS_ATTACHED) };
                blocks.extend((is_attached != 0).then_some(trees));
            }
        }
        blocks.sort_by_key(|shown| shown.block);
        blocks
    }
}

/// `BGSTerrainNode`
#[repr(C)]
struct Node {
    _manager: usize,
    land: *const File,
    objects: *const File,
    trees: *const File,
    _map: [usize; 2],
    children: *const Node,
    parent: *const Node,
    state: u32,
    _number: u32,
    cell: [i16; 2],
    fade: f32,
}

const _: () = assert!(size_of::<Node>() == 0x50);

impl Node {
    const HAS_LAND: u32 = 1 << 2;
    const HAS_OBJECTS: u32 = 1 << 7;
    const HAS_NO_OBJECTS: u32 = 1 << 5;
    const HAS_DIVIDED_OBJECTS: u32 = 1 << 6;
    const HAS_NO_FILE: u32 = 1 << 8;
    const IS_APPEARING: u32 = 1 << 15;
    const IS_LEAVING: u32 = 1 << 16;
    const IS_DIVIDING: u32 = 1 << 17;
    const IS_FADING: u32 = Self::IS_APPEARING | Self::IS_LEAVING | Self::IS_DIVIDING;
}

/// The blocks of the Commonwealth that have files.
fn blocks_of_commonwealth() -> BTreeSet<Block> {
    let archives = data::archives();
    let paths = archives.iter().flat_map(|(_, archive)| archive.entries()).map(data::path_of);
    let paths: BTreeSet<_> = paths.map(str::to_ascii_lowercase).collect();
    let blocks: BTreeSet<_> = all_blocks(COMMONWEALTH)
        .into_iter()
        .filter(|block| paths.contains(&block.path("Commonwealth").to_ascii_lowercase()))
        .collect();
    // 2304 + 576 + 144 + 36 of land, 344 + 97 + 20 + 4 of buildings.
    assert!(blocks.len() >= 3060 + 465, "only {}", blocks.len());
    blocks
}

fn all_blocks(DistantTerrain { west, south, size, smallest, largest }: DistantTerrain) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut side = smallest;
    while side <= largest {
        for place in 0..(size / side).pow(2) {
            let [x, y] = [place / (size / side), place % (size / side)].map(|place| (place * side) as i16);
            let square = Square { west: west + x, south: south + y, size: side as u16 };
            blocks.extend([Kind::Land, Kind::Objects, Kind::Trees].map(|kind| Block { kind, square }));
        }
        side *= 2;
    }
    blocks
}

/// What a way is like.
struct Way {
    terrain: DistantTerrain,
    blocks: BTreeSet<Block>,
    frames: u32,
    /// The most frames that loading takes.
    slowest: u32,
    /// Seed of the settings, 0 for the defaults.
    settings: u32,
    /// Cells know what can be seen from them.
    has_sight: bool,
}

/// Somebody who walks, runs or flies around in a world, and sometimes travels.
struct Traveller {
    /// The corner of the world and the length of its sides.
    world: (Vec2, f32),
    position: Vec2,
    goal: Vec2,
    /// In game units for a frame.
    speed: f32,
    /// In a room with a view of the world.
    is_in_room: bool,
}

impl Traveller {
    fn new(terrain: DistantTerrain, random: &mut Random) -> Self {
        let corner = Vec2::new(terrain.west.into(), terrain.south.into()) * CELL;
        let world = (corner, terrain.size as f32 * CELL);
        let position = Self::anywhere(world, random);
        Self { world, position, goal: position, speed: 0.0, is_in_room: false }
    }

    /// Also a little outside of the world.
    fn anywhere((corner, size): (Vec2, f32), random: &mut Random) -> Vec2 {
        corner + Vec2::new(random.between(-0.05, 1.05), random.between(-0.05, 1.05)) * size
    }

    fn go_on(&mut self, random: &mut Random) -> Event {
        let before = self.cell();
        let mut event = Event::Nothing;
        if self.position.distance(self.goal) <= self.speed {
            self.position = self.goal;
            self.goal = self.position.lerp(Self::anywhere(self.world, random), random.unit() * 0.3);
            self.speed = random.between(50.0, 3000.0);
            if random.below(8) == 0 {
                self.position = Self::anywhere(self.world, random);
                self.is_in_room = random.below(4) == 0;
                event = Event::Journey;
            }
        }
        self.position += (self.goal - self.position).clamp_length_max(self.speed);
        if event == Event::Nothing && self.cell() != before { Event::CellsChanged } else { event }
    }

    fn cell(&self) -> [i32; 2] {
        self.position.to_array().map(|place| (place / CELL).floor() as i32)
    }
}

/// What cells know about visible squares, made up when somebody comes near.
struct Sights {
    cells: HashMap<[i32; 2], Option<Vec<u8>>>,
    /// Bytes for each cell, or `None` if none of them knows anything.
    size: Option<usize>,
}

impl Sights {
    fn new(way: &Way) -> Self {
        let counts = (0..).map(|level| 4_usize.pow(level));
        let squares: usize = counts.take_while(|count| count * 16 <= way.terrain.size.pow(2) as usize).sum();
        Self { cells: HashMap::new(), size: way.has_sight.then_some(squares.div_ceil(32) * 4) }
    }

    /// Of a cell and those around it, which is the one in the middle.
    fn around(&mut self, [x, y]: [i32; 2], random: &mut Random) -> [Option<Vec<u8>>; 9] {
        [0, 1, 2, 3, 4, 5, 6, 7, 8].map(|place| {
            let known = self.cells.entry([x + place / 3 - 1, y + place % 3 - 1]).or_insert_with(|| {
                let size = self.size.filter(|_| random.below(40) != 0)?;
                Some((0..size).map(|_| random.number() as u8).collect())
            });
            known.clone()
        })
    }
}

/// Goes a random way on both sides, and compares in each frame.
fn compare(way: &Way, seed: u32) {
    let mut game = game();
    Original::prepare(&mut game);
    let random = &mut Random::new(seed);
    let distances: Distances = game.settings(way.settings);
    let crossfade = Crossfade { is_on: random.below(4) != 0, ..game.settings(0) };
    let grids = [3, 5, 5, 7][random.below(4) as usize];
    // SAFETY: the values of `bEnableCrossfading` and `uGridsToLoad`.
    unsafe {
        game.global::<bool>(Original::FADES).write(crossfade.is_on);
        game.global::<i32>(Original::GRIDS).write(grids);
    }
    TERRAIN.set(way.terrain);
    CELLS.take();
    FILES.set(Files {
        times: way.blocks.iter().map(|block| (*block, random.below(way.slowest + 1))).collect(),
        asked: BTreeMap::new(),
    });
    let [of_world, of_region] = [random.between(0.3, 2.0), random.between(0.5, 1.5)];
    let mut original = Original::new(&game, of_world);
    original.regions.set(0x5c, of_region);
    let mut ours = Distant::new(&way.terrain, distances, crossfade).unwrap();
    let mut sights = Sights::new(way);
    let mut traveller = Traveller::new(way.terrain, random);
    for frame in 0..way.frames {
        let event = traveller.go_on(random);
        let (position, cell, is_room) = (traveller.position, traveller.cell(), traveller.is_in_room);
        let around = sights.around(cell, random);
        // One sees everything from 2048 above the highest thing.
        HIGHEST.set((random.below(50) == 0).then_some(1000.0));
        let height = if random.below(2) == 0 { 3049.0 } else { 3047.0 };
        let sight = if is_room || HIGHEST.get().is_some() && height > 3048.0 {
            Sight::Everything
        } else {
            Sight::FromCells { here: around[4].as_deref(), around: around.each_ref().map(Option::as_deref) }
        };
        let loaded = (!is_room).then(|| LoadedCells::around(cell, grids));
        let view = View { position, loaded, sight, distance_change: of_world * of_region };

        let arrived = FILES.with_borrow_mut(Files::load);
        for block in arrived.into_iter().filter(|block| block.kind != Kind::Objects) {
            original.hurry(block.square);
            ours.hurry(block);
        }
        // Only a frame of its own takes time here, as the game lets blocks fade whenever it looks at them.
        let seconds = if event == Event::Nothing { random.between(0.0, 0.12) } else { 0.0 };
        original.enter(cell, &around, is_room);
        original.update([position.x, position.y, height], event, seconds);
        let files = |block| FILES.with_borrow(|files| files.state(block));
        match event {
            Event::Nothing => ours.update(&view, seconds, files),
            Event::Journey => ours.update_all(&view, files),
            Event::CellsChanged => ours.cells_changed(&view, files),
        }

        let mut blocks: Vec<_> = ours.blocks().collect();
        blocks.sort_by_key(|shown| shown.block);
        let theirs = original.blocks(crossfade.is_on);
        if blocks != theirs {
            let missing: Vec<_> = theirs.iter().filter(|shown| !blocks.contains(shown)).collect();
            let wrong: Vec<_> = blocks.iter().filter(|shown| !theirs.contains(shown)).collect();
            panic!("seed {seed}, frame {frame}, {event:?}: missing {missing:#?}, wrong {wrong:#?}");
        }
        if let Some(loaded) = loaded {
            let [least, most] = loaded.bounds().map(|corner| corner.to_array().map(|place| place as i32));
            assert_eq!(LOADED_BOUNDS.get(), [least[0], most[1], most[0], least[1]]);
        }
        if random.below(10) == 0 {
            let wanted: BTreeSet<_> = ours.wanted().collect();
            FILES.with_borrow_mut(|files| files.unload(|block| !wanted.contains(block)));
        }
    }
}

impl Original<'_> {
    /// Puts the player into a cell, where `around` is what the nine cells around it know.
    fn enter(&mut self, cell: [i32; 2], around: &[Option<Vec<u8>>; 9], is_room: bool) {
        const VERSION: u16 = 131;
        const WORLD: usize = 0xc8;
        let key = |cell: [i32; 2]| (cell[0] as u32) << 16 | u32::from(cell[1] as u16);
        for (place, sight) in around.iter().enumerate() {
            let [x, y] = [cell[0] + place as i32 / 3 - 1, cell[1] + place as i32 % 3 - 1];
            CELLS.with_borrow_mut(|cells| {
                cells.entry(key([x, y])).or_insert_with(|| {
                    let field = |tag: &[u8], data: &[u8]| [tag, &(data.len() as u16).to_le_bytes(), data].concat();
                    let place = [x.to_le_bytes(), y.to_le_bytes(), [0; 4]].concat();
                    let mut fields = [field(b"DATA", &[0, 0]), field(b"XCLC", &place)].concat();
                    fields.extend(sight.iter().flat_map(|sight| field(b"TVDT", sight)));
                    let form = self.game.load_form(Tag(*b"CELL"), VERSION, &fields);
                    // SAFETY: a cell outside has its world there.
                    unsafe { ((form.address + WORLD) as *mut usize).write(self.world.address) };
                    form.address
                });
            });
        }
        self.player.set(0xb8, find_cell(0, key(cell)));
        self.surroundings.set(0x48, cell);
        // For a room, `TES` has any address here.
        self.surroundings.set(0x58, if is_room { self.surroundings.address() } else { 0 });
    }
}

/// Ways through worlds where each file is missing with this chance.
fn compare_with_gaps(terrain: DistantTerrain, chance: f32, has_sight: bool, seeds: Range<u32>) {
    for seed in seeds {
        let mut random = Random::new(seed ^ 0xd157);
        let blocks = all_blocks(terrain).into_iter().filter(|_| random.unit() >= chance).collect();
        let settings = if seed % 2 == 0 { 0 } else { seed };
        let way = Way { terrain, blocks, frames: 500, slowest: seed % 20, settings, has_sight };
        compare(&way, seed);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn ways_through_the_commonwealth_show_the_same_blocks() {
    let blocks = blocks_of_commonwealth();
    for seed in 0..6 {
        let blocks = blocks.clone();
        let way = Way { terrain: COMMONWEALTH, blocks, frames: 1500, slowest: seed * 6, settings: 0, has_sight: false };
        compare(&way, seed);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn missing_files_leave_the_same_blocks() {
    for (number, chance) in (0_u32..).zip([0.0, 0.05, 0.3, 0.7]) {
        compare_with_gaps(SMALL_WORLD, chance, false, number * 10..number * 10 + 10);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn cells_know_the_same_blocks_to_be_visible() {
    compare_with_gaps(SMALL_WORLD, 0.1, true, 100..110);
    compare_with_gaps(DIAMOND_CITY, 0.1, true, 110..130);
}

#[test]
#[ignore = "needs the game's executable"]
fn files_have_the_same_names() {
    /// The functions that write the path of a file with land, buildings and trees.
    const NAMES: [(Kind, usize); 3] =
        [(Kind::Land, 0x1407caae0), (Kind::Objects, 0x1407cac40), (Kind::Trees, 0x1407cad10)];
    type Write = unsafe extern "win64" fn(*mut u8, u32, *const c_char, i16, i16, u32) -> i32;

    let game = game();
    for (kind, address) in NAMES {
        for (west, south, size) in [(-96, 64, 4), (0, -32, 32), (i16::MIN, i16::MAX, 16)] {
            let mut path = [0_u8; 260];
            // SAFETY: the signature of these functions, with enough room for the path.
            unsafe {
                game.function::<Write>(address)(path.as_mut_ptr(), 260, c"Some World".as_ptr(), west, south, size)
            };
            let path = CStr::from_bytes_until_nul(&path).unwrap().to_str().unwrap();
            let ours = Block { kind, square: Square { west, south, size: size as u16 } }.path("Some World");
            assert!(path.eq_ignore_ascii_case(&format!(r"Data\{ours}")), "{path} {ours}");
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn groups_of_triangles_are_of_the_same_cells() {
    /// Where the game has the address of `div`.
    const DIV: usize = 0x142c17a88;

    /// A `BSScrapArray` of cells.
    #[repr(C)]
    #[derive(Default)]
    struct Cells {
        _heap: usize,
        cells: usize,
        _room: u64,
        count: u32,
    }

    /// Gives both numbers in one register, as the original does.
    extern "win64" fn div(a: i32, b: i32) -> u64 {
        u64::from((a % b) as u32) << 32 | u64::from((a / b) as u32)
    }

    extern "win64" fn cell_of_key(_: usize, key: u32) -> usize {
        key as usize
    }

    let mut game = game();
    Original::prepare(&mut game);
    // SAFETY: both have the signatures of the originals.
    unsafe {
        game.global::<*const c_void>(DIV).write(div as *const c_void);
        game.replace(0x140066950, cell_of_key as *const c_void);
    }
    let original = Original::new(&game, 1.0);
    for (west, south) in [(0, 0), (-96, 60), (12, -4), (-4, -4)] {
        let square = Square { west, south, size: 4 };
        let node = Node {
            _manager: original.manager.address(),
            land: ptr::null(),
            objects: ptr::null(),
            trees: ptr::null(),
            _map: [0; 2],
            children: ptr::null(),
            parent: ptr::null(),
            state: 1 << 23,
            _number: 0,
            cell: [west, south],
            fade: 1.0,
        };
        let mut cells = Cells::default();
        // SAFETY: the signature of `BGSTerrainNode::BuildCellCache`, which gives a list of 16 cells.
        let cells = unsafe {
            game.function::<unsafe extern "win64" fn(*const Node, *mut Cells)>(0x1407c7720)(&node, &mut cells);
            assert_eq!(cells.count, 16);
            slice::from_raw_parts(cells.cells as *const usize, 16)
        };
        let ours = square.cells().map(|[x, y]| ((x as u32) << 16 | u32::from(y as u16)) as usize);
        assert!(ours.eq(cells.iter().copied()), "{square:?}: {cells:x?}");
    }
}

/// Stands for `NiBinaryStream`: a file in memory.
#[repr(C)]
struct Stream {
    functions: *const [unsafe extern "win64" fn(*mut Stream, *mut u8, u32) -> u32; 6],
    _position: u64,
    data: *const [u8],
}

impl Stream {
    fn new(data: &[u8]) -> Self {
        unsafe extern "win64" fn read(stream: *mut Stream, to: *mut u8, count: u32) -> u32 {
            // SAFETY: the game passes the stream that it has from the test, whose data lives as long, and a place for
            // the bytes.
            unsafe {
                let data = &*(*stream).data;
                let (bytes, rest) = data.split_at(count as usize);
                to.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
                (*stream).data = rest;
            }
            count
        }

        static FUNCTIONS: [unsafe extern "win64" fn(*mut Stream, *mut u8, u32) -> u32; 6] = [read; 6];
        Self { functions: &raw const FUNCTIONS, _position: 0, data }
    }

    fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn looks_of_trees_are_the_same() {
    /// `BGSDistantTreeBlock::TreeTypes`: where they are, and how many.
    const LOOKS: usize = 0x145a1cbf0;
    const COUNT: usize = 0x145a1cc00;

    let mut game = game();
    // SAFETY: this makes the mesh of a look.
    unsafe { game.replace(0x1407b0fd0, nothing as *const c_void) };
    for seed in 0..50 {
        let mut random = Random::new(seed);
        let count = random.below(20);
        let mut data = count.to_le_bytes().to_vec();
        data.extend((0..count * 36).map(|_| random.number() as u8));
        let mut stream = Stream::new(&data);
        // SAFETY: the signature of `ReadTypes`, and the types of the globals. Each look has 40 bytes.
        let theirs = unsafe {
            game.function::<unsafe extern "win64" fn(*mut Stream)>(0x1407b0670)(&mut stream);
            assert_eq!(*game.global::<u32>(COUNT), count);
            let looks = *game.global::<*const [f32; 10]>(LOOKS);
            (0..count as usize).map(|look| looks.add(look).read()).collect::<Vec<_>>()
        };
        assert!(stream.is_empty());
        let ours = read_tree_looks(&data).unwrap();
        let ours = ours.iter().map(|&TreeLook { number, size, upper_left, lower_right }| {
            [f32::from_bits(number), size.x, size.y, upper_left.x, upper_left.y, lower_right.x, lower_right.y]
        });
        let bits = |numbers: &[f32]| numbers.iter().map(|number| number.to_bits()).collect::<Vec<_>>();
        assert!(ours.map(|look| bits(&look)).eq(theirs.iter().map(|look| bits(&look[..7]))));
    }
}

/// `BGSDistantTreeBlock::InstanceData`, with 16-bit floats.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tree {
    reference: u32,
    position: [u16; 3],
    rotation: u16,
    scale: u16,
    is_hidden: u8,
}

#[test]
#[ignore = "needs the game's executable"]
fn trees_are_in_the_same_places() {
    thread_local! {
        static TREES: RefCell<Vec<(u32, Tree)>> = RefCell::default();
    }

    /// Stands for `BGSDistantTreeBlock::AddTree`.
    unsafe extern "win64" fn keep_tree(_: usize, look: u32, tree: *const Tree) {
        // SAFETY: the game passes a tree.
        TREES.with_borrow_mut(|trees| trees.push((look, unsafe { *tree })));
    }

    let mut game = game();
    // SAFETY: the replacement for `AddTree` has its signature, and the other removes what the block had before.
    unsafe {
        game.replace(0x1407afb00, keep_tree as *const c_void);
        game.replace(0x1407afe80, nothing as *const c_void);
    }
    // SAFETY: the signature of `BSUtilities::ConvertFloatToHalf`.
    let half = |number: f32| unsafe { game.function::<unsafe extern "win64" fn(f32) -> u16>(0x141c94510)(number) };
    for seed in 0..50 {
        let random = &mut Random::new(seed);
        let [west, south] = [(); 2].map(|()| random.below(64) as i16 - 32);
        let groups = random.below(5);
        let mut data = groups.to_le_bytes().to_vec();
        for _ in 0..groups {
            let trees = random.below(30);
            data.extend([random.below(9), trees].map(u32::to_le_bytes).as_flattened());
            for _ in 0..trees {
                let [x, y] = [west, south].map(|cell| (f32::from(cell) + random.between(0.0, 4.0)) * CELL);
                let numbers = [x, y, random.between(-999.0, 9999.0), random.angle(), random.between(0.1, 3.0)];
                data.extend(numbers.map(f32::to_le_bytes).as_flattened());
                data.extend([random.number() & 0xff_ffff, random.number()].map(u32::to_le_bytes).as_flattened());
                data.extend([random.below(2) as u8, 7, 7, 7]);
            }
        }
        let node = Memory::new();
        // SAFETY: the node has its cell there, and nobody else uses it.
        unsafe { ptr::from_ref(&*node).cast_mut().byte_add(0x48).cast::<[i16; 2]>().write([west, south]) };
        let mut block = Memory::new();
        block.set(0x78, node.address());
        let mut stream = Stream::new(&data);
        // SAFETY: the signature of `BGSDistantTreeBlock::Read`, which only looks for the node in the block.
        unsafe {
            let read: unsafe extern "win64" fn(*const Memory, *mut Stream) = game.function(0x1407b04b0);
            read(&raw const *block, &mut stream);
        }
        assert!(stream.is_empty());
        let corner = Vec2::new(west.into(), south.into()) * CELL;
        let ours = read_trees(&data).unwrap();
        let ours = ours.iter().flat_map(|TreeGroup { look, trees }| trees.iter().map(|tree| (*look, *tree)));
        let ours = ours.map(|(look, tree)| {
            let DistantTree { position, rotation, scale, reference, is_hidden } = tree;
            let place = position.truncate() - corner;
            let position = [place.x, place.y, position.z].map(half);
            (
                look,
                Tree { reference, position, rotation: half(rotation), scale: half(scale), is_hidden: is_hidden.into() },
            )
        });
        assert_eq!(ours.collect::<Vec<_>>(), TREES.take());
    }
}

/// How many triangles of the smallest blocks are in the cell of their group, and how many are not.
type Triangles = [AtomicUsize; 2];

#[test]
#[ignore = "needs the game's files"]
fn every_block_has_its_place_and_groups_for_its_cells() {
    let [water, objects] = [Triangles::default(), Triangles::default()];
    let switches = AtomicUsize::new(0);
    for (extension, kind, expected) in [(".btr", Kind::Land, 4_244), (".bto", Kind::Objects, 497)] {
        let count = check_archived(extension, |entry, contents| {
            let path = data::path_of(entry);
            let [world, size, west, south] = name_parts(path).ok_or("another kind of name")?;
            let number = |text: &str| text.parse::<i16>().map_err(|error| error.to_string());
            let square = Square { west: number(west)?, south: number(south)?, size: number(size)? as u16 };
            if !(Block { kind, square }).path(world).eq_ignore_ascii_case(path) {
                return Err("we would look for another file".into());
            }
            let nif = Nif::read(&contents).map_err(|error| error.to_string())?;
            let triangles = if kind == Kind::Land { &water } else { &objects };
            for block in &nif.blocks {
                check_shape(block, Block { kind, square }, triangles)?;
                let needs_something = block.shape().and_then(|shape| needed_reference(&nif, shape)).is_some();
                switches.fetch_add(needs_something.into(), Ordering::Relaxed);
            }
            Ok(())
        });
        assert!(count >= expected, "only {count} files with {extension}");
    }
    let [water, objects] = [water, objects].map(|triangles| triangles.map(AtomicUsize::into_inner));
    println!("water {water:?}, objects {objects:?}, switches {switches:?}");
    assert_eq!(water[1], 0);
    // A group has all triangles of an object, also those that reach into the next cell.
    assert!(objects[0] > objects[1] * 9, "{objects:?}");
    assert!(switches.into_inner() > 0);
}

/// World, size, and the cell in the south-west.
fn name_parts(path: &str) -> Option<[&str; 4]> {
    let parts: Vec<_> = path.rsplit('\\').next()?.split('.').collect();
    let [world, size, west, south, _] = parts[..] else { return None };
    Some([world, size, west, south])
}

/// Checks that the corners are in the square, and counts the triangles by whether they are in the right cell.
fn check_shape(block: &nif::Block, file: Block, triangles: &Triangles) -> Result<(), String> {
    let nif::Block::BSSubIndexTriShape(segmented) = block else { return Ok(()) };
    let Block { kind, square } = file;
    let shape = &segmented.shape;
    let transform = shape.geometry.placed.transform;
    let layout = shape.geometry.layout;
    let position = layout.offset(VertexPart::Position).ok_or("no positions")?;
    let corner = |number: u16| {
        let mut reader = Reader::new(&shape.vertices[usize::from(number) * layout.size() + position..]);
        let [x, y] = reader.read::<[u16; 2]>().unwrap().map(half_to_float);
        transform.translation.truncate() + Vec2::new(x, y) * transform.scale
    };
    // Land is put into its place only when it is shown.
    let origin =
        if kind == Kind::Land { Vec2::ZERO } else { Vec2::new(square.west.into(), square.south.into()) * CELL };
    let segments = &segmented.segments.segments;
    if square.size != 4 {
        return if segments.len() == 1 { Ok(()) } else { Err("groups in a large block".into()) };
    }
    if segments.len() > 16 {
        return Err(format!("{} groups", segments.len()));
    }
    for (segment, [x, y]) in segments.iter().zip(square.cells()) {
        let first = segment.start as usize / 3;
        let group = shape.triangles.get(first..first + segment.triangles as usize).ok_or("no such triangles")?;
        let cell = [x - i32::from(square.west), y - i32::from(square.south)];
        for &corners in group {
            let middle = corners.map(corner).into_iter().sum::<Vec2>() / 3.0 - origin;
            let is_right = middle.to_array().map(|place| (place / CELL).floor() as i32) == cell;
            triangles[usize::from(!is_right)].fetch_add(1, Ordering::Relaxed);
        }
    }
    Ok(())
}

/// The value of a 16-bit float that is neither infinite nor tiny.
fn half_to_float(bits: u16) -> f32 {
    let sign = if bits >> 15 == 0 { 1.0 } else { -1.0 };
    let [exponent, fraction] = [i32::from(bits >> 10 & 0x1f), i32::from(bits & 0x3ff)];
    let (exponent, whole) = if exponent == 0 { (1, 0) } else { (exponent, 1024) };
    sign * (whole + fraction) as f32 * 2_f32.powi(exponent - 25)
}
