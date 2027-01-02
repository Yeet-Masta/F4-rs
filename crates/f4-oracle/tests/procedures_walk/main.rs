//! Procedures of people who walk with others against the game's: the same states, requests and results in a made-up world.

mod escort;
mod events;
mod follow;
mod memory;
mod package;
mod patrol;
mod people;
mod places;
mod route;
mod saves;
mod start;
mod travel;
mod wander;
mod warp;
mod ways;

use std::{
    cell::RefCell,
    ffi::c_void,
    sync::{MutexGuard, Once},
};

use f4_oracle::game::{Game, game};
use f4_world::ReferenceKey;
use slotmap::{Key, KeyData};

use self::memory::{Address, get, put};

/// Where the game counts who holds on to a reference.
const HOLDERS: usize = 0x28;

thread_local! {
    /// What each handle stands for, from 1. Nothing for who is gone.
    static THINGS: RefCell<Vec<Option<Address>>> = const { RefCell::new(Vec::new()) };
}

/// The key of who has a handle.
fn key(handle: u32) -> ReferenceKey {
    KeyData::from_ffi(1 << 32 | u64::from(handle)).into()
}

/// The handle of a key, or 0.
fn handle(key: Option<ReferenceKey>) -> u32 {
    key.map_or(0, |key| key.data().as_ffi() as u32)
}

/// What a handle stands for, or 0.
fn thing(handle: u32) -> Address {
    let index = handle.checked_sub(1).map(|index| index as usize);
    THINGS.with_borrow(|things| index.and_then(|index| *things.get(index)?)).unwrap_or(0)
}

/// The handle of a thing, or 0.
fn handle_of(address: Address) -> u32 {
    THINGS
        .with_borrow(|things| things.iter().position(|&thing| thing == Some(address)))
        .map_or(0, |index| index as u32 + 1)
}

/// Stands for the functions that look up a handle.
unsafe extern "win64" fn find(handle: *const u32, found: *mut Address) -> bool {
    // SAFETY: the game passes a handle and room for a pointer.
    unsafe {
        let thing = thing(*handle);
        if thing != 0 {
            put(thing, HOLDERS, 0x100_u32);
        }
        found.write(thing);
        thing != 0
    }
}

/// Stands for the functions of references that give their handle.
unsafe extern "win64" fn give_handle(thing: Address, handle: *mut u32) -> *mut u32 {
    // SAFETY: the game passes room for a handle.
    unsafe { handle.write(handle_of(thing)) };
    handle
}

/// Stands for the functions that make a handle.
unsafe extern "win64" fn make_handle(handle: *mut u32, thing: Address) -> *mut u32 {
    // SAFETY: as above.
    unsafe { give_handle(thing, handle) }
}

/// The seeds of made-up worlds. With `F4_ALL_WALKS`, there are ten times as many.
fn seeds(count: u32) -> std::ops::Range<u32> {
    let times = if std::env::var_os("F4_ALL_WALKS").is_some() { 10 } else { 1 };
    1..count * times
}

/// The game with stand-ins for its world, which stay for the rest of the process.
fn made_up_world() -> MutexGuard<'static, Game> {
    static ONCE: Once = Once::new();
    let mut game = game();
    ONCE.call_once(|| {
        saves::prepare(&game);
        let handles: [(usize, *const c_void); 7] = [
            (0x1_4000_ab60, find as *const c_void),
            (0x1_4000_ac90, find as *const c_void),
            (0x1_4002_3740, find as *const c_void),
            (0x1_4002_3870, find as *const c_void),
            (0x1_4041_1410, give_handle as *const c_void),
            (0x1_40d8_9690, give_handle as *const c_void),
            (0x1_4002_29c0, make_handle as *const c_void),
        ];
        // SAFETY: all have the signatures of those that they replace.
        unsafe {
            memory::replace_all(&mut game, &handles);
            for stand_ins in [
                escort::STAND_INS,
                follow::STAND_INS,
                route::STAND_INS,
                saves::STAND_INS,
                start::STAND_INS,
                travel::STAND_INS,
                patrol::STAND_INS,
                people::STAND_INS,
                places::STAND_INS,
                warp::STAND_INS,
                ways::STAND_INS,
                package::STAND_INS,
                wander::STAND_INS,
            ] {
                memory::replace_all(&mut game, stand_ins);
            }
        }
    });
    memory::forget();
    game
}

/// The handles in a list of the game.
fn handles(object: Address, offset: usize) -> Vec<u32> {
    let (list, count): (Address, u32) = (get(object, offset), get(object, offset + 0x10));
    (0..count as usize).map(|index| get(list, index * 4)).collect()
}
