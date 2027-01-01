//! Havok's files: every `.hkx` file of the owner, and what meshes have of the same kind.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Mutex, PoisonError},
};

use f4_formats::{
    hkx::Packfile,
    nif::{Block, Nif},
};
use f4_oracle::data::{check_archived, path_of};

/// Meshes of a later version, which the game cannot read either.
const TOO_NEW: [&str; 2] = [r"Meshes\Actors\Mirelurk\LS_Mirelurk.nif", r"Meshes\Interface\Objects\Screen.nif"];

/// How many files and objects a class has.
#[derive(Clone, Copy, Debug, Default)]
struct Count {
    files: usize,
    objects: usize,
}

/// Reads one file and adds its objects to `counts`.
fn read(data: &[u8], counts: &Mutex<BTreeMap<String, Count>>) -> Result<(), String> {
    let file = Packfile::read(data).map_err(|error| error.to_string())?;
    let leftovers = file.leftovers();
    if !leftovers.is_empty() {
        return Err(format!("not explained: {leftovers:x?}"));
    }
    let mut counts = counts.lock().unwrap_or_else(PoisonError::into_inner);
    let mut seen = BTreeSet::new();
    for object in file.objects() {
        if object.class().is_some_and(|class| class.signature != object.signature()) {
            return Err(format!("{object:?} is of another version"));
        }
        let count = counts.entry(object.class_name().to_owned()).or_default();
        count.objects += 1;
        count.files += usize::from(seen.insert(object.class_name()));
    }
    Ok(())
}

#[test]
#[ignore = "needs the game's files"]
fn every_file_can_be_read() {
    let counts = Mutex::default();
    let files = check_archived(".hkx", |_, contents| read(&contents, &counts));
    println!("{files} {counts:?}");
}

#[test]
#[ignore = "needs the game's files"]
fn every_part_of_a_mesh_can_be_read() {
    let counts = Mutex::default();
    check_archived(".nif", |entry, contents| {
        if TOO_NEW.contains(&path_of(entry)) {
            return Ok(());
        }
        let nif = Nif::read(&contents).map_err(|error| error.to_string())?;
        nif.blocks.iter().try_for_each(|block| match block {
            Block::BhkPhysicsSystem(system) | Block::BhkRagdollSystem(system) | Block::BSClothExtraData(system) => {
                read(&system.data, &counts)
            }
            _ => Ok(()),
        })
    });
    println!("{counts:?}");
}
