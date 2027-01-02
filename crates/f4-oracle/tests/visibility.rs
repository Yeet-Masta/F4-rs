//! What the editor found out about what can be seen from where: that every file can be read, and that we see what the
//! game's own library does.

use std::{
    cell::UnsafeCell,
    collections::HashMap,
    env,
    ffi::c_void,
    fs, ptr,
    sync::atomic::{AtomicUsize, Ordering},
    time::SystemTime,
};

use f4_core::{
    maths::{Frustum, Transform},
    random::Random,
};
use f4_formats::{
    plugin,
    visibility::{Bounds, ObjectId, StepBounds, Tile, TreeNode, VisibilityMap},
};
use f4_forms::{
    Forms,
    form::FormId,
    load_order::{Found, LoadOrder, MAIN},
};
use f4_oracle::{
    data::{archives, check_archived, folder, path_of},
    game::{Game, game},
};
use f4_render::{
    View,
    visibility::{VisibilitySettings, Visible},
};
use f4_scene::{
    cell,
    visibility::{RoomMap, file},
};
use glam::{Mat3, Quat, Vec3};

/// Memory for an object of the game, which wants it at a multiple of 16.
#[repr(C, align(16))]
struct Memory<const N: usize>([u8; N]);

impl<const N: usize> Memory<N> {
    fn new() -> Box<Self> {
        Box::new(Self([0; N]))
    }

    fn start(&mut self) -> *mut c_void {
        self.0.as_mut_ptr().cast()
    }
}

/// Room for what the library draws into, in pieces of 32 bytes. It has 1,024 of them itself. When they are used up, it
/// takes a cell as seen in the whole picture, and so finds objects that are behind walls.
struct Pieces {
    memory: UnsafeCell<[[u128; 2]; Self::COUNT]>,
    used: AtomicUsize,
}

// SAFETY: only the game uses the memory, and `game` lets one test at a time at it.
unsafe impl Sync for Pieces {}

static PIECES: Pieces = Pieces { memory: UnsafeCell::new([[0; 2]; Pieces::COUNT]), used: AtomicUsize::new(0) };

impl Pieces {
    /// Far more than any look needs.
    const COUNT: usize = 1 << 16;

    /// Takes the place of the library's own function: gives `count` pieces in a row, or nothing if there are no more.
    unsafe extern "win64" fn allocate(_pool: *mut c_void, count: i32, _is_exact: bool) -> *mut c_void {
        let first = PIECES.used.fetch_add(count as usize, Ordering::Relaxed);
        if first + count as usize > Self::COUNT {
            return ptr::null_mut();
        }
        // SAFETY: the pieces were just found to be in the memory.
        unsafe { PIECES.memory.get().cast::<[u128; 2]>().add(first).cast() }
    }

    /// Does nothing, as all pieces are free again before each look.
    unsafe extern "win64" fn release(_pool: *mut c_void, _pieces: *mut c_void, _count: i32) {}
}

/// Gives the library as much room as it wants, until this is dropped.
struct MuchRoom {
    /// The starts of the functions that were replaced, with their addresses.
    originals: [(usize, [u8; 16]); 2],
}

impl MuchRoom {
    fn new(game: &mut Game) -> Self {
        const ALLOCATE: usize = 0x1_4291_fdb0;
        const RELEASE: usize = 0x1_4292_4c50;

        // SAFETY: both functions are longer than that.
        let originals = [ALLOCATE, RELEASE].map(|address| (address, unsafe { *(address as *const [u8; 16]) }));
        // SAFETY: the functions have the same signatures as the game's.
        unsafe {
            game.replace(ALLOCATE, Pieces::allocate as *const c_void);
            game.replace(RELEASE, Pieces::release as *const c_void);
        }
        Self { originals }
    }
}

impl Drop for MuchRoom {
    fn drop(&mut self) {
        for (address, start) in self.originals {
            // SAFETY: the image is writable, and no other thread runs its code.
            unsafe { (address as *mut [u8; 16]).write(start) };
        }
    }
}

/// How the game would ask.
struct Question {
    camera: Transform,
    frustum: Frustum,
    settings: VisibilitySettings,
    /// Which doors are open.
    doors: Vec<bool>,
}

