//! Meshes here and in the game, and names.

use std::{
    ffi::{CStr, CString},
    sync::Once,
};

use f4_formats::nif::{Block, Nif};
use f4_oracle::{
    data::{archives, path_of},
    game::Game,
    scenes::SceneObject,
};

/// Classes that the game has to know before it loads meshes, each with what makes an object of it.
const LOADERS: [(&CStr, usize); 9] = [
    (c"BSMasterParticleSystem", 0x1_41cf_9fe0),
    (c"BSBlastNode", 0x1_41cc_0440),
    (c"BSDamageStage", 0x1_41cc_08a0),
    (c"BSLeafAnimNode", 0x1_427d_39b0),
    (c"BSTreeNode", 0x1_427d_41d0),
    (c"BSSubIndexTriShape", 0x1_41cd_4e50),
    (c"BSMeshLODTriShape", 0x1_428b_d030),
    (c"BSLightingShaderProperty", 0x1_427c_c300),
    (c"BSEffectShaderProperty", 0x1_427c_a9e0),
];

/// Lets the game know more classes than `load_scene` does.
pub fn prepare(game: &Game, mesh: &[u8]) {
    static READY: Once = Once::new();
    READY.call_once(|| {
        // This prepares the list of classes.
        game.load_scene(mesh.to_vec(), |class| class == "NiNode");
        for (class, create) in LOADERS {
            // SAFETY: the signature of `NiStream::RegisterLoader`, and the address of what makes an object of the class.
            unsafe {
                game.function::<unsafe extern "win64" fn(*const i8, usize)>(0x1_41bb_a390)(class.as_ptr(), create);
            }
        }
    });
}

/// A `BSFixedString` of the game, which stays.
pub fn name(game: &Game, text: &str) -> usize {
    let text = CString::new(text).unwrap();
    let mut entry = 0;
    // SAFETY: the signature of its constructor.
    unsafe {
        game.function::<unsafe extern "win64" fn(&mut usize, *const i8)>(0x1_41b4_1d40)(&mut entry, text.as_ptr());
    }
    entry
}

/// The base game's meshes of which one of so many is looked at, with their paths. They are read one after the other.
pub fn meshes(one_of: u32) -> impl Iterator<Item = (String, Vec<u8>)> {
    archives().into_iter().filter(|(path, _)| path.ends_with("Fallout4 - Meshes.ba2")).flat_map(move |(_, archive)| {
        let is_wanted = |path: &str| {
            let sum = path
                .bytes()
                .fold(0_u32, |sum, byte| sum.wrapping_mul(31).wrapping_add(byte.to_ascii_lowercase().into()));
            path.to_ascii_lowercase().ends_with(".nif") && sum.is_multiple_of(one_of)
        };
        let wanted = archive.entries().iter().filter(|entry| is_wanted(path_of(entry)));
        let read = |entry| Some((path_of(entry).to_owned(), archive.read(entry).ok()?));
        wanted.filter_map(read).collect::<Vec<_>>()
    })
}

/// What is in the scene with the numbers of the blocks. Nothing if the game has it in another way.
pub fn pairs<'a>(
    mesh: &Nif,
    root: SceneObject<'a>,
    is_needed: impl Fn(&str) -> bool + Copy,
) -> Option<Vec<(usize, SceneObject<'a>)>> {
    fn blocks(mesh: &Nif, number: usize, is_needed: impl Fn(&str) -> bool + Copy, all: &mut Vec<usize>) {
        all.push(number);
        for child in mesh.blocks[number].node().iter().flat_map(|node| &node.children).filter_map(|child| child.0) {
            if is_needed(mesh.blocks[child].kind()) {
                blocks(mesh, child, is_needed, all);
            }
        }
    }
    let mut numbers = Vec::new();
    blocks(mesh, mesh.roots[0].0?, is_needed, &mut numbers);
    let objects = root.all();
    let name = |block: &Block| block.placed().map(|placed| placed.object.name);
    let is_same = |(&number, object): (&usize, &SceneObject)| {
        name(&mesh.blocks[number]).is_some_and(|name| name.eq_ignore_ascii_case(&object.name()))
    };
    let all_are_same = numbers.len() == objects.len() && numbers.iter().zip(&objects).all(is_same);
    all_are_same.then(|| numbers.into_iter().zip(objects).collect())
}

/// What an object refers to at an offset, if it refers to anything.
pub fn link(object: SceneObject<'_>, offset: usize) -> Option<SceneObject<'_>> {
    // SAFETY: the callers give the offsets of fields that hold the address of another object, or 0.
    unsafe { (object.get::<usize>(offset) != 0).then(|| object.at(offset)) }
}

/// The controllers of an object.
pub fn controllers(object: SceneObject<'_>) -> impl Iterator<Item = SceneObject<'_>> {
    const FIRST: usize = 0x18;
    const NEXT: usize = 0x40;
    std::iter::successors(link(object, FIRST), |&controller| link(controller, NEXT))
}

/// Where the names of a file begin: how many there are, how long the longest is, and then each with its length.
fn place_of_names(file: &[u8]) -> usize {
    let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
    // After the first line: version, byte order and the version of Bethesda.
    let mut at = file.iter().position(|&byte| byte == b'\n').unwrap() + 1 + 4 + 1 + 4;
    let blocks = number(at);
    at += 8;
    for _ in 0..4 {
        at += 1 + usize::from(file[at]);
    }
    let classes = u16::from_le_bytes([file[at], file[at + 1]]);
    at += 2;
    for _ in 0..classes {
        at += 4 + number(at);
    }
    at + blocks * 2 + blocks * 4
}

/// Changes the names and texts in a file, wherever they are used.
pub fn rename(file: &[u8], new: impl Fn(&str) -> Option<String>) -> Vec<u8> {
    let start = place_of_names(file);
    let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
    let mut at = start + 8;
    let names: Vec<Vec<u8>> = (0..number(start))
        .map(|_| {
            let old = &file[at + 4..at + 4 + number(at)];
            at += 4 + old.len();
            str::from_utf8(old).ok().and_then(&new).map_or_else(|| old.to_vec(), String::into_bytes)
        })
        .collect();
    let longest = names.iter().map(Vec::len).max().unwrap_or(0) as u32;
    let sized = names.iter().flat_map(|name| (name.len() as u32).to_le_bytes().into_iter().chain(name.iter().copied()));
    let counts = [names.len() as u32, longest].into_iter().flat_map(u32::to_le_bytes);
    file[..start].iter().copied().chain(counts).chain(sized).chain(file[at..].iter().copied()).collect()
}
