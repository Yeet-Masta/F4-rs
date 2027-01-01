//! Settings while the game runs: what the console and scripts do with them.

use std::{
    cell::RefCell,
    collections::HashSet,
    ffi::{c_char, c_void},
    fs,
    sync::OnceLock,
};

use f4_core::{random::Random, settings::Source};
use f4_oracle::game::{Game, game, text};
use f4_platform::settings::{
    SettingsFiles,
    current::{CurrentSettings, Value},
    ini::IniFile,
};
use proptest::prelude::*;

use super::{
    disk::{self, Entry, Folder},
    leak, pick,
};

/// A setting of the game.
#[derive(Clone, Copy)]
struct Setting {
    /// Where the game has it: its class, its value, its name.
    address: usize,
    source: Source,
    name: &'static str,
    /// The bits of the value, and where the name is, as they are when the game starts.
    at_start: [usize; 2],
}

impl Setting {
    /// The value that the game has now.
    fn value(&self, game: &Game) -> Value {
        // SAFETY: the setting's value, whose type is in the first letter of its name. A text ends with a zero byte.
        unsafe {
            let number = *game.global::<u32>(self.address + 8);
            match self.name.as_bytes()[0] {
                b'b' => Value::Bool(number & 0xff != 0),
                b'i' => Value::Integer(number.cast_signed()),
                b'u' => Value::Unsigned(number),
                b'f' => Value::Float(f32::from_bits(number)),
                b's' => Value::Text(text(*game.global(self.address + 8))),
                // The console makes such a color transparent, which nobody looks at.
                b'r' => Value::Color((number | 0xff).to_be_bytes()),
                letter => panic!("{} begins with {letter}", self.name),
            }
        }
    }
}

/// The settings in files that the console can change. The 11 with 8 bits and the text of a language are left out.
fn all_settings(game: &Game) -> &'static [Setting] {
    /// Where the game has its two lists of settings, and where the first entry is in one.
    const LISTS: [(usize, Source); 2] = [(0x1_45ed_b528, Source::Ini), (0x1_45b5_be58, Source::Preferences)];
    const FIRST: usize = 0x118;
    static ALL: OnceLock<Vec<Setting>> = OnceLock::new();

    ALL.get_or_init(|| {
        let mut all = Vec::new();
        for (list, source) in LISTS {
            // SAFETY: an entry is the place of a setting and that of the next entry. A setting has a class, a value of 8
            // bytes, and a name.
            unsafe {
                let mut entry = *game.global::<usize>(list) + FIRST;
                while entry != 0 {
                    let address = *game.global::<usize>(entry);
                    let name: &str = text(*game.global(address + 16)).leak();
                    all.push(Setting { address, source, name, at_start: *game.global(address + 8) });
                    entry = *game.global(entry + 8);
                }
            }
        }
        all.retain(|setting| {
            !setting.name.starts_with(['c', 'h'])
                && !setting.name.ends_with(":LANGUAGE")
                && setting.name != "sLanguage:General"
        });
        all
    })
}

thread_local! {
    /// What somebody types after the name of a command.
    static TYPED: RefCell<Vec<String>> = RefCell::default();
    /// What the console shows, and the errors of scripts.
    static LINES: RefCell<Vec<String>> = RefCell::default();
}

/// Stands for `Script::ParseParameters`, and gives both texts of [`TYPED`], or the only one.
unsafe extern "win64" fn parameters(
    _about: usize,
    _script: usize,
    _position: usize,
    _object: usize,
    _container: usize,
    _owner: usize,
    _locals: usize,
    first: *mut u8,
    second: *mut u8,
) -> bool {
    TYPED.with_borrow(|typed| {
        for (text, to) in typed.iter().zip([first, second]) {
            // SAFETY: the caller has room for 512 letters, and for as many texts as there are.
            unsafe {
                to.copy_from(text.as_ptr(), text.len());
                to.add(text.len()).write(0);
            }
        }
    });
    true
}

