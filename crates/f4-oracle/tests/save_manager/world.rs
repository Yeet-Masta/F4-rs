//! A made-up folder with saves and a made-up game around the manager of saves, which is the game's own.

use std::{
    collections::BTreeMap,
    ffi::{CStr, CString, c_char, c_void},
    mem, ptr,
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use f4_game::load::{Action, Fate, Made, Notice, Obstacles};
use f4_oracle::{
    game::{self, Game, game},
    shading::Memory,
};
use f4_save::files::{CharacterId, Kind, PlayTime};

/// A file with a save.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stored {
    /// When it was changed, in units of 100 ns since 1601.
    pub time: u64,
    /// The number in its header.
    pub number: u32,
    /// The name of its character.
    pub player: Vec<u8>,
}

impl Stored {
    /// The beginning of a save with this, written down after the code that saves in the game.
    pub fn bytes(&self) -> Vec<u8> {
        let mut block = Vec::new();
        for number in [15, self.number] {
            block.extend(u32::to_le_bytes(number));
        }
        block.extend((self.player.len() as u16).to_le_bytes());
        block.extend(&self.player);
        // The level, three empty texts, the sex, the experience, the time, and a picture without a pixel.
        block.extend([0; 4 + 3 * 2 + 2 + 2 * 4 + 8 + 2 * 4]);
        [b"FO4_SAVEGAME", &(block.len() as u32).to_le_bytes()[..], &block].concat()
    }
}

/// What the stand-ins answer, and what they were told.
#[derive(Default)]
pub struct World {
    /// The files, by their names.
    pub files: BTreeMap<String, Stored>,
    /// What a search for files has not given yet.
    found: Vec<String>,
    /// The time, in units of 100 ns since 1601, in UTC.
    pub now: u64,
    /// For how many milliseconds the character was played.
    pub play_time: u64,
    /// The name of the player.
    pub player: Vec<u8>,
    /// What the editor calls the world.
    pub place: Vec<u8>,
    pub level: u16,
    pub is_survival: bool,
    pub is_modded: bool,
    /// The next random number.
    pub random: u32,
    /// Plugins that a save needs and that are not there.
    pub missing: Vec<String>,
    /// What the player is asked.
    pub asked: Option<String>,
    /// Whether saving is allowed.
    pub can_save: bool,
    /// The file that a job for loading was made for.
    loading: Option<String>,
    /// What was done.
    pub actions: Vec<Action>,
    /// What is in the way, for the questions that a function answers.
    pub obstacles: Obstacles,
    /// What counts about a reference that the game made, and what became of it.
    pub made: Made,
    pub fate: Option<Fate>,
    /// The container that it lies in.
    pub container: usize,
    manager: usize,
    main: usize,
}

static WORLD: Mutex<Option<World>> = Mutex::new(None);

