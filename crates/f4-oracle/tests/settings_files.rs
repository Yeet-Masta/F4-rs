//! `f4_platform::settings` against the game, and against Wine.
//!
//! The game's own code starts up with made-up files: it finds them, reads all of its settings from them, and writes the
//! preferences. Windows is played by [`Windows`], which follows Microsoft's documentation. Whether it is right about
//! files with settings is a question for Wine, in the second test.

use std::{
    arch::naked_asm,
    collections::{HashMap, HashSet},
    env,
    ffi::{CStr, CString, c_char, c_int, c_void},
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicU32, AtomicUsize, Ordering},
    },
};

use f4_core::{
    random::Random,
    settings::{Settings, Source, Value},
};
use f4_oracle::game::{Game, game, text};
use f4_platform::settings::{SettingsFiles, ini::IniFile, prepare};
use proptest::prelude::*;

/// A setting of the game.
#[derive(Clone, Copy, Debug)]
struct Setting {
    /// Where the game has it: its class, its value, its name.
    address: usize,
    source: Source,
    name: &'static str,
    /// What the game has there when it starts: the bits of the value, and where the name is.
    at_start: [usize; 2],
}

impl Setting {
    fn section_and_name(&self) -> (&'static str, &'static str) {
        self.name.split_once(':').map_or(("MAIN", self.name), |(name, section)| (section, name))
    }

    fn letter(&self) -> u8 {
        self.name.as_bytes()[0]
    }

    /// The value in the game, for one that is no text.
    fn bits(&self, game: &Game) -> u32 {
        // SAFETY: the setting's value, which has 8 bytes.
        let bits = unsafe { *game.global::<u32>(self.address + 8) };
        match self.letter() {
            b'b' => u32::from(bits & 0xff != 0),
            b'c' => bits as u8 as i8 as u32,
            _ => bits,
        }
    }

    fn set_bits(&self, game: &Game, bits: u32) {
        // SAFETY: as above.
        unsafe { *game.global::<u32>(self.address + 8) = bits };
    }

    fn text(&self, game: &Game) -> String {
        // SAFETY: the value of such a setting is a text that ends with a zero byte.
        unsafe { text(*game.global(self.address + 8)) }
    }
}

/// The settings that the game reads from files, with the values that it has when it starts.
///
/// The game has 14 more. Each has the name of one of these, and the game adds only the first one of a name to its
/// collection. So no file changes the other, which is what `every_name_is_there_once` shows.
fn all_settings(game: &Game) -> &'static [Setting] {
    const COLLECTIONS: [(usize, Source); 2] = [(0x1_45ed_b528, Source::Ini), (0x1_45b5_be58, Source::Preferences)];
    static ALL: OnceLock<Vec<Setting>> = OnceLock::new();

    ALL.get_or_init(|| {
        let mut all = Vec::new();
        for (collection, source) in COLLECTIONS {
            // SAFETY: a collection has a list, whose entries are the place of a setting and that of the next entry.
            // A setting has a class, a value of 8 bytes, and a name.
            unsafe {
                let mut entry = *game.global::<usize>(collection) + 0x118;
                while entry != 0 {
                    let address = *game.global::<usize>(entry);
                    let name = text(*game.global(address + 16)).leak();
                    all.push(Setting { address, source, name, at_start: *game.global(address + 8) });
                    entry = *game.global(entry + 8);
                }
            }
        }
        // The list has the last one first.
        all.reverse();
        all
    })
}

/// The numbers among the game's settings, as a group of ours.
#[derive(Clone, Default)]
struct Numbers(Vec<(Setting, u32)>);

impl Settings for Numbers {
    fn visit(&mut self, visit: &mut dyn FnMut(Source, &'static str, Value<'_>)) {
        for (setting, bits) in &mut self.0 {
            match setting.letter() {
                b'b' => {
                    let mut value = *bits != 0;
                    visit(setting.source, setting.name, (&mut value).into());
                    *bits = value.into();
                }
                b'f' => {
                    let mut value = f32::from_bits(*bits);
                    visit(setting.source, setting.name, (&mut value).into());
                    *bits = value.to_bits();
                }
                b'u' => visit(setting.source, setting.name, bits.into()),
                b'i' | b'c' | b'h' => {
                    let mut value = bits.cast_signed();
                    visit(setting.source, setting.name, (&mut value).into());
                    *bits = value.cast_unsigned();
                }
                _ => {}
            }
        }
    }
}

