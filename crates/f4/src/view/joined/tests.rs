//! Draws a room of the owner's game with its joined meshes and without.

use std::{env, fs, os, path::PathBuf, process};

use crate::view::{Options, Wish, without_window};

/// A folder for a test, which is deleted at the end.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        _ = fs::remove_dir_all(&self.0);
    }
}

/// The bytes of a picture of a room, and how many solid things were drawn for it.
fn picture(folder: &Folder, data: PathBuf) -> (Vec<u8>, usize) {
    /// A camp in a room, with lamps, palettes and things that one sees through.
    const ROOM: &str = "3C0F0";
    let settings = folder.0.join("none");
    fs::create_dir_all(&settings).unwrap();
    let options =
        Options { data: Some(data), settings: Some(settings.clone()), plugins: Some(settings), language: None };
    let wish = Wish { options, cell: ROOM, from: None, hour: None, guest: None };
    let file = folder.0.join("picture.bmp");
    let drawn = without_window(&mut Vec::new(), &wish, |_, _, screen| {
        screen.write(&file)?;
        Ok(screen.viewer.census().iter().map(|(_, [solid, ..])| solid).sum())
    });
    (fs::read(&file).unwrap(), drawn.unwrap())
}

#[test]
#[ignore = "needs the owner's game files and a graphics card with Vulkan"]
fn a_room_looks_the_same_with_joined_meshes() {
    /// Steps of a color that one does not notice. Corners are in other places by less than a thousandth of a unit.
    const CLOSE: u8 = 8;
    let folder = Folder(env::temp_dir().join(format!("f4-joined-{}", process::id())));
    let data = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../private/data"));
    // Without the files that they share their triangles with, joined meshes cannot be used.
    let without = folder.0.join("data");
    fs::create_dir_all(&without).unwrap();
    for entry in fs::read_dir(&data).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|extension| extension != "csg") {
            os::unix::fs::symlink(path.canonicalize().unwrap(), without.join(path.file_name().unwrap())).unwrap();
        }
    }

    let (joined, joined_count) = picture(&folder, data);
    let (single, single_count) = picture(&folder, without);
    assert!(joined_count * 3 < single_count * 2, "{joined_count} of {single_count}");
    assert_eq!(joined.len(), single.len());
    let different = joined.iter().zip(&single).filter(|(one, other)| one.abs_diff(**other) > CLOSE).count();
    assert!(different * 2_000 < joined.len(), "{different} of {} bytes", joined.len());
}
