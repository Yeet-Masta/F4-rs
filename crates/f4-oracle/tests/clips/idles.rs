//! Idles that are found by what their files are called.

use std::{ffi::CString, ptr};

use f4_animation::library::{
    Idles,
    idles::{
        ANY, ARCHETYPE, ARCHETYPE_LABEL, DEFAULT_ARCHETYPE, FACE_LABEL, FLAVOR, FLAVOR_LABEL, GRAPH, REPLACED,
        checksum, choose, default_flavor,
    },
};
use f4_core::random::Random;
use f4_oracle::game::{Game, game};

use crate::{
    original::{Address, Path, Scrap, Text, functions},
    world::{graph_files, some},
};

/// Somebody who remembers three idles: a `TESObjectREFR`.
#[repr(C)]
struct Somebody {
    functions: *const [Address; 0x80],
    recent: [u32; 3],
    /// What they have done since.
    added: Option<u32>,
}

unsafe extern "win64" fn remember(somebody: *mut Somebody, idle: u32) {
    // SAFETY: the game passes the one that it got.
    unsafe { (*somebody).added = Some(idle) };
}

unsafe extern "win64" fn recall(somebody: *const Somebody, idles: *mut u32, count: u32) {
    // SAFETY: the game passes the one that it got, and room for so many numbers.
    unsafe { ptr::copy_nonoverlapping(&raw const (*somebody).recent as *const u32, idles, (count as usize).min(3)) };
}

/// Lets the game choose one of these idles.
fn choose_original(game: &Game, idles: &[String], recent: [u32; 3]) -> Option<(String, u32)> {
    type Choose = unsafe extern "win64" fn(*mut Somebody, *mut Scrap<Text>, *mut Path) -> bool;
    let functions = functions(&[(0x298, remember as *const _), (0x2a0, recall as *const _)]);
    let mut somebody = Somebody { functions, recent, added: None };
    let mut names: Vec<_> = idles.iter().map(|idle| Text::new(game, idle)).collect();
    let mut list = Scrap::empty();
    let mut path = Path::new(c"");
    // SAFETY: the signature of `GetRandomFileName`, which takes some away from the list and never adds any. Their counts
    // of users do not matter, as names stay.
    let is_chosen = unsafe {
        list.point_to(&mut names);
        game.function::<Choose>(0x1_4003_7840)(&raw mut somebody, &raw mut list, &raw mut *path)
    };
    is_chosen.then(|| (path.read().to_ascii_lowercase(), somebody.added.unwrap()))
}

fn sorted(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut names: Vec<_> = names.into_iter().map(|name| name.to_ascii_lowercase()).collect();
    names.sort();
    names
}

