//! What a log looks like, and which older ones are kept.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    env,
    ffi::{CStr, c_char, c_void},
    fs, mem, process,
};

use f4_core::{name::Name, random::Random};
use f4_forms::FormId;
use f4_gameplay::scripts::{
    debug::{self, Filled, Logging, Logs, WallTime},
    frame::{Host as _, file_of},
};
use f4_oracle::game::{Game, game};
use f4_script::{Call, Handle, Natives, StackId, Value};

use super::{
    kitchen::{Kitchen, QUEST},
    original::{functions, make_text, memory},
    pair,
};

thread_local! {
    /// The files of the original, by their paths.
    static FILES: RefCell<BTreeMap<String, Vec<u8>>> = RefCell::default();
    /// The one that it has open.
    static OPEN: RefCell<String> = RefCell::default();
    static NOW: Cell<WallTime> = Cell::default();
}

/// # Safety
///
/// It has to be text that ends with a zero.
unsafe fn text(text: *const c_char) -> String {
    // SAFETY: the caller vouches for it.
    unsafe { CStr::from_ptr(text) }.to_str().unwrap().to_owned()
}

/// Stands in for `BSSystemFile::DeleteFileA`.
unsafe extern "win64" fn delete(path: *const c_char) -> u32 {
    // SAFETY: the game passes a path.
    FILES.with_borrow_mut(|files| files.remove(&unsafe { text(path) }));
    0
}

/// Stands in for `BSSystemFile::RenameFile`.
unsafe extern "win64" fn rename(from: *const c_char, to: *const c_char, _replaces: bool) -> u32 {
    // SAFETY: the game passes two paths.
    let [from, to] = [from, to].map(|path| unsafe { text(path) });
    FILES.with_borrow_mut(|files| files.remove(&from).map(|data| files.insert(to, data)));
    0
}

/// Stands in for the constructor of `BSSystemFile` that opens one.
unsafe extern "win64" fn open(file: *mut [usize; 2], path: *const c_char) -> *mut [usize; 2] {
    // SAFETY: the game passes a path, and room for the file: no problem, and no handle of Windows.
    unsafe {
        OPEN.set(text(path));
        *file = [0, usize::MAX];
    }
    FILES.with_borrow_mut(|files| files.insert(OPEN.with_borrow(Clone::clone), Vec::new()));
    file
}

extern "win64" fn nothing() -> usize {
    0
}

/// Stands in for `BSLog::WriteData`.
unsafe extern "win64" fn write(_: usize, data: *const u8, length: u32, _flushes: bool) -> bool {
    // SAFETY: the game passes as many bytes.
    let data = unsafe { std::slice::from_raw_parts(data, length as usize) };
    FILES.with_borrow_mut(|files| {
        OPEN.with_borrow(|path| files.get_mut(path).unwrap().extend(data));
    });
    true
}

/// Stands in for `_localtime64_s`.
unsafe extern "win64" fn local_time(time: *mut [i32; 9], _: *const i64) -> i32 {
    /// Years are counted from here.
    const FIRST: i32 = 1900;
    let WallTime { year, month, day, hour, minute, second } = NOW.get();
    let [month, day, hour, minute, second] = [month, day, hour, minute, second].map(i32::from);
    // SAFETY: the game has room for a `tm`.
    unsafe { *time = [second, minute, hour, day, month - 1, i32::from(year) - FIRST, 0, 0, 0] };
    0
}

/// Stands in for `strftime`, with that of the system. On Linux, a `tm` has more behind the nine numbers.
unsafe extern "win64" fn write_time(
    to: *mut c_char,
    size: usize,
    format: *const c_char,
    time: *const [i32; 9],
) -> usize {
    // SAFETY: a `tm` is made of numbers and a pointer to the name of a time zone, which the format does not want.
    unsafe {
        let mut whole: libc::tm = mem::zeroed();
        (&raw mut whole).cast::<[i32; 9]>().write(*time);
        libc::strftime(to, size, format, &raw const whole)
    }
}

fn prepare(game: &mut Game) {
    // SAFETY: the stand-ins have the signatures of the originals, or do nothing. Two functions of Windows are found
    // through these places.
    unsafe {
        game.replace(0x1_41b4_74c0, delete as _);
        game.replace(0x1_41b4_7520, rename as _);
        game.replace(0x1_41b4_6f50, open as _);
        game.replace(0x1_41cf_4ac0, nothing as _);
        game.replace(0x1_41cf_4130, write as _);
        *game.global(0x1_42c1_7c30) = local_time as *const c_void;
        *game.global(0x1_42c1_7c18) = write_time as *const c_void;
    }
}

