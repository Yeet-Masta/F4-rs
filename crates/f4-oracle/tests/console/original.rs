//! The console of the game: compiles lines with the game's own compiler, and runs them.

use std::{
    collections::BTreeMap,
    ffi::{CStr, c_char, c_int, c_void},
    ptr,
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_formats::plugin::Tag;
use f4_oracle::game::{Game, game, text};

use crate::world::{self, FORMS, Log, World};

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:expr, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with what the original's callers pass, and the objects are the game's own.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}

/// Where the tables of commands are, as the code that looks through them has it, and how many there are.
const SCRIPT_COMMANDS: (usize, usize) = (0x1_436f_6dd0, 818);
const BLOCKS: (usize, usize) = (0x1_436f_5d90, 36);
const CONSOLE_COMMANDS: (usize, usize) = (0x1_4370_6dc0, 521);
/// The size of one of them, and where it has the function that carries it out.
const COMMAND_SIZE: usize = 0x50;
const CARRY_OUT: usize = 0x30;
/// The code of commands that do nothing, and of those that only fail.
const EMPTY: [[u8; 3]; 2] = [[0xb0, 0x01, 0xc3], [0x32, 0xc0, 0xc3]];
/// Commands of the console that are not replaced, by their place in its table: `Show`, `PickRefByID` and
/// `GetSelectedRef`.
const OWN: [usize; 3] = [0, 32, 37];

/// Where a form has its number.
const NUMBER: usize = 0x14;
/// Where it has its type, and the one of settings.
const TYPE: usize = 0x1a;
const SETTING: u8 = 3;
/// Where a global has its value.
const VALUE: usize = 0x30;
/// Where a cell has whether it is inside, and a reference what it is one of.
const CELL_FLAGS: usize = 0x40;
const BASE: usize = 0xe0;

/// What the game and the port are asked with. One test at a time has it.
pub struct Original {
    pub game: MutexGuard<'static, Game>,
}

/// What the functions below answer with, as the game cannot hand anything to them.
static STATE: Mutex<State> =
    Mutex::new(State { forms: BTreeMap::new(), world: None, lines: Vec::new(), code: BTreeMap::new(), question: None });

struct State {
    /// The made-up forms, by their number.
    forms: BTreeMap<u32, usize>,
    world: Option<World>,
    lines: Vec<String>,
    /// The functions of commands that are replaced, by where the table has them.
    code: BTreeMap<usize, usize>,
    /// What a condition was asked last.
    question: Option<Question>,
}

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Compiles a script and runs it.
const COMPILE_AND_RUN: usize = 0x1_404e_29b0;

/// What the game's compiler makes of a text.
#[derive(Debug, PartialEq)]
pub struct Compiled {
    /// Whether the game would run it.
    pub is_good: bool,
    pub lines: Vec<String>,
    pub code: Vec<u8>,
    /// What it names, with the form and the number of the variable that it is.
    pub references: Vec<(String, u32, u32)>,
    /// Names and numbers of its variables, and whether they are whole numbers.
    pub variables: Vec<(String, u32, bool)>,
}

pub fn original() -> Original {
    let mut game = game();
    if state().forms.is_empty() {
        prepare(&mut game);
    }
    state().lines.clear();
    Original { game }
}

