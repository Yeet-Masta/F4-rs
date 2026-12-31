//! Archives against the owner's files, another reader and the game.

use std::ffi::{CString, c_char};

use ba2::{
    fo4::{Archive as Other, ArchiveKey, FileWriteOptions},
    prelude::*,
};
use encoding_rs::WINDOWS_1252;
use f4_formats::archive::PathHash;
use f4_oracle::{
    data::{self, archives, path_of},
    game::game,
};
use proptest::prelude::*;

/// `BSResource::ID`.
#[repr(C)]
#[derive(Default)]
struct StoredHash {
    file: u32,
    extension: u32,
    folder: u32,
}

type HashPath = unsafe extern "win64" fn(&mut StoredHash, *const c_char) -> *const StoredHash;

fn hash_in_game(path: &[u8]) -> PathHash {
    let path = CString::new(path).unwrap();
    let mut hash = StoredHash::default();
    // SAFETY: the function reads the path up to its zero byte and writes the hash.
    unsafe { game().function::<HashPath>(0x141b6f0e0)(&mut hash, path.as_ptr()) };
    PathHash { file: hash.file, extension: hash.extension, folder: hash.folder }
}

proptest! {
    #[test]
    #[ignore = "needs the game's executable"]
    fn hashes_of_paths(path in r"[ -~]{0,8}([/\\.]?[ -~]{0,8}){0,4}") {
        prop_assert_eq!(PathHash::new(&path), hash_in_game(path.as_bytes()));
    }

    /// The game can also take the folder and the name apart.
    #[test]
    #[ignore = "needs the game's executable"]
    fn hashes_of_a_folder_and_a_name(folder in r"[ -.0-~]{1,8}([/\\][ -.0-~]{1,8}){0,2}", name in r"[0-Z]{1,8}\.[a-z]{1,5}") {
        type HashParts = unsafe extern "win64" fn(&mut StoredHash, *const c_char, *const c_char) -> *const StoredHash;
        let [stored_folder, stored_name] = [&folder, &name].map(|text| CString::new(text.as_str()).unwrap());
        let mut hash = StoredHash::default();
        // SAFETY: the function reads both texts up to their zero bytes and writes the hash.
        unsafe { game().function::<HashParts>(0x141b6f110)(&mut hash, stored_folder.as_ptr(), stored_name.as_ptr()) };
        let hash = PathHash { file: hash.file, extension: hash.extension, folder: hash.folder };
        prop_assume!(!folder.ends_with('\\'));
        prop_assert_eq!(PathHash::new(&format!("{folder}/{name}")), hash);
    }
}

#[test]
#[ignore = "needs the game's files"]
fn every_archive_is_used_up_and_finds_its_files() {
    for (path, archive) in archives() {
        assert_eq!(archive.unused(), [], "{}", path.display());
        for entry in archive.entries() {
            assert_eq!(entry.hash, PathHash::new(path_of(entry)), "{}", path_of(entry));
            assert!(std::ptr::eq(archive.find(path_of(entry)).unwrap(), entry), "{}", path_of(entry));
        }
    }
}

#[test]
#[ignore = "needs the game's files"]
fn every_file_can_be_unpacked() {
    let count = data::check_archived("", |entry, contents| {
        if contents.len() == entry.size() { Ok(()) } else { Err(format!("{} bytes", contents.len())) }
    });
    println!("{count} files");
}

/// `ba2` is a separate implementation. It writes textures with a header, which the archive does not have.
#[test]
#[ignore = "needs the game's files"]
fn another_reader_finds_the_same() {
    for (path, archive) in archives() {
        let (other, meta) = Other::read(path.as_path()).unwrap();
        let options: FileWriteOptions = meta.into();
        assert_eq!(archive.entries().len(), other.len(), "{}", path.display());
        let some: Vec<_> = archive.entries().iter().step_by(40).collect();
        data::each(&some, |entry| {
            let name = WINDOWS_1252.encode(path_of(entry)).0;
            let file = other.get(&ArchiveKey::from(name.as_ref())).ok_or("not found")?;
            let mut contents = Vec::new();
            file.write(&mut contents, &options).map_err(|error| error.to_string())?;
            let ours = archive.read(entry).map_err(|error| error.to_string())?;
            if contents.ends_with(&ours) { Ok(()) } else { Err(format!("{} differs", path_of(entry))) }
        });
    }
}