/// Opens a log with the original and writes into it.
fn write_theirs(name: &CStr, folder: &CStr, has_times: bool, entries: &[String]) {
    /// How many files are kept, as for all logs of scripts. No buffer, which another thread would empty.
    const KEPT: usize = 4;
    const NO_BUFFER: usize = 0;
    let log = memory(0x58);
    call!(0x1_41cf_37f0, log, name.as_ptr(), folder.as_ptr(), has_times, KEPT, NO_BUFFER => usize);
    for entry in entries {
        let entry = std::ffi::CString::new(&**entry).unwrap();
        call!(0x1_41cf_3d20, log, entry.as_ptr(), false => bool);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn files_are_the_same() {
    const TEXTS: [&str; 6] = ["a word", "", "two\nlines", "ends\n", "\n", "error: no\nstack:\n\t<empty stack>"];

    let mut game = game();
    prepare(&mut game);
    FILES.take();
    let folder = env::temp_dir().join(format!("f4-script-files-{}", process::id()));
    _ = fs::remove_dir_all(&folder);
    let mut random = Random::new(4);
    for _ in 0..200 {
        let [month, day, hour, minute, second] =
            [(1, 12), (1, 28), (0, 24), (0, 60), (0, 60)].map(|(first, count)| first + random.below(count) as u8);
        let now = WallTime { year: 1990 + random.below(60) as u16, month, day, hour, minute, second };
        NOW.set(now);
        let count = 1 + random.below(4);
        let entries: Vec<_> = (0..count).map(|_| TEXTS[random.below(6) as usize].to_owned()).collect();

        let mut logs = Logs::new(Logging { is_on: true, has_traces: true }, Some(folder.clone()));
        logs.now = now;
        if random.below(2) == 0 {
            write_theirs(c"Papyrus", c"Logs/Script", true, &entries);
            entries.iter().for_each(|entry| logs.write(entry));
        } else {
            let user = Name::new("My Log_1");
            assert!(logs.open_user(user));
            write_theirs(c"My Log_1", c"Logs/Script/User", true, &entries);
            entries.iter().for_each(|entry| assert!(logs.write_user(user, entry)));
        }
        drop(logs);

        let theirs = FILES.with_borrow(Clone::clone);
        let names = ["Logs/Script/Papyrus", "Logs/Script/User/My Log_1"];
        let paths = names.iter().flat_map(|name| (0..6).map(move |number| format!("{name}.{number}.log")));
        let ours: BTreeMap<_, _> = paths
            .filter_map(|path| {
                let data = fs::read(folder.join(&path)).ok()?;
                // The original has no folder of the player here, so its paths begin with the next part.
                Some((format!("\\{}", path.replace('/', "\\")), data))
            })
            .collect();
        assert_eq!(ours, theirs);
    }
    let count = FILES.with_borrow(BTreeMap::len);
    assert_eq!(count, 8, "four of each");
    _ = fs::remove_dir_all(&folder);
}

/// Classes in folders, and odd names.
#[test]
#[ignore = "needs the game's executable"]
fn scripts_are_in_the_same_files() {
    /// What `Store::Open` puts around it.
    const AROUND: [&str; 2] = ["Scripts\\", ".pex"];
    let _game = game();
    for name in ["Actor", "MyMod:Quests:Start", ":a", "a:", "a::b", "with space", "DLC01:DLC01:x_1"] {
        let (class, mut path) = (std::ffi::CString::new(name).unwrap(), 0_usize);
        call!(0x1_4135_8650, class.as_ptr(), &raw mut path => usize);
        let theirs = super::original::text(&raw const path);
        // The name may have been spelled in another way before.
        let ours = file_of(Name::new(name));
        assert_eq!(ours.to_lowercase(), format!("{}{theirs}{}", AROUND[0], AROUND[1]).to_lowercase());
    }
}

/// What stands in for what fills an alias: its number is that of the alias, and 0 is nothing.
extern "win64" fn name_of_filled(_: usize) -> *const c_char {
    c"SomethingInIt".as_ptr()
}

extern "win64" fn name_of_quest(_: usize) -> *const c_char {
    c"MQ101".as_ptr()
}

/// Where the game has the names of the three kinds of aliases: for a reference, for many, and for a location.
const KINDS: [usize; 3] = [0x1_459d_a838, 0x1_458e_29a8, 0x1_459d_a588];

extern "win64" fn kind<const NUMBER: usize>(_: usize) -> usize {
    KINDS[NUMBER]
}

/// Makes a form of which only the number and the name are there.
fn form(number: u32, name: *const c_void) -> usize {
    /// The place of `GetFormEditorID` in the table of its functions.
    const NAME: usize = 0x1d0 / 8;
    const COUNT: usize = 0x28;
    let (form, table) = (memory(0x100), memory(0x400));
    // SAFETY: fields of objects that were just made. The count is so high that nobody frees it.
    unsafe {
        *((table + NAME * 8) as *mut usize) = name.expose_provenance();
        *(form as *mut usize) = table;
        *((form + 0x14) as *mut u32) = number;
        *((form + COUNT) as *mut u32) = 100;
    }
    form
}

/// Stands in for `TESQuest::GetAliasedRef`, whose handle is the number of the alias here.
unsafe extern "win64" fn reference_in(_: usize, handle: *mut u32, alias: u32) -> *mut u32 {
    // SAFETY: the game has room for a handle.
    unsafe { *handle = alias };
    handle
}

/// Stands in for the search for a reference by its handle.
unsafe extern "win64" fn find_reference(handle: *const u32, found: *mut usize) -> bool {
    // SAFETY: the game passes a handle and room for a pointer.
    unsafe {
        *found = if *handle == 0 { 0 } else { form(*handle, name_of_filled as _) };
        *found != 0
    }
}

/// Stands in for `TESQuest::GetAliasedLoc`.
extern "win64" fn location_in(_: usize, alias: u32) -> usize {
    if alias == 0 { 0 } else { form(alias, name_of_filled as _) }
}

/// The list of what fills the aliases of a quest.
#[test]
#[ignore = "needs the game's executable"]
fn aliases_are_listed_the_same() {
    const DUMP: usize = 0x1_413b_9370;
    let mut game = game();
    prepare(&mut game);
    FILES.take();
    // One for each kind, with and without something in it.
    let filled: Vec<_> = (0..6)
        .map(|index| {
            let number = [0, 0x0100_0801][index / 3];
            Filled {
                alias: format!("Alias {index}"),
                is_location: index % 3 == 2,
                with: (number != 0).then(|| ("SomethingInIt".into(), FormId(number))),
            }
        })
        .collect();

    let quest = form(QUEST, name_of_quest as _);
    let list = memory(6 * 8);
    let kinds: [*const c_void; 3] = [kind::<0> as _, kind::<1> as _, kind::<2> as _];
    for (index, one) in filled.iter().enumerate() {
        let alias = memory(0x40);
        // SAFETY: fields of a `BGSBaseAlias`: its functions, name and number. Then the list that the quest has.
        unsafe {
            *(alias as *mut usize) = functions(&[(3, kinds[index % 3])]).expose_provenance();
            *((alias + 0x8) as *mut usize) = make_text(&one.alias);
            *((alias + 0x18) as *mut u32) = one.with.as_ref().map_or(0, |(_, form)| form.0);
            *((list + index * 8) as *mut usize) = alias;
        }
    }
    // SAFETY: where a quest has its aliases.
    unsafe {
        *((quest + 0x70) as *mut usize) = list;
        *((quest + 0x80) as *mut u32) = 6;
    }
    fn dump(quest: usize) -> usize {
        call!(DUMP, 0, 0, 0, quest => usize)
    }
    // SAFETY: the stand-ins have the signatures of the originals. No other test of this program needs those.
    unsafe {
        game.replace(0x1_405d_d0a0, location_in as _);
        game.replace(0x1_405d_cf60, reference_in as _);
        game.with_replaced(0x1_4000_ac90, find_reference as _, |_| dump(quest));
    }

    // `bEnableLogging` does not matter for this one.
    let mut kitchen = Kitchen::new(pair::files([]), Logging::default());
    kitchen.aliases = filled;
    let mut natives = Natives::default();
    debug::add_to(&mut natives);
    let dump = natives.get(Name::new("Debug"), Name::new("DumpAliasData")).unwrap();
    let given = Value::Object { handle: Handle::Form(FormId(QUEST)), class: Name::new("Quest") };
    let mut complaints = Vec::new();
    dump.call(&mut Call::new(StackId(0), &mut complaints), &mut kitchen, None, vec![given]).unwrap();
    assert_eq!(complaints, []);
    kitchen.logs().flush();
    let theirs = FILES.with_borrow(|files| files["\\Logs\\Script\\AliasDump\\AliasDump.0.log"].clone());
    let theirs = String::from_utf8(theirs).unwrap();
    assert_eq!(kitchen.file("AliasDump/AliasDump.0.log"), theirs);
    assert_eq!(theirs.lines().count(), 1 + 1 + 6);
}