#[test]
#[ignore = "needs the game and its files"]
fn idles_have_the_same_files() {
    type Like = unsafe extern "win64" fn(*const Text, *mut Scrap<Text>, *const Path, u64) -> bool;
    let game = &mut *game();
    let mut idles = Idles::default();
    let mut folders = Vec::new();
    for path in graph_files(game.behaviors(), "DynamicIdleData").values() {
        let data = game.behaviors().file(path).unwrap();
        idles.add(&data);
        let text = String::from_utf8(data).unwrap();
        folders.extend(text.lines().skip(1).filter_map(|line| Some(line.rsplit_once('\\')?.0.to_ascii_lowercase())));
    }
    folders.sort();
    folders.dedup();
    let mut random = Random::new(31);
    let (mut found, mut chosen) = (0, 0);
    for folder in some(&folders, 400) {
        let all = idles.in_folder(folder);
        assert!(!all.is_empty());
        let names: Vec<_> = all.iter().map(|path| path.rsplit_once('\\').unwrap().1).collect();
        for _ in 0..6 {
            // The start of a name and then a star, sometimes with its end.
            let name = names[random.below(names.len() as u32) as usize];
            let start = random.below(name.len() as u32 + 1) as usize;
            let rest = (start + random.below(4) as usize).min(name.len());
            let end = if random.below(2) == 0 { "" } else { &name[rest..] };
            let pattern = format!("{}*{end}.hkx", &name[..start]);
            let ours = idles.like(folder, &pattern);
            let mut theirs = Scrap::empty();
            let wildcard = Path::new(&CString::new(pattern.as_str()).unwrap());
            // SAFETY: the signature of `GetWildcardFilePath`.
            unsafe {
                let folder = Text::new(game, &format!(r"{folder}\"));
                game.function::<Like>(0x1_4003_7810)(&folder, &raw mut theirs, &raw const *wildcard, start as u64);
            }
            let theirs = sorted(theirs.items().iter().map(|path| path.read(game)));
            found += theirs.len();
            assert_eq!(sorted(ours), theirs, r"{folder}\{pattern}");
        }
        for round in 0..4 {
            // Files that are found by a pattern have an extension, and others do not.
            let extension = if round == 0 { "" } else { ".hkx" };
            let all: Vec<_> = all.iter().map(|idle| format!("{idle}{extension}")).collect();
            let recent = [(); 3].map(|()| {
                let idle = &all[random.below(all.len() as u32) as usize];
                if random.below(3) == 0 { 0 } else { checksum(idle) }
            });
            let mut numbers = game.random(random.number());
            let theirs = choose_original(game, &all, recent).unwrap();
            let ours = choose(all.clone(), recent, &mut numbers).unwrap();
            assert_eq!((ours.to_ascii_lowercase(), checksum(&ours)), theirs, "{recent:?} {all:?}");
            chosen += 1;
        }
    }
    // The game chooses one of a folder itself. Which one depends on the order in which it read the lists.
    for folder in some(&folders, 400) {
        type Choose = unsafe extern "win64" fn(*const i8, *mut Somebody, *mut Path) -> bool;
        let functions = functions(&[(0x298, remember as *const _), (0x2a0, recall as *const _)]);
        let mut somebody = Somebody { functions, recent: [0; 3], added: None };
        let mut path = Path::new(c"");
        let directory = CString::new(format!(r"{folder}\")).unwrap();
        // SAFETY: the signature of `DynamicIdleDataSingleton::GetFilePath`.
        unsafe {
            let choose: Choose = game.function(0x1_4003_77f0);
            assert!(choose(directory.as_ptr(), &raw mut somebody, &raw mut *path), "{folder}");
        }
        let path = path.read();
        let is_ours = idles.in_folder(folder).iter().any(|idle| format!("{idle}.hkx").eq_ignore_ascii_case(&path));
        assert!(is_ours, "{path}");
    }
    println!("{} folders, {found} files found by a pattern, {chosen} chosen", folders.len());
    assert!(found > 1000 && chosen > 500);
}

#[test]
#[ignore = "needs the game's executable"]
fn a_mood_that_nobody_has_has_the_same_name() {
    let game = game();
    for rest in ["", r"\", r"\Talk", "Talk", "Talk*"] {
        let name = format!("{FLAVOR}{rest}");
        let letters = CString::new(name.as_str()).unwrap();
        // SAFETY: the signature of `GetDefaultFlavor`, which gives the address of a name.
        let original = unsafe {
            let flavor: unsafe extern "win64" fn(*const i8) -> *const Text<'static> = game.function(0x1_4003_7a20);
            (*flavor(letters.as_ptr())).read(&game)
        };
        assert_eq!(default_flavor(&name), original);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn parts_of_names_are_the_same() {
    let game = game();
    let names = [
        (0x1_4003_79a0, ARCHETYPE),
        (0x1_4003_79b0, GRAPH),
        (0x1_4003_79c0, FLAVOR),
        (0x1_4003_79d0, DEFAULT_ARCHETYPE),
        (0x1_4003_79e0, ARCHETYPE_LABEL),
        (0x1_4003_79f0, FACE_LABEL),
        (0x1_4003_7a00, FLAVOR_LABEL),
    ];
    for (function, name) in names {
        // SAFETY: the signature of these functions, which give the address of a name.
        let original =
            unsafe { (*game.function::<unsafe extern "win64" fn() -> *const Text<'static>>(function)()).read(&game) };
        assert_eq!(name, original);
    }
    for (function, letter) in [(0x1_4003_7970, REPLACED), (0x1_4003_7980, ANY)] {
        // SAFETY: the signature of these functions.
        let original = unsafe { game.function::<unsafe extern "win64" fn() -> u8>(function)() };
        assert_eq!(letter, char::from(original));
    }
}