/// What the game gets to see of Windows.
#[derive(Default)]
struct Windows {
    /// By name, in lower case.
    files: HashMap<String, Vec<u8>>,
    /// How much the game has read of the file that it has open.
    position: usize,
    /// What the game has written: file, section, name and value.
    written: Vec<[String; 4]>,
}

const DOCUMENTS: &str = r"C:\Documents";
const LOCAL: &str = r"C:\Local";
const PLUGINS: &str = r"c:\local\fallout4\plugins.txt";

fn windows() -> MutexGuard<'static, Windows> {
    static WINDOWS: OnceLock<Mutex<Windows>> = OnceLock::new();
    WINDOWS.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a file says about a name, by Microsoft's documentation of `GetPrivateProfileString`.
fn look_up(file: &[u8], section: &[u8], name: &[u8]) -> Option<Vec<u8>> {
    let mut lines = file.split(|&letter| letter == b'\r' || letter == b'\n').map(<[u8]>::trim_ascii);
    lines.find(|line| {
        let end = line.iter().rposition(|&letter| letter == b']');
        line.first() == Some(&b'[') && end.is_some_and(|end| line[1..end].trim_ascii().eq_ignore_ascii_case(section))
    })?;
    for line in lines {
        if line.first() == Some(&b'[') && line.contains(&b']') {
            return None;
        }
        let mut parts = line.splitn(2, |&letter| letter == b'=');
        if let (Some(found), Some(value)) = (parts.next(), parts.next())
            && found.trim_ascii().eq_ignore_ascii_case(name)
        {
            let value = value.trim_ascii();
            let quoted = value.len() > 1 && b"\"'".contains(&value[0]) && value.first() == value.last();
            return Some(if quoted { &value[1..value.len() - 1] } else { value }.to_vec());
        }
    }
    None
}

/// A text without a power of ten that has no number. In `1e`, the game's library finds 1, and newer ones of Linux nothing.
fn without_empty_power(text: &[u8]) -> &[u8] {
    let Some(end) = text.iter().position(|letter| letter.eq_ignore_ascii_case(&b'e')) else { return text };
    let power = &text[end + 1..];
    let power = power.strip_prefix(b"-").or(power.strip_prefix(b"+")).unwrap_or(power);
    if power.first().is_some_and(u8::is_ascii_digit) { text } else { &text[..end] }
}

/// The number in a text, as `GetPrivateProfileInt` gives it.
fn whole_number(text: &[u8]) -> u32 {
    let text = String::from_utf8_lossy(text);
    let text = text.trim_start();
    let (sign, digits) = match text.split_at_checked(1) {
        Some(("-", rest)) => (-1, rest),
        Some(("+", rest)) => (1, rest),
        _ => (1, text),
    };
    let (base, digits) = match digits.split_at_checked(2) {
        Some(("0x", rest)) => (16, rest),
        Some(("0o", rest)) => (8, rest),
        Some(("0b", rest)) => (2, rest),
        _ => (10, digits),
    };
    let end = digits.find(|letter: char| !letter.is_digit(base)).unwrap_or(digits.len());
    (sign * i128::from_str_radix(&digits[..end], base).unwrap_or(0)) as u32
}

// SAFETY of all stand-ins: the signatures are Microsoft's, and the game vouches for its arguments: texts end with a zero
// byte, and buffers are as large as it says.
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
mod stand_ins {
    use super::*;

    unsafe fn lower(name: *const c_char) -> String {
        unsafe { text(name.cast()) }.to_ascii_lowercase()
    }

    unsafe fn bytes<'a>(text: *const c_char) -> &'a [u8] {
        unsafe { CStr::from_ptr(text) }.to_bytes()
    }

    unsafe fn answer(to: *mut u8, room: usize, text: &[u8]) -> u32 {
        let length = text.len().min(room - 1);
        unsafe {
            to.copy_from_nonoverlapping(text.as_ptr(), length);
            *to.add(length) = 0;
        }
        length as u32
    }

    pub unsafe extern "win64" fn get_text(
        section: *const c_char,
        name: *const c_char,
        default: *const c_char,
        to: *mut u8,
        room: u32,
        file: *const c_char,
    ) -> u32 {
        unsafe {
            let windows = windows();
            let found = windows.files.get(&lower(file)).and_then(|file| look_up(file, bytes(section), bytes(name)));
            let found = found.unwrap_or_else(|| {
                let default = bytes(default);
                let end = default.iter().rposition(|&letter| letter != b' ').map_or(0, |last| last + 1);
                default[..end].to_vec()
            });
            answer(to, room as usize, &found)
        }
    }