/// Makes the forms, and puts the functions below in the place of what the test has no game for.
fn prepare(game: &mut Game) {
    const ATOL: usize = 0x1_42c1_7a58;
    const STRTOUI64: usize = 0x1_42c1_7970;
    const STRPBRK: usize = 0x1_42c1_7ab0;
    const STRNCAT_S: usize = 0x1_42c1_7ac8;
    const FORM_BY_NAME: usize = 0x1_4015_2eb0;
    const FORM_BY_NUMBER: usize = 0x1_4015_2c90;
    const HAS_CONTAINER: usize = 0x1_4040_11f0;
    const STATISTIC: usize = 0x1_401e_1600;
    const DESCRIPTION: usize = 0x1_4014_faf0;
    const ADD_TO_LOG: usize = 0x1_4126_2f50;
    /// Where the console is told what is selected from now on.
    const SELECT: usize = 0x1_4125_bb30;
    const LOG: usize = 0x1_458e_0ae0;
    const PLAYER: usize = 0x1_45aa_4388;
    const IS_MENU_OPEN: usize = 0x1_4204_2160;
    const MENU_NAME: usize = 0x1_4204_aad0;
    const WRITE_MACROS: usize = 0x1_4125_e210;
    const IS_LOADED: usize = 0x1_45aa_425d;
    const COMPILER: usize = 0x1_45ad_b420;
    const MAP_MARKER: usize = 0x1_459d_6f30;

    // SAFETY: these are entries of the table of imports that are still without a function, and globals of the game. All
    // functions have the signature of what they stand in for.
    unsafe {
        game.global::<*const c_void>(ATOL).write(atol as *const c_void);
        game.global::<*const c_void>(STRTOUI64).write(strtoui64 as *const c_void);
        game.global::<*const c_void>(STRPBRK).write(strpbrk as *const c_void);
        game.global::<*const c_void>(STRNCAT_S).write(strncat_s as *const c_void);
        game.replace(FORM_BY_NAME, form_by_name as *const c_void);
        game.replace(FORM_BY_NUMBER, form_by_number as *const c_void);
        game.replace(HAS_CONTAINER, has_container as *const c_void);
        game.replace(STATISTIC, statistic as *const c_void);
        game.replace(DESCRIPTION, description as *const c_void);
        game.replace(SELECT, select as *const c_void);
        game.replace(ADD_TO_LOG, add_to_log as *const c_void);
        // The console is open, and has nothing to write its macros into.
        game.replace(IS_MENU_OPEN, is_open as *const c_void);
        game.replace(MENU_NAME, menu_name as *const c_void);
        game.replace(WRITE_MACROS, write_macros as *const c_void);
        game.global::<bool>(IS_LOADED).write(true);
        game.global::<usize>(COMPILER).write(Box::leak(Box::new(0_u64)) as *mut u64 as usize);
        game.global::<usize>(LOG).write(Box::leak(Box::new([0_u64; 8])).as_ptr().addr());
        for (start, count) in [SCRIPT_COMMANDS, CONSOLE_COMMANDS, BLOCKS] {
            // A block has its size between its number and its parameters, a command only that of them.
            let stand_in = if start == BLOCKS.0 { carry_out::<6> } else { carry_out::<4> };
            let is_replaced = |command: &usize| start != CONSOLE_COMMANDS.0 || !OWN.contains(command);
            for command in (0..count).filter(is_replaced) {
                let function = game.global::<usize>(start + command * COMMAND_SIZE + CARRY_OUT);
                // Those that only say that they are done, or have failed, stay as they are.
                if *function != 0 && !EMPTY.contains(&*(*function as *const [u8; 3])) {
                    state().code.insert(function.addr(), *function);
                    *function = stand_in as *const () as usize;
                }
            }
        }
    }
    /// Gives the game its words for the sides of furniture.
    const PREPARE_FURNITURE: usize = 0x1_41cc_6620;
    /// Makes a shared text. All later ones with these letters have this spelling.
    const MAKE_TEXT: usize = 0x1_41b4_1d40;
    call!(game, PREPARE_FURNITURE, fn());
    let mut shared = 0_usize;
    call!(game, MAKE_TEXT, fn(*mut usize, *const c_char), &raw mut shared, c"Locks Picked".as_ptr());
    let mut made = BTreeMap::new();
    for form in FORMS.iter() {
        // The game keeps settings in another way, but they have a type of form as well.
        let is_setting = form.kind == Tag(*b"GMST");
        let kind = if is_setting { Tag(*b"MATT") } else { form.kind };
        let address = game.create_form(kind).expect("a type of form").address;
        // SAFETY: all forms have their number there, and what follows is in objects of these types.
        unsafe {
            ((address + NUMBER) as *mut u32).write(form.id);
            if is_setting {
                ((address + TYPE) as *mut u8).write(SETTING);
            }
            if form.kind == Tag(*b"CELL") {
                ((address + CELL_FLAGS) as *mut u16).write(u16::from(form.is_special));
            }
            if form.kind == Tag(*b"REFR") && form.is_special {
                ((address + BASE) as *mut usize).write(made[&world::MAP_MARKER]);
            }
            match form.id {
                world::PLAYER => game.global::<usize>(PLAYER).write(address),
                world::MAP_MARKER => game.global::<usize>(MAP_MARKER).write(address),
                _ => {}
            }
        }
        made.insert(form.id, address);
    }
    state().forms = made;
    world::TYPES.get_or_init(|| object_types(game));
}

