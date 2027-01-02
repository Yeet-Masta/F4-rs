//! Which mesh a form has in a menu: the game asks for the same file, with the same other materials.

use std::{
    ffi::c_void,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use f4_formats::plugin::{Fields, Tag};
use f4_forms::equipment::extra::Sex;
use f4_oracle::{
    game::{Game, text},
    shading::nothing,
};
use f4_scene::menus::{exhibit, stand_in};

use super::{
    Address, call,
    items::{FORMS, Raw, exists, last_records},
    locked, read,
    stages::prepared,
    write, zeros,
};

/// The file, the materials, and the color of a model for which the game has asked.
static ASKED: Mutex<Option<(String, usize, f32)>> = Mutex::new(None);
/// The file for which the game looks whether it is there.
static LOOKED_FOR: Mutex<String> = Mutex::new(String::new());

/// Stands for `TESModelDB_Request`. There is no such file.
unsafe extern "win64" fn request(model: Address) -> u32 {
    const NO_FILE: u32 = 1;
    /// `TESModel::cModel`, and the two fields of `BGSModelMaterialSwap`.
    const FILE: usize = 0x8;
    const SWAP: usize = 0x30;
    const COLOR: usize = 0x38;
    *locked(&ASKED) = Some((file_of(read(model, FILE)), read(model, SWAP), read(model, COLOR)));
    NO_FILE
}

fn file_of(name: Address) -> String {
    // SAFETY: a `BSFixedString`, whose text comes after its head.
    if name == 0 { String::new() } else { unsafe { text((name + 0x18) as *const _) } }
}

/// Stands for the constructor of `BSModelDB::NameContext`.
unsafe extern "win64" fn look_for(context: Address, name: *const u8) -> Address {
    // SAFETY: the name of a file.
    *locked(&LOOKED_FOR) = unsafe { text(name) };
    context
}

/// Whether the form that the game looks at has a description.
static HAS_TEXT: AtomicBool = AtomicBool::new(false);

/// Stands for reading a description from the plugin, into a `BSString`. Only its length is read.
unsafe extern "win64" fn describe(_: Address, result: *mut [u32; 4], _: Address) {
    // SAFETY: the address of the text comes first.
    unsafe { (*result)[2] = u32::from(HAS_TEXT.load(Ordering::Relaxed)) * 4 };
}

extern "win64" fn is_there() -> bool {
    exists(&locked(&LOOKED_FOR))
}

fn ready() -> std::sync::MutexGuard<'static, Game> {
    let mut game = prepared();
    let replaced: [(usize, *const c_void); 12] = [
        (0x1_4014_fcb0, describe as *const c_void),
        (0x1_4013_74d0, request as *const c_void),
        (0x1_41c8_d6b0, look_for as *const c_void),
        // `BSResource::ID::ID` and `IEntryDB::ExistsIn`.
        (0x1_41b6_f0e0, nothing as *const c_void),
        (0x1_41b6_d300, is_there as *const c_void),
        // The tasks for other materials, and putting them into the queue.
        (0x1_4129_31d0, nothing as *const c_void),
        (0x1_4129_39f0, nothing as *const c_void),
        (0x1_4129_3140, nothing as *const c_void),
        (0x1_4129_39b0, nothing as *const c_void),
        (0x1_4129_1210, nothing as *const c_void),
        (0x1_41ca_7d50, nothing as *const c_void),
        // `ExtraDataList::GetByType`: nothing has parts here.
        (0x1_4004_36a0, nothing as *const c_void),
    ];
    for (address, function) in replaced {
        // SAFETY: the signatures are those of the originals, or nothing is read of them.
        unsafe { game.replace(address, function) };
    }
    game
}