    pub unsafe extern "win64" fn get_number(
        section: *const c_char,
        name: *const c_char,
        default: u32,
        file: *const c_char,
    ) -> u32 {
        let windows = windows();
        let found =
            unsafe { windows.files.get(&lower(file)).and_then(|file| look_up(file, bytes(section), bytes(name))) };
        found.filter(|text| !text.is_empty()).map_or(default, |text| whole_number(&text))
    }

    pub unsafe extern "win64" fn write_text(
        section: *const c_char,
        name: *const c_char,
        value: *const c_char,
        file: *const c_char,
    ) -> c_int {
        let written = unsafe { [lower(file), text(section.cast()), text(name.cast()), text(value.cast())] };
        windows().written.push(written);
        1
    }

    /// Reads one number, or several whole ones. Unlike Microsoft's, that of Linux knows `inf`, `nan` and `0x`.
    pub unsafe extern "win64" fn scan(
        from: *const c_char,
        format: *const c_char,
        a: *mut c_void,
        b: *mut c_void,
        c: *mut c_void,
        d: *mut c_void,
    ) -> c_int {
        unsafe {
            if bytes(format) != b"%f" {
                return libc::sscanf(from, format, a, b, c, d);
            }
            let number = bytes(from).trim_ascii_start();
            let number = number.strip_prefix(b"-").or(number.strip_prefix(b"+")).unwrap_or(number);
            if number.starts_with(b"0x") || number.starts_with(b"0X") {
                *a.cast::<f32>() = if bytes(from).contains(&b'-') { -0.0 } else { 0.0 };
                return 1;
            }
            if number.first().is_some_and(u8::is_ascii_alphabetic) {
                return 0;
            }
            let text = CString::new(without_empty_power(bytes(from))).unwrap();
            libc::sscanf(text.as_ptr(), format, a)
        }
    }

    pub unsafe extern "win64" fn folder(
        _window: usize,
        folder: c_int,
        _user: usize,
        _flags: u32,
        to: *mut u8,
    ) -> c_int {
        let path = match folder {
            5 => DOCUMENTS,
            28 => LOCAL,
            _ => return -1,
        };
        unsafe { answer(to, 260, path.as_bytes()) };
        0
    }

    pub unsafe extern "win64" fn make_folder(_path: *const c_char, _security: usize) -> c_int {
        1
    }

    pub unsafe extern "win64" fn access(path: *const c_char, _mode: c_int) -> c_int {
        let path = unsafe { lower(path) };
        if windows().files.contains_key(&path) { 0 } else { -1 }
    }

    pub unsafe extern "win64" fn copy(from: *const c_char, to: *const c_char, _keep: c_int) -> c_int {
        let (from, to) = unsafe { (lower(from), lower(to)) };
        let mut windows = windows();
        let Some(data) = windows.files.get(&from).cloned() else { return 0 };
        windows.files.insert(to, data);
        1
    }

    pub unsafe extern "win64" fn open(file: *mut usize, path: *const c_char, _mode: *const c_char) -> c_int {
        let mut windows = windows();
        windows.position = 0;
        let is_there = unsafe { lower(path) } == PLUGINS && windows.files.contains_key(PLUGINS);
        unsafe { *file = is_there.into() };
        if is_there { 0 } else { 2 }
    }

    /// Files are open as text: the two letters that end a line of Windows are one.
    pub unsafe extern "win64" fn read_line(to: *mut u8, room: c_int, _file: usize) -> *mut u8 {
        let mut windows = windows();
        let file = String::from_utf8_lossy(&windows.files[PLUGINS]).replace("\r\n", "\n");
        let Some(line) = file[windows.position..].split_inclusive('\n').next() else { return std::ptr::null_mut() };
        windows.position += line.len();
        unsafe { answer(to, room as usize, line.as_bytes()) };
        to
    }

    pub unsafe extern "win64" fn close(_file: usize) -> c_int {
        0
    }
}

