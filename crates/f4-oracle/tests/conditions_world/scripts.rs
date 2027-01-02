//! The script machine of the made-up world: a few scripts, what has them, and what is in their variables.

use std::{
    cell::RefCell,
    ffi::{CStr, CString, c_char, c_void},
};

use f4_oracle::game::Game;
use f4_script::Value;

use super::{
    keys as key, kinds,
    stage::{number_of, object, read, signed, stop, write},
};
use crate::conditions_people::{
    facts::{below, form, real, whether},
    stage::address,
};

/// All texts that conditions name here: scripts, variables, and no text at all.
pub const TEXTS: [&str; 8] =
    ["ThingScript", "OtherThingScript", "AliasScript", "QuestScript", "NoScript", "::one_var", "::two_var", ""];
/// How many of them are scripts that exist.
const SCRIPTS: u32 = 4;
/// Where the variables begin, which include the empty text.
pub const FIRST_VARIABLE: u32 = 5;

/// What the game knows a script by, for whom it is.
const BASES: [Option<&str>; SCRIPTS as usize] =
    [Some("ObjectReference"), Some("ObjectReference"), Some("ReferenceAlias"), None];

/// Where the information about a class has its name and the class that it extends.
const CLASS_NAME: usize = 0x10;
const CLASS_PARENT: usize = 0x18;
const HOLDERS: usize = 0x8;