/// Stands for `ConsoleLog::PrintLine`, where a name and at most one number or text follow the format.
unsafe extern "win64" fn print_line(_log: usize, format: *const c_char, name: *const c_char, value: usize) {
    let mut line = [0_u8; 1200];
    // SAFETY: the formats of these commands have `%s` first, and then something that fits `value`. Numbers with a point are
    // in both kinds of registers on Windows, but only in the other ones on Linux.
    let line = unsafe {
        let format_text = text(format.cast());
        if format_text.contains("%.2f") {
            libc::snprintf(line.as_mut_ptr().cast(), line.len(), format, name, f64::from_bits(value as u64));
        } else {
            libc::snprintf(line.as_mut_ptr().cast(), line.len(), format, name, value);
        }
        text(line.as_ptr())
    };
    LINES.with_borrow_mut(|lines| lines.push(line));
}

/// Stands for what the machine for scripts does with an error, which has its text behind its class.
unsafe extern "win64" fn script_error(_machine: usize, error: *const *const u8, _stack: u32, _severity: u32) {
    // SAFETY: as above.
    let line = unsafe { text(*error.add(1)) };
    LINES.with_borrow_mut(|lines| lines.push(line));
}

fn prepare(game: &mut Game) {
    extern "win64" fn nothing() -> usize {
        0
    }
    /// Whether what a command does is shown, for each thread.
    const SHOWS_OUTPUT: usize = 0x830;
    const CAMERA: usize = 0x1_458c_eb28;

    super::disk::link(game);
    let functions = [
        (0x1_404e_37d0, parameters as *const c_void),
        (0x1_4126_2e90, print_line as _),
        // `PlayerCamera::ResetFOVToDefaults` and `QCameraEquals`, for two settings about its angle
        (0x1_4124_d260, nothing as _),
        (0x1_4124_e7f0, nothing as _),
    ];
    for (place, function) in functions {
        // SAFETY: the signatures are those of the functions, as far as they are used.
        unsafe { game.replace(place, function) };
    }
    // SAFETY: the variables have these types. The camera gets its angle written into it.
    unsafe {
        *game.thread_local(SHOWS_OUTPUT) = true;
        *game.global(CAMERA) = Box::leak(Box::new([0_u64; 0x40])).as_mut_ptr();
    }
}

/// Lets the game run a command of the console, and gives its lines and its number.
fn run_command(game: &Game, command: usize, typed: &[&str]) -> (Vec<String>, f32) {
    type Command = unsafe extern "win64" fn(usize, usize, usize, usize, usize, usize, *mut f32, *mut u32) -> bool;

    TYPED.set(typed.iter().map(|&text| text.to_owned()).collect());
    let (mut number, mut position) = (0.0, 0);
    // SAFETY: the signature that all commands have. What they do with their arguments is in `parameters`.
    let worked = unsafe { game.function::<Command>(command)(0, 0, 0, 0, 0, 0, &raw mut number, &raw mut position) };
    assert!(worked);
    (LINES.take(), number)
}

/// Lets a script change a setting, and gives the error.
fn run_script(game: &Game, name: &str, value: &Value) -> Vec<String> {
    const ERROR: usize = 0x1e0 / 8;
    type Set<T> = unsafe extern "win64" fn(*const *const usize, u32, usize, *const usize, T);

    let mut class = [0; ERROR + 1];
    class[ERROR] = script_error as *const () as usize;
    let machine = class.as_ptr();
    let fixed_text = |text: &str| {
        let mut made = 0;
        // SAFETY: the constructor of `BSFixedString` takes the place of the new text and its letters.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut usize, *const c_char) -> *mut usize>(0x1_41b4_1d40)(
                &raw mut made,
                leak(text),
            );
        }
        made
    };
    let name = fixed_text(name);
    // SAFETY: `Utility.SetINIBool` and so on take the machine, the number of a stack, nothing, a name and a value. In a
    // float, the value is the fifth argument, which is on the stack.
    unsafe {
        match value {
            Value::Bool(value) => {
                game.function::<Set<bool>>(0x1_4145_1f60)(&raw const machine, 0, 0, &raw const name, *value);
            }
            Value::Float(value) => {
                game.function::<Set<f32>>(0x1_4145_20a0)(&raw const machine, 0, 0, &raw const name, *value);
            }
            Value::Integer(value) => {
                game.function::<Set<i32>>(0x1_4145_21e0)(&raw const machine, 0, 0, &raw const name, *value);
            }
            Value::Text(value) => {
                let value = fixed_text(value);
                game.function::<Set<*const usize>>(0x1_4145_2320)(
                    &raw const machine,
                    0,
                    0,
                    &raw const name,
                    &raw const value,
                );
            }
            _ => unreachable!("scripts have no function for it"),
        }
    }
    LINES.take()
}

