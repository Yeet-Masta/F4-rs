//! The functions of the game that scripts can call, as the executable registers them.

use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::{CStr, c_char, c_void},
    fmt,
};

use f4_core::name::Name;
use f4_formats::script::Script;
use f4_oracle::data;
use f4_script::{Native, Reading, ValueType};

use super::{
    original::{Original, get, text},
    trap::trap,
    world::memory,
};

/// A function that the game registers.
#[derive(Clone, Debug, PartialEq)]
pub struct Signature {
    pub class: String,
    pub name: String,
    pub parameters: Vec<ValueType>,
    /// How it reads each parameter. The game does not say it: this is what was seen to arrive.
    pub readings: Vec<Reading>,
    pub result: ValueType,
    pub is_method: bool,
    /// The same for what it is called on.
    pub receiver: Option<Reading>,
    pub is_latent: bool,
    pub is_immediate: bool,
}

impl Signature {
    /// Whether a function of the port is the same for scripts, and gets the same.
    pub fn fits<E>(&self, native: &Native<E>) -> bool {
        self.parameters == native.parameters()
            && self.readings == native.readings()
            && self.result == *native.result()
            && self.receiver == native.receiver()
            && (self.is_latent, self.is_immediate) == (native.is_latent(), native.is_immediate())
    }
}

thread_local! {
    /// The functions that the game registered, as `NF_util::NativeFunctionBase`.
    static BOUND: RefCell<Vec<usize>> = RefCell::default();
}

/// Stands in for `VirtualMachine::BindNativeMethod`.
extern "win64" fn bind(_: usize, function: usize) -> bool {
    const COUNT: usize = 8;
    // SAFETY: the game passes a function that it has just made. From now on, the test has it too.
    unsafe { *((function + COUNT) as *mut u32) += 1 };
    BOUND.with_borrow_mut(|bound| bound.push(function));
    true
}

const NAME: usize = 0x10;
const CLASS: usize = 0x18;
const IS_IMMEDIATE: usize = 0x41;

/// Stands in for `VirtualMachine::SetCallableFromTasklets`.
unsafe extern "win64" fn set_immediate(
    _: usize,
    class: *const c_char,
    _state: usize,
    name: *const c_char,
    is_immediate: bool,
) {
    // SAFETY: the game passes text that ends with a zero.
    let [class, name] = [class, name].map(|name| unsafe { CStr::from_ptr(name) }.to_str().unwrap());
    let is_meant = |&function: &usize| {
        let [named, of] = [NAME, CLASS].map(|place| text((function + place) as _));
        named.eq_ignore_ascii_case(name) && of.eq_ignore_ascii_case(class)
    };
    match BOUND.with_borrow(|bound| bound.iter().copied().find(is_meant)) {
        // SAFETY: a flag of a function that the game has made.
        Some(function) => unsafe { *((function + IS_IMMEDIATE) as *mut bool) = is_immediate },
        None => eprintln!("{class}.{name} is not there to be called at once"),
    }
}

/// The scripts of the game without its add-ons, by class.
pub fn scripts() -> HashMap<String, Vec<u8>> {
    let archives = data::archives();
    let (_, archive) = archives.iter().find(|(path, _)| path.ends_with("Fallout4 - Misc.ba2")).unwrap();
    let mut files = HashMap::new();
    for entry in archive.entries() {
        if data::path_of(entry).to_lowercase().ends_with(".pex") {
            let data = archive.read(entry).unwrap();
            let class = Script::read(&data).unwrap().objects[0].name.to_lowercase();
            files.insert(class, data);
        }
    }
    files
}

/// Lets the game register all its functions, and puts a trap in the place of each.
pub fn register(original: &Original<'_>) -> Vec<Signature> {
    /// `GameScript::BindEverythingToScript`.
    const BIND_ALL: usize = 0x1_413e_6bc0;
    /// Where the machine's table has `BindNativeMethod` and `SetCallableFromTasklets`.
    const BIND: usize = 0xd8 / 8;
    const SET_IMMEDIATE: usize = 0xe0 / 8;
    /// More than the table has.
    const TABLE: usize = 96;
    /// Where a function has the address of what it calls.
    const CALLED: usize = 0x50;

    let machine = original.machine;
    let functions: usize = get(machine, 0);
    let real_bind: usize = get(functions, BIND * 8);
    let changed = memory(TABLE);
    for place in 0..TABLE {
        // SAFETY: the table has as many places, and the image goes on behind the original's.
        unsafe { *changed.add(place) = get(functions, place * 8) };
    }
    BOUND.take();
    // SAFETY: the stand-ins have the signatures of what the table had. The machine gets its own table back before anybody
    // else uses it. `BIND_ALL` takes a pointer to a smart pointer to the machine.
    unsafe {
        *changed.add(BIND) = (bind as *const c_void).addr();
        *changed.add(SET_IMMEDIATE) = (set_immediate as *const c_void).addr();
        *(machine as *mut usize) = changed.expose_provenance();
        let bind_all: unsafe extern "win64" fn(*const usize) = std::mem::transmute(BIND_ALL as *const c_void);
        bind_all(&raw const machine);
        *(machine as *mut usize) = functions;
    }
    let bound = BOUND.take();
    for &function in &bound {
        // SAFETY: the signature of `BindNativeMethod`, and a field of a function that nobody has called yet.
        let is_taken = unsafe {
            *((function + CALLED) as *mut usize) = (trap as *const c_void).addr();
            let bind: unsafe extern "win64" fn(usize, usize) -> bool = std::mem::transmute(real_bind as *const c_void);
            bind(machine, function)
        };
        let Signature { class, name, .. } = signature(function);
        assert!(is_taken, "the script of {class} declares {name} in another way: {:?}", original.log());
    }
    bound.into_iter().map(signature).collect()
}