/// Gives the game our stand-ins, by the places in its table of imports.
fn link(game: &Game) {
    let functions: [(usize, *const c_void); 11] = [
        (0x1_42c1_7308, stand_ins::get_text as *const c_void),
        (0x1_42c1_7310, stand_ins::get_number as *const c_void),
        (0x1_42c1_7190, stand_ins::write_text as *const c_void),
        (0x1_42c1_79e0, stand_ins::scan as *const c_void),
        (0x1_42c1_80c0, stand_ins::folder as *const c_void),
        (0x1_42c1_7160, stand_ins::make_folder as *const c_void),
        (0x1_42c1_7ab8, stand_ins::access as *const c_void),
        (0x1_42c1_7198, stand_ins::copy as *const c_void),
        (0x1_42c1_7fe8, stand_ins::open as *const c_void),
        (0x1_42c1_8000, stand_ins::read_line as *const c_void),
        (0x1_42c1_8008, stand_ins::close as *const c_void),
    ];
    for (place, function) in functions {
        // SAFETY: the place holds a pointer to a function with this signature.
        unsafe { *game.global(place) = function };
    }
}

/// How large the part of the stack is that `read_settings` makes for the game.
const FRAME: usize = 0x178;
static STACK: AtomicUsize = AtomicUsize::new(0);

/// Jumps into the middle of `Main::StartUp`, where it begins to read files with settings. What it has before and after
/// that needs the whole game. `path` is that of `Fallout4.ini`, and `variables` are those of the thread.
#[unsafe(naked)]
unsafe extern "win64" fn read_settings(path: *const u8, variables: *const u8) {
    naked_asm!(
        "push rbx", "push rbp", "push rdi", "push rsi", "push r12", "push r13", "push r14", "push r15",
        "sub rsp, {frame}",
        "mov [rip + {stack}], rsp",
        // The function keeps the path in its part of the stack.
        "mov rsi, rcx",
        "lea rdi, [rsp + 0x40]",
        "mov ecx, 260",
        "rep movsb",
        "mov rdi, rdx",
        "mov r14d, 0x9c0",
        "mov rax, 0x140d36268",
        "jmp rax",
        frame = const FRAME,
        stack = sym STACK,
    )
}

/// Stands in for the first function that is called after the settings are read, and returns from [`read_settings`].
#[unsafe(naked)]
unsafe extern "win64" fn settings_are_read() {
    naked_asm!(
        "mov rsp, [rip + {stack}]",
        "add rsp, {frame}",
        "pop r15", "pop r14", "pop r13", "pop r12", "pop rsi", "pop rdi", "pop rbp", "pop rbx",
        "ret",
        frame = const FRAME,
        stack = sym STACK,
    )
}

/// Lets the game find and read its files, beginning with the values that it has without any.
fn start(game: &mut Game) {
    const PICK_FILE: usize = 0x1_40d3_ec60;
    const AFTER_SETTINGS: usize = 0x1_4148_13f0;

    for setting in all_settings(game) {
        // SAFETY: the setting's value and name.
        unsafe { *game.global(setting.address + 8) = setting.at_start };
    }
    let mut path = [0; 260];
    // SAFETY: the signature of `Main::PickIniFile`, and what the two functions above say.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut u8)>(PICK_FILE)(path.as_mut_ptr());
        game.with_replaced(AFTER_SETTINGS, settings_are_read as *const c_void, |game| {
            read_settings(path.as_ptr(), game.thread_local(0));
        });
    }
}

/// Lets the game write its preferences, as it does when it ends.
fn write_preferences(game: &Game) {
    const WRITE_TO_FILE: usize = 0x1_4055_1a40;
    const PREFERENCES: usize = 0x1_45b5_be58;
    // SAFETY: the signature of `SettingCollection::WriteSettingsToFile`, and its collection, which begins with its class
    // and the name of its file.
    unsafe {
        let collection = *game.global::<*const u8>(PREFERENCES);
        let write = game.function::<unsafe extern "win64" fn(*const u8, *const u8) -> bool>(WRITE_TO_FILE);
        assert!(write(collection, collection.add(8)));
    }
}

fn pick<T: Copy>(random: &mut Random, items: &[T]) -> T {
    items[random.below(items.len() as u32) as usize]
}

