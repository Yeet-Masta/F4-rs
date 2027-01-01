//! The game's own machine for scripts, in the test process.
//!
//! The game makes it with `BSScript::CreateVirtualMachine` and gives it a number of objects to ask: for the files of
//! scripts, for the number of a form, for the log. Here these are stand-ins. The machine itself, the reader of
//! files and the memory of stacks are the game's.

use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::{CStr, CString, c_char, c_void},
    ptr,
};

use f4_core::name::Name;
use f4_formats::reader;
use f4_oracle::game::Game;
use f4_script::{Handle, Value};

/// What `BSScript::Variable` is: the type, and a value or where it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Variable {
    pub kind: usize,
    pub value: usize,
}

/// A `BSScrapArray`.
#[repr(C)]
struct Array {
    heap: usize,
    items: *const Variable,
    capacity: usize,
    count: u32,
}

/// An object of the original of which only the table of its virtual functions and a few fields matter.
#[repr(C)]
struct Fake {
    functions: *const [*const c_void; 24],
    fields: [usize; 15],
}

/// A `BSScript::IStore`, from which the game reads the file of a class.
#[repr(C)]
struct Store {
    functions: *const [*const c_void; 24],
    /// How many refer to it.
    count: usize,
    fields: [usize; 2],
    /// The name of the open file, a `BSFixedString`.
    name: usize,
    data: Vec<u8>,
    position: usize,
}

const _: () = assert!(size_of::<Variable>() == 0x10 && size_of::<Array>() == 0x20);

thread_local! {
    /// The files of the classes, by name in small letters.
    static FILES: RefCell<HashMap<String, Vec<u8>>> = RefCell::default();
    /// What the log was told, with how bad it is.
    static LOG: RefCell<Vec<(u32, String)>> = RefCell::default();
}

/// Places of the game's functions that the stand-ins need.
const MAKE_TEXT: usize = 0x1_41b4_1d40;
const SET_TEXT: usize = 0x1_41b4_1e70;
const TEXT: usize = 0x1_41b4_1fe0;

/// Where the machine has its base class `IVMObjectBindInterface`.
const OBJECTS: usize = 0x10;

/// Calls a function of the game with up to eight whole numbers or pointers.
macro_rules! call {
    ($address:expr $(, $argument:expr)* => $result:ty) => {{
        // SAFETY: each use names a function of the original with the arguments that it has.
        unsafe {
            let function: unsafe extern "win64" fn($(call!(@word $argument)),*) -> $result =
                std::mem::transmute($address as *const c_void);
            function($($argument as usize),*)
        }
    }};
    (@word $argument:expr) => { usize };
}

/// Makes a `BSFixedString`, which is never freed.
pub fn make_text(text: &str) -> usize {
    let mut made = 0_usize;
    let text = CString::new(text).unwrap();
    call!(MAKE_TEXT, &raw mut made, text.as_ptr() => usize);
    made
}

/// The text of a `BSFixedString`.
fn text(place: *const usize) -> String {
    let text = call!(TEXT, place => *const c_char);
    // SAFETY: the game gives text that ends with a zero, or nothing.
    if text.is_null() { String::new() } else { reader::text(unsafe { CStr::from_ptr(text) }.to_bytes()).into_owned() }
}

/// Reads a field of an object of the game.
pub fn get<T: Copy>(address: usize, offset: usize) -> T {
    // SAFETY: the callers take the places from the original's classes.
    unsafe { ((address + offset) as *const T).read_unaligned() }
}

extern "win64" fn nothing() -> usize {
    0
}

extern "win64" fn yes() -> usize {
    1
}

/// Stands in for `ErrorLogger::PostErrorImpl`.
extern "win64" fn log(_: usize, message: usize, severity: u32) {
    let mut told = 0_usize;
    let functions: usize = get(message, 0);
    call!(get::<usize>(functions, 8), message, &raw mut told => usize);
    LOG.with_borrow_mut(|log| log.push((severity, text(&raw const told))));
}

/// Stands in for `IObjectHandlePolicy::HandleIsType`: the lowest byte of a handle says which types it has. As in the
/// original, all are of the class that all others extend.
extern "win64" fn is_type(_: usize, kind: u32, handle: u64) -> bool {
    const BASE: u32 = u32::MAX;
    handle != Handle::NONE && (kind == BASE || kind < 8 && handle & 1 << kind != 0)
}

/// # Safety
///
/// As for `_strtoi64` of Microsoft's library.
unsafe extern "win64" fn to_integer(text: *const c_char, end: *mut *mut c_char, base: i32) -> i64 {
    // SAFETY: that of Linux has the same arguments.
    unsafe { libc::strtoll(text, end, base) }
}

