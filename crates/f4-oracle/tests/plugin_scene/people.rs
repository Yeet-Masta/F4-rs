//! `f4_scene::head::extra`, and hair of another color, against the game.

use std::{
    ffi::{CString, c_void},
    ptr,
    sync::Mutex,
};

use f4_core::{name::Name, random::Random};
use f4_formats::{
    face::FaceShape,
    nif::{Block, Nif, material::Feature},
};
use f4_oracle::{
    data::{archives, path_of},
    game::{game, text},
    shading::Memory,
};
use f4_scene::head::extra::{is_bone_or_its_skin, mesh_of, names_of_changes};
use glam::Vec3;

use super::original::{meshes, name};

#[test]
#[ignore = "needs the game's executable"]
fn bones_go_with_their_skin_as_in_the_game() {
    // Names keep the letters that they were first made with, so each of these is another one.
    const BONES: [&str; 7] =
        ["bone_C_Nose", "skin_bone_C_Nose", "Bone_C_Chin", "SKIN_BONE_c_chin", "skin_", "skin_skin_bone_C_Nose", "x"];
    let game = game();
    for (one, other) in BONES.iter().flat_map(|one| BONES.iter().map(move |other| (one, other))) {
        let names = [name(&game, one), name(&game, other)];
        // SAFETY: the signature of `BSFaceGenUtils::DoBoneNamesMatch`.
        let theirs = unsafe {
            let ask: unsafe extern "win64" fn(&usize, &usize) -> bool = game.function(0x1_4068_f480);
            ask(&names[0], &names[1])
        };
        assert_eq!(is_bone_or_its_skin(Name::new(one), Name::new(other)), theirs, "{one} and {other}");
    }
}

/// The file that the game has looked for.
static LOOKED_FOR: Mutex<Option<[u32; 3]>> = Mutex::new(None);

/// Stands for `IEntryDB::ExistsIn`.
unsafe extern "win64" fn look_for(_: usize, id: *const [u32; 3]) -> bool {
    // SAFETY: the game gives it the checksums of the folder and the name, and the ending.
    *LOOKED_FOR.lock().unwrap() = Some(unsafe { id.read() });
    true
}

#[test]
#[ignore = "needs the game's executable"]
fn files_of_heads_need_the_same_meshes() {
    let mut game = game();
    let ask = |game: &f4_oracle::game::Game| {
        for file in [r"Actors\Character\Head.tri", "Head.v1.egt", r"Head.nif"] {
            let path = CString::new(file).unwrap();
            let ours = CString::new(mesh_of(file).unwrap()).unwrap();
            let mut expected = [0; 3];
            LOOKED_FOR.lock().unwrap().take();
            // SAFETY: the signatures of `BSFaceGenUtils::VerifyFileOkay` and `BSResource::ID::GenerateFromPath`.
            unsafe {
                let verify: unsafe extern "win64" fn(*const i8, bool) -> bool = game.function(0x1_4068_aed0);
                assert!(verify(ptr::null(), true) && verify(path.as_ptr(), false));
                assert_eq!(*LOOKED_FOR.lock().unwrap(), None);
                assert!(verify(path.as_ptr(), true));
                let id: unsafe extern "win64" fn(&mut [u32; 3], *const i8) = game.function(0x1_41b6_f1e0);
                id(&mut expected, ours.as_ptr());
            }
            assert_eq!(*LOOKED_FOR.lock().unwrap(), Some(expected), "{file}");
        }
    };
    // SAFETY: the signature of what is replaced.
    unsafe { game.with_replaced(0x1_41b6_d300, look_for as *const c_void, ask) };
}

/// A file that the game reads from memory: its functions, the content, and how far it has come.
#[repr(C)]
struct MemoryFile<'a> {
    functions: *const [usize; 16],
    rest: [usize; 16],
    data: &'a [u8],
}

/// Stands for `FutBinaryFileC::read`.
unsafe extern "win64" fn read_file(file: *mut MemoryFile, to: *mut u8, size: u32, count: u32) -> bool {
    // SAFETY: the test gives one of these, and the game a place for so many bytes.
    unsafe {
        let Some((read, rest)) = (*file).data.split_at_checked(size as usize * count as usize) else { return false };
        to.copy_from_nonoverlapping(read.as_ptr(), read.len());
        (*file).data = rest;
    }
    true
}

/// Stands for `FutBinaryFileC::readHeader`, which has looked at the first eight letters already.
unsafe extern "win64" fn read_header(file: *mut MemoryFile, to: *mut u8, size: u32, count: u32) -> bool {
    // SAFETY: as above.
    unsafe {
        let data = (*file).data;
        (*file).data = &data[8..];
        read_file(file, to, size, count)
    }
}

/// The names that the game would put into its list.
#[expect(clippy::vec_box, reason = "the game has their addresses")]
static NAMES: Mutex<Vec<Box<usize>>> = Mutex::new(Vec::new());

/// Stands for `BSTObjectArena::Reserve`, which makes room in a list of names.
extern "win64" fn reserve() -> *mut usize {
    let mut names = NAMES.lock().unwrap();
    names.push(Box::new(0));
    ptr::from_mut(&mut **names.last_mut().unwrap())
}