fn signature(function: usize) -> Signature {
    /// Each parameter has its name and its type.
    const PARAMETER: usize = 0x10;
    let entries: usize = get(function, 0x30);
    let count = usize::from(get::<u16>(function, 0x38));
    let is_method = !get::<bool>(function, 0x40);
    Signature {
        name: text((function + NAME) as _),
        class: text((function + CLASS) as _),
        parameters: (0..count).map(|index| value_type(get(entries, index * PARAMETER + 8))).collect(),
        readings: vec![Reading::Plain; count],
        result: value_type(get(function, 0x28)),
        is_method,
        receiver: is_method.then_some(Reading::Plain),
        is_immediate: get(function, IS_IMMEDIATE),
        is_latent: get(function, 0x42),
    }
}

impl fmt::Display for Signature {
    /// As one would declare it in Rust.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fn rust(kind: &ValueType, reading: Reading) -> String {
            match (kind, reading) {
                (ValueType::None, _) => "()".into(),
                (ValueType::Text, _) => "Arc<str>".into(),
                (ValueType::Integer, Reading::Unsigned) => "u32".into(),
                (ValueType::Integer, _) => "i32".into(),
                (ValueType::Number, _) => "f32".into(),
                (ValueType::Bool, _) => "bool".into(),
                (ValueType::Any, _) => "Value".into(),
                (ValueType::Object(_), Reading::Script) => "Option<Scripted>".into(),
                (ValueType::Object(class), Reading::MaybeCarried) if *class == Name::new("Form") => {
                    "Option<FormOrItem>".into()
                }
                (ValueType::Object(_), Reading::MaybeCarried) => "Option<ReferenceOrItem>".into(),
                (ValueType::Object(class) | ValueType::Struct(class), _) => format!("Option<Object<{class}>>"),
                (ValueType::List(element), _) => format!("Vec<{}>", rust(element, reading)),
            }
        }

        let receiver = self.receiver.map(|reading| match reading {
            Reading::Plain | Reading::Unsigned => format!("Object<{}>", self.class),
            Reading::MaybeCarried => "ReferenceOrItem".into(),
            Reading::Script => "Scripted".into(),
        });
        let parameters = self.parameters.iter().zip(&self.readings).map(|(kind, &reading)| rust(kind, reading));
        let parameters: Vec<_> = receiver.into_iter().chain(parameters).collect();
        let result = rust(&self.result, Reading::Plain);
        let result = if self.is_latent { format!("Option<Waiting<{result}>>") } else { result };
        let at_once = if self.is_immediate { " at once" } else { "" };
        write!(f, "{}.{}({}) -> {result}{at_once}", self.class, self.name, parameters.join(", "))
    }
}

/// What a `BSScript::TypeInfo` means.
pub fn value_type(kind: usize) -> ValueType {
    const ARRAYS: usize = 10;
    const COMPLEX: usize = 0x12;
    if kind >= COMPLEX {
        let class = kind & !1;
        let name = Name::new(&text((class + 0x10) as _));
        let kind_of: extern "win64" fn(usize) -> u32 =
            // SAFETY: the second virtual function of a type says what it is.
            unsafe { std::mem::transmute(get::<usize>(get(class, 0), 8)) };
        let plain = if kind_of(class) == 1 { ValueType::Object(name) } else { ValueType::Struct(name) };
        return if kind & 1 == 1 { ValueType::List(Box::new(plain)) } else { plain };
    }
    match kind {
        0 => ValueType::None,
        2 => ValueType::Text,
        3 => ValueType::Integer,
        4 => ValueType::Number,
        5 => ValueType::Bool,
        6 => ValueType::Any,
        _ if kind > ARRAYS => ValueType::List(Box::new(value_type(kind - ARRAYS))),
        _ => panic!("no type has the number {kind}"),
    }
}
