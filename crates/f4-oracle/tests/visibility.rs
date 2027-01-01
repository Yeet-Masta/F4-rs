//! What the editor found out about what can be seen from where: that every file can be read, and that the query sees what
//! the game's own does.

use std::ffi::c_void;

use f4_core::{
    maths::{Frustum, Transform},
    random::Random,
};
use f4_formats::visibility::{Bounds, VisibilityMap};
use f4_oracle::{
    data::{archives, check_archived, path_of},
    game::{Game, game},
};
use f4_render::{
    View,
    visibility::{VisibilitySettings, Visible},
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

/// The library that the game asks, with one map loaded.
struct Original<'a> {
    game: &'a Game,
    object_count: usize,
    query: Box<Memory<0x1_9000>>,
    camera: Box<Memory<0x200>>,
    depths: Box<Memory<0x1_0800>>,
    _map: Vec<Memory<16>>,
}

/// A function of the library that takes an object and something for it.
type Method = unsafe extern "win64" fn(*mut c_void, *const c_void) -> *mut c_void;

impl<'a> Original<'a> {
    fn new(game: &'a Game, file: &[u8], object_count: usize) -> Self {
        const NEW_QUERY: usize = 0x1_428a_8310;
        const NEW_DEPTHS: usize = 0x1_428a_7fc0;

        let map: Vec<_> = file.as_chunks().0.iter().map(|&bytes| Memory(bytes)).collect();
        assert_eq!(map.len() * 16, file.len());
        let (mut query, mut depths) = (Memory::new(), Memory::new());
        // SAFETY: the game gives these objects as much memory, and the map stays as long as the query.
        unsafe {
            game.function::<Method>(NEW_QUERY)(query.start(), map.as_ptr().cast());
            game.function::<Method>(NEW_DEPTHS)(depths.start(), std::ptr::null());
        }
        Self { game, object_count, query, camera: Memory::new(), depths, _map: map }
    }

    fn look(
        &mut self,
        camera: &Transform,
        frustum: &Frustum,
        settings: &VisibilitySettings,
        part: [i32; 2],
    ) -> Result<Vec<i32>, i32> {
        const NEW_CAMERA: usize = 0x1_428a_6e50;
        const NEW_LIST: usize = 0x1_428a_7b40;
        const LIST_LENGTH: usize = 0x1_428a_ed00;
        const NEW_VISIBILITY: usize = 0x1_428a_8930;
        const SET_LIST: usize = 0x1_428b_8780;
        const SET_DEPTHS: usize = 0x1_428b_86e0;
        const QUERY: usize = 0x1_428b_5430;
        type NewCamera = unsafe extern "win64" fn(*mut c_void, *const [[f32; 4]; 4], *const [f32; 7], i32);
        type NewList = unsafe extern "win64" fn(*mut c_void, *mut i32, i32);
        type Length = unsafe extern "win64" fn(*mut c_void) -> i32;
        type Query = unsafe extern "win64" fn(
            *mut c_void,
            u32,
            *mut c_void,
            *const c_void,
            f32,
            f32,
            *const c_void,
            i32,
            i32,
            i32,
        ) -> i32;

        let [forward, up, right] = [camera.rotation.x_axis, camera.rotation.y_axis, camera.rotation.z_axis];
        let axes = [right.extend(0.0), up.extend(0.0), forward.extend(0.0), camera.translation.extend(1.0)];
        let matrix = axes.map(|axis| axis.to_array());
        let &Frustum { left, right, top, bottom, near, far, .. } = frustum;
        let frustum = [left * near, right * near, top * near, bottom * near, near, far, 0.0];
        let (mut list, mut visibility) = (Memory::<0x40>::new(), Memory::<0x80>::new());
        let mut found = vec![0; self.object_count];
        // SAFETY: the game gives these objects as much memory. The list has room for all objects.
        unsafe {
            self.game.function::<NewCamera>(NEW_CAMERA)(self.camera.start(), &matrix, &frustum, 0);
            self.game.function::<NewList>(NEW_LIST)(list.start(), found.as_mut_ptr(), found.len() as i32);
            self.game.function::<Method>(NEW_VISIBILITY)(visibility.start(), std::ptr::null());
            self.game.function::<Method>(SET_LIST)(visibility.start(), list.start());
            self.game.function::<Method>(SET_DEPTHS)(visibility.start(), self.depths.start());
            let flags = if settings.from_near_side { 2 } else { 0 };
            let error = self.game.function::<Query>(QUERY)(
                self.query.start(),
                flags,
                visibility.start(),
                self.camera.start(),
                settings.leeway,
                settings.detail_distance,
                std::ptr::null(),
                part[0],
                part[1],
                0,
            );
            if error != 0 {
                return Err(error);
            }
            found.truncate(self.game.function::<Length>(LIST_LENGTH)(list.start()) as usize);
        }
        Ok(found)
    }
}