unsafe extern "win64" fn atol(text: *const c_char) -> c_int {
    // SAFETY: the game passes text that ends with a zero. Windows has 32 bits for this, and stays at the limits.
    let number = unsafe { libc::strtoll(text, ptr::null_mut(), 10) };
    number.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as c_int
}

unsafe extern "win64" fn strtoui64(text: *const c_char, end: *mut *mut c_char, base: c_int) -> u64 {
    // SAFETY: as above.
    unsafe { libc::strtoull(text, end, base) }
}

unsafe extern "win64" fn strpbrk(text: *const c_char, letters: *const c_char) -> *mut c_char {
    // SAFETY: as above.
    unsafe { libc::strpbrk(text, letters) }
}

unsafe extern "win64" fn strncat_s(to: *mut c_char, room: usize, from: *const c_char, count: usize) -> c_int {
    // SAFETY: the game passes texts that end with a zero, and how much room there is.
    unsafe {
        let needed = libc::strlen(to) + libc::strnlen(from, count) + 1;
        assert!(needed <= room, "no test has texts that are so long");
        libc::strncat(to, from, count);
    }
    0
}

unsafe extern "win64" fn form_by_name(name: *const u8) -> usize {
    // SAFETY: as above.
    let name = unsafe { text(name) };
    FORMS.iter().find(|form| form.name.eq_ignore_ascii_case(&name)).map_or(0, |form| address(form.id))
}

unsafe extern "win64" fn form_by_number(id: u32) -> usize {
    address(id)
}

fn address(id: u32) -> usize {
    state().forms.get(&id).copied().unwrap_or_default()
}

/// The number of a form at an address, or 0 for none.
fn number(address: usize) -> u32 {
    // SAFETY: it is one of the forms.
    if address == 0 { 0 } else { unsafe { ((address + NUMBER) as *const u32).read() } }
}

/// Gives back the container itself in the game, where only whether there is one counts.
unsafe extern "win64" fn has_container(reference: usize) -> usize {
    world::has_container(number(reference)).into()
}

unsafe extern "win64" fn statistic(name: *const *const u8, value: *mut u32) -> bool {
    /// Where the text of a shared string begins.
    const TEXT: usize = 0x18;
    // SAFETY: the game passes one of its shared strings, and a place for a number.
    let name = unsafe {
        value.write(1);
        if (*name).is_null() { String::new() } else { text((*name).add(TEXT)) }
    };
    world::STATISTIC.eq_ignore_ascii_case(&name)
}

/// Gives a `BSStringT` of the game a copy of a text.
///
/// # Safety
///
/// Both must be what they say.
unsafe fn set_text(to: *mut c_void, text: *const c_char) {
    const SET: usize = 0x1_4004_4040;
    // SAFETY: the signature is that of the original.
    unsafe {
        let set: unsafe extern "win64" fn(*mut c_void, *const c_char, u64) -> bool = std::mem::transmute(SET);
        set(to, text, 0);
    }
}

unsafe extern "win64" fn description(_: usize, to: *mut c_void, _: usize) {
    // SAFETY: the game passes one of its texts.
    unsafe { set_text(to, world::MESSAGE_ENDED.as_ptr()) };
}

unsafe extern "win64" fn is_open(_: usize, _: usize) -> bool {
    true
}

unsafe extern "win64" fn menu_name() -> usize {
    0
}

unsafe extern "win64" fn write_macros(_: *const u8) {}

unsafe extern "win64" fn select(_: *const u32) {}

unsafe extern "win64" fn add_to_log(_: usize, line: *const u8) {
    // SAFETY: the game passes text that ends with a zero.
    let line = unsafe { text(line) };
    state().lines.push(line.strip_suffix('\n').unwrap_or(&line).to_owned());
}

/// How many parameters a command can have, and how long a text for one of them.
const MOST_PARAMETERS: usize = 11;
const ROOM: usize = 0x400;
/// What a parameter holds that the game did not write to.
const UNTOUCHED: u8 = 0xa5;

