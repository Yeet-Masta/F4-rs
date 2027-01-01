//! `f4_forms::load_order` against the game.

use std::{
    cell::RefCell,
    ffi::{CString, c_char, c_int, c_void},
    fs, ptr, slice,
    time::SystemTime,
};

use f4_formats::plugin::{self, Header};
use f4_forms::load_order::{ADD_ONS, Found, Library, LoadOrder, MAIN, Slot, State};
use f4_oracle::{
    data,
    game::{Game, game, text},
};
use proptest::prelude::*;

/// Parts of the original's `TESFile` by their offsets.
mod file {
    pub const SIZE: usize = 0x400;
    pub const NAME: usize = 0x70;
    pub const FLAGS: usize = 0x334;
    pub const MASTERS: usize = 0x338;
    pub const MASTER_COUNT: usize = 0x358;
    pub const INDEX: usize = 0x370;
    pub const SMALL_INDEX: usize = 0x372;
}

/// `BSSimpleList`, whose first node is part of its owner.
#[repr(C)]
#[derive(Clone, Copy)]
struct Node {
    item: *const u8,
    next: *mut Node,
}

const EMPTY: Node = Node { item: ptr::null(), next: ptr::null_mut() };

/// Makes a list. The nodes behind the first are never freed here, because the game may do that.
fn list(items: impl DoubleEndedIterator<Item = *const u8>) -> Node {
    let mut items: Vec<_> = items.collect();
    let Some(first) = (!items.is_empty()).then(|| items.remove(0)) else { return EMPTY };
    let next = items.into_iter().rev().fold(ptr::null_mut(), |next, item| {
        let node: *mut [Node; 1] = Box::into_raw(Box::new([Node { item, next }]));
        node.cast()
    });
    Node { item: first, next }
}

/// The original's file objects for some plugins.
struct Files {
    memory: Vec<Vec<u64>>,
    _names: Vec<CString>,
}

impl Files {
    fn new(plugins: &[Found]) -> Self {
        let mut names = Vec::new();
        let memory = plugins.iter().map(|plugin| {
            let mut memory = vec![0_u64; file::SIZE / 8];
            let masters: Vec<_> = plugin.header.masters.iter().map(|name| CString::new(&**name).unwrap()).collect();
            let start = memory.as_mut_ptr().cast::<u8>();
            // SAFETY: all of these places are in the object, which starts at an address for any of these types.
            unsafe {
                start.add(file::NAME).copy_from(plugin.name.as_ptr(), plugin.name.len());
                start.add(file::FLAGS).cast::<u32>().write(plugin.is_master().into());
                start.add(file::MASTERS).cast::<Node>().write(list(masters.iter().map(|name| name.as_ptr().cast())));
                start.add(file::MASTER_COUNT).cast::<u32>().write(masters.len() as u32);
            }
            names.extend(masters);
            memory
        });
        Self { memory: memory.collect(), _names: names }
    }

    fn pointer(&mut self, index: usize) -> *mut u8 {
        self.memory[index].as_mut_ptr().cast()
    }
}

/// Where `TESDataHandler` has its list of files.
const LIST: usize = 0xfb0;

thread_local! {
    /// `Plugins.txt`, and how much of it the game has read.
    static PLUGINS_FILE: RefCell<(Vec<u8>, usize)> = RefCell::default();
}

/// What the game does with `Plugins.txt` and the plugins that are there.
struct Menu {
    handler: Box<[u64; 0x1020 / 8]>,
    _files: Files,
    _creations: Vec<usize>,
}