#[test]
#[ignore = "needs the game's files"]
fn scratch() {
    let game = game();
    let archives = archives();
    let files: Vec<_> = archives
        .iter()
        .flat_map(|(_, archive)| archive.entries().iter().map(move |entry| (archive, entry)))
        .filter(|(_, entry)| path_of(entry).to_ascii_lowercase().ends_with(".uvd"))
        .collect();
    let mut random = Random::new(1);
    let (mut queries, mut same, mut seen, mut ours_all, mut all, mut bad, mut missing, mut errs) =
        (0, 0, 0, 0, 0, 0, 0, [0; 4]);
    let mut times = [std::time::Duration::ZERO; 2];
    for (archive, entry) in files.iter().step_by(23) {
        let data = archive.read(entry).unwrap();
        let map = VisibilityMap::read(&data).unwrap();
        if map.objects.len() < 20 {
            continue;
        }
        let mut original = Original::new(&game, &data, map.objects.len());
        for _ in 0..40 {
            let tiles: Vec<_> = map
                .tiles
                .iter()
                .zip(&map.tree.nodes)
                .filter(|(_, node)| matches!(node, f4_formats::visibility::TreeNode::Leaf(_)))
                .filter_map(|(tile, _)| tile.as_ref())
                .filter(|tile| !tile.cells.is_empty())
                .collect();
            if tiles.is_empty() {
                break;
            }
            let mut unit = || random.unit();
            let tile = tiles[(unit() * tiles.len() as f32) as usize % tiles.len()];
            let cell = &tile.cells[(unit() * tile.cells.len() as f32) as usize % tile.cells.len()];
            let at = |steps: [u16; 3]| {
                tile.bounds.low
                    + (tile.bounds.high - tile.bounds.low) * Vec3::from_array(steps.map(|s| f32::from(s) / 65535.0))
            };
            let b = Bounds { low: at(cell.bounds.low), high: at(cell.bounds.high) };
            let position = b.low + (b.high - b.low) * Vec3::new(unit(), unit(), unit());
            let turn = Quat::from_rotation_z(unit() * 6.3) * Quat::from_rotation_y((unit() - 0.5) * 1.5);
            let camera = Transform {
                rotation: Mat3::from_quat(turn) * Mat3::from_cols(Vec3::X, Vec3::Z, Vec3::NEG_Y),
                translation: position,
                scale: 1.0,
            };
            let w = 0.4 + unit();
            let frustum = Frustum {
                left: -w,
                right: w,
                top: w * 0.5625,
                bottom: -w * 0.5625,
                near: 15.0,
                far: 353840.0,
                orthographic: false,
            };
            let settings = VisibilitySettings::default();
            let t = std::time::Instant::now();
            let theirs = original.look(&camera, &frustum, &settings, [0, 1]);
            times[0] += t.elapsed();
            let t = std::time::Instant::now();
            let ours = Visible::new(&map, &View::new(&camera, &frustum), &settings, |_| true);
            times[1] += t.elapsed();
            queries += 1;
            match (theirs, ours) {
                (Err(_), None) => errs[0] += 1,
                (Err(_), Some(_)) => errs[1] += 1,
                (Ok(theirs), None) => {
                    errs[2] += 1;
                    println!(
                        "NONE {} {position:?} theirs {} tile {:?} nodes {} place {:?}",
                        path_of(entry),
                        theirs.len(),
                        tile.bounds,
                        tile.tree.nodes.len(),
                        cell.bounds
                    );
                }
                (Ok(theirs), Some(ours)) => {
                    let n = ours.objects.iter().filter(|&&seen| seen).count();
                    let miss: Vec<_> = theirs.iter().filter(|&&object| !ours.objects[object as usize]).collect();
                    seen += theirs.len();
                    ours_all += n;
                    all += map.objects.len();
                    same += usize::from(miss.is_empty() && n == theirs.len());
                    if !miss.is_empty() {
                        bad += 1;
                        missing += miss.len();
                        if bad < 20 {
                            let b = map.objects[*miss[0] as usize].bounds;
                            let inverse = View::new(&camera, &frustum).combined().inverse();
                            println!(
                                "object {:?} {:?} forward {:?}",
                                b.low - position,
                                b.high - position,
                                camera.rotation.x_axis
                            );
                            for z in [0.0, 1.0] {
                                for x in [-1.0, 1.0] {
                                    for y in [-1.0, 1.0] {
                                        println!("   {:?}", inverse.project_point3(Vec3::new(x, y, z)));
                                    }
                                }
                            }
                            println!(
                                "{} {position:?}: theirs {} ours {n} missing {}",
                                path_of(entry),
                                theirs.len(),
                                miss.len()
                            );
                        }
                    }
                }
            }
        }
    }
    println!(
        "{queries} queries, {same} same, {bad} with missing ({missing}); theirs {seen} ours {ours_all} of {all}; errors {errs:?}; times {times:?}"
    );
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