/// The library in the game, with one map.
struct Original<'a> {
    game: &'a Game,
    object_count: usize,
    query: Box<Memory<0x1_9000>>,
    /// How far one sees in each part of the picture. After a look, the first has all parts.
    depths: [Box<Memory<0x1_0800>>; 4],
    /// The query has its address.
    _map: Vec<Memory<16>>,
}

/// A function of the library that gives something to an object.
type Method = unsafe extern "win64" fn(*mut c_void, *const c_void) -> *mut c_void;

impl<'a> Original<'a> {
    fn new(game: &'a Game, file: &[u8], object_count: usize) -> Self {
        const NEW_QUERY: usize = 0x1_428a_8310;
        const NEW_DEPTHS: usize = 0x1_428a_7fc0;

        let (blocks, rest) = file.as_chunks();
        assert!(rest.is_empty(), "the size of a map is a multiple of 16");
        let map: Vec<_> = blocks.iter().map(|&bytes| Memory(bytes)).collect();
        let (mut query, mut depths) = (Memory::new(), [(); 4].map(|()| Memory::new()));
        // SAFETY: the game gives these objects as much memory, and the map stays where it is for as long as the query.
        unsafe {
            game.function::<Method>(NEW_QUERY)(query.start(), map.as_ptr().cast());
            for depths in &mut depths {
                game.function::<Method>(NEW_DEPTHS)(depths.start(), ptr::null());
            }
        }
        Self { game, object_count, query, depths, _map: map }
    }

    /// Which objects are seen in one of four parts of the picture, or the number of an error.
    fn look_in_part(&mut self, question: &Question, part: usize) -> Result<Vec<i32>, i32> {
        const NEW_CAMERA: usize = 0x1_428a_6e50;
        const NEW_LIST: usize = 0x1_428a_7b40;
        const LIST_LENGTH: usize = 0x1_428a_ed00;
        const NEW_VISIBILITY: usize = 0x1_428a_8930;
        const SET_LIST: usize = 0x1_428b_8780;
        const SET_DEPTHS: usize = 0x1_428b_86e0;
        const SET_DOORS: usize = 0x1_428b_85f0;
        const QUERY: usize = 0x1_428b_5430;
        /// The flag for `from_near_side`.
        const FROM_NEAR_SIDE: u32 = 2;
        type NewCamera = unsafe extern "win64" fn(*mut c_void, *const [[f32; 4]; 4], *const [f32; 7], i32);
        type NewList = unsafe extern "win64" fn(*mut c_void, *mut i32, i32);
        type Length = unsafe extern "win64" fn(*mut c_void) -> i32;
        type Query = unsafe extern "win64" fn(
            *mut c_void,
            u32,
            *mut c_void,
            *mut c_void,
            f32,
            f32,
            *const c_void,
            i32,
            i32,
            i32,
        ) -> i32;

        // As `BSPrecomputedVisibility::SetupUmbraCameraTransform` does it.
        let Question { camera, settings, .. } = question;
        let [forward, up, right] = [camera.rotation.x_axis, camera.rotation.y_axis, camera.rotation.z_axis];
        let axes = [right.extend(0.0), up.extend(0.0), forward.extend(0.0), camera.translation.extend(1.0)];
        let axes = axes.map(|axis| axis.to_array());
        let Frustum { left, right, top, bottom, near, far, .. } = question.frustum;
        let frustum = [left * near, right * near, top * near, bottom * near, near, far, 0.0];
        let mut doors = vec![0_u32; question.doors.len() / 32 + 1];
        for (door, _) in question.doors.iter().enumerate().filter(|&(_, &is_open)| is_open) {
            doors[door / 32] |= 1 << (door % 32);
        }
        let doors = doors.as_ptr();

        let (mut view, mut list, mut visibility) =
            (Memory::<0x200>::new(), Memory::<0x40>::new(), Memory::<0x80>::new());
        let mut found = vec![0; self.object_count];
        PIECES.used.store(0, Ordering::Relaxed);
        // SAFETY: the game gives these objects as much memory. All that they point to lives until the query is over, and
        // the list has room for all objects.
        unsafe {
            self.game.function::<NewCamera>(NEW_CAMERA)(view.start(), &axes, &frustum, 0);
            self.game.function::<NewList>(NEW_LIST)(list.start(), found.as_mut_ptr(), found.len() as i32);
            self.game.function::<Method>(NEW_VISIBILITY)(visibility.start(), ptr::null());
            self.game.function::<Method>(SET_LIST)(visibility.start(), list.start());
            self.game.function::<Method>(SET_DEPTHS)(visibility.start(), self.depths[part].start());
            self.game.function::<Method>(SET_DOORS)(self.query.start(), (&raw const doors).cast());
            let error = self.game.function::<Query>(QUERY)(
                self.query.start(),
                if settings.from_near_side { FROM_NEAR_SIDE } else { 0 },
                visibility.start(),
                view.start(),
                settings.leeway,
                settings.detail_distance,
                ptr::null(),
                part as i32,
                4,
                0,
            );
            if error != 0 {
                return Err(error);
            }
            found.truncate(self.game.function::<Length>(LIST_LENGTH)(list.start()) as usize);
        }
        Ok(found)
    }

