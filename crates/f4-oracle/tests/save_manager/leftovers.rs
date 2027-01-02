//! Which references the game deletes after loading, with a list of all forms that has one made-up reference.

use std::ffi::c_void;

use f4_game::load::{Fate, Made};
use f4_oracle::shading::Memory;

use crate::world::{Loader, world};

fn is(what: Made) -> bool {
    world().made.contains(what)
}

/// An item in the container, which the stand-in for the search does not look at.
static ITEM: [u64; 2] = [0; 2];

unsafe extern "win64" fn itself(object: *const c_void) -> *const c_void {
    object
}

unsafe extern "win64" fn yes(_: *const c_void) -> bool {
    true
}

unsafe extern "win64" fn is_workshop_item(_: *const c_void) -> bool {
    is(Made::WORKSHOP_ITEM)
}

unsafe extern "win64" fn is_persistent(_: *const c_void) -> bool {
    is(Made::PERSISTENT)
}

unsafe extern "win64" fn is_stacked(_: *const c_void, _: *const c_void) -> bool {
    is(Made::STACKED)
}

unsafe extern "win64" fn is_promoted(_: *const c_void) -> bool {
    is(Made::PROMOTED)
}

/// Stands for what makes a pointer of the handle of the container.
unsafe extern "win64" fn find_container(_: *const c_void, to: *mut *const c_void) {
    if is(Made::IN_CONTAINER) {
        // SAFETY: the game gives room for a pointer.
        unsafe { to.write(world().container as *const c_void) };
    }
}

/// Stands for the search in one item, and finds the reference.
unsafe extern "win64" fn find_in_item(search: *mut u8, _: *const c_void) -> u32 {
    const FOUND: usize = 8;
    const STOP: u32 = 0;
    // SAFETY: the game gives its search, which has this field.
    unsafe { search.add(FOUND).write(1) };
    STOP
}

/// Stands for `ObjectBindPolicy::GetBoundInfoImpl`, which lists the scripts of an object. Only their number matters.
unsafe extern "win64" fn list_scripts(_: *const c_void, _: u64, _: bool, list: *mut u8) {
    const COUNT: usize = 0x18;
    // SAFETY: the game gives an empty array. Without items, it does not look at any of them.
    unsafe { list.add(COUNT).cast::<u32>().write(is(Made::HAS_SCRIPTS).into()) };
}

unsafe extern "win64" fn delete(_: *const c_void) {
    world().fate = Some(Fate::Delete);
}

unsafe extern "win64" fn release(_: *const c_void, _: *const c_void) {
    world().fate = Some(Fate::Release);
}

unsafe extern "win64" fn nothing() -> usize {
    0
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_references_are_deleted() {
    /// The end of a chain in a table of forms. Any address that is no entry does.
    const END: usize = 8;

    let mut loader = Loader::new();
    for (address, function) in [
        (0x1_4015_3cc0, yes as *const c_void),
        (0x1_401f_2e00, is_workshop_item as *const c_void),
        (0x1_403f_4da0, is_persistent as *const c_void),
        // The extra data with links, and whether there is one with a keyword.
        (0x1_4008_0680, yes as *const c_void),
        (0x1_400b_9ff0, is_stacked as *const c_void),
        (0x1_403f_51d0, is_promoted as *const c_void),
        (0x1_4008_b660, nothing as *const c_void),
        (0x1_4000_ac90, find_container as *const c_void),
        (0x1_4040_0bc0, find_in_item as *const c_void),
        (0x1_426e_4f60, list_scripts as *const c_void),
        // `SetReferenceWantsDelete`, and what follows for the same references: the handle and the list of what waits.
        (0x1_4041_15c0, nothing as *const c_void),
        (0x1_403f_4e00, nothing as *const c_void),
        (0x1_4041_1410, itself as *const c_void),
        (0x1_40d2_41c0, delete as *const c_void),
        (0x1_4018_c160, release as *const c_void),
    ] {
        loader.replace(address, function);
    }

    let mut inventory = Memory::new();
    inventory.set(0x68, 1u32);
    inventory.set(0x58, &raw const ITEM);
    let mut container = Memory::new();
    container.set(0x28, 0x100u32);
    container.set(0xf8, inventory.address());

    // The machine for scripts, whose functions all give itself.
    let functions = [itself as *const c_void; 0x40];
    let mut scripts = Memory::new();
    scripts.set(0, functions.as_ptr());
    scripts.set(8, 0x100u32);
    let mut machine = Memory::new();
    machine.set(0xb0, scripts.address());
    loader.point(0x1_458d_3308, machine.address());
    // The keyword `WorkshopStackedItemParent`.
    loader.point(0x1_458d_f790, scripts.address());

    let extra_data = Memory::new();
    let mut counts = [0; 3];
    for made in (0..=Made::all().bits()).map(Made::from_bits_truncate) {
        let mut reference = Memory::new();
        reference.set(0, functions.as_ptr());
        reference.set(0x28, 0x100u32);
        reference.set(0x100, extra_data.address());
        reference.set(0x1a, if made.contains(Made::ACTOR) { 0x41u8 } else { 0x40 });
        let flags = [(Made::DELETED, 5), (Made::DISABLED, 11)];
        let flags = flags.map(|(flag, bit)| u32::from(made.contains(flag)) << bit);
        reference.set(0x10, flags[0] | flags[1]);
        // A table with room for one form.
        let entry = [0xff00_0800, reference.address(), END];
        let mut table = Memory::new();
        table.set(0x0c, 1u32);
        table.set(0x28, entry.as_ptr());
        loader.point(0x1_458d_36c8, table.address());

        {
            let mut world = world();
            (world.made, world.fate) = (made, None);
            world.container = container.address();
        }
        // SAFETY: `LoadGameCleanUp`, which takes nothing and finds the objects above.
        unsafe { loader.game.function::<unsafe extern "win64" fn()>(0x1_40cf_3b20)() };
        let theirs = world().fate.unwrap_or(Fate::Keep);
        assert_eq!(made.fate(), theirs, "{made:?}");
        counts[theirs as usize] += 1;
    }
    assert!(counts.iter().all(|count| *count > 20), "{counts:?}");
}
