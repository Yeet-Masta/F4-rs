//! What the original knows about plugins, and how its `ModManager` begins without the service.

use std::{
    cell::Cell,
    ffi::{CString, c_char, c_void},
    path::Path,
};

use f4_oracle::game::Game;
use f4_ui::{Movie, movie::Nobody, objects};

use super::{
    disk::{self, CREATION, Mods},
    page::find_page,
    player::{Replaced, Running},
    world::{Address, call, get, memory, name, set},
};

/// Parts of the original's `TESFile` by their offsets.
mod file {
    pub const SIZE: usize = 0x400;
    pub const NAME: usize = 0x70;
    pub const LENGTH: usize = 0x2bc;
    pub const FLAGS: usize = 0x334;
    pub const MASTERS: usize = 0x338;
    pub const MASTER_COUNT: usize = 0x358;
}

/// Places of variables of the game.
mod global {
    pub const HANDLER: usize = 0x1_458c_f080;
    pub const CREATIONS: usize = 0x1_4673_3978;
    /// What `ModManager` has to do in the next frame, and whether plugins have changed.
    pub const QUEUED: usize = 0x1_45a6_7a2c;
    pub const HAS_CHANGED: usize = 0x1_45a6_7a14;
    /// The kind of value that the page is, which is an object while it is open.
    pub const PAGE_KIND: usize = 0x1_45a6_7a48;
}

/// Where `TESDataHandler` has its list of files. A `BSSimpleList` is an item and the next node.
const LIST: usize = 0xfb0;
const NODE: usize = 0x10;

/// `TESDataHandler::GetListFile`, which the other stand-ins replace.
const FIND_FILE: usize = 0x1_4011_5390;

/// Writes a list into its first node, which is part of its owner. The game may free the others.
fn write_list(first: Address, items: &[usize]) {
    let mut node = first;
    for (index, item) in items.iter().enumerate() {
        set(node, 0, *item);
        if index + 1 < items.len() {
            let next = memory(NODE);
            set(node, 8, next);
            node = next;
        }
    }
}

thread_local! {
    /// The main menu while it goes on.
    static MENU: Cell<Address> = const { Cell::new(std::ptr::null_mut()) };
    static UTILITY: Cell<Address> = const { Cell::new(std::ptr::null_mut()) };
}

/// `StartMenuBase::UpdateModManager` without the answers of the service.
extern "win64" fn update(menu: Address) {
    const MENU_OBJECT: usize = 0x20;
    const OBJECT: u32 = 10;
    MENU.set(menu);
    if get::<u32>(global::PAGE_KIND as Address, 0) & 0x8f != OBJECT {
        return;
    }
    // `HandleQueuedActions` takes a copy of the value and lets go of it.
    let value: [usize; 4] = get(menu, MENU_OBJECT);
    let copy = memory(size_of_val(&value));
    set(copy, 0, value);
    call!(0x1_420b_9c30, (usize, Address, usize), value[0], copy, value[2]);
    call!(0x1_40b7_3eb0, (Address), copy);
}

/// Stands for `DoStandardLogin`: instead of asking for a name and a password, it goes on as after a login where nothing can
/// be loaded.
extern "win64" fn go_on() {
    let movie = &mut Running::of_game(get(MENU.get(), 0x40));
    let page = find_page(movie).expect("the page is there").1;
    let categories = movie.member(&page, "dataArray").object().expect("the movie has an array").clone();
    for _ in 0..2 {
        let category = movie.create_object(None);
        let entries = movie.create_array(&[]);
        movie.set_member(category.object().expect("it was just made"), "entries", entries);
        objects::push(movie, &categories, category);
    }
    movie.invoke(&page, "onInitDataComplete", &[], &mut Nobody);
}

/// `BSGameDataSystemUtility::QInstance`
extern "win64" fn utility() -> Address {
    UTILITY.get()
}

/// `GetEncryptedAppTicket` of Steam, without any.
extern "win64" fn no_ticket(_: Address, ticket: &mut usize, size: &mut u64) {
    (*ticket, *size) = (0, 0);
}

extern "win64" fn nothing() -> usize {
    0
}

/// The keyboard on the screen, with functions that do nothing.
extern "win64" fn keyboard() -> Address {
    let functions = memory(0x40);
    (0..8).for_each(|place| set(functions, place * 8, nothing as *const c_void));
    let keyboard = memory(0x40);
    set(keyboard, 0, functions);
    keyboard
}

/// `TESDataHandler::RemoveListFile`, which also frees the file in the game.
extern "win64" fn remove_file(handler: Address, file: usize) -> bool {
    // SAFETY: the list is in the object.
    let first = unsafe { handler.byte_add(LIST) };
    let items: Vec<_> = items(first).into_iter().filter(|item| *item != file).collect();
    set(first, 0, [0_usize; 2]);
    write_list(first, &items);
    true
}