/// Something that can stand behind the name of a setting with this first letter.
fn made_up_value(random: &mut Random, letter: u8) -> String {
    const NUMBERS: [&str; 30] = [
        "0",
        "1",
        "-1",
        "+7",
        "12 ; note",
        "12;note",
        "0x1f",
        "0X1f",
        "-0x10",
        "0b11",
        "0o17",
        "010",
        "4294967295",
        "4294967296",
        "-2147483649",
        "99999999999",
        "200",
        "300",
        "1.5",
        "-.5",
        "5.",
        ".",
        "1e3",
        "1e",
        "0.12345678",
        "1,5",
        "1e-7",
        "1e40",
        "123456.789",
        "16777217.5",
    ];
    const WORDS: [&str; 14] =
        ["", "true", "abc", "-", "--5", "- 5", "inf", "nan", "a=b", "a b", "de", "a ; b", "[x]", "\" x \""];
    let value = match letter {
        // With too few numbers, the game takes what is on its stack.
        b'r' => pick(random, &["1,2,3", "300, -1,+2", "1,2,3,4", "4294967296,0,255 ; note", ""]).to_owned(),
        b's' if random.below(8) == 0 => "long ".repeat(250),
        b's' => pick(random, &WORDS).to_owned(),
        _ if random.below(5) == 0 => pick(random, &WORDS).to_owned(),
        _ if random.below(3) == 0 => random.between(-1000.0, 1000.0).to_string(),
        _ => pick(random, &NUMBERS).to_owned(),
    };
    match random.below(8) {
        0 => format!("\"{value}\""),
        1 => format!("'{value}'"),
        2 if letter != b'r' => format!("\"{value}"),
        _ => value,
    }
}

/// A file that has some of the settings, and lines that mean nothing.
fn made_up_file(random: &mut Random, settings: &[Setting]) -> Vec<u8> {
    let end = pick(random, &["\r\n", "\n", "\r"]);
    let mut file = String::new();
    let mut add = |line: &str| {
        file.push_str(line);
        file.push_str(end);
    };
    let mut last = "";
    for setting in settings {
        let (section, name) = setting.section_and_name();
        if random.below(3) == 0 {
            continue;
        }
        // Sometimes a name is in the wrong section, and some sections begin twice.
        if section != last && random.below(20) > 0 || random.below(20) == 0 {
            let blanks = pick(random, &["", "", " ", "\t"]);
            let note = pick(random, &["", "", " ; note", "x=1"]);
            let section = if random.below(4) == 0 { section.to_ascii_lowercase() } else { section.to_owned() };
            add(&format!("{blanks}[{blanks}{section}{blanks}]{note}"));
            last = setting.section_and_name().0;
        }
        for _ in 0..=random.below(5) / 4 {
            let name = if random.below(4) == 0 { name.to_ascii_uppercase() } else { name.to_owned() };
            let [before, middle, behind] = [(); 3].map(|()| pick(random, &["", "", "", " ", "\t "]));
            let value = made_up_value(random, setting.letter());
            // The game has little room for the name of a language.
            let value = if setting.name.starts_with("sLanguage") { value.chars().take(20).collect() } else { value };
            add(&format!("{before}{name}{middle}={behind}{value}{middle}"));
        }
        if random.below(4) == 0 {
            add(pick(random, &["", "; note", ";[Display]", "nothing", "[broken", "= 5", " ", "#a=1"]));
        }
    }
    file.into_bytes()
}

/// A folder for one test, which is deleted at the end.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let folder = env::temp_dir().join(format!("f4-settings-files-{}-{number}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn write(&self, name: &str, data: &[u8]) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // It is only in the way if this fails.
        _ = fs::remove_dir_all(&self.0);
    }
}

/// Settings for one try, of which some are always there, in the order of their sections.
fn some_settings(random: &mut Random, all: &[Setting]) -> Vec<Setting> {
    let mut some: Vec<_> = (0..40).map(|_| pick(random, all)).collect();
    let preferences: Vec<_> = all.iter().filter(|setting| setting.source == Source::Preferences).copied().collect();
    some.extend((0..15).map(|_| pick(random, &preferences)));
    let always = |setting: &&Setting| {
        setting.name.ends_with(":LANGUAGE") || setting.name == "sLanguage:General" || b"rch".contains(&setting.letter())
    };
    some.extend(all.iter().filter(always));
    some.sort_by_key(|setting| setting.section_and_name());
    some
}

/// Puts a file in front of the game and of our own code.
fn place(folder: &Folder, ours: &str, theirs: &str, data: Vec<u8>) {
    folder.write(ours, &data);
    windows().files.insert(theirs.to_owned(), data);
}