    /// For each object, whether it is seen. It is nothing if the camera is outside of all cells.
    fn look(&mut self, question: &Question) -> Option<Vec<bool>> {
        const COMBINE: usize = 0x1_428a_bff0;
        /// The error for a camera without a cell.
        const OUTSIDE: i32 = 5;

        let mut is_seen = vec![false; self.object_count];
        let mut is_anywhere = false;
        for part in 0..4 {
            match self.look_in_part(question, part) {
                Ok(found) => {
                    is_anywhere = true;
                    found.iter().for_each(|&object| is_seen[object as usize] = true);
                }
                Err(error) => assert_eq!(error, OUTSIDE),
            }
        }
        let [all, others @ ..] = &mut self.depths;
        for other in others {
            // SAFETY: both are what the function wants, and were filled by the query.
            unsafe { self.game.function::<Method>(COMBINE)(all.start(), other.start()) };
        }
        is_anywhere.then_some(is_seen)
    }

    /// Whether any of a box may be seen, by the last look.
    fn sees(&mut self, bounds: &Bounds) -> bool {
        const TEST: usize = 0x1_428b_8ba0;
        type Test = unsafe extern "win64" fn(*mut c_void, *const [f32; 3], *const [f32; 3], u32, *mut f32) -> u32;

        let [low, high] = [bounds.low, bounds.high].map(|corner| corner.to_array());
        // SAFETY: the corners are three numbers each, and the function does without the last argument.
        unsafe { self.game.function::<Test>(TEST)(self.depths[0].start(), &low, &high, 0, ptr::null_mut()) & 1 == 1 }
    }
}

/// A box somewhere in the map, as large as people or furniture.
fn random_box(map: &VisibilityMap, near: Vec3, random: &mut Random) -> Bounds {
    let size = Vec3::from_array([(); 3].map(|()| random.between(5.0, 200.0)));
    let object = map.objects[random.below(map.objects.len() as u32) as usize].bounds;
    let place = (object.low + object.high) * 0.5;
    // Between the camera and an object, as most of what is far away is not seen.
    let middle = near.lerp(place, random.unit()) + Vec3::splat(random.between(-100.0, 100.0));
    Bounds { low: middle - size * 0.5, high: middle + size * 0.5 }
}