thread_local! {
    /// The texts of the game, by their number.
    static IN_GAME: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// Where the game has a text, so that a parameter can point to it.
pub fn text(number: u32) -> usize {
    object(key::SCRIPTS, 0x1000 | number)
}

/// The number of a text that the game passes.
pub fn name_of_text(text: *const usize) -> u32 {
    // SAFETY: the game passes a text, which is a pointer to its only copy.
    let copy = unsafe { *text };
    let number = IN_GAME.with_borrow(|texts| texts.iter().position(|&own| own == copy));
    number.unwrap_or_else(|| stop("the game asks for another text")) as u32
}

/// What a script is for: 0 for things, 1 for aliases, and nothing for others and those that do not exist.
pub fn base_of_script(script: u32) -> Option<u32> {
    match BASES.get(script as usize)?.as_ref()? {
        &"ObjectReference" => Some(0),
        _ => Some(1),
    }
}

/// What has scripts, as one number: what it is, and which one.
#[derive(Clone, Copy, Debug)]
pub enum Owner {
    Form(u32),
    Alias(u32, u32),
}

impl Owner {
    fn handle(self) -> u32 {
        match self {
            Self::Form(number) => number,
            Self::Alias(quest, alias) => 1 << 31 | quest << 8 | alias,
        }
    }
}

/// Whether something has a script.
pub fn has_script(owner: Owner, script: u32) -> bool {
    has(owner.handle(), script)
}

fn has(handle: u32, script: u32) -> bool {
    script < SCRIPTS && whether(key::HAS_SCRIPT, handle, script)
}

/// What is in a variable of a script, if something has it.
pub fn variable(owner: Owner, script: u32, variable: u32) -> Option<Value> {
    let handle = owner.handle();
    whether(key::VARIABLE, handle, script << 8 | variable << 16).then(|| value(handle, script, variable))
}

pub fn has_variable(script: u32, variable: u32) -> bool {
    script < SCRIPTS && below(key::VARIABLE, script, variable, 4) != 0
}

fn value(handle: u32, script: u32, variable: u32) -> Value {
    let about = script << 8 | variable;
    match below(key::VARIABLE, handle, about, 5) {
        0 => Value::None,
        1 => Value::Integer(signed(key::VARIABLE, handle, about | 1 << 20)),
        2 => Value::Number(real(key::VARIABLE, handle, about | 2 << 20)),
        3 => Value::Bool(whether(key::VARIABLE, handle, about | 3 << 20)),
        _ => Value::Text("text".into()),
    }
}

/// The scripts that a form has, and whether conditions may look into each.
pub fn scripts_of(form: u32) -> Vec<(u32, bool)> {
    (1..=below(key::SCRIPTS, form, 0, 4))
        .map(|index| {
            let script = below(key::SCRIPTS, form, index, SCRIPTS);
            (script, is_conditional(script))
        })
        .collect()
}

fn is_conditional(script: u32) -> bool {
    below(key::IS_CONDITIONAL, script, 0, 3) != 0
}

/// The aliases that something fills, each with its quest.
pub fn aliases_of(reference: u32) -> Vec<(u32, u32)> {
    (1..=below(key::ALIASES, reference, 0, 5))
        .map(|index| (form(key::ALIASES, reference, index, kinds::QUEST), below(key::ALIASES, reference, index + 9, 6)))
        .collect()
}

/// What the game has about a script.
fn class(script: u32) -> usize {
    object(key::SCRIPTS, script)
}

/// The number of the script that a class of the game is.
fn script_of(class: usize) -> u32 {
    name_of_text((class + CLASS_NAME) as *const usize)
}

// Methods of the machine.

unsafe extern "win64" fn find_class(_: usize, name: *const usize, found: *mut usize) -> bool {
    let script = name_of_text(name);
    if script >= SCRIPTS {
        return false;
    }
    // SAFETY: the game passes room for a pointer.
    unsafe { *found = class(script) };
    true
}

unsafe extern "win64" fn handles(_: usize) -> usize {
    object(key::GAME_MACHINE, 2)
}

/// The handle of a form or an alias, by the number of its type.
unsafe extern "win64" fn handle_of(_: usize, kind: u32, whose: usize) -> u64 {
    const ALIAS: u32 = 0xa1;
    const REFERENCE: u32 = 0x40;
    let quest = u32::from(kinds::number(kinds::QUEST));
    match kind {
        ALIAS => {
            // SAFETY: an alias has both there.
            let (quest, number) = unsafe { (number_of(read(whose, ALIAS_QUEST)), read(whose, ALIAS_NUMBER)) };
            Owner::Alias(quest, number).handle().into()
        }
        _ if kind == REFERENCE || kind == quest => number_of(whose).into(),
        _ => stop("the game wants the scripts of something else"),
    }
}

/// Gives a script of something by its name. The game does not look into it.
unsafe extern "win64" fn find_script(
    _: usize,
    handle: u64,
    name: *const c_char,
    _: bool,
    found: *mut usize,
    _: bool,
) -> bool {
    // SAFETY: the game passes text.
    let name = unsafe { CStr::from_ptr(name) }.to_str().unwrap_or_default();
    let Some(script) = TEXTS.iter().position(|text| text.eq_ignore_ascii_case(name)) else {
        stop("the game looks for another script")
    };
    let has_script = has(handle as u32, script as u32);
    // SAFETY: the game passes room for a pointer.
    unsafe { *found = if has_script { object(key::HAS_SCRIPT, 0) } else { 0 } };
    has_script
}

/// Calls a function of the game for each script of something, until it says that it is enough.
unsafe extern "win64" fn for_each_script(_: usize, handle: u64, function: usize) {
    /// Where the function has what it does, and the place of that in its table.
    const DOES: usize = 0x18;
    const CALL: usize = 0x10;
    for (script, _) in scripts_of(handle as u32) {
        let bound = object(key::HAS_SCRIPT, 1 + script);
        // SAFETY: the function was made by the game, and takes a pointer to a script, which has its class.
        unsafe {
            write(bound, 0x8, class(script));
            let does: usize = read(function, DOES);
            let call: unsafe extern "win64" fn(usize, *const usize) -> i32 =
                std::mem::transmute(read::<usize>(read(does, 0), CALL) as *const c_void);
            if call(does, &bound) == 0 {
                return;
            }
        }
    }
}

/// A variable as the game has it: its type, and what is in it.
unsafe extern "win64" fn find_value(
    _: usize,
    handle: u64,
    class: *const usize,
    index: u32,
    found: *mut [u64; 2],
) -> bool {
    let (script, handle) = (name_of_text(class), handle as u32);
    if !whether(key::VARIABLE, handle, script << 8 | index << 16) {
        return false;
    }
    let as_game = match value(handle, script, index) {
        Value::Integer(value) => [3, u64::from(value as u32)],
        Value::Number(value) => [4, u64::from(value.to_bits())],
        Value::Bool(value) => [5, u64::from(value)],
        Value::Text(_) => [2, 0x1234],
        _ => [0, 0],
    };
    // SAFETY: the game passes room for a variable.
    unsafe { *found = as_game };
    true
}

// Functions of the machine.

/// The place of a variable among those of a class, which is the number of its name here.
unsafe extern "win64" fn index_of_variable(class: usize, name: *const usize) -> u32 {
    let variable = name_of_text(name);
    if has_variable(script_of(class), variable) { variable } else { u32::MAX }
}

unsafe extern "win64" fn has_user_flag(class: usize, _: usize, _: bool) -> bool {
    is_conditional(script_of(class))
}

/// Where an alias has its quest, and for this test its number.
const ALIAS_QUEST: usize = 0x10;
const ALIAS_NUMBER: usize = 0x40;

/// Calls a method of the game for each alias of something, until it says that it is enough.
unsafe extern "win64" fn for_each_alias(whose: usize, functor: usize) {
    const CALL: usize = 0x8;
    let reference = number_of(whose);
    for (index, (quest, number)) in aliases_of(reference).into_iter().enumerate() {
        let alias = object(key::ALIASES, 1 << 16 | (index as u32) << 8 | number);
        // SAFETY: the functor was made by the game, and takes an alias, which has its quest.
        unsafe {
            write(alias, ALIAS_QUEST, address(quest));
            write(alias, ALIAS_NUMBER, number);
            let call: unsafe extern "win64" fn(usize, usize) -> i32 =
                std::mem::transmute(read::<usize>(read(functor, 0), CALL) as *const c_void);
            if call(functor, alias) == 0 {
                return;
            }
        }
    }
}

unsafe extern "win64" fn nothing() -> usize {
    0
}

/// Says that somebody else still holds on to a script.
unsafe extern "win64" fn release() -> u32 {
    1
}

/// The functions of the machine that others stand in for.
pub fn stand_ins() -> Vec<(usize, *const c_void)> {
    vec![
        (key::INDEX_OF_VARIABLE, index_of_variable as _),
        (key::HAS_USER_FLAG, has_user_flag as _),
        (key::CLEAN_VALUE, nothing as _),
        (key::RELEASE_SCRIPT, release as _),
        (key::FOR_EACH_ALIAS, for_each_alias as _),
    ]
}

/// Makes the machine, its classes and all texts, if they are not there yet.
pub fn fill(game: &Game) {
    const MACHINE: usize = 0xb0;
    if IN_GAME.with_borrow(|texts| !texts.is_empty()) {
        return;
    }
    let new_text = |place: usize, text: &str| {
        let text = CString::new(text).unwrap();
        // SAFETY: the signature of the function that makes a text. The place is in an object from here.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize, *const c_char) -> usize>(0x1_41b4_1d40)(
                place,
                text.as_ptr(),
            );
            read::<usize>(place, 0)
        }
    };
    let texts = TEXTS.iter().zip(0..).map(|(content, number)| new_text(text(number), content)).collect();
    IN_GAME.set(texts);

    let [outer, machine, handles_table] = [0, 1, 3].map(|part| object(key::GAME_MACHINE, part));
    let machine_table = object(key::GAME_MACHINE, 4);
    let class_table = object(key::GAME_MACHINE, 5);
    // SAFETY: the objects have room for all of these.
    unsafe {
        write(class_table, 0, nothing as *const c_void);
        for (script, (content, base)) in TEXTS.iter().zip(BASES).enumerate() {
            let class = class(script as u32);
            write(class, 0, class_table);
            write(class, HOLDERS, 1000_u32);
            new_text(class + CLASS_NAME, content);
            if let Some(base) = base {
                let parent = object(key::SCRIPTS, 0x2000 | script as u32);
                write(parent, 0, class_table);
                write(parent, HOLDERS, 1000_u32);
                new_text(parent + CLASS_NAME, base);
                write(class, CLASS_PARENT, parent);
            }
        }
        write(machine_table, 0, nothing as *const c_void);
        write(machine_table, 0x40, find_class as *const c_void);
        write(machine_table, 0xf0, for_each_script as *const c_void);
        write(machine_table, 0xf8, find_script as *const c_void);
        write(machine_table, 0x130, find_value as *const c_void);
        write(machine_table, 0x198, handles as *const c_void);
        write(machine, 0, machine_table);
        write(machine, HOLDERS, 1000_u32);
        write(handles_table, 0x38, handle_of as *const c_void);
        write(handles(0), 0, handles_table);
        write(outer, MACHINE, machine);
        *game.global::<usize>(key::GAME_MACHINE) = outer;
    }
}