/// 60 tries, or as many as `PROPTEST_CASES` says. Each reads all settings of the game from five files.
fn some_cases() -> ProptestConfig {
    let config = ProptestConfig { failure_persistence: None, ..ProptestConfig::default() };
    if env::var_os("PROPTEST_CASES").is_some() { config } else { ProptestConfig { cases: 60, ..config } }
}

proptest! {
    #![proptest_config(some_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_game_reads_and_writes_the_same(seed: u32) {
        const LANGUAGE: &str = "[de]\nsFailureMessage=kaputt\n[abc]\nsFailureMessage=broken\n";
        let mut game = game();
        link(&game);
        let all = all_settings(&game);
        let random = &mut Random::new(seed);
        let some = some_settings(random, all);

        *windows() = Windows::default();
        let folder = Folder::new();
        for (ours, theirs) in [
            ("game/Fallout4_Default.ini", r"fallout4_default.ini"),
            ("player/Fallout4.ini", r"c:\documents\my games\fallout4\fallout4.ini"),
            ("player/Fallout4Custom.ini", r"c:\documents\my games\fallout4\fallout4custom.ini"),
            ("player/Fallout4Prefs.ini", r"c:\documents\my games\fallout4\fallout4prefs.ini"),
            ("game/Data/One.ini", r"data\one.ini"),
            ("game/Data/Two.esp.ini", r"data\two.esp.ini"),
            ("game/Data/Two.ini", r"data\two.ini"),
            ("game/Data/Off.ini", r"data\off.ini"),
        ] {
            if random.below(4) > 0 {
                let file = [made_up_file(random, &some), LANGUAGE.into()].concat();
                place(&folder, ours, theirs, file);
            }
        }
        let plugins = pick(random, &[
            "# *Off.esp\r\n*One.esp\r\nOff.esp\r\n*Two.esp.esm\r\n",
            "*two.ESL\n\n*Gone.esp\n*ONE.esm\n*Two.esl",
            "*One.esl\n*Two.esp\n*one.ESL\n*Off\n",
        ]);
        place(&folder, "local/Plugins.txt", PLUGINS, plugins.into());

        start(&mut game);
        let [main, player] = ["game", "player"].map(|name| folder.0.join(name));
        prepare(&main, &player).unwrap();
        let mut ours = SettingsFiles::read(&player).unwrap();
        ours.add_plugins(&main.join("Data"), plugins).unwrap();

        let (texts, others): (Vec<&Setting>, Vec<&Setting>) = all.iter().partition(|setting| setting.letter() == b's');
        let (colors, numbers): (Vec<&Setting>, Vec<&Setting>) =
            others.into_iter().partition(|setting: &&Setting| setting.letter() == b'r');
        for setting in texts {
            // SAFETY: the text that the game begins with.
            let default = unsafe { text(setting.at_start[0] as *const u8) };
            prop_assert_eq!(ours.text(setting.source, setting.name, &default), setting.text(&game), "{}", setting.name);
        }
        for setting in colors {
            let default = (setting.at_start[0] as u32).to_be_bytes();
            let color = ours.color(setting.source, setting.name, default);
            prop_assert_eq!(color, setting.bits(&game).to_be_bytes(), "{}", setting.name);
        }
        let mut group = Numbers(numbers.iter().map(|&&setting| (setting, setting.at_start[0] as u32)).collect());
        ours.apply(&mut group);
        for (setting, bits) in &group.0 {
            prop_assert_eq!(*bits, setting.bits(&game), "{}", setting.name);
        }
        prop_assert_eq!(windows().written.len(), 0);

        check_writing(&game, random, &mut ours, group, &player)?;
    }
}

/// Of two settings with the same name, files change only the one that the game made first. So groups of ours must not
/// have the other.
#[test]
#[ignore = "needs the game's executable"]
fn every_name_is_there_once() {
    const FIRST: usize = 0x1_438a_a340;
    const SECOND: usize = 0x1_438a_a358;

    let game = game();
    let all = all_settings(&game);
    let names: HashSet<_> = all.iter().map(|setting| (setting.source, setting.name.to_ascii_lowercase())).collect();
    assert_eq!((names.len(), all.len()), (2348, 2348));
    let names = [FIRST, SECOND].map(|address| {
        // SAFETY: both are settings.
        unsafe { text(*game.global(address + 16)) }
    });
    assert_eq!(names, ["fMaxDistanceMoved:Pathfinding"; 2]);
    assert!(all.iter().any(|setting| setting.address == FIRST));
    assert!(!all.iter().any(|setting| setting.address == SECOND));
}