/// A camera anywhere in the box around some cell of a tile. Sometimes that is in a wall.
fn random_question(map: &VisibilityMap, tiles: &[&Tile], random: &mut Random) -> Question {
    let tile = tiles[random.below(tiles.len() as u32) as usize];
    let cell = &tile.cells[random.below(tile.cells.len() as u32) as usize];
    let mut within = |low: Vec3, high: Vec3| low + (high - low) * Vec3::from_array([(); 3].map(|()| random.unit()));
    let steps =
        within(Vec3::from_array(cell.bounds.low.map(f32::from)), Vec3::from_array(cell.bounds.high.map(f32::from)));
    let position = tile.bounds.low + (tile.bounds.high - tile.bounds.low) * steps / f32::from(StepBounds::STEPS);

    let roll = if random.unit() < 0.5 { 0.0 } else { random.signed_angle() };
    let turn = Quat::from_rotation_z(random.angle()) * Quat::from_rotation_y(random.between(-1.5, 1.5));
    let level = Mat3::from_cols(Vec3::X, Vec3::Z, Vec3::NEG_Y);
    let rotation = Mat3::from_quat(turn * Quat::from_rotation_x(roll)) * level;
    let (width, height) = (random.between(0.3, 1.5), random.between(0.5, 1.0));
    let frustum = Frustum {
        left: -width,
        right: width,
        top: width * height,
        bottom: -width * height,
        near: random.between(5.0, 20.0),
        far: 353_840.0,
        orthographic: false,
    };
    // Often as the game asks, and else anything.
    let settings = VisibilitySettings {
        detail_distance: if random.unit() < 0.5 { 768.0 } else { random.between(100.0, 4000.0) },
        leeway: if random.unit() < 0.5 { 0.0 } else { 18.0 },
        from_near_side: random.unit() < 0.25,
    };
    let doors = map.doors.iter().map(|_| random.unit() < 0.5).collect();
    Question { camera: Transform { rotation, translation: position, scale: 1.0 }, frustum, settings, doors }
}

/// The usual CRC-32C, which these files have in their header, of all that follows it.
fn checksum(data: &[u8]) -> u32 {
    /// The polynomial with its bits in reverse.
    const POLYNOMIAL: u32 = 0x82f6_3b78;

    let table: [u32; 256] = std::array::from_fn(|byte| {
        (0..8).fold(byte as u32, |crc, _| if crc & 1 == 1 { crc >> 1 ^ POLYNOMIAL } else { crc >> 1 })
    });
    !data.iter().fold(!0, |crc, &byte| table[usize::from(crc as u8 ^ byte)] ^ crc >> 8)
}

#[test]
#[ignore = "needs the game's files"]
fn every_map_can_be_read() {
    let count = check_archived(".uvd", |_, contents| {
        if contents[4..8] != checksum(&contents[8..]).to_le_bytes() {
            return Err("the checksum is another one".into());
        }
        // This fails if a single byte is left.
        let map = VisibilityMap::read(&contents).map_err(|error| error.to_string())?;
        // A map that hides nothing would be of no use, but a few cells are empty.
        if map.objects.is_empty() && contents.len() > 0x1_0000 {
            return Err("no objects".into());
        }
        Ok(())
    });
    assert!(count >= 966, "only {count}");
}