impl Menu {
    /// Lets the game know these plugins. Those that `is_on` says have the sign that they are to be loaded.
    fn new(game: &mut Game, found: &[Found], creations: &[&str], is_on: impl Fn(&str) -> bool) -> Self {
        const HANDLER: usize = 0x1_458c_f080;
        const CREATIONS: usize = 0x1_4673_3978;

        give_file(game);
        let creations: Vec<usize> = creations.iter().map(|name| fixed_text(game, name)).collect();
        // SAFETY: the game's `BSTArray` of the names of creations: where they are, and how many.
        unsafe {
            game.global::<*const usize>(CREATIONS).write(creations.as_ptr());
            game.global::<u32>(CREATIONS + 0x10).write(creations.len() as u32);
        }
        let mut files = Files::new(found);
        for (index, plugin) in found.iter().enumerate().filter(|(_, plugin)| is_on(&plugin.name)) {
            let flags = u32::from(plugin.is_master()) | ON;
            // SAFETY: the flags are in the object.
            unsafe { files.pointer(index).add(file::FLAGS).cast::<u32>().write(flags) };
        }
        // As the game finds them: the last one first, and masters in front.
        let mut order: Vec<_> = (0..found.len()).rev().collect();
        order.sort_by_key(|&plugin| !found[plugin].is_master());
        let pointers: Vec<_> = order.into_iter().map(|plugin| files.pointer(plugin).cast_const()).collect();
        let mut handler = Box::new([0_u64; 0x1020 / 8]);
        // SAFETY: the list is in the object, and the game keeps the object's place in this variable.
        unsafe {
            handler.as_mut_ptr().byte_add(LIST).cast::<Node>().write(list(pointers.into_iter()));
            game.global::<*mut u64>(HANDLER).write(handler.as_mut_ptr());
        }
        Self { handler, _files: files, _creations: creations }
    }

    /// The game's list of files.
    fn order(&self) -> Vec<*const u8> {
        let mut files = Vec::new();
        // SAFETY: the list is in the object.
        let mut node = unsafe { self.handler.as_ptr().byte_add(LIST).cast::<Node>() };
        // SAFETY: the nodes are made here or by the game, and the last one has no next.
        while let Some(Node { item, next }) = unsafe { node.as_ref() }.filter(|node| !node.item.is_null()) {
            files.push(*item);
            node = *next;
        }
        files
    }

    /// The game's file object for a plugin.
    fn file(&self, name: &str) -> *const u8 {
        self.order().into_iter().find(|&file| name_of(file) == name).expect("the plugin is there")
    }
}

/// A bit of the flags: the plugin is to be loaded.
const ON: u32 = 4;

fn name_of(file: *const u8) -> String {
    // SAFETY: the name in the file object ends with a zero.
    unsafe { text(file.add(file::NAME)) }
}

fn is_on(file: *const u8) -> bool {
    // SAFETY: the flags are in the object.
    unsafe { file.add(file::FLAGS).cast::<u32>().read() & ON != 0 }
}

/// Makes a `BSFixedString`, which is never freed.
fn fixed_text(game: &Game, text: &str) -> usize {
    let text = CString::new(text).unwrap();
    let mut made = 0;
    // SAFETY: the constructor takes the place of the new text and its letters.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut usize, *const c_char) -> *mut usize>(0x1_41b4_1d40)(
            &raw mut made,
            text.as_ptr(),
        );
    }
    made
}

