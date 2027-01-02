//! Where limbs can be cut, and what becomes of the parts.

use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::c_void,
    sync::{
        LazyLock,
        atomic::{AtomicUsize, Ordering},
    },
};

use f4_core::{name::Name, random::Random};
use f4_formats::body::SegmentBones;
use f4_oracle::{data::path_of, game::Game, shading::Memory};
use f4_scene::limbs::cut::{self, Side};

use crate::{
    fake::Fake,
    shapes::{Object, Shape, each_mesh, find_files, load, name_in_game, ready, shown},
};

/// The bones of the parts of all meshes, by the path of the file without `Meshes`, in small letters.
static BONES: LazyLock<BTreeMap<String, BTreeMap<Box<str>, SegmentBones>>> = LazyLock::new(|| {
    let read = |(archive, entry)| {
        let archive: &f4_formats::archive::Archive = archive;
        let bones = SegmentBones::read(&archive.read(entry).unwrap()).unwrap();
        (path_of(entry).to_ascii_lowercase().trim_start_matches(r"meshes\").to_owned(), bones)
    };
    find_files(".ssf").map(read).collect()
});

/// Tells the game the bones of the parts of a shape.
fn set_bones(game: &Game, shape: Shape, bones: &SegmentBones) {
    /// Where the data has what shapes share, and where that has the bones, and their usual one.
    const SHARED: usize = 0x10;
    const BONES: usize = 0x28;
    const USUAL: usize = 0x58;
    type Set = unsafe extern "win64" fn(usize, u32, &usize);
    // SAFETY: shapes that have parts have this, and the signature is that of
    // `BSGeometrySegmentFlagData::SetSegmentBoneName`.
    unsafe {
        let shared: Object = shape.data().get(SHARED);
        ((shared.0 + USUAL) as *mut usize).write(name_in_game(game, &bones.base));
        for (&part, bone) in &bones.others {
            game.function::<Set>(0x1_41b9_a670)(shared.0 + BONES, part, &name_in_game(game, bone));
        }
    }
}

/// The parts that the game would give to its shader, with what it says about each.
static PARTS: std::sync::Mutex<Vec<[u32; 4]>> = std::sync::Mutex::new(Vec::new());

/// Stands for `BGSDismembermentManager::FillConstantBuffer`, which copies the parts for the shader.
unsafe extern "win64" fn keep_parts(_: usize, _: usize, parts: *const [u32; 4], count: *const u32) {
    // SAFETY: the game passes a list of 12 parts, and how many of them there are.
    let parts = unsafe { std::slice::from_raw_parts(parts, *count as usize) };
    *PARTS.lock().unwrap() = parts.to_vec();
}

/// Where the data for the shader has the shape.
const SHAPE_TO_CUT: usize = 0x1f0;

/// Stands for the constructor of `DismemberCSData`, which makes buffers on the graphics card.
unsafe extern "win64" fn prepare_cut(data: usize, shape: Shape) -> usize {
    // SAFETY: the game passes memory for an object that has the shape here.
    unsafe { ((data + SHAPE_TO_CUT) as *mut Shape).write(shape) };
    data
}

/// What the game would do with the parts of a segment.
fn sides_in_game(game: &Game, shape: Shape, segment: u32, bone: usize) -> Vec<[u32; 4]> {
    /// The object with the shader that cuts.
    const SHADER: usize = 0x1_4672_3140;
    /// Where a shape has its buffers.
    const BUFFERS: usize = 0x148;
    let (buffers, shader) = (Memory::new(), Fake::new(&[]));
    // SAFETY: nothing but this function uses either.
    unsafe {
        ((shape.0.0 + BUFFERS) as *mut usize).write(buffers.address());
        game.global::<usize>(SHADER).write(shader.address());
    }
    let mut node = Memory::new();
    node.set(0x10, bone);
    let mut cut = Memory::new();
    cut.set(0x50, node.address());
    cut.set(0x94, segment);
    let place = Memory::new();
    let context = [place.address(), place.address(), place.address(), cut.address(), place.address()];
    // SAFETY: the signature of the step of `BGSDismembermentManager::DoCut` for each shape, and what it refers to: the
    // place, the direction and the offset of the cut, what is cut, and the manager.
    unsafe {
        game.function::<unsafe extern "win64" fn(*const usize, &Shape) -> u32>(0x1_402b_4200)(context.as_ptr(), &shape);
    }
    std::mem::take(&mut PARTS.lock().unwrap())
}

#[test]
#[ignore = "needs the game's executable and files"]
fn cuts_are_the_same() {
    {
        let mut game = ready();
        // SAFETY: the signatures of those that they stand for.
        unsafe {
            game.replace(0x1_402a_ccb0, prepare_cut as *const c_void);
            game.replace(0x1_402b_00b0, keep_parts as *const c_void);
            // `BSGraphics::Renderer::SetComputeConstants`
            game.replace(0x1_41d1_1a40, f4_oracle::shading::nothing as *const c_void);
        }
    }
    let (found, divided, without_file) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0));
    each_mesh(|mesh, file| {
        let Some((game, pairs)) = load(mesh, file) else { return Ok(()) };
        for (number, (file, theirs)) in pairs.into_iter().enumerate() {
            let mut random = Random::new(number as u32);
            let ours = shown(file);
            let path = file.segments.file.to_ascii_lowercase();
            let bones = BONES.get(path.trim_start_matches(r"meshes\"));
            let bones = bones.and_then(|file_bones| {
                let name = &*file.shape.geometry.placed.object.name;
                file_bones.iter().find(|(shape, _)| shape.eq_ignore_ascii_case(name)).map(|(_, bones)| bones)
            });
            if (0..ours.len()).all(|segment| ours.slots(segment).len() == 0) {
                continue;
            }
            match bones {
                Some(bones) => set_bones(&game, theirs, bones),
                None => drop(without_file.fetch_add(1, Ordering::Relaxed)),
            }
            let shape = cut::Shape { segments: &ours, bones };
            let names = bones.into_iter().flat_map(|bones| bones.others.values().copied().chain([bones.base]));
            let names = names.map(|name| name.to_string()).chain(["no bone".to_owned()]);
            // No bone has the name that stands for parts that cannot be cut.
            let is_bone = |name: &String| !name.eq_ignore_ascii_case(SegmentBones::DISABLED);
            let names: BTreeSet<_> = names.filter(is_bone).collect();
            for (segment, name) in (0..ours.len()).flat_map(|segment| names.iter().map(move |name| (segment, name))) {
                let (bone, entry) = (Name::new(name), name_in_game(&game, name));
                let wanted = random.between(-5.0, 40.0);
                type Find = unsafe extern "win64" fn(Object, u32, &usize, f32) -> f32;
                // SAFETY: the signature of `BSGeometrySegmentData::FindClosestValidCutOffset`.
                let expected =
                    unsafe { game.function::<Find>(0x1_41b9_dc40)(theirs.data(), segment as u32, &entry, wanted) };
                let expected = Some(expected).filter(|&offset| offset != f32::MAX);
                let offset = shape.closest_cut(segment, bone, wanted);
                if offset != expected {
                    return Err(format!("{segment} at {name}: {offset:?} instead of {expected:?}"));
                }
                found.fetch_add(usize::from(offset.is_some()), Ordering::Relaxed);

                let sides = cut::sides(&shape, segment, bone);
                let ours: Vec<_> = sides.iter().map(|(triangles, side)| (triangles.clone(), *side)).collect();
                let parts = sides_in_game(&game, theirs, segment as u32, entry).into_iter();
                let parts: Vec<_> = parts.filter(|part| part[0] as u16 != 0).collect();
                if ours.len() != parts.len() && !(parts.is_empty() && ours.iter().all(|(range, _)| range.is_empty())) {
                    return Err(format!("{segment} at {name}: {ours:?} instead of {parts:?}"));
                }
                for ((triangles, side), [range, sorted, body, limb]) in ours.into_iter().zip(parts) {
                    let expected = match [sorted, body, limb] {
                        [0, 0, 0] => Side::Divided,
                        [1, 0, 0] => Side::Sorted,
                        [0, 1, 0] => Side::Body,
                        [0, 0, 1] => Side::Limb,
                        other => return Err(format!("{other:?}")),
                    };
                    // Each is in 16 bits, which is too little for the first index of some.
                    let own = (triangles.start as u32 * 3) << 16 | u32::from(triangles.len() as u16);
                    if (own, side) != (range, expected) {
                        return Err(format!(
                            "{segment} at {name}: {triangles:?} {side:?}, not {range:#x} {expected:?}"
                        ));
                    }
                    divided.fetch_add(usize::from(side == Side::Divided), Ordering::Relaxed);
                }
            }
        }
        Ok(())
    });
    let (found, divided) = (found.into_inner(), divided.into_inner());
    println!("{found} places for cuts, {divided} divided parts, {} shapes without bones", without_file.into_inner());
    assert!(found > 1000 && divided > 1000, "only {found} places for cuts, {divided} divided parts");
}