#[test]
#[ignore = "needs the game and its files"]
fn nothing_that_the_game_sees_is_missing() {
    /// How many cells to look at, and how often in each.
    const CELLS: usize = 200;
    const LOOKS: usize = 40;
    /// How many things that move to look for each time.
    const BOXES: usize = 20;

    let mut game = game();
    let _room = MuchRoom::new(&mut game);
    let archives = archives();
    let entries = archives.iter().flat_map(|(_, archive)| archive.entries().iter().map(move |entry| (archive, entry)));
    let maps: Vec<_> = entries.filter(|(_, entry)| path_of(entry).to_ascii_lowercase().ends_with(".uvd")).collect();
    let mut random = Random::new(20);
    let (mut cells, mut looks, mut same, mut outside) = (0, 0, 0, 0);
    let (mut boxes, mut more_boxes) = ([0; 2], 0);
    let (mut theirs_seen, mut ours_seen, mut objects) = (0, 0, 0);
    // An odd step, so that all archives and kinds of cells get their turn.
    let step = (maps.len() / CELLS).max(1) | 1;
    for (archive, entry) in (0..step).flat_map(|first| maps.iter().skip(first).step_by(step)) {
        let file = archive.read(entry).unwrap();
        let map = VisibilityMap::read(&file).unwrap();
        let leaves = map.tiles.iter().zip(&map.tree.nodes).filter(|(_, node)| matches!(node, TreeNode::Leaf(_)));
        let tiles: Vec<_> =
            leaves.filter_map(|(tile, _)| tile.as_ref()).filter(|tile| !tile.cells.is_empty()).collect();
        if tiles.is_empty() || map.objects.len() < 20 {
            continue;
        }
        let mut original = Original::new(&game, &file, map.objects.len());
        for _ in 0..LOOKS {
            let question = random_question(&map, &tiles, &mut random);
            let theirs = original.look(&question);
            let view = View::new(&question.camera, &question.frustum);
            let ours = Visible::new(&map, &view, &question.settings, |door| question.doors[door]);
            looks += 1;
            let (Some(theirs), Some(ours)) = (&theirs, &ours) else {
                // Where the game has no cell, it sees nothing or gives up. We may still have one just beside the camera.
                let sees_any = theirs.is_some_and(|theirs| theirs.contains(&true));
                assert!(!sees_any, "{}: only the game finds {:?}", path_of(entry), question.camera);
                outside += 1;
                continue;
            };
            let missing = theirs.iter().zip(&ours.objects).filter(|&(&theirs, &ours)| theirs && !ours).count();
            assert_eq!(missing, 0, "{}: {:?} with {:?}", path_of(entry), question.camera, question.settings);
            let [count, our_count] =
                [theirs, &ours.objects].map(|seen| seen.iter().filter(|&&is_seen| is_seen).count());
            for _ in 0..BOXES {
                let bounds = random_box(&map, question.camera.translation, &mut random);
                let (theirs, ours) = (original.sees(&bounds), ours.sees(&bounds));
                let context = || format!("{}: {:?} with {:?}", path_of(entry), question.camera, question.settings);
                assert!(ours || !theirs, "{bounds:?} is missing, {}", context());
                boxes[usize::from(theirs)] += 1;
                more_boxes += usize::from(ours && !theirs);
            }
            same += usize::from(count == our_count);
            theirs_seen += count;
            ours_seen += our_count;
            objects += theirs.len();
        }
        cells += 1;
        if cells == CELLS {
            break;
        }
    }
    let result = format!(
        "{looks} looks in {cells} cells, {outside} from a wall, {same} with the same objects; the game sees {theirs_seen} \
         of {objects}, we {ours_seen}; boxes that the game does not see and sees: {boxes:?}, we see {more_boxes} more"
    );
    assert!(cells >= 50 && looks - outside >= 2000, "{result}");
    // To see everything would be right as well, but of no use.
    assert!(same * 10 >= (looks - outside) * 9 && ours_seen * 100 <= theirs_seen * 101, "{result}");
    assert!(theirs_seen * 5 < objects, "{result}");
}

/// The library has little room for its pictures. When it runs out, it sees more than there is to see, and we do not.
#[test]
#[ignore = "needs the game and its files"]
fn only_a_lack_of_room_makes_the_game_see_more() {
    let mut game = game();
    let archives = archives();
    let mut entries =
        archives.iter().flat_map(|(_, archive)| archive.entries().iter().map(move |entry| (archive, entry)));
    let (archive, entry) = entries
        .find(|(_, entry)| path_of(entry).to_ascii_lowercase().ends_with("dlcnukaworld.esm\\0001092a.uvd"))
        .expect("DLCNukaWorld's main archive is there");
    let file = archive.read(entry).unwrap();
    let map = VisibilityMap::read(&file).unwrap();
    let rotation = Mat3::from_cols(
        Vec3::new(0.994_999_95, -0.044_474_26, -0.089_426_58),
        Vec3::new(0.098_623_11, 0.296_177_98, 0.950_027_4),
        Vec3::new(-0.015_765_581, -0.954_096_73, 0.299_083_3),
    );
    let question = Question {
        camera: Transform { rotation, translation: Vec3::new(-3775.0283, 3402.8862, 480.7342), scale: 1.0 },
        frustum: Frustum {
            left: -1.3565006,
            right: 1.3565006,
            top: 1.148039,
            bottom: -1.148039,
            near: 13.3155365,
            far: 353_840.0,
            orthographic: false,
        },
        settings: VisibilitySettings::default(),
        doors: [1, 1, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 0, 0, 1, 1, 1].map(|is_open| is_open == 1).to_vec(),
    };
    let view = View::new(&question.camera, &question.frustum);
    let ours = Visible::new(&map, &view, &question.settings, |door| question.doors[door]).unwrap();
    let count_missing = |theirs: Vec<bool>| theirs.iter().zip(&ours.objects).filter(|&(&a, &b)| a && !b).count();

    let with_little_room = Original::new(&game, &file, map.objects.len()).look(&question).unwrap();
    assert_eq!(count_missing(with_little_room), 81);
    let _room = MuchRoom::new(&mut game);
    let with_much_room = Original::new(&game, &file, map.objects.len()).look(&question).unwrap();
    assert_eq!(count_missing(with_much_room), 0);
}

