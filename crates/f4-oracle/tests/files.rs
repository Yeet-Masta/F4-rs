//! `f4_platform::files` against the game and the owner's `Data` folder.

use std::{collections::HashMap, ffi::CString};

use f4_formats::archive::{Archive, PathHash};
use f4_forms::load_order::{ADD_ONS, MAIN};
use f4_oracle::{
    data,
    game::{game, text},
};
use f4_platform::files::{Files, Settings, in_folder};
use proptest::prelude::*;

proptest! {
    #[test]
    #[ignore = "needs the game's executable"]
    fn folders_match(path in r"((abc|ABC|ab|b|a)?[/\\]){0,4}(abc|a|b)?", folder in prop::sample::select(vec![r"Abc\", r"b\", r"ab\"])) {
        const PREPARE_NAME: usize = 0x1_41b7_cd40;

        let ours = in_folder(&path, folder);
        let [path, folder] = [&*path, folder].map(|text| CString::new(text).unwrap());
        let mut buffer = [0_u8; 260];
        // SAFETY: the signature of `BSResource::PrepareName`. The result is in the buffer or the path.
        let theirs = unsafe {
            let prepare_name = game().function::<unsafe extern "win64" fn(*mut u8, u32, *const i8, *const i8) -> *const u8>(PREPARE_NAME);
            text(prepare_name(buffer.as_mut_ptr(), 260, path.as_ptr(), folder.as_ptr()))
        };
        prop_assert_eq!(ours, theirs);
    }
}

/// Files of add-ons replace those of the main game and of earlier add-ons.
#[test]
#[ignore = "needs the game's files"]
fn every_archived_file_is_found() {
    let settings = Settings::default();
    let mut files = Files::new(data::folder());
    files.add_all(&settings, &ADD_ONS, &[]).unwrap();
    for plugin in ADD_ONS.into_iter().filter(|plugin| files.exists(plugin)).collect::<Vec<_>>() {
        files.add_plugin(&settings, plugin).unwrap();
    }
    assert!(files.exists(MAIN));

    // For each file the last add-on that has it, or 0 for the main game, and the archive.
    let archives = data::archives();
    let mut holders: HashMap<PathHash, Vec<(usize, &Archive)>> = HashMap::new();
    for (path, archive) in &archives {
        let name = path.file_name().unwrap().to_string_lossy();
        // The settings do not name the first two; the last belong to add-ons that `Fallout4.ccc` lists.
        if name.contains("TexturesPatch") || name.contains("Nvflex") || name.starts_with("cc") {
            continue;
        }
        let add_on = ADD_ONS.iter().position(|add_on| name.starts_with(add_on.trim_end_matches(".esm")));
        for entry in archive.entries() {
            holders.entry(entry.hash).or_default().push((add_on.map_or(0, |add_on| add_on + 1), archive));
        }
    }
    let mut replaced = 0;
    for (hash, holders) in &holders {
        let &(add_on, archive) = holders.iter().max_by_key(|(add_on, _)| add_on).unwrap();
        let entry = archive.find_hash(*hash).unwrap();
        let path = data::path_of(entry);
        assert!(files.exists(path), "{path}");
        if add_on > 0 && holders.len() > 1 {
            replaced += 1;
            assert!(files.read(path).unwrap() == archive.read(entry).unwrap(), "{path}");
        }
    }
    println!("{} files, {replaced} of them replaced by add-ons", holders.len());
    assert_ne!(replaced, 0);
}
