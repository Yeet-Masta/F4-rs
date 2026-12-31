//! Combined shapes of the owner's `Data` folder, and the lists of what cells need.

use std::{
    collections::{HashMap, HashSet},
    fs,
    sync::atomic::{AtomicUsize, Ordering},
};

use f4_formats::{
    archive::PathHash,
    combined::{CellNeed, SharedShapes, read_cell_needs},
    nif::{Block, Nif},
};
use f4_oracle::data::{archives, check_archived, each, files};

/// All `.csg` files by the checksums of their names.
fn shared() -> HashMap<u32, SharedShapes> {
    let open = |path: std::path::PathBuf| {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        (PathHash::new(&name).file, SharedShapes::open(&path).unwrap())
    };
    files("csg").into_iter().map(open).collect()
}

#[test]
#[ignore = "needs the game's files"]
fn every_shared_shape_can_be_read() {
    let files = shared();
    let shapes: Vec<_> = files.values().flat_map(|file| file.shapes().iter().map(move |shape| (file, shape))).collect();
    assert!(shapes.len() >= 69_869, "only {}", shapes.len());
    for file in files.values() {
        // No bytes between them.
        let end = file.shapes().iter().fold(0, |end, shape| {
            assert_eq!(shape.offset as usize, end);
            end + shape.size()
        });
        assert!(end > 0);
    }
    each(&shapes, |(file, shape)| {
        let data = file.read(shape).map_err(|error| error.to_string())?;
        let indices = &data[shape.vertices as usize * shape.layout.size()..];
        let highest = indices.as_chunks().0.iter().map(|&index| u16::from_le_bytes(index)).max();
        if highest.is_none_or(|highest| u32::from(highest) >= shape.vertices) || shape.indices % 3 != 0 {
            return Err(format!("{shape:?} has index {highest:?}"));
        }
        Ok(())
    });
}

#[test]
#[ignore = "needs the game's files"]
fn combined_meshes_find_their_shapes() {
    let files = shared();
    let count = AtomicUsize::new(0);
    check_archived(".nif", |entry, contents| {
        if !entry.path.as_deref().is_some_and(|path| path.to_ascii_lowercase().starts_with(r"meshes\precombined")) {
            return Ok(());
        }
        // Two test meshes of other games cannot be read, but those are elsewhere.
        for block in Nif::read(&contents).map_err(|error| error.to_string())?.blocks {
            let Block::BSPackedCombinedSharedGeomDataExtra(combined) = block else { continue };
            for (place, copies) in combined.shapes.shapes.iter().zip(&combined.shapes.copies) {
                count.fetch_add(1, Ordering::Relaxed);
                let shape = files.get(&place.file).and_then(|file| file.find(place.offset));
                let triangles: u32 = copies.triangles.iter().map(|[count, _]| count).sum();
                if shape.is_none_or(|shape| {
                    (shape.layout, shape.vertices, shape.indices) != (copies.layout, copies.vertices, triangles * 3)
                }) {
                    return Err(format!("{place:?} with {triangles} triangles is {shape:?}"));
                }
            }
        }
        Ok(())
    });
    let count = count.into_inner();
    assert!(count >= 1_755_163, "only {count}");
}

#[test]
#[ignore = "needs the game's files"]
fn cells_need_what_there_is() {
    let shapes = shared();
    let archives = archives();
    let mut count = 0;
    let mut missing = HashSet::new();
    for path in files("cdx") {
        for (_, need) in read_cell_needs(&fs::read(&path).unwrap()).unwrap() {
            count += 1;
            let hash = match need {
                CellNeed::Shape { file, offset } => {
                    assert!(shapes[&file].find(offset).is_some(), "{need:?}");
                    continue;
                }
                CellNeed::Reference { .. } => continue,
                CellNeed::Unknown { file, .. } => {
                    assert_eq!(file, 0, "{need:?}");
                    continue;
                }
                CellNeed::Surface(hash) | CellNeed::Effect(hash) | CellNeed::Texture(hash, _) => hash,
                CellNeed::Mesh(hash) | CellNeed::Visibility(hash) => hash,
            };
            if !archives.iter().any(|(_, archive)| archive.find_hash(hash).is_some()) {
                missing.insert(hash);
            }
        }
    }
    assert!(count >= 2_328_992, "only {count}");
    // The game comes without a few files: 20 textures, 67 of visibility and 3 materials.
    assert!(missing.len() <= 90, "{} files are missing", missing.len());
}