/// Stands in for each command: reads its parameters with the game's own function, and notes them.
unsafe extern "win64" fn carry_out<const BEFORE: usize>(
    parameters: *const Parameter,
    code: *const u8,
    reference: usize,
    container: usize,
    script: usize,
    locals: usize,
    result: *mut f32,
    offset: *mut u32,
) -> bool {
    const PARSE: usize = 0x1_404e_37d0;
    const VALUE: usize = 0x1_404e_4170;
    const SHOW_MESSAGE: u16 = 0x1059;
    const SHOW_WARNING: u16 = 0x11b8;
    type Value = unsafe extern "win64" fn(*mut f32, *const u8, *mut u32, usize, usize, usize, usize, bool) -> bool;
    type Room = *mut [u8; ROOM];
    type Parse = unsafe extern "win64" fn(
        *const Parameter,
        *const u8,
        *mut u32,
        usize,
        usize,
        usize,
        usize,
        Room,
        Room,
        Room,
        Room,
        Room,
        Room,
        Room,
        Room,
        Room,
        Room,
        Room,
    ) -> bool;

    // SAFETY: the arguments are those of the original. Its number stands so many bytes before its parameters.
    unsafe {
        let start = *offset as usize;
        let command = code.add(start - BEFORE).cast::<u16>().read_unaligned();
        let mut rooms = vec![[UNTOUCHED; ROOM]; MOST_PARAMETERS];
        let [a, b, c, d, e, f, g, h, i, j, k] = std::array::from_fn(|index| rooms.as_mut_ptr().add(index));
        let parse: Parse = std::mem::transmute(PARSE);
        let is_good = parameters.is_null()
            || parse(parameters, code, offset, reference, container, script, locals, a, b, c, d, e, f, g, h, i, j, k);
        let given = if parameters.is_null() { 0 } else { code.add(start).cast::<u16>().read_unaligned() };
        let arguments = is_good.then(|| {
            let describe = |index: usize| describe((*parameters.add(index)).kind, &rooms[index]);
            let mut arguments: Vec<_> = (0..usize::from(given)).map(describe).collect();
            if [SHOW_MESSAGE, SHOW_WARNING].contains(&command) {
                // The command itself reads the numbers in the text, and for how long it is shown.
                let count = code.add(*offset as usize).cast::<u16>().read_unaligned();
                *offset += 2;
                for _ in 0..count {
                    let value: Value = std::mem::transmute(VALUE);
                    let mut number = 0.0;
                    assert!(value(&mut number, code, offset, reference, container, script, locals, false));
                    arguments.push(world::Argument::Number(number));
                }
                if command == SHOW_MESSAGE {
                    let time = code.add(*offset as usize).cast::<i32>().read_unaligned();
                    arguments.push(world::Argument::Whole(time));
                }
            }
            arguments
        });
        let about = number(reference);
        let mut state = state();
        let answer = state.world.as_mut().and_then(|world| world.carry_out(command, about, arguments));
        drop(state);
        if let Some(answer) = answer {
            result.write(answer);
        }
        answer.is_some()
    }
}

/// A parameter of a command.
#[repr(C)]
struct Parameter {
    name: *const u8,
    kind: u32,
    is_optional: bool,
}

/// What the game has read for a parameter, in the words of [`world::Argument`].
fn describe(kind: u32, room: &[u8; ROOM]) -> world::Argument {
    let whole = || i32::from_le_bytes(room[..4].try_into().unwrap());
    if room[..8].iter().all(|byte| *byte == UNTOUCHED) {
        return world::Argument::Nothing;
    }
    match kind {
        0 => {
            let text = CStr::from_bytes_until_nul(room).unwrap();
            world::Argument::Text(text.to_string_lossy().into_owned())
        }
        1 | 23 | 10 | 18 | 28 | 41 | 54 | 58 | 66 | 68 | 70 => world::Argument::Whole(whole()),
        // The game moves these to where conditions have them.
        87 => world::Argument::Whole(whole() >> 16),
        2 => world::Argument::Number(f32::from_le_bytes(room[..4].try_into().unwrap())),
        8 | 32 => world::Argument::Whole(room[0].into()),
        _ => world::Argument::Form(number(usize::from_le_bytes(room[..8].try_into().unwrap()))),
    }
}