fn load(game: &Game, record: &Raw) -> Address {
    game.load_form_with(record.tag, record.flags, record.version, &record.data).address
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_meshes_are_loaded() {
    /// Fields of `NewInventoryMenuItemLoadTask`.
    const FORM: usize = 0xd0;
    const BOUND: usize = 0xd8;
    const REFERENCE: usize = 0xe0;
    const COUNT: usize = 0xf0;
    let game = ready();
    let forms = &*FORMS;
    let tags = [b"WEAP", b"ARMO", b"MISC", b"AMMO", b"ALCH", b"BOOK", b"KEYM", b"NOTE", b"LIGH"];
    let (mut count, mut from_near, mut swapped) = (0, 0, 0);
    for (id, (plugin, record)) in last_records(&tags) {
        let form = load(&game, record);
        // Something in the world that nobody can see, without an owner.
        let reference = zeros(0x200);
        write(reference, 0, vec![nothing as *const c_void; 0x100].leak().as_ptr());
        let task = zeros(0x100);
        write(task, FORM, form);
        write(task, BOUND, form);
        write(task, REFERENCE, reference);
        write(task, COUNT, 1);
        *locked(&ASKED) = None;
        call!(game, 0x1_4128_db30, fn(Address), task);
        let theirs = locked(&ASKED).take().filter(|(file, ..)| !file.is_empty());
        // Books without a text are another thing, which the other test looks at.
        if stand_in(id, forms) != Some(id) {
            continue;
        }
        let ours = exhibit(id, Sex::Male, forms, exists);
        let about = || format!("{} {id}, {:?}", record.tag, forms.name_of(id));
        let Some((file, swap, color)) = theirs else {
            assert_eq!(ours, None, "{}", about());
            continue;
        };
        // Our own list leaves out what only editors show.
        let Some(ours) = ours else {
            assert!(
                file.eq_ignore_ascii_case("EditorMarker.nif") || record.flags & 0x80_0000 != 0,
                "{}: {file}",
                about()
            );
            continue;
        };
        assert!(ours.path.eq_ignore_ascii_case(&file), "{}: {} {file}", about(), ours.path);
        // Holotapes have a simpler model, and something else behind it.
        if record.tag != Tag(*b"NOTE") {
            let swap = u32::try_from(swap).unwrap();
            assert_eq!(ours.swap.map(|swap| swap.id), (swap != 0).then(|| plugin.form_id(swap)), "{}", about());
            assert_eq!(ours.color, (color != f32::MAX).then_some(color), "{}", about());
        }
        count += 1;
        from_near += u32::from(ours.path.to_ascii_lowercase().ends_with("_1.nif"));
        swapped += u32::from(ours.swap.is_some());
    }
    assert!(count > 2000 && from_near > 20 && swapped > 20, "{count} {from_near} {swapped}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_things_stand_for_others() {
    let game = ready();
    let forms = &*FORMS;
    const ALL_FORMS: usize = 0x1_458c_f080;
    let (old, all_forms): (Address, _) = (read(ALL_FORMS, 0), zeros(0x1020));
    let (mut others, mut none) = (0, 0);
    for (id, (plugin, record)) in last_records(&[b"SPEL", b"MGEF", b"BOOK", b"MISC"]) {
        let form = load(&game, record);
        let description = Fields::new(&record.data).map(Result::unwrap).find(|field| field.tag == Tag(*b"DESC"));
        // The one object with all forms, which is gone after a form was loaded. It says that they are not being loaded.
        write(ALL_FORMS, 0, all_forms);
        HAS_TEXT.store(description.is_some_and(|field| field.data.len() > 1), Ordering::Relaxed);
        let theirs = call!(game, 0x1_4128_c7d0, fn(Address, Address) -> Address, 0, form);
        // Links are still the numbers of the file.
        let theirs = match theirs {
            0 => None,
            itself if itself == form => Some(id),
            other => Some(plugin.form_id(u32::try_from(other).unwrap())),
        };
        assert_eq!(stand_in(id, forms), theirs, "{} {id}, {:?}", record.tag, forms.name_of(id));
        others += u32::from(theirs.is_some_and(|other| other != id));
        none += u32::from(theirs.is_none());
    }
    write(ALL_FORMS, 0, old);
    assert!(others > 20 && none > 20, "{others} {none}");
}