/// What somebody may type. Numbers that are too large for the type are left out: Linux, which converts them for the game
/// here, does something else with them than Windows.
const TYPED_VALUES: [&str; 20] = [
    "0",
    "1",
    "-1",
    "+7",
    "12abc",
    " 5",
    "x",
    "1.5",
    "-3.755e2",
    "2147483647",
    "-2147483648",
    "1e-7",
    "123456.789",
    "ff8000",
    "80ff8001",
    "FFFFFFFF",
    "0.005",
    "1.005",
    "true",
    "a text",
];

fn script_value(random: &mut Random) -> Value {
    match random.below(4) {
        0 => Value::Bool(random.below(2) == 0),
        1 => Value::Float(random.between(-100.0, 100.0)),
        2 => Value::Integer(random.number().cast_signed()),
        // The game has each text of scripts only once. So these are not among its own in other letters.
        _ => Value::Text(format!("script {}", pick(random, &TYPED_VALUES))),
    }
}

/// Files with new values for some settings.
fn made_up_files(random: &mut Random, some: &[Setting]) -> Vec<Entry> {
    let files = ["Fallout4.ini", "Fallout4Custom.ini", "Fallout4Prefs.ini"].map(|name| {
        let mut file = IniFile::default();
        for setting in some.iter().filter(|_| random.below(3) == 0).collect::<Vec<_>>() {
            let (name, section) = setting.name.split_once(':').unwrap_or((setting.name, "MAIN"));
            let value = match setting.name.as_bytes()[0] {
                b'b' => random.below(2).to_string(),
                b'f' => random.between(-10.0, 10.0).to_string(),
                b's' => pick(random, &TYPED_VALUES).to_owned(),
                b'r' => format!("{},{},{}", random.below(256), random.below(256), random.below(256)),
                _ => random.below(1000).to_string(),
            };
            file.set(section, name, &value);
        }
        Entry { path: name.into(), data: file.to_bytes(), second: 0 }
    });
    files.into_iter().filter(|_| random.below(5) > 0).collect()
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, cases: 40, ..ProptestConfig::default() })]

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_console_and_scripts_do_the_same(seed: u32) {
        const GET: usize = 0x1_404f_1d10;
        const SET: usize = 0x1_404f_1fa0;
        const REFRESH: usize = 0x1_4051_e470;
        const SAVE: usize = 0x1_4051_fb80;

        let random = &mut Random::new(seed);
        let mut game = game();
        prepare(&mut game);
        let all = all_settings(&game);
        let mut some: Vec<_> = (0..60).map(|_| pick(random, all)).collect();
        // There are only few colors.
        some.extend(all.iter().filter(|setting| setting.name.starts_with('r') || setting.name.contains("iDifficulty:")));
        let mut seen = HashSet::new();
        some.retain(|setting| seen.insert(setting.address));

        let folder = Folder::new(&[]);
        let mut ours = CurrentSettings::new(SettingsFiles::read(&folder.0).unwrap());
        for setting in &some {
            // SAFETY: the setting's value and name, as they are when the game starts.
            unsafe { *game.global(setting.address + 8) = setting.at_start };
            ours.declare(setting.source, setting.name, setting.value(&game));
            // Our side has read the files that are not there, which takes decimals from floats.
            if let Value::Float(value) = setting.value(&game) {
                // SAFETY: as above, for a float.
                unsafe { *game.global(setting.address + 8) = format!("{value:.6}").parse::<f32>().unwrap() };
            }
        }

        for _ in 0..100 {
            let setting = pick(random, &some);
            let name = match random.below(20) {
                0 => "iGone:Nowhere".to_owned(),
                1 => setting.name.to_ascii_uppercase(),
                2 => setting.name.split(':').next().unwrap().to_owned(),
                _ => setting.name.to_owned(),
            };
            match random.below(3) {
                0 => {
                    let (lines, number) = run_command(&game, GET, &[&name]);
                    let answer = ours.console_get(&name);
                    prop_assert_eq!(&lines, &[answer.line]);
                    prop_assert_eq!(answer.number.unwrap_or(0.0).to_bits(), number.to_bits(), "{:?}", lines);
                }
                1 => {
                    let value = pick(random, &TYPED_VALUES);
                    // The stand-in for the function that reads colors does not do what Microsoft says about numbers below
                    // 0, nor about those with more than 8 digits.
                    if setting.name.starts_with('r') && (value.len() > 8 || value.starts_with('-')) {
                        continue;
                    }
                    let (lines, _) = run_command(&game, SET, &[&name, value]);
                    prop_assert_eq!(ours.console_set(&name, value), lines, "{} {}", name, value);
                }
                _ => {
                    let value = script_value(random);
                    let lines = run_script(&game, &name, &value);
                    let error = ours.set(&name, value.clone()).err().map(|error| error.to_string());
                    // Texts of scripts are spelled as the first one that only differed in case.
                    let lower = |line: String| line.to_ascii_lowercase();
                    let [error, lines]: [Vec<_>; 2] =
                        [error.into_iter().map(lower).collect(), lines.into_iter().map(lower).collect()];
                    prop_assert_eq!(error, lines, "{} {:?}", name, value);
                }
            }
            prop_assert_eq!(ours.get(setting.name), Some(&setting.value(&game)), "{}", setting.name);
        }

        // The files are read again.
        let files = made_up_files(random, &some);
        disk::insert(&files);
        files.iter().for_each(|file| folder.write(file));
        let (lines, _) = run_command(&game, REFRESH, &[]);
        prop_assert_eq!(lines, ["The in-game settings have been refreshed from the Fallout4.INI file."]);
        ours.refresh().unwrap();
        for setting in &some {
            prop_assert_eq!(ours.get(setting.name), Some(&setting.value(&game)), "{}", setting.name);
        }

        // Both write them. The original has the wrong file for those that are no preferences.
        // SAFETY: the command does not use the arguments that it gets.
        let worked = unsafe { game.function::<unsafe extern "win64" fn() -> bool>(SAVE)() };
        prop_assert!(worked);
        let written = disk::take_written();
        ours.save().unwrap();
        let files = ["Fallout4.ini", "Fallout4Custom.ini", "Fallout4Prefs.ini"]
            .map(|name| IniFile::new(&fs::read(folder.0.join(name)).unwrap_or_default()));
        for setting in &some {
            let (name, section) = setting.name.split_once(':').unwrap_or((setting.name, "MAIN"));
            let theirs = written.iter().find(|line| line[1].eq_ignore_ascii_case(section) && line[2].eq_ignore_ascii_case(name));
            let [file, .., theirs] = theirs.unwrap();
            let (wrong, right) = match setting.source {
                Source::Preferences => ("FALLOUT4PREFS.INI", files[2].get(section, name)),
                // What was not changed is not written, but the original writes all of it.
                _ => ("FALLOUT4CUSTOM.INI", files[1].get(section, name).or_else(|| files[0].get(section, name))),
            };
            prop_assert_eq!(file, wrong);
            let Some(right) = right else { continue };
            let is_float = setting.name.starts_with('f');
            let is_same = if is_float {
                // A line that already gives the value stays as it is, with more decimals.
                (right.parse::<f32>().unwrap() - theirs.parse::<f32>().unwrap()).abs() <= 0.000_1
            } else {
                right.trim_end_matches(' ') == theirs.trim_end_matches(' ')
            };
            prop_assert!(is_same, "{}: {} and {}", setting.name, right, theirs);
        }
        let all_changed = some.iter().filter(|setting| setting.source == Source::Ini).count();
        prop_assert!(written.iter().filter(|line| line[0] == "FALLOUT4CUSTOM.INI").count() >= all_changed);
    }
}

/// The groups that the program declares have the same names, types and values as the game.
#[test]
#[ignore = "needs the game's executable"]
fn the_settings_at_the_start_match() {
    let game = game();
    game.settings::<super::load::WindowSettings>(0);
    game.settings::<super::load::AtStart>(0);
}
