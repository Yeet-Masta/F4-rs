//! `f4_platform::mods` against the game.

use std::{
    cell::RefCell,
    collections::HashSet,
    ffi::{CString, c_char, c_void},
    fs,
    path::PathBuf,
    process, slice,
};

use f4_oracle::game::{Game, game, text};
use f4_platform::mods::{Manifest, files_of_mod};
use proptest::prelude::*;

thread_local! {
    /// The manifest, and how much of it the game has read.
    static MANIFEST: RefCell<(Vec<u8>, usize)> = RefCell::default();
    /// The files that are there, in small letters and with `/`.
    static THERE: RefCell<HashSet<String>> = RefCell::default();
    /// The files that the game deleted, in the same way.
    static DELETED: RefCell<Vec<String>> = RefCell::default();
}

/// What the game would find on a disk of Windows.
fn on_windows(path: &str) -> String {
    path.replace('\\', "/").to_ascii_lowercase()
}

/// Gives the game [`MANIFEST`] in place of each file that it opens, and [`THERE`] in place of the files on the disk.
fn give_files(game: &mut Game) {
    unsafe extern "win64" fn open(file: *mut u32) -> *mut u32 {
        MANIFEST.with_borrow_mut(|(_, position)| *position = 0);
        // SAFETY: the object begins with its state, where 0 is good.
        unsafe { file.write(0) };
        file
    }
    unsafe extern "win64" fn read(_: *mut u32, to: *mut u8, size: u32, count: *mut u64) -> u32 {
        MANIFEST.with_borrow_mut(|(contents, position)| {
            let rest = &contents[*position..];
            let rest = &rest[..rest.len().min(size as usize)];
            *position += rest.len();
            // SAFETY: the caller has room for `size` bytes, and a place for the count.
            unsafe {
                to.copy_from(rest.as_ptr(), rest.len());
                count.write(rest.len() as u64);
            }
        });
        0
    }
    extern "win64" fn to_start(_: *mut u32) -> u32 {
        MANIFEST.with_borrow_mut(|(_, position)| *position = 0);
        0
    }
    extern "win64" fn nothing(_: *mut c_void) -> usize {
        0
    }
    unsafe extern "win64" fn exists(_finder: usize, path: *const u8) -> u32 {
        // SAFETY: the caller's text ends with a zero.
        let path = on_windows(&unsafe { text(path) });
        THERE.with_borrow(|there| there.contains(&path)).into()
    }
    unsafe extern "win64" fn delete(path: *const u8) -> u32 {
        // SAFETY: as above.
        let path = on_windows(&unsafe { text(path) });
        THERE.with_borrow_mut(|there| there.remove(&path));
        DELETED.with_borrow_mut(|deleted| deleted.push(path));
        0
    }

    let functions = [
        // `BSSystemFile`: the constructor, `DoRead`, `DoSeek`, the destructor and `DeleteFileA`.
        (0x1_41b4_6f50, open as *const c_void),
        (0x1_41b4_77e0, read as *const c_void),
        (0x1_41b4_7a60, to_start as *const c_void),
        (0x1_41b4_6fa0, nothing as *const c_void),
        (0x1_41b4_74c0, delete as *const c_void),
        // `FileFinder::Exist`
        (0x1_41b4_f6e0, exists as *const c_void),
        // `TESDataHandler::GetListFile` and `CloseRegisteredArchive`, as no plugins are loaded.
        (0x1_4011_5390, nothing as *const c_void),
        (0x1_4011_a6f0, nothing as *const c_void),
        // `Value::ObjectInterface::GetMember`: the service knows of no mod.
        (0x1_420a_8060, nothing as *const c_void),
    ];
    for (place, function) in functions {
        // SAFETY: these take the arguments that the functions of the game take, and no other test here needs those.
        unsafe { game.replace(place, function) };
    }
}

/// The text of a `BSFixedString`.
fn fixed_text(game: &Game, place: *const usize) -> String {
    // SAFETY: `BSFixedString::QString` gives text that ends with a zero.
    unsafe { text(game.function::<unsafe extern "win64" fn(*const usize) -> *const u8>(0x1_41b4_1fe0)(place)) }
}

/// The names of the plugins that the game finds in [`MANIFEST`].
fn plugins_in_the_game(game: &Game) -> Vec<String> {
    let mut storage = [0_usize; 8];
    // A `BSScrapArray`: its heap, where the items are, for how many there is room, and how many there are.
    let mut array = [0_usize; 4];
    // SAFETY: the constructor of `BSSystemFileStorage`, which has 0x38 bytes, and `GetPluginFilesFromManifest`.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut usize, *const c_char, u32, u32) -> *mut usize>(0x1_41b6_2a60)(
            storage.as_mut_ptr(),
            c"a.manifest".as_ptr(),
            0,
            0,
        );
        game.function::<unsafe extern "win64" fn(*const usize, *mut usize)>(0x1_40b6_4670)(
            storage.as_ptr(),
            array.as_mut_ptr(),
        );
    }
    let count = array[3] & 0xffff_ffff;
    if count == 0 {
        return Vec::new();
    }
    // SAFETY: the game has filled this many items.
    let items = unsafe { slice::from_raw_parts(array[1] as *const usize, count) };
    items.iter().map(|item| fixed_text(game, item)).collect()
}

