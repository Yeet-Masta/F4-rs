//! `f4_forms::load_order` against the game.

use std::{ffi::CString, fs, ptr, time::SystemTime};

use f4_formats::plugin::{self, Header};
use f4_forms::load_order::{ADD_ONS, Found, LoadOrder, MAIN, Slot};
use f4_oracle::{
    data,
    game::{game, text},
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
        /// Where `TESDataHandler` has its list of files.
        const LIST: usize = 0xfb0;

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