/// Changes some preferences, and lets both write them.
fn check_writing(
    game: &Game,
    random: &mut Random,
    ours: &mut SettingsFiles,
    mut group: Numbers,
    player: &Path,
) -> Result<(), TestCaseError> {
    group.0.retain(|(setting, _)| setting.source == Source::Preferences);
    for (setting, bits) in &mut group.0 {
        if random.below(3) == 0 {
            *bits = match setting.letter() {
                b'b' => 1 - *bits,
                b'f' => random.between(-100.0, 100.0).to_bits(),
                _ => pick(random, &[0, 1, 2048, 0x7fff_ffff, 0x8000_0000, 0xffff_ffff]),
            };
            setting.set_bits(game, *bits);
        }
    }
    let read = || fs::read(player.join("Fallout4Prefs.ini")).map(|data| IniFile::new(&data)).unwrap_or_default();
    let before = read();
    write_preferences(game);
    ours.save(group.clone()).unwrap();
    let after = read();
    let written = std::mem::take(&mut windows().written);
    prop_assert!(written.iter().all(|[file, ..]| file == r"c:\documents\my games\fallout4\fallout4prefs.ini"));
    let written: HashMap<_, _> =
        written.iter().map(|[_, section, name, value]| ((&**section, &**name), &**value)).collect();
    // All numbers, and one text.
    prop_assert_eq!(group.0.len() + 1, written.len());
    for (setting, bits) in &group.0 {
        let (section, name) = setting.section_and_name();
        let text = after.get(section, name);
        if text.as_deref() != Some(written[&(section, name)]) {
            // We leave a line alone that gives the same value.
            prop_assert_eq!(&text, &before.get(section, name), "{}", setting.name);
            let mut again = Numbers(vec![(*setting, 1)]);
            ours.apply(&mut again);
            prop_assert_eq!(again.0[0].1, *bits, "{}", setting.name);
        }
    }
    Ok(())
}

/// A question for the program in `windows/read_settings.rs`.
fn question(file: usize, section: &str, name: &str, value: &str) -> Vec<u8> {
    CString::new(format!(".\\{file}.ini"))
        .unwrap()
        .into_bytes_with_nul()
        .into_iter()
        .chain([section, name, value].into_iter().flat_map(|text| text.bytes().chain([0])))
        .collect()
}

/// Builds the program in `windows/read_settings.rs`, which needs no library of Microsoft.
fn build_program(folder: &Path) {
    let sysroot = Command::new("rustc").args(["--print", "sysroot"]).output().unwrap().stdout;
    let sysroot = PathBuf::from(String::from_utf8(sysroot).unwrap().trim());
    let linker = sysroot.join("lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld");
    // The program needs no library of C, but Rust asks for one.
    fs::write(folder.join("msvcrt.lib"), "!<arch>\n").unwrap();
    // The folder is outside of the repository, where `rustc` can be another version.
    let built = Command::new(sysroot.join("bin/rustc"))
        .args(["--edition=2024", "--target=x86_64-pc-windows-msvc", "-O", "-Cpanic=abort", "-Clinker-flavor=lld-link"])
        .arg(format!("-Clinker={}", linker.display()))
        .args(["-Clink-arg=/libpath:.", "-Clink-arg=/entry:start", "-Clink-arg=/subsystem:console", "-oask.exe"])
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/windows/read_settings.rs"))
        .current_dir(folder)
        .status();
    assert!(built.unwrap().success());
}

/// Lets Wine answer questions: the text, and the whole number.
fn ask_wine(folder: &Path, questions: &[u8]) -> Vec<(Vec<u8>, u32)> {
    fs::write(folder.join("questions"), questions).unwrap();
    let wine =
        ["/usr/lib/wine/wine64", "wine"].into_iter().find(|path| !path.contains('/') || Path::new(path).exists());
    let ran = Command::new(wine.unwrap())
        .arg("ask.exe")
        .current_dir(folder)
        // Wine does not start with some of the variables of a build machine.
        .env_clear()
        .env("PATH", env::var_os("PATH").unwrap())
        .env("HOME", folder)
        .env("WINEPREFIX", Path::new(env!("CARGO_TARGET_TMPDIR")).join("settings-prefix"))
        .env("WINEDEBUG", "-all")
        .env("WINEDLLOVERRIDES", "mscoree,mshtml=")
        .status();
    assert!(ran.unwrap().success());
    let answers = fs::read(folder.join("answers")).unwrap();
    let mut rest = &answers[..];
    let mut read = Vec::new();
    while let Some(end) = rest.iter().position(|&letter| letter == 0) {
        let (number, others) = rest[end + 1..].split_first_chunk().unwrap();
        read.push((rest[..end].to_vec(), u32::from_le_bytes(*number)));
        rest = others;
    }
    read
}

