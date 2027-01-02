//! What menus with two lists color: the constructors of the game's menus ask for the same as the port does.
//!
//! This is a program of its own, as so much of the game is replaced here that nothing else would work beside it.

use std::{
    collections::HashMap,
    ffi::{CStr, c_char, c_void},
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};
use f4_ui::menus::{
    barter,
    container::colors::{Look, OWN, Part, SHARED},
};

/// An object of the game.
type Address = usize;

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:literal, fn($($type:ty),*) -> $result:ty, $($argument:expr),* $(,)?) => {
        // SAFETY: the signature was compared with what the original's callers pass, and the objects have what the function
        // reads.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) -> $result>($address)($($argument),*) }
    };
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Writes into an object of the game.
fn write<T>(object: Address, offset: usize, value: T) {
    // SAFETY: the test only writes numbers and addresses into fields of this type.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

fn read<T: Copy>(object: Address, offset: usize) -> T {
    // SAFETY: as for `write`.
    unsafe { GameForm { address: object }.get(offset) }
}

/// An object full of zeros, which is never freed.
fn zeros(size: usize) -> Address {
    vec![0_u128; size.div_ceil(16)].leak().as_mut_ptr().expose_provenance()
}

/// The parts that the game has made, by their addresses.
static PARTS: Mutex<Option<HashMap<Address, String>>> = Mutex::new(None);
/// What it did with them.
static DONE: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn name_of(part: Address) -> String {
    locked(&PARTS).get_or_insert_default().get(&part).cloned().unwrap_or_else(|| "?".to_owned())
}

/// `BSGFxObject::make_unique_ptr`, which finds a part by its path.
unsafe extern "win64" fn make(pointer: Address, _: Address, path: *const c_char) -> Address {
    // SAFETY: the game gives a path.
    let path = unsafe { CStr::from_ptr(path) }.to_str().unwrap();
    let part = zeros(0x400);
    locked(&PARTS).get_or_insert_default().insert(part, path.to_owned());
    // The menu deletes it by the first function in its table.
    write(part, 0, vec![nothing as *const () as usize; 4].leak().as_ptr());
    write(pointer, 0, part);
    pointer
}

/// The constructor of something with a color, from a member of something in the movie.
unsafe extern "win64" fn make_member(part: Address, _: Address, name: *const c_char) -> Address {
    // SAFETY: as above.
    let name = unsafe { CStr::from_ptr(name) }.to_str().unwrap();
    locked(&PARTS).get_or_insert_default().insert(part, name.to_owned());
    part
}

/// `BSGFxObject::GetMember` and the constructor of what has a color, which gets its result.
unsafe extern "win64" fn member(_: Address, result: Address, name: *const c_char) -> Address {
    write(result, 0, name);
    result
}

unsafe extern "win64" fn make_of_value(part: Address, value: Address) -> Address {
    // SAFETY: `member` wrote the name there.
    unsafe { make_member(part, 0, read(value, 0)) }
}

/// `CreateAndSetFiltersToHUD`
extern "win64" fn tint(part: Address, kind: u32, brightness: f32) {
    locked(&DONE).push(format!("{} has color {kind} x{brightness}", name_of(part)));
}

/// `EnableShadedBackground`
extern "win64" fn shade(part: Address, kind: u32, share: f32) {
    locked(&DONE).push(format!("{} is before {kind} x{share}", name_of(part)));
}

extern "win64" fn clear_offer() {
    locked(&DONE).push("the offer goes".to_owned());
}

extern "win64" fn nothing() -> usize {
    0
}

extern "win64" fn something() -> usize {
    1
}

fn prepare(game: &mut Game) {
    let make = make as *const c_void;
    let nothing = nothing as *const c_void;
    let functions = [
        // `BSGFxObject::make_unique_ptr`, once for each length of a path.
        (0x1_40b1_00c0, make),
        (0x1_40b0_fd80, make),
        (0x1_40b0_fe50, make),
        (0x1_40b0_fbe0, make),
        (0x1_40b0_ff20, make),
        (0x1_40b0_fff0, make),
        (0x1_40b0_fcb0, make),
        (0x1_40b1_0180, make),
        (0x1_40b0_2140, make),
        (0x1_40b0_2070, make),
        (0x1_4126_8c90, make),
        (0x1_420f_1890, make_member as *const c_void),
        (0x1_420f_0dc0, member as *const c_void),
        (0x1_420f_1770, make_of_value as *const c_void),
        (0x1_420b_9c80, nothing),
        (0x1_420f_1d90, tint as *const c_void),
        (0x1_420f_1c20, shade as *const c_void),
        // The bar with buttons, the constructors of `GameMenuBase` and of what draws models, and lists.
        (0x1_40b3_26d0, nothing),
        (0x1_40b3_24e0, nothing),
        (0x1_4128_9f80, nothing),
        (0x1_40a9_c060, nothing),
        (0x1_41b2_5df0, nothing),
        // Loading the movie, keys, the HUD, what draws the menu, which is there, and its light.
        (0x1_4211_0ad0, nothing),
        (0x1_41b2_85a0, nothing),
        (0x1_40a4_fea0, nothing),
        (0x1_40ae_1ff0, nothing),
        (0x1_40ae_5ca0, something as *const c_void),
        (0x1_4128_a440, nothing),
        (0x1_4128_b630, nothing),
        (0x1_41b4_1ed0, nothing),
        // The message for the vignette, whose the lists are, and hearing of other menus.
        (0x1_4204_cb90, nothing),
        (0x1_4041_1410, nothing),
        (0x1_40ae_d200, nothing),
        (0x1_40b1_0680, nothing),
        (0x1_405d_12a0, nothing),
        // `TESDataHandler::ClearBarterContainer`, and what the destructor does with the basket and with its base.
        (0x1_4011_a350, clear_offer as *const c_void),
        (0x1_40af_9fc0, nothing),
        (0x1_40aa_1470, nothing),
        (0x1_40a9_cd20, nothing),
        (0x1_40b0_2780, nothing),
        (0x1_40b0_a090, nothing),
    ];
    for (address, function) in functions {
        // SAFETY: the signatures are those of the originals, or nothing is read of them.
        unsafe { game.replace(address, function) };
    }
}

/// What the game would do for these parts.
fn expected<'p>(parts: impl IntoIterator<Item = &'p Part>, before: &str) -> Vec<String> {
    /// The numbers of the color of the HUD, and of what is behind it.
    const HUD: [u32; 2] = [2, 1];
    let parts = parts.into_iter().filter_map(|part| match part.look {
        Look::Hud => Some(format!("{before}{} has color {} x1", part.path, HUD[0])),
        Look::Shaded => Some(format!("{before}{} is before {} x1", part.path, HUD[1])),
        Look::Plain => None,
    });
    let mut parts: Vec<_> = parts.collect();
    parts.sort_unstable();
    parts
}

