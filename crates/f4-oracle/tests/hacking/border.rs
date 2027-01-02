//! Where the game's code ends in these tests: what it calls there, and what it says to movies.

use std::{
    cell::{Cell, RefCell},
    ffi::{CString, c_char, c_void},
};

use f4_oracle::game::{Game, text};
use f4_platform::input::controls::Context;
use f4_ui::{
    Depth, Features, Object, Value,
    menu::{Behavior, Surface},
    movie::{self, Calls, Input},
};

/// The address of an object of the game.
pub type Address = usize;

/// Calls the game's function at an address.
///
/// It is `unsafe` in the same way as what it calls: the signature has to be right, and so have the arguments.
macro_rules! call {
    ($game:expr, $address:expr, ($($type:ty),*) $(-> $result:ty)?, $($argument:expr),* $(,)?) => {{
        let game: &f4_oracle::game::Game = $game;
        // SAFETY: the signatures in these files are those of the decompilation, and were compared with the machine code.
        // Objects are alive: the tests hold what they give to the game.
        unsafe { game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    }};
}
pub(crate) use call;

thread_local! {
    /// What the game did, and then what we did.
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// How often the game looked at the clock of Windows since [`reset_clock`].
    static LOOKS: Cell<u64> = const { Cell::new(0) };
}

/// Writes something down.
pub fn say(what: impl Into<String>) {
    LOG.with_borrow_mut(|log| log.push(what.into()));
}

/// Takes what was written down.
pub fn heard() -> Vec<String> {
    LOG.take()
}

/// Reads a field of an object of the game.
pub fn field<T: Copy>(object: Address, offset: usize) -> T {
    // SAFETY: the tests name fields of objects that are there, with the types of the decompilation.
    unsafe { ((object + offset) as *const T).read_unaligned() }
}

/// Changes a field of an object of the game.
pub fn set_field<T>(object: Address, offset: usize, value: T) {
    // SAFETY: as in `field`. Nobody refers to it, as only the game's code uses these objects.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

/// Text of the game that ends with a zero byte, or nothing for no address.
pub fn text_at(address: Address) -> String {
    // SAFETY: what the game gives as text is one.
    if address == 0 { String::new() } else { unsafe { text(address as *const u8) } }
}

/// The text of the `BSFixedString` at an address, for functions that the game calls.
pub fn name_at(address: Address) -> String {
    type Read = unsafe extern "win64" fn(Address) -> Address;
    // SAFETY: `BSFixedString::QString` has this signature, and the game is loaded, as it calls this.
    text_at(unsafe { std::mem::transmute::<usize, Read>(0x1_41b4_1fe0)(address) })
}

/// Makes a `BSFixedString`, which is never freed.
pub fn fixed(game: &Game, text: &str) -> Address {
    let text = CString::new(text).expect("no zero bytes");
    let mut made = 0;
    call!(game, 0x1_41b4_1d40, (*mut Address, *const c_char) -> Address, &mut made, text.as_ptr());
    made
}

/// What stands in the place of a function of the game.
pub type Replacement = (usize, *const c_void);

/// Lets the game work with other functions in the place of its own.
pub fn with_replaced(game: &mut Game, functions: &[Replacement], action: &mut dyn FnMut(&Game)) {
    let Some(((address, function), rest)) = functions.split_first() else { return action(game) };
    let game: *mut Game = game;
    // SAFETY: the signatures fit. Only the start of other functions is replaced meanwhile, through the same game, which
    // nobody else has.
    unsafe { (*game).with_replaced(*address, *function, |_| with_replaced(&mut *game, rest, action)) }
}

/// A stand-in for what does not matter here.
pub extern "win64" fn nothing() -> usize {
    0
}

/// `UIUtils::PlayMenuSound`.
pub extern "win64" fn play(sound: Address) {
    say(format!("sound {}", text_at(sound)));
}

/// `GameMenuBase::SetUpButtonBar`, of which only the flag of the menu is left.
pub extern "win64" fn set_up_buttons(menu: Address) {
    const FLAGS: usize = 0x58;
    const HAS_BUTTONS: u32 = 0x4_0000;
    set_field(menu, FLAGS, field::<u32>(menu, FLAGS) | HAS_BUTTONS);
}

/// How often the original tries to find words in the tenth of a second that it has, if [`Dictionary`] does it as often.
///
/// [`Dictionary`]: f4_gameplay::hacking::Dictionary
const ROUNDS: u64 = 100;

/// A clock for the search for words: one look when it begins, then one before each try, and one that ends it.
pub extern "win64" fn clock() -> u64 {
    const LOOKS_IN_SEARCH: u64 = ROUNDS + 2;
    let looks = LOOKS.replace(LOOKS.get() + 1);
    looks / LOOKS_IN_SEARCH * 1000 + (looks % LOOKS_IN_SEARCH).saturating_sub(1)
}

/// Lets the next search for words begin.
pub fn reset_clock() {
    LOOKS.set(0);
}

/// `GFx::Value`, as far as the tests look at it.
pub mod value {
    use super::{Address, field, set_field, text_at};

    /// How large one is.
    pub const SIZE: usize = 0x20;
    const TYPE: usize = 8;
    pub const CONTENT: usize = 0x10;
    const OBJECT: u32 = 8;

    /// Makes an object of the movie out of a value.
    pub fn set_object(value: Address, number: u64) {
        set_field(value, TYPE, OBJECT);
        set_field(value, CONTENT, number);
    }

    /// Makes a truth value.
    pub fn set_bool(value: Address, truth: bool) {
        set_field(value, TYPE, 2_u32);
        set_field(value, CONTENT, truth);
    }

    /// Makes a whole number.
    pub fn set_integer(value: Address, number: i32) {
        set_field(value, TYPE, 3_u32);
        set_field(value, CONTENT, number);
    }

    /// Makes a whole number that is not negative.
    pub fn set_unsigned(value: Address, number: u32) {
        set_field(value, TYPE, 4_u32);
        set_field(value, CONTENT, number);
    }

    /// Makes a text, which has to live as long as the value.
    pub fn set_text(value: Address, text: Address) {
        set_field(value, TYPE, 6_u32);
        set_field(value, CONTENT, text);
    }

    /// Describes a value.
    pub fn describe(value: Address) -> String {
        match field::<u32>(value, TYPE) & 0xf {
            0 => "undefined".into(),
            1 => "null".into(),
            2 => field::<bool>(value, CONTENT).to_string(),
            3 => field::<i32>(value, CONTENT).to_string(),
            4 => field::<u32>(value, CONTENT).to_string(),
            5 => field::<f64>(value, CONTENT).to_string(),
            6 => match field::<Address>(value, CONTENT) {
                0 => "null".into(),
                text => format!("{:?}", text_at(text)),
            },
            OBJECT => format!("#{}", field::<u64>(value, CONTENT)),
            other => format!("type {other}"),
        }
    }
}

/// What a movie answers, which is the same for both sides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    /// The entry of the list that is chosen.
    pub selected: i32,
    /// Whether letters still appear.
    pub is_writing: bool,
    /// Whether all of a text was shown.
    pub is_done: bool,
}

thread_local! {
    /// The movie as it is now.
    pub static SHOWN: Cell<Shown> = const { Cell::new(Shown { selected: 0, is_writing: false, is_done: false }) };
}

/// The function with which the movie of a terminal says which parts it has, and the numbers of these parts.
pub const REGISTER: &str = "RegisterTerminalElements";
pub const PARTS: std::ops::Range<usize> = 20..26;

/// The list of entries that the movie has, and a new line for it.
const ENTRIES: u64 = 30;
const LINE: u64 = 31;

/// The answer of the movie to a question, which is not written down as it changes nothing.
fn answer(function: &str) -> Option<bool> {
    match function {
        "IsTextAnimating" => Some(SHOWN.get().is_writing),
        "IsDisplayTextDone" => Some(SHOWN.get().is_done),
        _ => None,
    }
}

/// Notices that the game chose another entry.
fn select(name: &str, value: i32) {
    if name == "selectedIndex" {
        SHOWN.set(Shown { selected: value, ..SHOWN.get() });
    }
}

/// `GFx::Value::ObjectInterface::GetMember`, for the list of entries.
pub extern "win64" fn member(_: Address, _object: u64, name: Address, value: Address, _: bool) -> bool {
    match &*text_at(name) {
        "selectedIndex" => value::set_integer(value, SHOWN.get().selected),
        "entryList" => value::set_object(value, ENTRIES),
        other => say(format!("asks for {other}")),
    }
    true
}

/// `GFx::Value::ObjectInterface::SetMember`.
pub extern "win64" fn set_member(_: Address, object: u64, name: Address, value: Address, _: bool) -> bool {
    let name = text_at(name);
    say(format!("#{object} {name} = {}", value::describe(value)));
    select(&name, field(value, value::CONTENT));
    true
}

/// `GFx::Value::ObjectInterface::SetDisplayInfo`, of which only whether something is seen is used.
pub extern "win64" fn set_display(_: Address, object: u64, display: Address) -> bool {
    const IS_VISIBLE: usize = 0xd6;
    say(format!("#{object} visible = {}", field::<bool>(display, IS_VISIBLE)));
    true
}

/// `GFx::Movie::CreateObject`.
pub extern "win64" fn create_object(_: Address, value: Address) {
    value::set_object(value, LINE);
}

/// `GFx::Value::ObjectInterface::PushBack`.
pub extern "win64" fn push(_: Address, object: u64, value: Address) -> bool {
    say(format!("#{object} push({})", value::describe(value)));
    true
}

/// `GFx::Value::ObjectInterface::RemoveElements`, for a whole list.
pub extern "win64" fn clear(_: Address, object: u64) -> bool {
    say(format!("#{object} splice(0, 1)"));
    true
}

/// `UIUtils::CreateManagedString`. The text lives as long as it is needed.
pub extern "win64" fn managed_text(_: Address, value: Address, text: Address) {
    value::set_text(value, text);
}

/// `GFx::Value::ObjectInterface::Invoke`.
pub extern "win64" fn invoke(
    _: Address,
    object: u64,
    result: Address,
    name: Address,
    arguments: Address,
    number: u64,
    _: bool,
) -> bool {
    if let Some(answer) = answer(&text_at(name)) {
        value::set_bool(result, answer);
        return true;
    }
    let arguments: Vec<_> =
        (0..number as usize).map(|index| value::describe(arguments + index * value::SIZE)).collect();
    say(format!("#{object} {}({})", text_at(name), arguments.join(", ")));
    true
}

/// The menu in the movie.
pub const MENU_OBJECT: u64 = 7;

/// How a menu of the game behaves among others, from its fields. Only what the menus of these tests have is known.
pub fn behavior(menu: Address, flags: usize, depth: usize, keys: usize) -> Behavior {
    const FEATURES: [(u32, Features); 8] = [
        (0x1, Features::PAUSES),
        (0x8, Features::NAVIGATES),
        (0x20, Features::FREEZES_WORLD),
        (0x400, Features::CURSOR_WITHOUT_GAMEPAD),
        (0x4000, Features::LEAVES_CURSOR),
        (0x4_0000, Features::HAS_BUTTONS),
        (0x40_0000, Features::BLURS_WORLD),
        (0x800_0000, Features::WALKING_IS_DIRECTION),
    ];
    const ON_MODEL: u32 = 0x8000;
    const NO_KEYS: u32 = 0x22;

    let (flags, keys) = (field::<u32>(menu, flags), field::<u32>(menu, keys));
    let features = FEATURES.into_iter().filter(|(bit, _)| flags & bit != 0).map(|(_, feature)| feature).collect();
    let known = FEATURES.iter().fold(ON_MODEL, |known, (bit, _)| known | bit);
    assert_eq!(flags & !known, 0, "flags of the menu");
    Behavior {
        depth: match field::<u8>(menu, depth) {
            6 => Depth::Standard,
            9 => Depth::Terminal,
            other => panic!("depth {other}"),
        },
        features,
        keys: (keys != NO_KEYS).then(|| Context::ALL[keys as usize]),
        surface: Surface::Screen,
        is_hidden: false,
    }
}

/// A movie that writes down what it is told.
#[derive(Debug, Default)]
pub struct Movie;

pub fn describe(value: &Value) -> String {
    match value {
        Value::Undefined => "undefined".into(),
        Value::Null => "null".into(),
        Value::Bool(is_so) => is_so.to_string(),
        Value::Integer(number) => number.to_string(),
        Value::Unsigned(number) => number.to_string(),
        Value::Number(number) => number.to_string(),
        Value::Text(text) => format!("{text:?}"),
        Value::Object(object) => format!("#{}", object.number()),
    }
}

impl movie::Movie for Movie {
    fn variable(&mut self, _: &str) -> Value {
        Value::Object(Object::new(MENU_OBJECT))
    }
    fn member(&mut self, _: &Object, name: &str) -> Value {
        match name {
            "selectedIndex" => SHOWN.get().selected.into(),
            "entryList" => Object::new(ENTRIES).into(),
            // So that taking everything out of a list is seen.
            "length" => 1.into(),
            _ => Value::Undefined,
        }
    }
    fn set_member(&mut self, object: &Object, name: &str, value: Value) {
        select(name, value.integer());
        say(format!("#{} {name} = {}", object.number(), describe(&value)));
    }
    fn create_object(&mut self, _: Option<&str>) -> Value {
        Object::new(LINE).into()
    }
    fn create_array(&mut self, _: &[Value]) -> Value {
        Value::Undefined
    }
    fn create_function(&mut self, _: &str) -> Value {
        Value::Undefined
    }
    fn elements(&mut self, _: &Object) -> Vec<Value> {
        Vec::new()
    }
    fn invoke(&mut self, object: &Object, function: &str, arguments: &[Value], game: &mut dyn Calls) -> Value {
        if let Some(answer) = answer(function) {
            return answer.into();
        }
        let arguments: Vec<_> = arguments.iter().map(describe).collect();
        say(format!("#{} {function}({})", object.number(), arguments.join(", ")));
        if function == REGISTER {
            let parts: Vec<_> = PARTS.map(|part| Object::new(part as u64).into()).collect();
            game.call(self, function, &parts);
        }
        Value::Undefined
    }
    fn input(&mut self, _: Input, _: &mut dyn Calls) {}
    fn advance(&mut self, _: f32, _: &mut dyn Calls) {}
    fn resize(&mut self, _: [u32; 2]) {}
}