fn items(first: Address) -> Vec<usize> {
    let (mut items, mut node) = (Vec::new(), first);
    while !node.is_null() {
        items.extend(Some(get::<usize>(node, 0)).filter(|item| *item != 0));
        node = get(node, 8);
    }
    items
}

/// The original's functions for files and plugins, until this is dropped.
pub struct Prepared {
    _replaced: [Replaced; 2],
}

/// The beginning of a function that other stand-ins are about to replace.
pub struct Real([u8; 12]);

/// Remembers what [`prepare`] brings back. This comes before all other stand-ins.
pub fn remember(game: &Game) -> Real {
    // SAFETY: the code of the game can be read.
    Real(unsafe { *game.global(FIND_FILE) })
}

/// Gives the original these mods, which are in this folder. This comes after all other stand-ins.
pub fn prepare(game: &mut Game, real: &Real, mods: &Mods, folder: &Path) -> Prepared {
    disk::set_root(folder);
    let nothing = nothing as *const c_void;
    // SAFETY: the signatures of the functions, but for arguments and results that nobody looks at. The places among the
    // imports are those of the functions of Windows with the same arguments.
    let replaced = unsafe {
        game.global::<[u8; 12]>(FIND_FILE).write(real.0);
        for (place, function) in disk::imports() {
            game.global::<*const c_void>(place).write(function);
        }
        [
            Replaced::new(game, disk::functions()),
            Replaced::new(
                game,
                [
                    (0x1_40b6_0360, update as *const c_void),
                    (0x1_40b6_53c0, go_on as *const c_void),
                    // `InitModsStagingFolders`, and whether somebody is signed in.
                    (0x1_40b6_7a20, nothing),
                    (0x1_4257_2960, nothing),
                    (0x1_4292_ca40, utility as *const c_void),
                    // `CloseTES` of a plugin, `CloseRegisteredArchive`, and `RemoveListFile`.
                    (0x1_4012_e8b0, nothing),
                    (0x1_4011_a6f0, nothing),
                    (0x1_4011_5440, remove_file as *const c_void),
                    // `QVkeyboard`, for the page to sign in, which comes when one leaves.
                    (0x1_41b2_c000, keyboard as *const c_void),
                    // What the page for faces forgets before the game starts again.
                    (0x1_40b3_bca0, nothing),
                ],
            ),
        ]
    };
    for (place, value) in [(global::QUEUED, 0_u8), (global::HAS_CHANGED, 0)] {
        set(place as Address, 0, value);
    }

    const PATH: usize = 0x44c;
    let utility = memory(0x600);
    let path = format!("{}/game/", folder.to_str().unwrap());
    path.bytes().enumerate().for_each(|(index, letter)| set(utility, PATH + index, letter));
    UTILITY.set(utility);
    let steam = memory(0x40);
    set(steam, 8, no_ticket as *const c_void);
    set(call!(0x1_4148_13f0, () -> Address,), 0, steam);

    let creations = memory(0x10);
    set(creations, 0, [name(CREATION), name("ccGone.esl")]);
    set(global::CREATIONS as Address, 0, creations);
    set(global::CREATIONS as Address, 0x10, 2_u32);

    let files: Vec<_> = mods.plugins.iter().map(|plugin| (plugin.is_master(), file_of(plugin) as usize)).collect();
    // As the game finds them: the last one first, and masters in front.
    let in_front = files.iter().rev().filter(|(is_master, _)| *is_master);
    let others = files.iter().rev().filter(|(is_master, _)| !*is_master);
    let order: Vec<_> = in_front.chain(others).map(|(_, file)| *file).collect();
    let handler = memory(0x1100);
    // SAFETY: the list is in the object.
    write_list(unsafe { handler.byte_add(LIST) }, &order);
    set(global::HANDLER as Address, 0, handler);
    // `SortAndLoadPluginsFromPluginsFile`, as when the game starts.
    call!(0x1_4011_7d80, (Address, bool) -> bool, handler, false);
    Prepared { _replaced: replaced }
}

/// The original's object for a plugin.
fn file_of(plugin: &disk::Plugin) -> Address {
    let file = memory(file::SIZE);
    plugin.name.bytes().enumerate().for_each(|(index, letter)| set(file, file::NAME + index, letter));
    set(file, file::LENGTH, plugin.contents().len() as u32);
    set(file, file::FLAGS, u32::from(plugin.is_master()));
    let text = |name: &String| CString::new(&**name).unwrap().into_raw().cast::<c_char>() as usize;
    let masters: Vec<_> = plugin.masters.iter().map(text).collect();
    // SAFETY: the list is in the object.
    write_list(unsafe { file.byte_add(file::MASTERS) }, &masters);
    set(file, file::MASTER_COUNT, masters.len() as u32);
    file
}

/// Lets the original fill its list again, as it does at the next change. Its list shows each change before the order is
/// read again.
pub fn fill_again() {
    call!(0x1_40b6_7650, (),);
}
