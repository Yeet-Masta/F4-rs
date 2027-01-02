//! Which things may be drawn as joined meshes, and a room of the owner's game with them and without.

#[cfg(unix)]
use std::os::unix::fs::symlink as link;
#[cfg(windows)]
use std::os::windows::fs::symlink_file as link;
use std::{env, fs, path::PathBuf, process, sync::Arc};

use f4_forms::{Form, FormId, placed::PlacedObject};
use f4_scene::cell;
use f4_world::cells::PlacedThing;
use glam::Vec3;

use super::as_recorded;
use crate::view::{Options, Start, Wish, cells::Placed, without_window};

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
    let wish = Wish { options, start: Start::Cell(ROOM), from: None, hour: None, guest: None, hits: None };
    let file = folder.0.join("picture.bmp");
    let drawn = without_window(&mut Vec::new(), &wish, |_, _, screen| {
        screen.write(&file)?;
        Ok(screen.viewer.census().iter().map(|(_, [solid, ..])| solid).sum())
    });
    (fs::read(&file).unwrap(), drawn.unwrap())
}

#[test]
fn what_was_moved_is_not_as_recorded() {
    let mut form = Form { id: FormId(0x810), ..Form::<PlacedObject>::default() };
    (form.data.position, form.data.angle) = (Vec3::new(1.0, 2.0, 3.0), Vec3::new(0.0, 0.0, 0.5));
    let recorded = cell::place(&form.data);
    let thing = Arc::new(PlacedThing::Object(Box::new(form)));
    let placed = |place, is_open| as_recorded(&Placed { thing: Arc::clone(&thing), place, flags: 0, is_open });
    let at = |place| placed(place, false);
    assert_eq!(at(recorded), Some(FormId(0x810)));
    let mut moved = recorded;
    moved.translation.z += 0.5;
    assert_eq!(at(moved), None);
    assert_eq!(placed(recorded, true), None);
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
            link(path.canonicalize().unwrap(), without.join(path.file_name().unwrap())).unwrap();
        }
    }

    let (joined, joined_count) = picture(&folder, data);
    let (single, single_count) = picture(&folder, without);
    assert!(joined_count * 3 < single_count * 2, "{joined_count} of {single_count}");
    assert_eq!(joined.len(), single.len());
    let different = joined.iter().zip(&single).filter(|(one, other)| one.abs_diff(**other) > CLOSE).count();
    assert!(different * 2_000 < joined.len(), "{different} of {} bytes", joined.len());
}