/// A manifest with these paths.
fn manifest(paths: &[String]) -> Vec<u8> {
    let entry = |path: &String| [&(path.len() as u16).to_le_bytes()[..], path.as_bytes()].concat();
    paths.iter().flat_map(entry).collect()
}

/// Paths with few different names, so that some are there twice.
fn paths() -> impl Strategy<Value = Vec<String>> {
    let path = r"((data|Data|mods)[/\\]){0,1}([ab][/\\]){0,2}[ab](\.b)?(\.(esp|ESM|esl|es|ba2|dds))?";
    prop::collection::vec(prop_oneof![9 => path, 1 => Just(String::new())], 0..10)
}

proptest! {
    #[test]
    #[ignore = "needs the game's executable"]
    fn plugins_of_manifests_match(paths in paths(), cut in 0..6_usize, junk in prop::collection::vec(any::<u8>(), 0..3)) {
        let mut data = manifest(&paths);
        data.truncate(data.len().saturating_sub(cut));
        data.extend(junk);

        let mut game = game();
        give_files(&mut game);
        MANIFEST.set((data.clone(), 0));
        let ours = Manifest::read(&data);
        // The game keeps one spelling of each text, the first that it ever saw.
        let ours: Vec<_> = ours.plugins().map(str::to_ascii_lowercase).collect();
        let theirs: Vec<_> = plugins_in_the_game(&game).iter().map(|name| name.to_ascii_lowercase()).collect();
        prop_assert_eq!(ours, theirs);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_files_are_deleted(paths in paths(), there in paths()) {
        /// A folder that is deleted at the end.
        struct Folder(PathBuf);
        impl Drop for Folder {
            fn drop(&mut self) {
                // It is only in the way if this fails.
                _ = fs::remove_dir_all(&self.0);
            }
        }

        /// The one plugin that the manifest has for sure.
        const PLUGIN: &str = "Mod.esp";

        let folder = Folder(std::env::temp_dir().join(format!("f4-mods-{}", process::id())));
        let paths = [vec![format!("Data/{PLUGIN}")], paths].concat();
        let data = manifest(&paths);
        fs::create_dir_all(folder.0.join("mods")).unwrap();
        fs::write(folder.0.join("mods/1-1.manifest"), &data).unwrap();
        // Half of the files are there, and some that the manifest does not have. Linux would keep two files whose names
        // differ in case, and a file where another path has a folder is none of Windows either.
        let mut files = HashSet::new();
        for path in paths.iter().step_by(2).chain(&there).map(|path| on_windows(path)).filter(|path| !path.is_empty()) {
            let place = folder.0.join(&path);
            if fs::create_dir_all(place.parent().unwrap()).is_ok() && !place.is_dir() && fs::write(place, "").is_ok() {
                files.insert(path);
            }
        }

        let mut game = game();
        give_files(&mut game);
        MANIFEST.set((data, 0));
        THERE.set(files);
        DELETED.take();
        let name = CString::new("mods/1-1.manifest").unwrap();
        // SAFETY: `DeleteFilesUsingManifest` takes the path of the manifest.
        unsafe { game.function::<unsafe extern "win64" fn(*const c_char)>(0x1_40b6_48d0)(name.as_ptr()) };
        // Who calls this function deletes the manifest itself afterwards.
        let theirs = [DELETED.take(), vec!["mods/1-1.manifest".to_owned()]].concat();

        let ours = files_of_mod(&folder.0, "Mods", PLUGIN).unwrap();
        let ours: Vec<_> = ours.iter().map(|path| path.strip_prefix(&folder.0).unwrap().to_str().unwrap()).collect();
        prop_assert_eq!(ours, theirs);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_manifest_of_a_plugin_matches(paths in paths(), plugin in "[abAB](\\.b)?\\.(esp|esm|ESL|ba2)", name in "1-1\\.(manifest|MANIFEST|txt)") {
        let data = manifest(&paths);
        let folder = std::env::temp_dir().join(format!("f4-mods-search-{}", process::id()));
        fs::create_dir_all(folder.join("Mods")).unwrap();
        fs::write(folder.join("Mods").join(&name), &data).unwrap();
        let ours = files_of_mod(&folder, "Mods", &plugin).unwrap();
        fs::remove_dir_all(&folder).unwrap();

        let mut game = game();
        give_files(&mut game);
        MANIFEST.set((data, 0));
        let [path, plugin] = [format!("Mods/{name}"), plugin].map(|text| CString::new(text).unwrap());
        let mut id = [0_u8; 260];
        let mut is_found = false;
        let mut found = [0_usize; 0x118 / 8];
        // A `Value` with text that belongs to somebody else: nothing, the kind, and the text.
        let value = [0, 6, plugin.as_ptr() as usize, 0];
        // What the function for each file of the folder refers to.
        let search = [
            id.as_mut_ptr() as usize,
            &raw mut is_found as usize,
            &raw const value as usize,
            &raw mut found as usize,
        ];
        // SAFETY: the function takes what it refers to, and a path. All of it is there.
        let goes_on = unsafe {
            game.function::<unsafe extern "win64" fn(*const [usize; 4], *const c_char) -> u32>(0x1_40b7_4330)(&raw const search, path.as_ptr())
        };
        // SAFETY: the game may have written it.
        let is_found = unsafe { (&raw const is_found).read_volatile() };
        prop_assert_eq!(goes_on == 1, !is_found);
        prop_assert_eq!(!ours.is_empty(), is_found);
    }
}