/// `Script`, as far as it is read here.
mod script {
    pub const SIZE: usize = 0x80;
    pub const LENGTH: usize = 0x28;
    pub const CODE: usize = 0x40;
    pub const REFERENCES: usize = 0x60;
    pub const VARIABLES: usize = 0x70;
}

/// An item of the game's simple list, and the next.
#[repr(C)]
struct Node<T> {
    item: *const T,
    next: *const Self,
}

#[repr(C)]
struct Reference {
    name: *const u8,
    _length: u64,
    form: usize,
    variable: u32,
}

#[repr(C)]
struct Variable {
    id: u32,
    _value: f32,
    is_whole: bool,
    name: *const u8,
}

fn items<'a, T>(mut node: *const Node<T>) -> Vec<&'a T> {
    let mut items = Vec::new();
    // SAFETY: the list is the game's, and ends with a null pointer.
    while let Some(Node { item, next }) = unsafe { node.as_ref() } {
        // SAFETY: as above. An empty list has one node without an item.
        items.extend(unsafe { item.as_ref() });
        node = *next;
    }
    items
}

/// Text of the game that may not be there.
fn name(text_: *const u8) -> String {
    // SAFETY: if it is there, it ends with a zero.
    if text_.is_null() { String::new() } else { unsafe { text(text_) } }
}

impl Original {
    /// Makes a script of a text. It is never freed.
    fn script(&self, text: &str) -> usize {
        const CONSTRUCT: usize = 0x1_404e_1670;
        const SET_TEXT: usize = 0x1_404e_2250;
        const FLAGS: usize = 0x10;
        const IS_TEMPORARY: u32 = 0x4000;
        /// Where an open block begins, which the game still has from what it has compiled before.
        const OPEN_BLOCK: usize = 0x1_459d_a060;

        let address = Box::leak(Box::new([0_u128; script::SIZE / 16])).as_ptr().addr();
        let text = std::ffi::CString::new(text).unwrap();
        call!(self.game, CONSTRUCT, fn(usize) -> usize, address);
        // SAFETY: all forms have their flags there.
        unsafe { *((address + FLAGS) as *mut u32) |= IS_TEMPORARY };
        call!(self.game, SET_TEXT, fn(usize, *const c_char), address, text.as_ptr());
        // SAFETY: a number of the game.
        unsafe { self.game.global::<u32>(OPEN_BLOCK).write(0) };
        address
    }

    /// Compiles a text, as the console does or as a script's would be.
    pub fn compile(&self, text: &str, is_console: bool) -> Compiled {
        const COMPILE: usize = 0x1_404e_2a60;
        let address = self.script(text);
        let mut compiler = 0_u64;
        let is_good = call!(
            self.game,
            COMPILE,
            fn(usize, *mut u64, c_int, usize) -> bool,
            address,
            &raw mut compiler,
            is_console.into(),
            0
        );
        // SAFETY: a script has these fields there.
        unsafe {
            let length = ((address + script::LENGTH) as *const u32).read() as usize;
            let code = ((address + script::CODE) as *const *const u8).read();
            let code = if code.is_null() { &[] } else { std::slice::from_raw_parts(code, length) };
            let references = items((address + script::REFERENCES) as *const Node<Reference>);
            let variables = items((address + script::VARIABLES) as *const Node<Variable>);
            Compiled {
                is_good,
                lines: std::mem::take(&mut state().lines),
                code: code.to_vec(),
                references: references.iter().map(|it| (name(it.name), number(it.form), it.variable)).collect(),
                variables: variables.iter().map(|it| (name(it.name), it.id, it.is_whole)).collect(),
            }
        }
    }

    /// Runs a text as the console does, with this reference selected, and gives back what happened.
    pub fn run(&self, text: &str, selected: u32, world: World) -> Log {
        /// The game remembers the last variable and the last reference that it has looked for by the place of what has
        /// them. Scripts come and go at the same places, so it can find what is long gone.
        const FORGET_VARIABLE: usize = 0x1_404e_1630;
        const FORGET_REFERENCE: usize = 0x1_404e_5190;
        call!(self.game, FORGET_VARIABLE, fn());
        call!(self.game, FORGET_REFERENCE, fn());
        let address = self.script(text);
        self.begin(world);
        let mut compiler = 0_u64;
        call!(
            self.game,
            COMPILE_AND_RUN,
            fn(usize, *mut u64, c_int, usize) -> bool,
            address,
            &raw mut compiler,
            1,
            self::address(selected)
        );
        self.finish()
    }