/// Stands in for `IObjectHandlePolicy::EmptyHandle`.
extern "win64" fn no_handle(_: usize) -> u64 {
    Handle::NONE
}

/// Stands in for `IObjectHandlePolicy::ConvertHandleToString`.
extern "win64" fn name_handle(_: usize, handle: u64, name: usize) {
    let text = CString::new(format!("{handle:08X}")).unwrap();
    call!(SET_TEXT, name, text.as_ptr() => usize);
}

/// # Safety
///
/// As for the original's `IStore::Open`.
unsafe extern "win64" fn open(store: *mut Store, name: *const c_char) -> bool {
    // SAFETY: the game passes the store that it was given, and a name.
    let (store, name) = unsafe { (&mut *store, CStr::from_ptr(name).to_str().unwrap().to_lowercase()) };
    let Some(data) = FILES.with_borrow(|files| files.get(&name).cloned()) else { return false };
    (store.data, store.position) = (data, 0);
    true
}

/// # Safety
///
/// As for the original's `BSStorage::Read`.
unsafe extern "win64" fn read(store: *mut Store, size: usize, to: *mut u8) -> u32 {
    // SAFETY: as above, and the game has room for what it asks for.
    unsafe {
        let store = &mut *store;
        let data = &store.data;
        let Some(bytes) = data.get(store.position..store.position + size) else { return 1 };
        ptr::copy_nonoverlapping(bytes.as_ptr(), to, size);
        store.position += size;
    }
    0
}

unsafe extern "win64" fn size(store: *const Store) -> usize {
    // SAFETY: as above.
    unsafe { (*store).data.len() }
}

unsafe extern "win64" fn position(store: *const Store) -> usize {
    // SAFETY: as above.
    unsafe { (*store).position }
}

unsafe extern "win64" fn seek(store: *mut Store, distance: usize, from: u32) -> u32 {
    // SAFETY: as above.
    let store = unsafe { &mut *store };
    store.position = distance.wrapping_add([0, store.position, store.data.len()][from as usize]);
    0
}

unsafe extern "win64" fn store_name(store: *const Store) -> *const usize {
    // SAFETY: as above.
    unsafe { &raw const (*store).name }
}

/// Memory with zeros that stays until the process ends, as the game keeps what it was given.
fn memory(size: usize) -> usize {
    Box::leak(vec![0_u128; size.div_ceil(16)].into_boxed_slice()).as_mut_ptr().expose_provenance()
}

/// A table of virtual functions. Those that are not named do nothing.
fn functions(named: &[(usize, *const c_void)]) -> *const [*const c_void; 24] {
    let mut functions = Box::new([nothing as *const c_void; 24]);
    for &(place, function) in named {
        functions[place] = function;
    }
    Box::leak(functions)
}

fn fake(named: &[(usize, *const c_void)]) -> usize {
    (&raw const *Box::leak(Box::new(Fake { functions: functions(named), fields: [0; 15] }))).expose_provenance()
}

/// The machine.
pub struct Original<'a> {
    machine: usize,
    _game: &'a mut Game,
}

/// An object in the machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Object(pub usize);

impl<'a> Original<'a> {
    /// A new machine that finds these files by the names of their classes.
    pub fn new(game: &'a mut Game, files: impl IntoIterator<Item = (String, Vec<u8>)>) -> Self {
        /// The value of `iMaxStackDepth:Papyrus` and the others that the game begins with.
        const MEMORY: [usize; 4] = [0x80, 0x200, 0x12c00, 100];
        /// `BSPrecisionTimer::fFrequencyMS`, which the game sets when it starts.
        const TICKS_PER_MILLISECOND: usize = 0x1_4384_5850;
        // SAFETY: a number in the image. The budget that the machine gets only has to be more than it needs.
        unsafe { *game.global::<f32>(TICKS_PER_MILLISECOND) = 1e4 };
        /// Where the game keeps the address of `_strtoi64`, which no other test needs.
        const TO_INTEGER: usize = 0x1_42c1_7d78;
        // SAFETY: a place for the address of a function, and one that does the same.
        unsafe { *game.global::<*const c_void>(TO_INTEGER) = to_integer as _ };
        FILES.set(files.into_iter().map(|(name, data)| (name.to_lowercase(), data)).collect());
        LOG.take();

        let logger = memory(0xa0);
        call!(0x1_4270_a160, logger, c"Papyrus".as_ptr() => usize);
        // SAFETY: the first field is the table of the virtual functions.
        unsafe { *(logger as *mut usize) = functions(&[(1, log as _)]).expose_provenance() };
        let pages = memory(0x40);
        call!(0x1_4271_d270, pages, MEMORY[0], MEMORY[1], MEMORY[2], MEMORY[3] => usize);
        let handles =
            fake(&[(1, is_type as _), (3, yes as _), (4, yes as _), (6, no_handle as _), (15, name_handle as _)]);
        let others = fake(&[]);
        let machine = memory(0xc080);
        call!(0x1_4273_0b50, machine, logger, pages, handles, fake(&[]), others, others, 0, others => usize);

        let store = Box::leak(Box::new(Store {
            functions: functions(&[
                (1, size as _),
                (2, position as _),
                (3, seek as _),
                (4, read as _),
                (6, open as _),
                (8, store_name as _),
                (9, yes as _),
                (10, yes as _),
            ]),
            count: 1,
            fields: [0; 2],
            name: make_text("made up"),
            data: Vec::new(),
            position: 0,
        }));
        let store = &raw const *store;
        let loader = memory(0x40);
        call!(0x1_4271_d990, loader, logger, 1, 0 => usize);
        call!(0x1_4271_db30, loader, &raw const store => usize);
        call!(0x1_4273_16d0, machine, loader => usize);
        Self { machine, _game: game }
    }