/// Wine has its own functions for such files, which Proton gives to the game.
#[test]
#[ignore = "needs wine"]
fn wine_reads_and_writes_the_same() {
    const FILES: usize = 400;
    const NAMES: [&str; 12] = [
        "iCount:One",
        "fSpeed:One",
        "sText:One",
        "bOn:One",
        "iSize W:Two",
        "fSpeed:Two",
        "sText:Two",
        "rColor:Two",
        "uSize",
        "sText",
        "sOther:Three",
        "iCount:Three",
    ];
    let settings = NAMES.map(|name| Setting { address: 0, source: Source::Ini, name, at_start: [0; 2] });
    let random = &mut Random::new(1);
    let folder = Folder::new();
    build_program(&folder.0);

    let mut questions = Vec::new();
    let mut files = Vec::new();
    for number in 0..FILES {
        let file = made_up_file(random, &settings);
        folder.write(&format!("{number}.ini"), &file);
        for setting in &settings {
            let (section, name) = setting.section_and_name();
            questions.extend(question(number, section, name, ""));
        }
        files.push(file);
    }
    let mut answers = ask_wine(&folder.0, &questions).into_iter();
    let mut found = 0;
    for file in &files {
        let ours = IniFile::new(file);
        for setting in &settings {
            let (section, name) = setting.section_and_name();
            let (text, number) = answers.next().unwrap();
            let about = || format!("{} in {:?}", setting.name, String::from_utf8_lossy(file));
            let stand_in = look_up(file, section.as_bytes(), name.as_bytes());
            assert_eq!(ours.get(section, name).as_deref().map(str::as_bytes), stand_in.as_deref(), "{}", about());
            let Some(mut expected) = stand_in else {
                assert_eq!((&text[..], number), (&b"missing"[..], 77), "{}", about());
                continue;
            };
            found += 1;
            let whole = if expected.is_empty() { 77 } else { whole_number(&expected) };
            expected.truncate(1023);
            assert_eq!(
                (String::from_utf8_lossy(&text), number),
                (String::from_utf8_lossy(&expected), whole),
                "{}",
                about()
            );
        }
    }
    println!("{found} of {} names have a value", FILES * NAMES.len());
    assert!(found > FILES * 3);
    assert!(answers.next().is_none());

    // Wine changes one copy of each file, and we another. Then each reads what the other wrote.
    let mut questions = Vec::new();
    let mut changed = Vec::new();
    for (number, file) in files.iter().enumerate() {
        let (section, name) = pick(random, &settings).section_and_name();
        let value = pick(random, &["1", "0.5000", "a b", "-3"]);
        questions.extend(question(number, section, name, value));
        let mut ours = IniFile::new(file);
        ours.set(section, name, value);
        folder.write(&format!("{}.ini", number + FILES), &ours.to_bytes());
        changed.push((section, name, value));
    }
    for number in FILES..2 * FILES {
        for setting in &settings {
            let (section, name) = setting.section_and_name();
            questions.extend(question(number, section, name, ""));
        }
    }
    let mut answers = ask_wine(&folder.0, &questions).into_iter();
    for (number, (section, name, value)) in changed.into_iter().enumerate() {
        let theirs = IniFile::new(&fs::read(folder.0.join(format!("{number}.ini"))).unwrap());
        assert_eq!(theirs.get(section, name).as_deref(), Some(value));
        for setting in &settings {
            let (section, name) = setting.section_and_name();
            let mut expected = theirs.get(section, name).map_or(b"missing".to_vec(), |text| text.as_bytes().to_vec());
            expected.truncate(1023);
            let (text, _) = answers.next().unwrap();
            assert_eq!(
                String::from_utf8_lossy(&text),
                String::from_utf8_lossy(&expected),
                "{}, file {number}",
                setting.name
            );
        }
    }
}