    /// Gives the globals their values, and the commands a world.
    fn begin(&self, world: World) {
        for (global, value) in &world.log.globals {
            // SAFETY: this is a global.
            unsafe { ((self::address(*global) + VALUE) as *mut f32).write(*value) };
        }
        state().world = Some(world);
    }

    /// What happened since a world was there.
    fn finish(&self) -> Log {
        let mut state = state();
        let mut log = state.world.take().expect("nobody else takes it").log;
        log.lines = std::mem::take(&mut state.lines);
        for (global, value) in &mut log.globals {
            // SAFETY: as above.
            *value = unsafe { ((state.forms[global] + VALUE) as *const f32).read() };
        }
        log
    }
}

/// What the game calls each type of objects, with its number.
fn object_types(game: &Game) -> Vec<(String, u8)> {
    const FACTORIES: usize = 0x1_458d_3bf0;
    const COUNT: usize = 0x9f;
    /// Where the table of a factory has the functions that say what it makes.
    const NAME: usize = 4;
    const NUMBER: usize = 5;
    /// What is no object.
    const NONE: u32 = 0x7e;

    let object_type = |index: usize| {
        // SAFETY: the game has a list of factories by the number of what they make, and some are not there.
        unsafe {
            let factory = game.global::<usize>(FACTORIES + index * size_of::<usize>()).read();
            if factory == 0 {
                return None;
            }
            let functions = *(factory as *const *const usize);
            let number = game.function::<unsafe extern "win64" fn(usize) -> u32>(*functions.add(NUMBER))(factory);
            let name = game.function::<unsafe extern "win64" fn(usize) -> *const u8>(*functions.add(NAME));
            (number != NONE).then(|| (text(name(factory)), number as u8))
        }
    };
    (0..COUNT).filter_map(object_type).collect()
}

/// A file of the game in memory, as far as it is read line by line.
#[repr(C)]
struct File<'a> {
    functions: *const [*const c_void; 6],
    position: usize,
    rest: &'a [u8],
}

unsafe extern "win64" fn read(file: *mut File<'_>, to: *mut u8, count: usize) -> usize {
    // SAFETY: the game passes the file that it has from `batch`, and a place for so many bytes.
    unsafe {
        let file = &mut *file;
        let (bytes, rest) = file.rest.split_at(file.rest.len().min(count));
        to.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
        file.rest = rest;
        bytes.len()
    }
}

/// Stands in for what writes each line of a batch file into the console.
#[repr(C)]
struct Printer {
    functions: *const [*const c_void; 2],
}

unsafe extern "win64" fn forward(_: *const Printer, line: *const u8) {
    // SAFETY: the game passes text that ends with a zero.
    let line = unsafe { text(line) };
    state().lines.push(format!("> {line}"));
}