    /// Says that a class is one of the game, whose handles have the bit `number`.
    pub fn register(&self, number: u32, class: &str) {
        let class = CString::new(class).unwrap();
        assert!(call!(0x1_4273_2100, self.machine, number, class.as_ptr() => bool));
    }

    /// What the log was told since the last time.
    pub fn log(&self) -> Vec<(u32, String)> {
        LOG.take()
    }

    /// Links a class and gives its `ObjectTypeInfo`.
    pub fn class(&self, name: &str) -> Option<usize> {
        let (name, mut class) = (make_text(name), 0_usize);
        call!(0x1_4273_24d0, self.machine, &raw const name, &raw mut class => bool).then_some(class)
    }

    /// Makes an object that is ready to run functions.
    pub fn object(&self, class: &str) -> Option<Object> {
        /// Says that `OnInit` has run.
        const INITIALIZED: u32 = 2;
        let (name, mut object) = (make_text(class), 0_usize);
        if !call!(0x1_4273_9080, self.machine + OBJECTS, &raw const name, 0, &raw mut object => bool) {
            return None;
        }
        // SAFETY: the flags are the first field of an object, and nobody else uses it now.
        unsafe { *(object as *mut u32) |= INITIALIZED };
        Some(Object(object))
    }

    /// Puts an object on a thing of the game.
    pub fn bind(&self, object: Object, handle: u64) {
        let interface = self.machine + OBJECTS;
        let functions: usize = get(interface, 0);
        call!(get::<usize>(functions, 0x18), interface, &raw const object.0, handle, 0 => usize);
    }

    /// Runs a function of an object, or a global one of a class.
    pub fn call(&self, class: &str, object: Option<Object>, function: &str, arguments: &[Variable]) -> Variable {
        const METHOD: u32 = 0;
        const GLOBAL: u32 = 1;
        let kind = self.class(class).unwrap_or_else(|| panic!("{class} is not linked: {:?}", self.log()));
        let target = object.map_or(Variable::default(), |object| Variable { kind: get(object.0, 8), value: object.0 });
        let call = if object.is_some() { METHOD } else { GLOBAL };
        let name = make_text(function);
        let arguments =
            Array { heap: 0, items: arguments.as_ptr(), capacity: arguments.len(), count: arguments.len() as u32 };
        let query = memory(0x50);
        call!(
            0x1_4275_a6f0, query, call, &raw const kind, &raw const name, &raw const target, &raw const arguments
            => usize
        );
        self.run(query)
    }

    /// Changes a property of an object as the game does it. Returns whether that is possible.
    pub fn set_property(&self, object: Object, name: &str, value: &Variable) -> bool {
        let (name, callback) = (CString::new(name).unwrap(), 0_usize);
        let object = &raw const object.0;
        let is_possible =
            call!(0x1_4273_4970, self.machine, object, name.as_ptr(), &raw const *value, &raw const callback => bool);
        self.settle();
        is_possible
    }

    /// Whether the game can read a property of an object.
    pub fn can_read_property(&self, object: Object, name: &str) -> bool {
        let (name, callback) = (CString::new(name).unwrap(), 0_usize);
        let object = &raw const object.0;
        let can_read = call!(0x1_4273_5000, self.machine, object, name.as_ptr(), &raw const callback => bool);
        self.settle();
        can_read
    }