/// The made-up world. No function of the game may be called while somebody has it.
pub struct Borrowed(MutexGuard<'static, Option<World>>);

impl std::ops::Deref for Borrowed {
    type Target = World;
    fn deref(&self) -> &World {
        self.0.as_ref().expect("set by `world`")
    }
}

impl std::ops::DerefMut for Borrowed {
    fn deref_mut(&mut self) -> &mut World {
        self.0.as_mut().expect("set by `world`")
    }
}

pub fn world() -> Borrowed {
    let mut world = WORLD.lock().unwrap_or_else(PoisonError::into_inner);
    world.get_or_insert_default();
    Borrowed(world)
}

impl World {
    /// Begins anew, without files.
    pub fn reset(&mut self, now: u64) {
        let World { manager, main, .. } = *self;
        *self = World {
            now,
            player: b"Nora".into(),
            place: b"Commonwealth".into(),
            level: 5,
            can_save: true,
            manager,
            main,
            ..World::default()
        };
    }

    /// The place, the level, the time played, and whether it is survival and there are mods.
    pub fn scene_parts(&self) -> (Vec<u8>, u16, PlayTime, bool, bool) {
        let play_time = PlayTime(Duration::from_millis(self.play_time));
        (self.place.clone(), self.level, play_time, self.is_survival, self.is_modded)
    }

    /// Writes down that the game goes to its main menu, which it only leaves a mark for.
    fn notice_leaving(&mut self) {
        /// Where `Main` has the mark.
        const LEAVES: usize = 0x25;

        let mark = (self.main + LEAVES) as *mut bool;
        // SAFETY: the test gives the game an object for `Main` that lives as long as the game is used.
        if unsafe { mark.replace(false) } {
            self.actions.push(Action::LeaveToMenu);
        }
    }

    fn act(&mut self, action: Action) {
        self.notice_leaving();
        self.actions.push(action);
    }
}

/// Where the game looks for saves. The test sets the first part.
const FOLDER: &str = r"P:\Saves\";

/// The name of a file in the folder, by the whole path.
///
/// # Safety
///
/// `path` must be text that ends with a zero byte.
unsafe fn file_name(path: *const c_char) -> Option<String> {
    // SAFETY: the caller vouches for it.
    let path = unsafe { CStr::from_ptr(path) }.to_str().ok()?;
    path.strip_prefix(FOLDER).map(str::to_owned)
}

/// Text that stays for good.
fn leak(text: impl Into<Vec<u8>>) -> *const c_char {
    CString::new(text).unwrap().into_raw()
}

// Functions of Windows.

/// Gives the next file that was found. The rest of a `WIN32_FIND_DATAA` is not looked at.
///
/// # Safety
///
/// `to` must have room for a `WIN32_FIND_DATAA`.
unsafe fn give_next(to: *mut u8) -> bool {
    const SIZE: usize = 0x20;
    const NAME: usize = 0x2c;

    let Some(name) = world().found.pop() else { return false };
    let name = CString::new(name).unwrap();
    // SAFETY: the caller vouches for the room, and names here are shorter than 260 bytes.
    unsafe {
        to.add(SIZE).cast::<u32>().write(100);
        ptr::copy_nonoverlapping(name.as_bytes_with_nul().as_ptr(), to.add(NAME), name.as_bytes_with_nul().len());
    }
    true
}

unsafe extern "win64" fn find_first(pattern: *const c_char, to: *mut u8) -> isize {
    const NONE: isize = -1;
    // SAFETY: the game gives text, and room for what is found.
    unsafe {
        if file_name(pattern).as_deref() != Some("*.fos") {
            return NONE;
        }
        {
            let mut world = world();
            // Like Windows, this finds also files whose ending only begins like that.
            world.found = world.files.keys().filter(|file| file.contains(".fos")).rev().cloned().collect();
        }
        if give_next(to) { 1 } else { NONE }
    }
}

unsafe extern "win64" fn find_next(_: isize, to: *mut u8) -> i32 {
    // SAFETY: as above.
    unsafe { give_next(to) }.into()
}

unsafe extern "win64" fn succeed() -> i32 {
    1
}

unsafe extern "win64" fn do_nothing() {}

unsafe extern "win64" fn delete(path: *const c_char) -> i32 {
    // SAFETY: the game gives text.
    let file = unsafe { file_name(path) };
    file.and_then(|file| world().files.remove(&file)).is_some().into()
}

/// 0 if the file is there.
unsafe extern "win64" fn access(path: *const c_char, _: i32) -> i32 {
    // SAFETY: the game gives text.
    let file = unsafe { file_name(path) };
    if file.is_some_and(|file| world().files.contains_key(&file)) { 0 } else { -1 }
}

unsafe extern "win64" fn rename(from: *const c_char, to: *const c_char) -> i32 {
    // SAFETY: the game gives text.
    let [from, to] = unsafe { [file_name(from), file_name(to)] }.map(Option::unwrap);
    let mut world = world();
    // That of Windows does not replace a file.
    if world.files.contains_key(&to) {
        return -1;
    }
    let file = world.files.remove(&from).expect("the game renames what it has");
    world.files.insert(to, file);
    0
}

unsafe extern "win64" fn whole_number(text: *const c_char, end: *mut *mut c_char, base: i32) -> u64 {
    // SAFETY: the game vouches for its arguments.
    unsafe { libc::strtoull(text, end, base) }
}

unsafe extern "win64" fn find_any(text: *const c_char, letters: *const c_char) -> *const c_char {
    // SAFETY: the game gives two texts.
    unsafe {
        let at = libc::strcspn(text, letters);
        if *text.add(at) == 0 { ptr::null() } else { text.add(at) }
    }
}

unsafe extern "win64" fn compare_times(a: *const u64, b: *const u64) -> i32 {
    // SAFETY: the game gives two times, which need not be aligned.
    unsafe { a.read_unaligned().cmp(&b.read_unaligned()) as i32 }
}

unsafe extern "win64" fn no_ticks() -> u64 {
    0
}

/// Takes a time apart, with the calendar of the C library.
unsafe extern "win64" fn take_apart(time: *const u64, to: *mut [u16; 8]) -> i32 {
    const UNIX: i64 = 11_644_473_600;
    // SAFETY: the game gives a time, and room for its parts. `gmtime_r` fills the other object.
    unsafe {
        let seconds = (time.read_unaligned() / 10_000_000) as i64 - UNIX;
        let mut parts: libc::tm = mem::zeroed();
        assert!(!libc::gmtime_r(&raw const seconds, &raw mut parts).is_null());
        let year = parts.tm_year + 1900;
        let parts =
            [year, parts.tm_mon + 1, parts.tm_wday, parts.tm_mday, parts.tm_hour, parts.tm_min, parts.tm_sec, 0];
        to.write(parts.map(|part| part as u16));
    }
    1
}

// Functions of the game that would need a running one.

/// Stands for `BGSSaveLoadHeader::GetFileCreationDate`, which asks Windows for the time and makes it that of UTC.
unsafe extern "win64" fn current_time(to: *mut u64) {
    // SAFETY: the game gives room for a time.
    unsafe { to.write_unaligned(world().now) };
}

/// Stands for `BGSSaveLoadFile::CreateFileA`. The file is there at once, with what the header will have.
unsafe extern "win64" fn open(path: *const c_char, for_writing: bool, _: u32) -> *mut c_void {
    /// Where the manager has the number for the next save.
    const NUMBER: usize = 0x28;

    // SAFETY: the game gives text, and frees the object with the function for what `calloc` gives. It has the number
    // where the test says.
    unsafe {
        let file = file_name(path).unwrap();
        let mut world = world();
        if for_writing {
            let number = ((world.manager + NUMBER) as *const u32).read();
            let stored = Stored { time: world.now, number, player: world.player.clone() };
            world.files.insert(file, stored);
        } else if !world.files.contains_key(&file) {
            return ptr::null_mut();
        }
        libc::calloc(1, 0x200)
    }
}

/// What the game knows about the file of a save: `BGSSaveLoadFileEntry`.
struct Entry(*mut u8);

impl Entry {
    fn stored(&self) -> Option<Stored> {
        world().files.get(&format!("{}.fos", self.name())).cloned()
    }

    fn name(&self) -> String {
        // SAFETY: the entry begins with its name.
        unsafe { game::text(self.0.cast::<*const u8>().read()) }
    }
}

/// Stands for `BGSSaveLoadFileEntry::CalculateFileTime`.
unsafe extern "win64" fn find_time(entry: *mut u8) {
    const TIME: usize = 0x50;
    if let Some(stored) = Entry(entry).stored() {
        // SAFETY: the game gives an entry, which has a time there.
        unsafe { entry.add(TIME).cast::<u64>().write_unaligned(stored.time) };
    }
}

/// Stands for `BGSSaveLoadFileEntry::LoadData`, which reads the header.
unsafe extern "win64" fn read_entry(entry: *mut u8) {
    const PLAYER: usize = 0x08;
    const NUMBER: usize = 0x34;
    if let Some(stored) = Entry(entry).stored() {
        // SAFETY: the game gives an entry, which has these fields. It frees the name with the function for `strdup`.
        unsafe {
            entry.add(NUMBER).cast::<u32>().write(stored.number);
            let player = CString::new(stored.player).unwrap();
            entry.add(PLAYER).cast::<*mut c_char>().write(libc::strdup(player.as_ptr()));
        }
    }
}

unsafe extern "win64" fn player_name(_: *const c_void) -> *const c_char {
    leak(world().player.clone())
}

/// Stands for `TESObjectREFR::GetWorldspace`.
unsafe extern "win64" fn current_world(_: *const c_void) -> *const c_void {
    /// The place of `GetFormEditorID` in the table of functions.
    const NAME: usize = 0x1d0 / 8;
    unsafe extern "win64" fn place(_: *const c_void) -> *const c_char {
        leak(world().place.clone())
    }
    static TABLE: [unsafe extern "win64" fn(*const c_void) -> *const c_char; NAME + 1] = [place; NAME + 1];
    static WORLDSPACE: &[unsafe extern "win64" fn(*const c_void) -> *const c_char; NAME + 1] = &TABLE;
    (&raw const WORLDSPACE).cast()
}

unsafe extern "win64" fn difficulty(_: *const c_void) -> u32 {
    if world().is_survival { 6 } else { 2 }
}

unsafe extern "win64" fn has_mods(_: *const c_void, _: bool) -> bool {
    world().is_modded
}

unsafe extern "win64" fn level(_: *const c_void) -> u16 {
    world().level
}

unsafe extern "win64" fn random() -> u32 {
    world().random
}

/// Stands for constructors, which give the object.
unsafe extern "win64" fn same(object: *const c_void) -> *const c_void {
    object
}

/// Stands for `BGSSaveLoadGame::LoadGame`.
unsafe extern "win64" fn load_contents(_: usize, _: usize, ignores_missing: bool, missing: *mut u8) -> bool {
    const ITEMS: usize = 0x08;
    const COUNT: usize = 0x18;
    /// `BSFixedString::BSFixedString(const char*)`.
    const MAKE_NAME: usize = 0x1_41b4_1d40;

    let plugins = world().missing.clone();
    let names: Vec<usize> = plugins
        .iter()
        .map(|plugin| {
            let mut name = 0;
            // SAFETY: the constructor fills a pointer.
            unsafe {
                let make: unsafe extern "win64" fn(*mut usize, *const c_char) -> usize = mem::transmute(MAKE_NAME);
                make(&raw mut name, leak(plugin.as_str()));
            }
            name
        })
        .collect();
    let (is_complete, count) = (names.is_empty(), names.len() as u32);
    if !is_complete {
        // SAFETY: the game gives an empty array with these fields, and freeing it does nothing here.
        unsafe {
            missing.add(ITEMS).cast::<*const usize>().write(names.leak().as_ptr());
            missing.add(COUNT).cast::<u32>().write(count);
        }
    }
    is_complete || ignores_missing
}

/// Stands for `MessageMenuManager::CreateYesNoMessage`.
unsafe extern "win64" fn ask(_: usize, _: usize, text: *const u8) {
    // SAFETY: the game gives text.
    world().asked = Some(unsafe { game::text(text) });
}

// Functions that only write down that they were called.

unsafe extern "win64" fn can_save(_: usize) -> bool {
    world().can_save
}

unsafe extern "win64" fn autosave(_: usize) {
    world().act(Action::Save(Kind::Autosave));
}

unsafe extern "win64" fn quicksave(_: usize) {
    world().act(Action::Save(Kind::Quicksave));
}

unsafe extern "win64" fn save(_: usize, name: *const c_char) -> bool {
    world().act(Action::Save(if name.is_null() { Kind::Manual } else { Kind::Exitsave }));
    true
}

unsafe extern "win64" fn no_name(_: usize, to: *mut u8) {
    // SAFETY: the game gives room for a name.
    unsafe { to.write(0) };
}

unsafe extern "win64" fn leave(_: usize) {
    world().act(Action::LeaveToDesktop);
}

unsafe extern "win64" fn take_picture(_: usize) {
    world().act(Action::TakePicture);
}

unsafe extern "win64" fn tell(_: usize, notice: *const u32) {
    // SAFETY: the game gives an event that begins with its kind.
    let notice = match unsafe { notice.read() } {
        0 => Notice::Autosaving,
        1 => Notice::Quicksaving,
        2 => Notice::Quickloading,
        other => panic!("another message, {other}"),
    };
    world().act(Action::Tell(notice));
}

unsafe extern "win64" fn load_last(_: usize) -> bool {
    world().act(Action::LoadLast);
    true
}

unsafe extern "win64" fn quickload(_: usize) -> bool {
    world().act(Action::LoadQuicksave);
    true
}

unsafe extern "win64" fn load_chosen(_: usize) {
    world().act(Action::LoadChosen);
}

/// Stands for `BSJobs::JobList::AddJob`. The only job here loads a save.
unsafe extern "win64" fn add_job(_: usize, _: usize, data: *const u8) {
    const ASKS_ABOUT_MODS: usize = 0x18;
    const IGNORES_PLUGINS: usize = 0x19;
    // SAFETY: the game gives what the job needs.
    let [asks, ignores_plugins] =
        unsafe { [ASKS_ABOUT_MODS, IGNORES_PLUGINS].map(|offset| data.add(offset).read() != 0) };
    assert!(!asks);
    world().act(Action::LoadAfterQuestion { ignores_plugins });
}

/// Stands for the same, and writes down the file only.
unsafe extern "win64" fn add_loading(_: usize, _: usize, data: *const u8) {
    const FILE: usize = 0x08;
    // SAFETY: the game gives what the job needs, with a text there.
    world().loading = Some(unsafe { game::text(data.add(FILE).cast::<*const u8>().read()) });
}

/// Functions that answer whether one thing is in the way.
mod answers {
    use std::ffi::c_void;

    use f4_game::load::Obstacles;

    use super::world;

    fn is_there(obstacle: Obstacles) -> bool {
        world().obstacles.contains(obstacle)
    }

    pub unsafe extern "win64" fn inside_of_borders(_: *const c_void, _: *const c_void) -> bool {
        !is_there(Obstacles::OUTSIDE_OF_BORDERS)
    }

    pub unsafe extern "win64" fn in_paired_animation(_: *const c_void, _: *const c_void) -> bool {
        is_there(Obstacles::PAIRED_ANIMATION)
    }

    pub unsafe extern "win64" fn teleporting(_: *const c_void) -> bool {
        is_there(Obstacles::TELEPORTING)
    }

    pub unsafe extern "win64" fn has_power_armor(_: *const c_void, _: u8) -> bool {
        is_there(Obstacles::POWER_ARMOR_MOVING)
    }

    pub unsafe extern "win64" fn has_message(_: *const c_void) -> bool {
        is_there(Obstacles::MESSAGE)
    }

    pub unsafe extern "win64" fn controls_on(_: *const c_void, _: u32) -> bool {
        !is_there(Obstacles::CONTROLS_OFF)
    }
}

/// What the game reads from the name of a save.
pub struct Parsed {
    /// Whose it is, or 0.
    pub character: u64,
    /// The number behind the first word, if the name follows the pattern.
    pub number: Option<u32>,
}

/// The game with its manager of saves.
pub struct Loader {
    pub game: MutexGuard<'static, Game>,
    pub manager: Box<Memory>,
    player: Box<Memory>,
    cell: Box<Memory>,
    vats: Box<Memory>,
    pip_boy: Box<Memory>,
    menus: Box<Memory>,
    main: Box<Memory>,
    save: Box<Memory>,
    /// What was replaced, with the bytes from before.
    originals: Vec<(usize, [u8; 12])>,
}

/// `pPlayer_2` and other places of the game.
const PLAYER: usize = 0x1_45aa_4388;
const MANAGER: usize = 0x1_45a7_35c8;
const PIP_BOY: usize = 0x1_459d_9dd0;
const SAVING_ALLOWED: usize = 0x1_40ce_e3d0;
const NOTIFY: usize = 0x1_40cf_afe0;
const SAVE_GAME: usize = 0x1_40ce_d1d0;
const MAKE_FILE_NAME: usize = 0x1_40ce_f520;

/// Where the manager has the identity of the character, and of the one that menus show.
const CHARACTER: usize = 0xd0;
const SHOWN: usize = 0xd8;
/// Whose saves the numbers are from.
const LISTED: usize = 0x30;
/// The numbers of the next save and the next autosave.
const NEXT: usize = 0x28;
const NEXT_AUTOSAVE: usize = 0x38;
/// Requests, and for how many frames they wait.
const REQUESTS: usize = 0x40;
const FRAMES: usize = 0x44;
const CHOSEN: usize = 0x48;

impl Loader {
    pub fn new() -> Self {
        let mut loader = Self {
            game: game(),
            manager: Memory::new(),
            player: Memory::new(),
            cell: Memory::new(),
            vats: Memory::new(),
            pip_boy: Memory::new(),
            menus: Memory::new(),
            main: Memory::new(),
            save: Memory::new(),
            originals: Vec::new(),
        };
        for (slot, function) in [
            (0x1_42c1_7568, find_first as *const c_void),
            (0x1_42c1_7168, find_next as *const c_void),
            (0x1_42c1_7570, succeed as *const c_void),
            (0x1_42c1_7160, succeed as *const c_void),
            (0x1_42c1_7130, delete as *const c_void),
            (0x1_42c1_7ab8, access as *const c_void),
            (0x1_42c1_7940, rename as *const c_void),
            (0x1_42c1_7520, succeed as *const c_void),
            (0x1_42c1_7518, succeed as *const c_void),
            (0x1_42c1_7970, whole_number as *const c_void),
            (0x1_42c1_7ab0, find_any as *const c_void),
            (0x1_42c1_7580, compare_times as *const c_void),
            (0x1_42c1_7510, no_ticks as *const c_void),
            (0x1_42c1_7548, take_apart as *const c_void),
        ] {
            // SAFETY: these are the slots for functions of Windows, which nothing else in this program fills.
            unsafe { loader.game.global::<*const c_void>(slot).write(function) };
        }
        for (address, function) in [
            // Two registrations for events.
            (0x1_40bb_8650, do_nothing as *const c_void),
            (0x1_40e9_6820, do_nothing as *const c_void),
            (0x1_40ce_9630, current_time as *const c_void),
            (0x1_40cd_a5d0, open as *const c_void),
            // `BGSSaveLoadFile::Open`, and what closes it.
            (0x1_40cd_a490, succeed as *const c_void),
            (0x1_40cd_a3c0, do_nothing as *const c_void),
            (0x1_40cd_ac00, find_time as *const c_void),
            (0x1_40cd_ad80, read_entry as *const c_void),
            (0x1_4040_bc60, player_name as *const c_void),
            (0x1_4040_f290, current_world as *const c_void),
            (0x1_40eb_06b0, difficulty as *const c_void),
            (0x1_4011_7d00, has_mods as *const c_void),
            (0x1_40d7_9e90, level as *const c_void),
            (0x1_41b1_2cf0, random as *const c_void),
            // `Actor::FadeIn`, the beginning and the end of saving, what is forgotten, the header, and the contents.
            (0x1_40d9_6fc0, do_nothing as *const c_void),
            (0x1_40cf_1e50, do_nothing as *const c_void),
            (0x1_40cf_1fa0, do_nothing as *const c_void),
            (0x1_40cd_d220, do_nothing as *const c_void),
            (0x1_40cf_2b00, do_nothing as *const c_void),
            (0x1_40cd_e4f0, do_nothing as *const c_void),
            // Two parts of loading around the whole, the header, the contents, and the end.
            (0x1_40ec_2130, same as *const c_void),
            (0x1_40ec_2180, do_nothing as *const c_void),
            (0x1_40cf_2c00, succeed as *const c_void),
            (0x1_40cd_e9f0, load_contents as *const c_void),
            (0x1_40cf_2330, do_nothing as *const c_void),
            // The question, the title of an add-on, and what frees the list of missing plugins.
            (0x1_412a_da60, ask as *const c_void),
            (0x1_4292_bcd0, no_ticks as *const c_void),
            (0x1_41b1_14b0, do_nothing as *const c_void),
            // Whoever wants to hear of saves, and a line in a log.
            (0x1_40a5_7850, same as *const c_void),
            (NOTIFY, do_nothing as *const c_void),
            (0x1_40d3_cbd0, do_nothing as *const c_void),
            (SAVING_ALLOWED, can_save as *const c_void),
            // A list of jobs, which has only one here.
            (0x1_41b5_03d0, add_loading as *const c_void),
            (0x1_41b5_0500, do_nothing as *const c_void),
            (0x1_41b5_0540, succeed as *const c_void),
            (0x1_41b5_0560, do_nothing as *const c_void),
        ] {
            loader.replace(address, function);
        }
        loader.make_player();
        for (place, object) in [
            (PLAYER, &loader.player),
            (0x1_458e_2a30, &loader.vats),
            (PIP_BOY, &loader.pip_boy),
            (0x1_458d_0898, &loader.menus),
            (0x1_45aa_4278, &loader.main),
            (0x1_45a7_3360, &loader.save),
        ] {
            // SAFETY: pointers to the only objects of their kinds, which live as long as the game is used here.
            unsafe { loader.game.global::<usize>(place).write(object.address()) };
        }
        /// `BSUtilities::pPersonalPath`, which has room for 260 bytes.
        const PERSONAL_PATH: usize = 0x1_45ed_b640;
        // SAFETY: a buffer that is large enough.
        unsafe { loader.game.global::<[u8; 4]>(PERSONAL_PATH).write(*b"P:\\\0") };

        let mut world = world();
        *world = World { main: loader.main.address(), ..World::default() };
        world.reset(0);
        drop(world);
        loader.forget();
        loader
    }

    /// Makes the game call something else until this loader is gone.
    pub fn replace(&mut self, address: usize, function: *const c_void) {
        // SAFETY: functions of the game have more bytes than this, and the stand-ins have their signatures.
        unsafe {
            self.originals.push((address, self.game.global::<[u8; 12]>(address).read()));
            self.game.replace(address, function);
        }
    }

    /// Lets a global of the game point to an object of ours, which has to live as long as the game uses it.
    pub fn point(&self, global: usize, object: usize) {
        // SAFETY: the test names globals that hold a pointer.
        unsafe { self.game.global::<usize>(global).write(object) };
    }

    /// Gives a function back that was replaced.
    pub fn restore(&mut self, address: usize) {
        while let Some(index) = self.originals.iter().rposition(|original| original.0 == address) {
            let (address, start) = self.originals.remove(index);
            // SAFETY: these are the bytes that were there.
            unsafe { self.game.global::<[u8; 12]>(address).write(start) };
        }
    }

    /// A player somewhere, whom nothing keeps from saving.
    fn make_player(&mut self) {
        /// Where the player has their cell, and a flag that stops the clock for the time played.
        const CELL: usize = 0xb8;
        const FLAGS: usize = 0xe02;
        *self.player = Memory([0; _]);
        *self.cell = Memory([0; _]);
        self.player.set(CELL, self.cell.address());
        self.player.set(FLAGS, 0x20u8);
    }

    /// Makes a new manager, which knows nothing about the folder.
    pub fn forget(&mut self) {
        self.manager = Memory::new();
        // SAFETY: the constructor of `BGSSaveLoadManager`, which needs less room than the object has.
        unsafe {
            self.game.global::<usize>(MANAGER).write(self.manager.address());
            self.game.function::<super::WithManager>(0x1_40ce_c640)(&raw const *self.manager);
        }
        world().manager = self.manager.address();
    }

    /// Says who is played. Without a number for the next save, the game looks for it.
    pub fn set_character(&self, character: CharacterId, next: u32) {
        let id = super::number_of(Some(character));
        for place in [CHARACTER, SHOWN, LISTED] {
            self.set(place, id);
        }
        for place in [NEXT, NEXT_AUTOSAVE] {
            self.set(place, next);
        }
    }

    fn set<T>(&self, place: usize, value: T) {
        // SAFETY: a field of the manager, which the game changes by a pointer too.
        unsafe { ((self.manager.address() + place) as *mut T).write(value) };
    }

    fn manager(&self) -> *const Memory {
        const TIME_PLAYED: usize = 0xc10;
        // SAFETY: a field of the player, as above.
        unsafe { ((self.player.address() + TIME_PLAYED) as *mut u64).write(world().play_time) };
        &raw const *self.manager
    }

    /// What the game reads from a name.
    pub fn parse(&self, name: &str) -> Parsed {
        const NUMBER: usize = 0x11c;
        const HAS_NUMBER: usize = 0x159;
        type Parse = unsafe extern "win64" fn(*const Memory, *const c_char);

        let (metadata, name) = (Memory::new(), super::text_for_game(name));
        // SAFETY: `SavefileMetadata::FillDataFromFileName` for an empty object, and then what frees it, and
        // `nsBGSSaveLoadManager::GetPlayerIDFromFileName`.
        unsafe {
            self.game.function::<Parse>(0x1_40cf_97d0)(&raw const *metadata, name.as_ptr());
            self.game.function::<super::WithManager>(0x1_40cf_8470)(&raw const *metadata);
            let character: unsafe extern "win64" fn(*const c_char) -> u64 = self.game.function(0x1_40cf_3860);
            Parsed {
                character: character(name.as_ptr()),
                number: metadata.get::<bool>(HAS_NUMBER).then(|| metadata.get(NUMBER)),
            }
        }
    }

    /// Whether a name is that of a manual save, an autosave, a quicksave or an exitsave.
    pub fn kinds(&self, name: &str) -> [bool; 4] {
        type Ask = unsafe extern "win64" fn(*const c_char) -> bool;
        type AskManager = unsafe extern "win64" fn(*const Memory, *const c_char) -> bool;
        let name = super::text_for_game(name);
        // SAFETY: functions that only look at the name.
        unsafe {
            let kinds = [0x1_40ce_fb30, 0x1_40ce_fb70, 0x1_40ce_fbf0, 0x1_40ce_fbb0]
                .map(|address| self.game.function::<Ask>(address)(name.as_ptr()));
            let is_custom = self.game.function::<AskManager>(0x1_40ce_fcc0)(self.manager(), name.as_ptr());
            assert_eq!(is_custom, kinds == [false; 4]);
            kinds
        }
    }

    /// The name for the next save.
    pub fn new_name(&self, kind: Kind) -> String {
        type MakeName = unsafe extern "win64" fn(*const Memory, *mut u8, bool, u32);
        let mut name = [0; 0x110];
        // SAFETY: the function writes up to 0x104 bytes.
        unsafe {
            self.game.function::<MakeName>(MAKE_FILE_NAME)(self.manager(), name.as_mut_ptr(), false, kind as u32);
        };
        CStr::from_bytes_until_nul(&name).unwrap().to_str().unwrap().to_owned()
    }

    /// The time played, as the header has it.
    pub fn play_time(&self) -> String {
        type Write = unsafe extern "win64" fn(*const Memory, *mut u8);
        let mut text = [0; 0x110];
        // SAFETY: the function writes up to 0x104 bytes.
        unsafe { self.game.function::<Write>(0x1_40ce_fd90)(self.manager(), text.as_mut_ptr()) };
        CStr::from_bytes_until_nul(&text).unwrap().to_str().unwrap().to_owned()
    }

    /// Lets the game list the saves of somebody, or of everybody for 0.
    fn entries(&self, character: u64) -> Vec<Entry> {
        const ITEMS: usize = 0x08;
        const COUNT: usize = 0x18;
        type List = unsafe extern "win64" fn(*const Memory, u64);
        // SAFETY: the function fills the list, whose items are pointers to entries.
        unsafe {
            self.game.function::<List>(0x1_40ce_eb90)(self.manager(), character);
            let count = self.field::<u32>(COUNT) as usize;
            let items = self.field::<*const *mut u8>(ITEMS);
            (0..count).rev().map(|index| Entry(items.add(index).read())).collect()
        }
    }

    /// A field of the manager, which the game may have changed.
    fn field<T: Copy>(&self, place: usize) -> T {
        // SAFETY: a field of the manager.
        unsafe { ((self.manager.address() + place) as *const T).read_volatile() }
    }

    /// The names of the saves, from the newest.
    pub fn list(&self, character: u64) -> Vec<String> {
        self.entries(character).iter().map(Entry::name).collect()
    }

    /// Everybody whom the game found when it listed all saves.
    pub fn characters(&self) -> Vec<(u64, String)> {
        #[repr(C)]
        struct Item {
            id: u64,
            name: usize,
            next: usize,
        }
        const ROOM: usize = 0x7c;
        const ITEMS: usize = 0x98;

        let (items, room) = (self.field::<*const Item>(ITEMS), self.field::<u32>(ROOM));
        if items.is_null() {
            return Vec::new();
        }
        let items = (0..room as usize).map(|index| {
            // SAFETY: the table has room for so many.
            unsafe { &*items.add(index) }
        });
        let text = |item: &Item| {
            // SAFETY: `BSFixedString::QString`, which gives text.
            unsafe {
                let text: unsafe extern "win64" fn(*const usize) -> *const u8 = self.game.function(0x1_41b4_1fe0);
                super::text_of_game(text(&raw const item.name))
            }
        };
        items.filter(|item| item.next != 0).map(|item| (item.id, text(item))).collect()
    }

    pub fn save(&self, kind: Kind) {
        let run = |address| {
            // SAFETY: both functions take the manager only.
            unsafe { self.game.function::<super::WithManager>(address)(self.manager()) };
        };
        match kind {
            Kind::Manual => self.save_named(ptr::null()),
            Kind::Autosave => run(0x1_40ce_e250),
            Kind::Quicksave => run(0x1_40ce_df20),
            Kind::Exitsave => {
                self.ask_for(0x4000);
                self.update();
            }
        }
    }

    /// Saves with a name that the player made up.
    ///
    /// The game only looks for the next number when it makes a name itself. Otherwise the save would have the number 0
    /// if it is the first since loading, and the next one would begin with 1 again.
    pub fn save_as(&self, name: &str) {
        self.new_name(Kind::Manual);
        self.save_named(super::text_for_game(name).as_ptr());
    }

    /// Saves with a name that the player made up, without this help.
    pub fn save_as_first(&self, name: &str) {
        self.save_named(super::text_for_game(name).as_ptr());
    }

    fn save_named(&self, name: *const c_char) {
        type Save = unsafe extern "win64" fn(*const Memory, *const c_char, i32, u32, bool) -> bool;
        // SAFETY: the signature of `BGSSaveLoadManager::SaveGame`.
        assert!(unsafe { self.game.function::<Save>(SAVE_GAME)(self.manager(), name, -1, 0, true) });
    }

    /// Calls a function for the entry of a save.
    fn with_entry(&self, name: &str, list: u64, address: usize) {
        let entry = self.entries(list).into_iter().find(|entry| entry.name() == name).expect("it is in the list");
        // SAFETY: both functions that the test uses take an entry only.
        unsafe { self.game.function::<unsafe extern "win64" fn(*mut u8)>(address)(entry.0) };
    }

    /// Saves over a save in the list of its character.
    pub fn save_over(&self, name: &str, character: u64) {
        self.with_entry(name, character, 0x1_40cd_a8d0);
    }

    pub fn delete(&self, name: &str) {
        self.with_entry(name, 0, 0x1_40cd_a9c0);
    }

    pub fn load(&self, name: &str) {
        self.load_asking(name, false, true);
    }

    pub fn load_asking(&self, name: &str, asks_about_mods: bool, ignores_missing: bool) {
        type Load = unsafe extern "win64" fn(*const Memory, *const c_char, i32, u32, bool, bool) -> bool;
        let name = super::text_for_game(name);
        // SAFETY: the signature of `BGSSaveLoadManager::DoLoadGame`.
        unsafe {
            let load: Load = self.game.function(0x1_40ce_d6f0);
            load(self.manager(), name.as_ptr(), -1, 0, asks_about_mods, ignores_missing);
        }
    }

    /// The save that the key for quick loading loads.
    pub fn quicksave(&self) -> Option<String> {
        type Load = unsafe extern "win64" fn(*const Memory) -> bool;
        world().loading = None;
        // SAFETY: `BGSSaveLoadManager::Quickload`. The job does nothing but to write down its file.
        unsafe { self.game.function::<Load>(0x1_40ce_e030)(self.manager()) };
        world().loading.take()
    }

    /// The save that would be loaded after the player died.
    pub fn last(&self) -> Option<String> {
        const LAST: usize = 0x60;
        let name: *const u8 = self.field(LAST);
        // SAFETY: the game has text there, or nothing.
        (!name.is_null()).then(|| unsafe { super::text_of_game(name) })
    }

    /// The player types a name.
    pub fn type_name(&self, name: &str) {
        type Hear = unsafe extern "win64" fn(*const Memory, *const (*const c_char, bool), *const c_void) -> u32;
        let event = (leak(name), true);
        // SAFETY: `BGSSaveLoadManager::ProcessEvent`. The event has the name, and whether it is a new one.
        unsafe { self.game.function::<Hear>(0x1_40cf_1c80)(self.manager(), &raw const event, super::NOTHING) };
    }

    /// Lets the game only write down what it would do about requests.
    pub fn only_write_down_actions(&mut self) {
        for (address, function) in [
            (0x1_40ce_e250, autosave as *const c_void),
            (0x1_40ce_df20, quicksave as *const c_void),
            (SAVE_GAME, save as *const c_void),
            (MAKE_FILE_NAME, no_name as *const c_void),
            (0x1_40d3_b5c0, leave as *const c_void),
            (0x1_40cf_1130, take_picture as *const c_void),
            (NOTIFY, tell as *const c_void),
            (0x1_40cf_0170, load_last as *const c_void),
            (0x1_40ce_e030, quickload as *const c_void),
            (0x1_40cd_a990, load_chosen as *const c_void),
            (0x1_41b5_03d0, add_job as *const c_void),
            (0x1_41b2_0ce0, succeed as *const c_void),
        ] {
            self.replace(address, function);
        }
    }

    /// Asks the game for something.
    pub fn request(&self, number: u32) {
        type Ask = unsafe extern "win64" fn(*const Memory, u32);
        // SAFETY: `BGSSaveLoadManager::QueueSaveLoadTask`.
        unsafe { self.game.function::<Ask>(0x1_40cf_1220)(self.manager(), number) };
    }

    /// Says what was asked for, without the game's own answer to that.
    pub fn ask_for(&self, number: u32) {
        self.set(REQUESTS, number);
    }

    /// A frame passes.
    pub fn update(&self) {
        // Somebody chose a save. Nothing looks at it here.
        self.set(CHOSEN, self.cell.address());
        // SAFETY: `BGSSaveLoadManager::UpdateQueuedTasks`.
        unsafe { self.game.function::<super::WithManager>(0x1_40cf_14c0)(self.manager()) };
        world().notice_leaving();
    }

    /// Lets the game find out itself whether saving is allowed.
    pub fn really_ask_for_obstacles(&mut self) {
        self.restore(SAVING_ALLOWED);
        for (address, function) in [
            (0x1_40eb_0450, answers::inside_of_borders as *const c_void),
            (0x1_4081_1870, answers::in_paired_animation as *const c_void),
            (0x1_40eb_1d80, answers::teleporting as *const c_void),
            (0x1_4042_d1e0, answers::has_power_armor as *const c_void),
            // The state of a power armor that somebody gets into, and the name of a menu.
            (0x1_4009_9c90, no_ticks as *const c_void),
            (0x1_4204_ba90, no_ticks as *const c_void),
            (0x1_4204_cc90, answers::has_message as *const c_void),
            (0x1_41b2_0ce0, answers::controls_on as *const c_void),
        ] {
            self.replace(address, function);
        }
    }

    /// In how many ways the game sees an obstacle.
    pub fn ways(obstacle: Obstacles) -> usize {
        match obstacle {
            Obstacles::NOWHERE | Obstacles::DEAD | Obstacles::INTERACTING => 2,
            Obstacles::PIPBOY_MOVING | Obstacles::LED_BY_GAME => 3,
            _ => 1,
        }
    }

    /// Whether the game allows to save, and to load, with one thing in the way.
    pub fn allows(&mut self, obstacle: Obstacles, way: usize) -> [bool; 2] {
        type Ask = unsafe extern "win64" fn(*const Memory) -> bool;
        self.make_player();
        for object in [&mut self.vats, &mut self.pip_boy, &mut self.menus] {
            **object = Memory([0; _]);
        }
        self.forget();
        world().obstacles = obstacle;
        // What neither side minds: the state of an animation in the middle of using something.
        self.player.set(0x134, 2u32 << 18);
        let mut player = self.player.address();
        match obstacle {
            Obstacles::NOWHERE if way == 0 => player = 0,
            Obstacles::NOWHERE => self.player.set(0xb8, 0usize),
            Obstacles::DEAD => self.player.set(0x130, (way as u32 + 1) << 17),
            Obstacles::FORBIDDEN_BY_SCRIPT => self.player.set(0xcf2, 1u8),
            Obstacles::VATS => self.vats.set(0x40, 1u32),
            Obstacles::MOUNTING => self.player.set(0x43c, 8u32),
            Obstacles::PIPBOY_MOVING => self.pip_boy.set([0x1c6, 0x1c7, 0x1a8][way], 1u8),
            Obstacles::LED_BY_GAME => {
                let (place, flag) = [(0xdfe, 1u8), (0xdfe, 2), (0xdfd, 0x80)][way];
                self.player.set(place, flag);
            }
            Obstacles::INTERACTING => self.player.set(0x134, [1u32, 3][way] << 18),
            Obstacles::BETWEEN_CELLS => self.cell.set(0x10, 0x10u32),
            Obstacles::MENU => self.menus.set(0x1f4, 1u32),
            Obstacles::SAVING => self.set(0x251, true),
            Obstacles::ABOUT_TO_SAVE => self.set(FRAMES, 1u32),
            _ => {}
        }
        // SAFETY: `IsSavingAllowed` and `IsLoadingAllowed`, which only look at the objects above.
        unsafe {
            self.game.global::<usize>(PLAYER).write(player);
            let allowed = [SAVING_ALLOWED, 0x1_40ce_e590]
                .map(|address| self.game.function::<Ask>(address)(&raw const *self.manager));
            self.game.global::<usize>(PLAYER).write(self.player.address());
            allowed
        }
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        while let Some((address, _)) = self.originals.last() {
            self.restore(*address);
        }
    }
}