impl Original {
    /// Runs a batch file.
    pub fn batch(&self, file: &str) -> Log {
        const RUN: usize = 0x1_404e_2b60;

        let functions = [ptr::null(), ptr::null(), ptr::null(), ptr::null(), ptr::null(), read as *const c_void];
        let mut file = File { functions: &raw const functions, position: 0, rest: file.as_bytes() };
        // Which of the two is called does not matter here.
        let functions = [forward as *const c_void; 2];
        let printer = Printer { functions: &raw const functions };
        let (mut compiler, mut nothing_selected) = (0_u64, 0_u32);
        self.begin(World::new());
        call!(
            self.game,
            RUN,
            fn(*mut File<'_>, *mut u64, *mut u32, *const Printer),
            &raw mut file,
            &raw mut compiler,
            &raw mut nothing_selected,
            &raw const printer,
        );
        self.finish()
    }

    /// Types some lines into the console, which begins without macros, with these references around the player.
    pub fn enter(&self, lines: &[String], around: &[u32]) -> Log {
        const ENTER: usize = 0x1_4125_b4a0;
        const NEXT_FRAME: usize = 0x1_4125_b780;
        /// How many macros there are.
        const MACRO_COUNT: usize = 0x1_45ad_b460;
        /// What knows the loaded cells, and where it has the one that is inside.
        const CELLS: usize = 0x1_45aa_4288;
        const INSIDE: usize = 0x58 / 8;
        /// Where a cell has its references, and how many.
        const REFERENCES: usize = 0x70 / 8;
        const REFERENCE_COUNT: usize = 0x80 / 8;

        // The game goes from the last to the first.
        let references: Vec<_> = around.iter().rev().map(|id| address(*id)).collect();
        let mut cell = [0_usize; 0x20];
        cell[REFERENCES] = references.as_ptr().addr();
        cell[REFERENCE_COUNT] = references.len();
        let mut cells = [0_usize; 0x20];
        cells[INSIDE] = cell.as_ptr().addr();
        // SAFETY: globals of the game.
        unsafe {
            self.game.global::<u32>(MACRO_COUNT).write(0);
            self.game.global::<usize>(CELLS).write(cells.as_ptr().addr());
        }
        self.begin(World::new());
        for line in lines {
            let line = std::ffi::CString::new(line.as_str()).unwrap();
            call!(self.game, ENTER, fn(*const c_char), line.as_ptr());
            call!(self.game, NEXT_FRAME, fn());
        }
        self.finish()
    }
}

/// What a command asks the function for conditions.
pub struct Question {
    /// The number of the reference that it is about.
    pub about: u32,
    /// Its parameters, as the command passes them.
    pub parameters: [usize; 2],
}

/// What the function of a condition answers in the test.
pub const ANSWER: f32 = 12.25;

/// Stands in for the function that conditions have for a command.
unsafe extern "win64" fn answer(scope: *const usize, first: usize, second: usize, result: *mut f32) -> bool {
    // SAFETY: the game passes what the condition is about, and a place for the answer.
    unsafe {
        state().question = Some(Question { about: number(*scope), parameters: [first, second] });
        result.write(ANSWER);
    }
    true
}

impl Original {
    /// Runs a text in which a command does what it does in the game, but for the function that conditions have for the
    /// same question. Gives back what that is asked.
    pub fn question(&mut self, command: u16, text: &str) -> Option<(Option<Question>, Log)> {
        /// Where the table has the function for conditions.
        const CONDITION: usize = 0x40;

        // Conditions only have functions for commands that scripts can have too.
        let place = SCRIPT_COMMANDS.0 + usize::from(command.checked_sub(0x1000)?) * COMMAND_SIZE;
        let code = state().code[&(place + CARRY_OUT)];
        let function = self.game.global::<usize>(place + CARRY_OUT);
        // SAFETY: a function or nothing.
        let condition = unsafe { *self.game.global::<usize>(place + CONDITION) };
        if condition == 0 {
            return None;
        }
        // SAFETY: both are in the table, and the function for conditions has the signature of the stand-in.
        let stand_in = unsafe { function.replace(code) };
        state().question = None;
        let address = self.script(text);
        self.begin(World::new());
        let mut compiler = 0_u64;
        let run = |game: &Game| {
            let compiler = &raw mut compiler;
            call!(game, COMPILE_AND_RUN, fn(usize, *mut u64, c_int, usize) -> bool, address, compiler, 1, 0)
        };
        // SAFETY: as above.
        unsafe {
            self.game.with_replaced(condition, answer as *const c_void, run);
            function.write(stand_in);
        }
        let log = self.finish();
        Some((state().question.take(), log))
    }
}

/// What the stand-in for conditions got, in the words of [`world::Argument`].
pub fn same(ours: &world::Argument, theirs: usize) -> bool {
    match ours {
        world::Argument::Nothing => theirs == 0,
        // SAFETY: the game passes a text for it, which is gone by now: only whether there is one can be told.
        world::Argument::Text(_) => theirs != 0,
        world::Argument::Whole(number) => theirs as i32 == *number,
        world::Argument::Number(number) => theirs as u32 == number.to_bits(),
        // One passes the number of the form, and the others the form.
        world::Argument::Form(form) => address(*form) == theirs || theirs == *form as usize,
    }
}