    /// How many items a function of the game gets if a script gives it this for a `Var[]`.
    pub fn count_items(&self, given: &Variable) -> u32 {
        // One item, which the game has to take away.
        let leftover = memory(size_of::<Variable>());
        let mut items = Array { heap: 0, items: leftover as *const Variable, capacity: 1, count: 1 };
        let mut wrapper = Variable::default();
        call!(0x1_413d_ea00, &raw mut wrapper, &raw const *given, self.machine => usize);
        call!(0x1_413d_de40, &raw const wrapper, &raw mut items, self.machine => usize);
        items.count
    }

    /// Runs what a `RawFuncCallQuery` says to its end, and gives the result.
    fn run(&self, query: usize) -> Variable {
        /// How often the machine may put something off before the script counts as endless.
        const ROUNDS: u32 = 1000;
        const STATE: usize = 0x68;
        const FINISHED: u32 = 1;

        let (none, mut stack) = (0_usize, 0_usize);
        call!(0x1_4274_2070, self.machine, 0, &raw const none, &raw const none, &raw mut stack => usize);
        call!(0x1_4273_e810, self.machine, stack, &raw const query, false => u32);
        for _ in 0..ROUNDS {
            if get::<u32>(stack, STATE) == FINISHED {
                break;
            }
            self.update();
        }
        assert_eq!(get::<u32>(stack, STATE), FINISHED, "the script did not end: {:?}", self.log());
        get(stack, 0x70)
    }

    /// Runs all functions to their ends, if they call none of the game's.
    fn settle(&self) {
        /// A call is put off once, and so is its return.
        const ENOUGH: usize = 4;
        (0..ENOUGH).for_each(|_| self.update());
    }

    /// Lets functions run, and then begins and ends the calls that the machine has put off.
    fn update(&self) {
        /// How many milliseconds the machine may use.
        const BUDGET: f32 = 1e6;
        /// `UpdateTasklets` and `Update`.
        const UPDATES: [usize; 2] = [0x1_4273_1ec0, 0x1_4273_17c0];
        for address in UPDATES {
            // SAFETY: both have this signature.
            unsafe {
                let update: unsafe extern "win64" fn(usize, f32) = std::mem::transmute(address);
                update(self.machine, BUDGET);
            }
        }
    }

    /// The state of an object.
    pub fn state(&self, object: Object) -> String {
        text((object.0 + 0x10) as *const usize)
    }

    /// The variables of an object, those of parents first.
    pub fn variables(&self, object: Object) -> Vec<Value> {
        let count = call!(0x1_426f_4290, get::<usize>(object.0, 8) => u32);
        self.values(object.0 + 0x30, count as usize)
    }

    fn values(&self, first: usize, count: usize) -> Vec<Value> {
        (0..count).map(|index| self.value(&get(first, index * size_of::<Variable>()))).collect()
    }

    /// What a variable means.
    pub fn value(&self, variable: &Variable) -> Value {
        const ARRAYS: u32 = 10;
        const COMPLEX: usize = 0x12;

        let &Variable { kind, value } = variable;
        let raw = if kind < COMPLEX {
            kind as u32
        } else {
            let functions: usize = get(kind & !1, 0);
            call!(get::<usize>(functions, 8), kind & !1 => u32) + if kind & 1 == 1 { ARRAYS } else { 0 }
        };
        match raw {
            1 | 6 | 7 if value == 0 => Value::None,
            1 => {
                let name = Name::new(&text((get::<usize>(value, 8) + 0x10) as *const usize));
                let handle = Handle::from_bits(get(value, 0x20));
                handle.map_or(Value::None, |handle| Value::Object { handle, class: name })
            }
            2 => Value::Text(text(&raw const variable.value).into()),
            3 => Value::Integer(value as i32),
            4 => Value::Number(f32::from_bits(value as u32)),
            5 => Value::Bool(value as u8 != 0),
            6 => self.value(&get(value, 0)),
            7 => {
                let kind: usize = get(value, 0x10);
                let count: u32 = get(kind, 0x30);
                let name = |index: usize| {
                    let mut name = 0_usize;
                    call!(MAKE_TEXT, &raw mut name, c"".as_ptr() => usize);
                    call!(0x1_4271_a210, kind, &raw mut name, index => usize);
                    Name::new(&text(&raw const name))
                };
                let values = self.values(value + 0x20, count as usize);
                let members = values.into_iter().enumerate().map(|(index, value)| (name(index), value)).collect();
                Value::Struct { name: Name::new(&text((kind + 0x10) as *const usize)), members }
            }
            11..=17 if value == 0 => Value::None,
            11..=17 => Value::List(self.values(get(value, 0x18), get::<u32>(value, 0x28) as usize)),
            _ => Value::None,
        }
    }
}