/// The main plugin and its maps belong together: what a map says about things by their numbers is true for these.
///
/// This looks at one room of four, or at all with `F4_ALL_ROOMS`.
#[test]
#[ignore = "needs the game's files"]
fn numbers_in_maps_are_of_things_in_the_room() {
    let data = fs::read(folder().join(MAIN)).unwrap();
    let (header, _) = plugin::read(&data).unwrap();
    let found = Found { name: MAIN.to_owned(), written: SystemTime::UNIX_EPOCH, header };
    let order = LoadOrder::new(vec![found], &[], "").unwrap();
    let mut forms = Forms::default();
    forms.load(&order.plugins()[0], &data, None).unwrap();
    let plugins = || [(&order.plugins()[0], &data[..])];

    // Add-ons have newer maps for some rooms.
    let is_main = |name: &str| name.starts_with("Fallout4 - ");
    let archives: Vec<_> =
        archives().into_iter().filter(|(path, _)| is_main(path.file_name().unwrap().to_str().unwrap())).collect();
    let entries = archives.iter().flat_map(|(_, archive)| archive.entries().iter().map(move |entry| (archive, entry)));
    let files: HashMap<_, _> = entries.map(|found| (path_of(found.1).to_ascii_lowercase(), found)).collect();

    let (mut rooms, mut things_in_maps, mut beside, mut pieces, mut doors) = (0, 0, 0, 0, [0; 2]);
    let mut with_date: Vec<_> = forms.cells.iter().filter(|room| room.data.is_room()).collect();
    with_date.retain(|room| room.data.visibility.date != 0);
    with_date.sort_by_key(|room| room.id);
    let step = if env::var_os("F4_ALL_ROOMS").is_some() { 1 } else { 4 };
    for room in with_date.into_iter().step_by(step) {
        let Some(path) = file(plugins(), room).unwrap() else { continue };
        let Some((archive, entry)) = files.get(&path.to_ascii_lowercase()) else { continue };
        let map = VisibilityMap::read(&archive.read(entry).unwrap()).unwrap();
        let things = cell::things(plugins(), room.id).unwrap();
        let by_id: HashMap<_, _> = things.iter().map(|thing| (thing.id, &thing.data)).collect();
        for object in &map.objects {
            match object.id {
                ObjectId::Placed(id) => {
                    let id = FormId(id);
                    let Bounds { low, high } = object.bounds;
                    let place = by_id[&id].position;
                    things_in_maps += 1;
                    beside += usize::from(place.distance(place.clamp(low, high)) > low.distance(high));
                    let link = id.link().unwrap();
                    assert!(room.data.visibility.references.contains(&link), "{path}: {id} is not in the list");
                    assert!(!room.data.combined.references.contains_key(&link), "{path}: {id} is combined");
                }
                ObjectId::Combined { cell, .. } => {
                    pieces += 1;
                    assert_eq!(cell, [0, 0], "{path}: rooms have no column and row");
                }
                ObjectId::PlacedElsewhere(id) => panic!("{path}: {id:06x} is of another plugin"),
            }
        }
        for &door in &map.doors {
            let door = by_id[&FormId(door)];
            assert!(forms.doors.get(door.base.unwrap().id).is_some(), "{path}: {door:?} is no door");
            doors[usize::from(door.actions & f4_forms::placed::PlacedObject::IS_OPEN != 0)] += 1;
        }
        assert!(RoomMap::new(map, plugins(), room, &things).unwrap().is_some(), "{path} does not fit its room");
        rooms += 1;
    }
    let result = format!(
        "{rooms} rooms with {things_in_maps} things, of which {beside} are far from their box, {pieces} pieces of combined \
         meshes, and doors that are closed and open: {doors:?}"
    );
    println!("{result}");
    assert!(rooms * step >= 240 && things_in_maps * step > 20_000 && pieces * step > 150_000, "{result}");
    assert!(beside * 50 < things_in_maps && doors[0] * step > 400 && doors[1] * step > 200, "{result}");
}