/// Gives the game [`PLUGINS_FILE`] in place of files on the disk.
fn give_file(game: &mut Game) {
    extern "win64" fn attributes(_: *const c_char) -> u32 {
        0
    }
    extern "win64" fn delete(_: *const c_char) -> u32 {
        PLUGINS_FILE.take();
        0
    }
    extern "win64" fn set_attributes(_: *const c_char, _: u32) -> c_int {
        1
    }
    unsafe extern "win64" fn open(file: *mut usize, _name: *const c_char, _mode: *const c_char) -> c_int {
        PLUGINS_FILE.with_borrow_mut(|(_, position)| *position = 0);
        // SAFETY: the caller has a place for the file, for which any number but 0 will do.
        unsafe { file.write(1) };
        0
    }
    /// As `fgets` of Microsoft's library for a file of text: the end of a line is one letter.
    unsafe extern "win64" fn line(to: *mut u8, room: c_int, _file: usize) -> *mut u8 {
        PLUGINS_FILE.with_borrow_mut(|(contents, position)| {
            let rest = &contents[*position..];
            if rest.is_empty() {
                return ptr::null_mut();
            }
            let end = rest.iter().position(|&letter| letter == b'\n').map_or(rest.len(), |end| end + 1);
            assert!(end < room as usize, "the lines here are short");
            *position += end;
            let line: Vec<u8> = rest[..end].iter().copied().filter(|&letter| letter != b'\r').chain([0]).collect();
            // SAFETY: the caller has this much room.
            unsafe { to.copy_from(line.as_ptr(), line.len()) };
            to
        })
    }
    extern "win64" fn close(_: usize) -> c_int {
        0
    }
    unsafe extern "win64" fn create(file: *mut u32) -> *mut u32 {
        PLUGINS_FILE.with_borrow_mut(|(contents, _)| contents.clear());
        // SAFETY: the object begins with its state, where 0 is good.
        unsafe { file.write(0) };
        file
    }
    unsafe extern "win64" fn write(_: *mut u32, data: *const u8, size: u32, written: *mut u64) -> u32 {
        // SAFETY: the caller has this much data, and a place for the count.
        let data = unsafe {
            written.write(size.into());
            slice::from_raw_parts(data, size as usize)
        };
        PLUGINS_FILE.with_borrow_mut(|(contents, _)| contents.extend(data));
        0
    }
    extern "win64" fn nothing(_: *mut u32) -> u32 {
        0
    }

    let imports = [
        (0x1_42c1_7520, attributes as *const c_void),
        (0x1_42c1_7518, set_attributes as *const c_void),
        (0x1_42c1_7fe8, open as *const c_void),
        (0x1_42c1_8000, line as *const c_void),
        (0x1_42c1_8008, close as *const c_void),
    ];
    for (place, function) in imports {
        // SAFETY: the game's table of imports has these five functions here, with the same arguments.
        unsafe { game.global::<*const c_void>(place).write(function) };
    }
    let functions = [
        (0x1_41b4_74c0, delete as *const c_void),
        (0x1_41b4_6f50, create as *const c_void),
        (0x1_41b4_7920, write as *const c_void),
        (0x1_41b4_7b50, nothing as *const c_void),
        (0x1_41b4_6fa0, nothing as *const c_void),
    ];
    for (place, function) in functions {
        // SAFETY: `BSSystemFile::DeleteFileA`, the constructor, `DoWrite`, `DoFlush` and the destructor. No other test needs them.
        unsafe { game.replace(place, function) };
    }
}

/// Names of creations, with and without a plugin.
const CREATIONS: [&str; 2] = ["cc1.esl", "ccGone.esl"];

/// Plugins as they may be in the folder, with some that build on what is not there, and a `Plugins.txt` for them.
fn folders() -> impl Strategy<Value = (Vec<Found>, String)> {
    let plugin = (0..3_usize, 0..8_u8, prop::collection::vec(any::<prop::sample::Index>(), 0..4));
    let line = (any::<prop::sample::Index>(), 0..12_u8);
    (prop::collection::vec(plugin, 1..10), prop::collection::vec(line, 0..14)).prop_flat_map(|(plugins, lines)| {
        let header = |masters| Header { version: 1.0, masters, ..Header::default() };
        let found =
            |name: &str, masters| Found { name: name.into(), written: SystemTime::UNIX_EPOCH, header: header(masters) };
        let official = [ADD_ONS[2], ADD_ONS[0], CREATIONS[0]];
        let mut all = vec![found(MAIN, Vec::new())];
        all.extend(official.map(|name| found(name, vec![MAIN.to_owned()])));
        for (index, (kind, special, parents)) in plugins.into_iter().enumerate() {
            let mut masters: Vec<_> = parents.iter().map(|parent| parent.get(&all).name.to_uppercase()).collect();
            if special == 0 {
                masters.push("gone.esm".into());
            }
            all.push(found(&format!("Mod{index}.{}", ["esm", "esp", "esl"][kind]), masters));
        }
        let mut text = String::new();
        for (plugin, kind) in lines {
            let name = &plugin.get(&all).name;
            text += &match kind {
                0 => "# Mod1.esp\n".to_owned(),
                1 => "\n".to_owned(),
                2 => "*unknown.esp\n".to_owned(),
                3 => format!("*{}\r\n", name.to_lowercase()),
                4..=7 => format!("*{name}\n"),
                _ => format!("{name}\n"),
            };
        }
        (Just(all).prop_shuffle(), Just(text))
    })
}

