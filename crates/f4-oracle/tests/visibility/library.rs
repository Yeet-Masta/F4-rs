//! The game's own library that finds out what a camera sees, and questions for it.

use std::{
    cell::UnsafeCell,
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicUsize, Ordering},
};

use f4_core::{
    maths::{Frustum, Transform},
    random::Random,
};
use f4_formats::visibility::{Bounds, StepBounds, Tile, VisibilityMap};
use f4_oracle::game::Game;
use f4_render::visibility::VisibilitySettings;
use glam::{Mat3, Quat, Vec3};

/// Memory for an object of the game, which wants it at a multiple of 16.
#[repr(C, align(16))]
pub(super) struct Memory<const N: usize>([u8; N]);

impl<const N: usize> Memory<N> {
    pub(super) fn new() -> Box<Self> {
        Box::new(Self([0; N]))
    }

    pub(super) fn start(&mut self) -> *mut c_void {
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
pub(super) struct MuchRoom {
    /// The starts of the functions that were replaced, with their addresses.
    originals: [(usize, [u8; 16]); 2],
}

impl MuchRoom {
    pub(super) fn new(game: &mut Game) -> Self {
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
pub(super) struct Question {
    pub(super) camera: Transform,
    pub(super) frustum: Frustum,
    pub(super) settings: VisibilitySettings,
    /// Which doors are open.
    pub(super) doors: Vec<bool>,
}

/// The library in the game, with one map.
pub(super) struct Original<'a> {
    pub(super) game: &'a Game,
    object_count: usize,
    pub(super) query: Box<Memory<0x1_9000>>,
    /// How far one sees in each part of the picture. After a look, the first has all parts.
    pub(super) depths: [Box<Memory<0x1_0800>>; 4],
    /// The query has its address.
    _map: Vec<Memory<16>>,
}

/// A function of the library that gives something to an object.
type Method = unsafe extern "win64" fn(*mut c_void, *const c_void) -> *mut c_void;

impl<'a> Original<'a> {
    pub(super) fn new(game: &'a Game, file: &[u8], object_count: usize) -> Self {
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

    /// Which objects are seen in one of some parts of the picture, or the number of an error. `flags` are for the
    /// library's tools to find errors, and the settings of the question add theirs.
    pub(super) fn look_in_part(
        &mut self,
        question: &Question,
        flags: u32,
        [part, parts]: [usize; 2],
    ) -> Result<Vec<i32>, i32> {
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
                if settings.from_near_side { flags | FROM_NEAR_SIDE } else { flags },
                visibility.start(),
                view.start(),
                settings.leeway,
                settings.detail_distance,
                ptr::null(),
                part as i32,
                parts as i32,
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
    pub(super) fn look(&mut self, question: &Question) -> Option<Vec<bool>> {
        const COMBINE: usize = 0x1_428a_bff0;
        /// The error for a camera without a cell.
        const OUTSIDE: i32 = 5;

        let mut is_seen = vec![false; self.object_count];
        let mut is_anywhere = false;
        for part in 0..4 {
            match self.look_in_part(question, 0, [part, 4]) {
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
    pub(super) fn sees(&mut self, bounds: &Bounds) -> bool {
        const TEST: usize = 0x1_428b_8ba0;
        type Test = unsafe extern "win64" fn(*mut c_void, *const [f32; 3], *const [f32; 3], u32, *mut f32) -> u32;

        let [low, high] = [bounds.low, bounds.high].map(|corner| corner.to_array());
        // SAFETY: the corners are three numbers each, and the function does without the last argument.
        unsafe { self.game.function::<Test>(TEST)(self.depths[0].start(), &low, &high, 0, ptr::null_mut()) & 1 == 1 }
    }
}

/// A box somewhere in the map, as large as people or furniture.
pub(super) fn random_box(map: &VisibilityMap, near: Vec3, random: &mut Random) -> Bounds {
    let size = Vec3::from_array([(); 3].map(|()| random.between(5.0, 200.0)));
    let object = map.objects[random.below(map.objects.len() as u32) as usize].bounds;
    let place = (object.low + object.high) * 0.5;
    // Between the camera and an object, as most of what is far away is not seen.
    let middle = near.lerp(place, random.unit()) + Vec3::splat(random.between(-100.0, 100.0));
    Bounds { low: middle - size * 0.5, high: middle + size * 0.5 }
}

/// A camera anywhere in the box around some cell of a tile. Sometimes that is in a wall.
pub(super) fn random_question(map: &VisibilityMap, tiles: &[&Tile], random: &mut Random) -> Question {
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