/// What the game did, and the parts that it draws.
fn done() -> Vec<String> {
    let mut done = std::mem::take(&mut *locked(&DONE));
    done.sort_unstable();
    done
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_parts_have_colors() {
    /// Where the game keeps what blurs the picture, and where that counts menus.
    const PICTURE: usize = 0x1_4672_20e8;
    const MENUS: usize = 0x1b0;
    let mut game = game();
    prepare(&mut game);
    let picture = zeros(0x400);
    // SAFETY: the game has a pointer there.
    unsafe { *game.global::<Address>(PICTURE) = picture };
    locked(&DONE).clear();

    let menu = zeros(0x800);
    call!(game, 0x1_40af_9b70, fn(Address, Address) -> Address, menu, zeros(0x40));
    assert_eq!(done(), expected(SHARED.iter().chain(&barter::COLORED), "Menu_mc."));
    assert_eq!(read::<u32>(picture, MENUS), 1);
    call!(game, 0x1_40af_9d50, fn(Address) -> (), menu);
    assert_eq!(done(), ["the offer goes"]);
    assert_eq!(read::<u32>(picture, MENUS), 0);

    call!(game, 0x1_4126_3750, fn(Address, Address) -> Address, zeros(0x800), zeros(0x40));
    let ours = expected(SHARED.iter().chain(&OWN), "Menu_mc.");
    // Its own part has the whole path.
    let theirs = done().into_iter().map(|line| line.replace("root1.FilterHolder_mc.", ""));
    let mut theirs: Vec<_> = theirs.collect();
    theirs.sort_unstable();
    assert_eq!(theirs, ours);
    assert_eq!(read::<u32>(picture, MENUS), 1);

    // The box for how many things, which is a part with parts.
    let quantity = SHARED.iter().find(|part| !part.parts.is_empty()).unwrap();
    call!(
        game,
        0x1_40b0_c430,
        fn(Address, Address, *const c_char) -> Address,
        zeros(0x800),
        zeros(0x40),
        c"QuantityMenu_mc".as_ptr()
    );
    assert_eq!(done(), expected(quantity.parts, ""));
    let mut names: Vec<_> = locked(&PARTS).get_or_insert_default().values().cloned().collect();
    names.retain(|name| !name.contains('.') && name != quantity.path);
    names.sort_unstable();
    let mut paths: Vec<_> = quantity.parts.iter().map(|part| part.path).collect();
    paths.sort_unstable();
    assert_eq!(names, paths);
}