/// A face of one corner, with more changes than any file of the game has.
fn face_with_changes(count: u32) -> Vec<u8> {
    let sizes = [1, 0, 0, 0, 0, 1, 1, count, 0, 0, 0, 0, 0, 0];
    let mut file = b"FRTRI003".to_vec();
    file.extend(sizes.iter().flat_map(|size: &u32| size.to_le_bytes()));
    // The corner, and its place in the texture.
    file.extend([0; 12 + 8]);
    for number in 0..count {
        let name = format!("Change{number}\0");
        file.extend((name.len() as u32).to_le_bytes());
        file.extend(name.bytes().chain([0; 4 + 6]));
    }
    file
}

#[test]
#[ignore = "needs the game's executable and files"]
fn changes_of_faces_have_the_same_names() {
    let mut game = game();
    let mut count = 0;
    let check = |game: &f4_oracle::game::Game| {
        let archives = archives();
        let entries =
            archives.iter().flat_map(|(_, archive)| archive.entries().iter().map(move |entry| (archive, entry)));
        let faces = entries.filter(|(_, entry)| path_of(entry).to_ascii_lowercase().ends_with(".tri")).step_by(4);
        let files = faces.map(|(archive, entry)| archive.read(entry).unwrap().into());
        for contents in files.chain([face_with_changes(200)]) {
            let Ok(ours) = FaceShape::read(&contents) else { continue };
            let mut functions = [0; 16];
            functions[6] = read_header as *const () as usize;
            functions[8] = read_file as *const () as usize;
            let mut file = MemoryFile { functions: &raw const functions, rest: [0; 16], data: &contents };
            let (memory, mut head) = (Memory::new(), Memory::new());
            head.set(0x10, memory.address());
            NAMES.lock().unwrap().clear();
            // SAFETY: the signatures of `fffReadTriFile`, which uses only these two functions, and of `GetDiffMorphNames`.
            unsafe {
                type Read = unsafe extern "win64" fn(*mut MemoryFile, usize, u32) -> bool;
                let corners = ours.vertices.len() as u32;
                assert!(game.function::<Read>(0x1_4293_4c40)(&raw mut file, memory.address(), corners));
                game.function::<unsafe extern "win64" fn(*const Memory, usize)>(0x1_4068_3ec0)(&raw const *head, 0);
            }
            // SAFETY: each is a `BSFixedString`, whose text comes after its head.
            let theirs = NAMES
                .lock()
                .unwrap()
                .iter()
                .map(|name| unsafe { text((**name + 0x18) as *const u8) })
                .collect::<Vec<_>>();
            let ours: Vec<_> = names_of_changes(&ours).collect();
            let is_same = |(ours, theirs): (&&str, &String)| ours.eq_ignore_ascii_case(theirs);
            assert!(ours.len() == theirs.len() && ours.iter().zip(&theirs).all(is_same), "{ours:?} and {theirs:?}");
            count += 1;
        }
    };
    // SAFETY: what makes room for a name in a list, of which only the result is used.
    unsafe { game.with_replaced(0x1_4003_6a00, reserve as *const c_void, check) };
    assert!(count > 10, "{count} files");
}

/// Stands for `GetFeature` of a material.
extern "win64" fn feature<const NUMBER: u32>() -> u32 {
    NUMBER
}

/// Stands for `GetRTTI` of a shader for surfaces.
extern "win64" fn is_surface() -> usize {
    0x1_4672_1908
}

#[test]
#[ignore = "needs the game's executable and files"]
fn only_hair_gets_another_color() {
    let game = game();
    let mut random = Random::new(1);
    let mut done = [0; 2];
    for (_, contents) in meshes(60) {
        let Ok(mut mesh) = Nif::read(&contents) else { continue };
        for block in &mut mesh.blocks {
            let Block::BSLightingShaderProperty(shader) = block else { continue };
            if random.below(2) == 0 {
                shader.feature = Feature::Hair(Vec3::ONE);
            }
            let before = shader.feature;
            let is_hair = matches!(before, Feature::Hair(_));
            let new = Vec3::new(random.unit(), random.unit(), random.unit());
            let of_surface = [ptr::null(), ptr::null(), is_surface as *const c_void];
            let (hair, other) = (feature::<6> as *const c_void, feature::<2> as *const c_void);
            let of_material = [if is_hair { hair } else { other }; 8];
            let [mut shape, mut surface, mut material] = [(); 3].map(|()| Memory::new());
            material.set(0, of_material.as_ptr());
            material.set(0xc0, Vec3::ONE);
            surface.set(0, of_surface.as_ptr());
            surface.set(0x58, material.address());
            shape.set(0x138, surface.address());
            // SAFETY: the signature of `UpdateHairColorFunctor`, which has the address of the color.
            unsafe {
                let dye: unsafe extern "win64" fn(&&Vec3, *const Memory) -> i32 = game.function(0x1_4069_3c30);
                dye(&&new, &raw const *shape);
            }
            shader.dye(new);
            let theirs: Vec3 = material.get(0xc0);
            match shader.feature {
                Feature::Hair(color) => assert_eq!(color, theirs),
                other => assert_eq!((other, theirs), (before, Vec3::ONE)),
            }
            done[usize::from(is_hair)] += 1;
        }
    }
    assert!(done.iter().all(|&times| times > 50), "{done:?}");
}