/// Plugins that only build on those before them, and then in another order.
fn plugins() -> impl Strategy<Value = Vec<Found>> {
    let plugin = (any::<bool>(), prop::collection::vec(any::<prop::sample::Index>(), 0..4));
    prop::collection::vec(plugin, 1..12).prop_flat_map(|plugins| {
        let mut found: Vec<Found> = Vec::new();
        for (index, (master, parents)) in plugins.into_iter().enumerate() {
            let parents = parents.iter().filter(|_| index > 0).map(|parent| found[parent.index(index)].name.clone());
            let header = Header { version: 1.0, masters: parents.collect(), ..Header::default() };
            let name = format!("{index}.es{}", if master { 'm' } else { 'p' });
            found.push(Found { name, written: SystemTime::UNIX_EPOCH, header });
        }
        Just(found).prop_shuffle()
    })
}

proptest! {
    #[test]
    #[ignore = "needs the game's executable"]
    fn masters_come_first_as_in_the_game(plugins in plugins()) {
        let chosen: String = plugins.iter().map(|plugin| format!("*{}\n", plugin.name)).collect();
        let ours = LoadOrder::new(plugins.clone(), &[], &chosen).unwrap();
        let ours: Vec<_> = ours.plugins().iter().map(|plugin| plugin.name.clone()).collect();

        let mut files = Files::new(&plugins);
        let mut order: Vec<_> = (0..plugins.len()).collect();
        order.sort_by_key(|&plugin| !plugins[plugin].is_master());
        let pointers: Vec<_> = order.into_iter().map(|plugin| files.pointer(plugin).cast_const()).collect();
        let mut handler = Box::new([0_u64; 0x1020 / 8]);
        // SAFETY: the list is in the object.
        let head = unsafe { handler.as_mut_ptr().byte_add(LIST).cast::<Node>() };
        // SAFETY: as above.
        unsafe { head.write(list(pointers.into_iter())) };
        let game = game();
        // SAFETY: `SortFileListByParentage` only takes the handler, and only uses its list of files.
        unsafe { game.function::<unsafe extern "win64" fn(*mut u64)>(0x1_4011_6460)(handler.as_mut_ptr()) };

        let mut theirs = Vec::new();
        let mut node = head;
        // SAFETY: the game leaves a list of the same files.
        while let Some(Node { item, next }) = unsafe { node.as_ref() }.filter(|node| !node.item.is_null()) {
            // SAFETY: the name in the file object ends with a zero.
            theirs.push(unsafe { text(item.add(file::NAME)) });
            node = *next;
        }
        prop_assert_eq!(ours, theirs);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_order_matches((found, text) in folders()) {
        type HasMasters = unsafe extern "win64" fn(*const u8) -> bool;

        let ours = Library::new(found.clone(), &CREATIONS, &text).unwrap();
        let loaded = LoadOrder::new(found.clone(), &CREATIONS, &text);

        let mut game = game();
        let menu = Menu::new(&mut game, &found, &CREATIONS, |_| false);
        PLUGINS_FILE.set((text.into_bytes(), 0));
        // SAFETY: `SortAndLoadPluginsFromPluginsFile` takes the handler, and whether it only sorts.
        unsafe { game.function::<unsafe extern "win64" fn(*const u64, bool) -> bool>(0x1_4011_7d80)(menu.handler.as_ptr(), false) };
        let order = menu.order();
        prop_assert_eq!(order.len(), found.len());
        let names: Vec<_> = order.iter().map(|&file| name_of(file)).collect();

        // All that we load is in the same order, and what the game turns on is among it. We load nothing if one of
        // them builds on a plugin that in turn needs one that is not there.
        if let Ok(loaded) = loaded {
            let loaded: Vec<_> = loaded.plugins().iter().map(|plugin| plugin.name.clone()).collect();
            let theirs: Vec<_> = names.iter().filter(|name| loaded.contains(name)).cloned().collect();
            prop_assert_eq!(&loaded, &theirs);
            prop_assert!(order.iter().filter(|&&file| is_on(file)).all(|&file| loaded.contains(&name_of(file))));
        }

        // SAFETY: `CanInstallPlugin` takes a file.
        let can_install = unsafe { game.function::<HasMasters>(0x1_40b6_4cf0) };
        let mut last = 0;
        for plugin in ours.plugins() {
            let file = menu.file(&plugin.name);
            // SAFETY: a file object as in the game.
            prop_assert_eq!(!matches!(plugin.state, State::Needs(_)), unsafe { can_install(file) });
            prop_assert_eq!(plugin.state == State::On, is_on(file));
            if !matches!(plugin.state, State::Needs(_)) {
                let place = order.iter().position(|&other| other == file).unwrap();
                prop_assert!(place > last, "{} is at another place", plugin.name);
                last = place;
            }
        }
        prop_assert_eq!(ours.plugins().len(), found.iter().filter(|plugin| plugin.name.starts_with("Mod")).count());
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_file_is_written_as_in_the_game((found, text) in folders(), changes in prop::collection::vec((0..4_u8, any::<prop::sample::Index>(), 0..12_usize), 0..6)) {
        let mut ours = Library::new(found.clone(), &CREATIONS, &text).unwrap();
        for (change, plugin, place) in changes {
            let name = &*plugin.get(&found).name;
            match change {
                0 => drop(ours.turn_on([name])),
                1 => ours.turn_off([name]),
                2 => ours.move_to(name, place),
                _ => {}
            }
        }
        let on: Vec<_> = ours.plugins().iter().filter(|plugin| plugin.state == State::On).map(|plugin| plugin.name.clone()).collect();

        let mut game = game();
        let menu = Menu::new(&mut game, &found, &CREATIONS, |name| on.iter().any(|on| on == name));
        // The game itself leaves out what is not of a mod.
        let official = found.iter().filter(|plugin| !plugin.name.starts_with("Mod")).map(|plugin| &*plugin.name);
        let files: Vec<_> = ours.plugins().iter().map(|plugin| &*plugin.name).chain(official).map(|name| menu.file(name)).collect();
        // A `BSTArray`: where the items are, for how many there is room, and how many there are.
        let array = [files.as_ptr() as usize, files.len(), files.len()];
        PLUGINS_FILE.set((b"old".to_vec(), 0));
        // SAFETY: `PluginsFile::WriteOut` takes an array of files.
        let is_written = unsafe {
            game.function::<unsafe extern "win64" fn(*const [usize; 3]) -> bool>(0x1_4004_6330)(&raw const array)
        };
        prop_assert!(is_written);
        let theirs = String::from_utf8(PLUGINS_FILE.take().0).unwrap();
        prop_assert_eq!(ours.to_text().unwrap(), &*theirs);

        // What is read and written again is the same once it is in order. There is none if a master builds on another
        // plugin: then it changes each time, also in the game.
        let masters: Vec<_> = found.iter().filter(|plugin| plugin.is_master()).collect();
        let is_master = |name: &String| masters.iter().any(|master| master.name.eq_ignore_ascii_case(name));
        if masters.iter().flat_map(|master| &master.header.masters).all(is_master) {
            let again = |text: &str| Library::new(found.clone(), &CREATIONS, text).unwrap().to_text().unwrap();
            let sorted = again(&theirs);
            prop_assert_eq!(&again(&sorted), &sorted);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn plugins_without_their_masters_are_turned_off((mut found, text) in folders(), gone in any::<prop::sample::Index>()) {
        let before = Library::new(found.clone(), &CREATIONS, &text).unwrap();
        let on = |name: &str| before.plugins().iter().any(|plugin| plugin.name == name && plugin.state == State::On);
        let file = before.to_text().unwrap();
        found.remove(gone.index(found.len()));

        let mut game = game();
        let _menu = Menu::new(&mut game, &found, &CREATIONS, on);
        PLUGINS_FILE.set((file.clone().into_bytes(), 0));
        // SAFETY: `FixModDependencies` takes nothing.
        unsafe { game.function::<unsafe extern "win64" fn()>(0x1_40b7_4050)() };
        let theirs = String::from_utf8(PLUGINS_FILE.take().0).unwrap();

        let ours = Library::new(found.clone(), &CREATIONS, &file).unwrap();
        prop_assert_eq!(&ours, &Library::new(found, &CREATIONS, &theirs).unwrap());
        // Those that cannot be used are last here, and stay where they are in the game until it writes the file again.
        let text = ours.to_text().unwrap_or_default();
        // If no plugin is left that the file named, it has only its header, or the game deletes it.
        let [text, theirs] = [&text, &theirs].map(|text| {
            let mut lines: Vec<_> = text.lines().filter(|line| !line.starts_with('#')).collect();
            lines.sort_unstable();
            lines
        });
        prop_assert_eq!(text, theirs);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn numbers_match(small in prop::collection::vec(any::<bool>(), 1..5), id in prop_oneof![prop::sample::select(vec![0, 1, 0x7ff, 0x800]), 0..0x1000_u32, any::<u32>(), 0..0x600_0000_u32]) {
        /// A bit of the flags.
        const SMALL: u32 = 0x200;

        let plugin = |index: usize| {
            let name = |index: usize| format!("{index}.es{}", if small[index] { 'l' } else { 'm' });
            let header = Header { version: 1.0, masters: (0..index).map(name).collect(), ..Header::default() };
            Found { name: name(index), written: SystemTime::UNIX_EPOCH, header }
        };
        let plugins: Vec<_> = (0..small.len()).map(plugin).collect();
        let chosen: String = plugins.iter().map(|plugin| format!("*{}\n", plugin.name)).collect();
        let order = LoadOrder::new(plugins.clone(), &[], &chosen).unwrap();

        let mut files = Files::new(&plugins);
        for (index, plugin) in order.plugins().iter().enumerate() {
            let pointer = files.pointer(index);
            let (flags, number, small_number) = match plugin.slot {
                Slot::Normal(number) => (1, number, 0),
                Slot::Small(number) => (1 | SMALL, 0xfe, number),
            };
            // SAFETY: these places are in the object.
            unsafe {
                pointer.add(file::FLAGS).cast::<u32>().write(flags);
                pointer.add(file::INDEX).write(number);
                pointer.add(file::SMALL_INDEX).cast::<u16>().write(small_number);
            }
        }
        let pointers: Vec<_> = (0..plugins.len()).map(|index| files.pointer(index).cast_const()).collect();
        let last = files.pointer(plugins.len() - 1);
        let mut head = list(pointers.into_iter());
        let game = game();
        let mut theirs = id;
        // SAFETY: `GenIndexTable` finds the masters of the last file, and `AddCompileIndex` uses them.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut u8, *mut Node, bool) -> bool>(0x1_4012_f7e0)(last, &mut head, false);
            game.function::<unsafe extern "win64" fn(&mut u32, *mut u8)>(0x1_4015_49f0)(&mut theirs, last);
        }
        prop_assert_eq!(order.plugins().last().unwrap().form_id(id).0, theirs);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn add_ons_match() {
    let game = game();
    // SAFETY: the game's table of seven names.
    let names = unsafe { *game.global::<[*const u8; 7]>(0x1_438c_bee0) };
    // SAFETY: they end with a zero.
    assert_eq!(names.map(|name| unsafe { text(name) }), ADD_ONS);
}

#[test]
#[ignore = "needs the game's files"]
fn the_game_can_be_loaded() {
    let found = data::files("esm").into_iter().map(|path| {
        let (header, _) = plugin::read(&fs::read(&path).unwrap()).unwrap();
        let written = path.metadata().unwrap().modified().unwrap();
        Found { name: path.file_name().unwrap().to_string_lossy().into_owned(), written, header }
    });
    let order = LoadOrder::new(found.collect(), &[], "").unwrap();
    let names: Vec<_> = order.plugins().iter().map(|plugin| &*plugin.name).collect();
    assert_eq!(names[0], MAIN);
    let add_ons: Vec<_> = ADD_ONS.into_iter().filter(|name| names.contains(name)).collect();
    assert_eq!(names[1..], add_ons);
}
