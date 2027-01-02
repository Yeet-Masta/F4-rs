//! How the game's own machine is told to stand still, and to save and load. The port does the same with what it gives.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::c_void,
    mem, ptr,
};

use f4_core::name::Name;
use f4_forms::{FormId, script::Script};
use f4_oracle::game::Game;
use f4_save::{
    FormNumbers, Reader, Writer,
    scripts::{Callback, GameCallback, LatentCallback, Scripts},
};
use f4_script::{Given, Handle, Keeper, Ticket};

use super::{
    original::{self, Original},
    world,
};

/// Where the machine has its base class `IVMSaveLoadInterface`.
const SAVES: usize = 0x18;
/// The same for `IVMObjectBindInterface`.
const OBJECTS: usize = 0x10;

thread_local! {
    /// Whether the game wants its machine to stand still.
    static STANDS_STILL: Cell<bool> = const { Cell::new(false) };
    /// The `CustomEventHandler` that has to hear when the machine is saved, and what it is given then.
    static BEFORE_SAVING: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
    /// Who waits for a result of the game's machine, by number.
    static CALLBACKS: RefCell<HashMap<u32, usize>> = RefCell::default();
    /// The numbers of the forms that the save names by their place.
    static FORMS: RefCell<FormNumbers> = RefCell::default();
}

/// Stands in for `MemoryManager::GetThreadScrapHeap`. The functions of that heap are replaced too and use no field of it,
/// but the game does not unpack functions if it gets none.
extern "win64" fn scratch_heap(_: usize) -> *const u64 {
    static HEAP: u64 = 0;
    &raw const HEAP
}

/// A `BSStorage` that reads and writes memory.
#[repr(C)]
struct Storage {
    functions: *const [*const c_void; 8],
    /// How many refer to it, and the buffer that it does not have.
    fields: [usize; 3],
    data: Vec<u8>,
    position: usize,
}

/// # Safety
///
/// As for the original's `BSStorage::Read`.
unsafe extern "win64" fn read(storage: *mut Storage, size: usize, to: *mut u8) -> u32 {
    // SAFETY: the game passes the storage that it was given, and has room for what it asks for.
    unsafe {
        let storage = &mut *storage;
        let data = &storage.data;
        let Some(bytes) = data.get(storage.position..storage.position + size) else { return 1 };
        ptr::copy_nonoverlapping(bytes.as_ptr(), to, size);
        storage.position += size;
    }
    0
}

/// # Safety
///
/// As for the original's `BSStorage::Write`.
unsafe extern "win64" fn write(storage: *mut Storage, size: usize, from: *const u8) -> u32 {
    // SAFETY: the game passes the storage that it was given, and as many bytes as it says.
    unsafe {
        let storage = &mut *storage;
        storage.data.extend_from_slice(std::slice::from_raw_parts(from, size));
    }
    0
}

extern "win64" fn nothing() -> usize {
    0
}

/// A table of virtual functions, which stays until the process ends. Those that are not named do nothing.
fn table<const N: usize>(named: &[(usize, *const c_void)]) -> *const [*const c_void; N] {
    let mut functions = Box::new([nothing as *const c_void; N]);
    for &(place, function) in named {
        functions[place] = function;
    }
    Box::leak(functions)
}

impl Storage {
    fn new(data: Vec<u8>) -> Self {
        Self { functions: table(&[(4, read as _), (5, write as _)]), fields: [0; 3], data, position: 0 }
    }
}

/// An object of the game with a table and a few fields.
fn fake(named: &[(usize, *const c_void)], fields: [usize; 7]) -> usize {
    let object: &mut [usize; 8] = Box::leak(Box::default());
    object[0] = table::<24>(named).expose_provenance();
    object[1..].copy_from_slice(&fields);
    object.as_mut_ptr().expose_provenance()
}

/// Calls a virtual function of an object of the game.
macro_rules! call_virtual {
    ($object:expr, $place:expr $(, $argument:expr)* => $result:ty) => {{
        let object: usize = $object;
        let function: usize = original::get(original::get(object, 0), $place * size_of::<usize>());
        // SAFETY: each use names a function of the original with the arguments that it has.
        unsafe {
            let function: unsafe extern "win64" fn(usize $(, call_virtual!(@word $argument))*) -> $result =
                mem::transmute(function);
            function(object $(, $argument as usize)*)
        }
    }};
    (@word $argument:expr) => { usize };
}

/// Stands in for `IClientVM::ShouldFreeze`.
extern "win64" fn stands_still(_: usize) -> bool {
    STANDS_STILL.get()
}

/// Stands in for `IClientVM::PreSave`.
extern "win64" fn before_saving(_: usize) {
    /// `CustomEventHandler::PreSave`, which adds the names of events to the texts of the machine.
    const ADD_TEXTS: usize = 0x1_4131_2bb0;
    if let Some((handler, interface)) = BEFORE_SAVING.get() {
        call!(ADD_TEXTS, handler, interface => usize);
    }
}

/// Stands in for functions of `IObjectHandlePolicy` that say where a script has moved to.
extern "win64" fn no_handle(_: usize, _: u64) -> u64 {
    Handle::NONE
}

/// The scripts of the first form have moved to the second one.
pub const MOVED: [Handle; 2] = [Handle::Form(FormId(0x801)), Handle::Form(FormId(0x3001))];

/// Stands in for `IObjectHandlePolicy::GetHandleScriptsMovedFrom`.
extern "win64" fn moved_from(_: usize, handle: u64) -> u64 {
    if handle == MOVED[1].bits() { MOVED[0].bits() } else { Handle::NONE }
}

/// Stands in for `IObjectHandlePolicy::GetHandleType`: all things are of the first kind.
extern "win64" fn kind_of_thing(_: usize, _: u64, kind: *mut u32) -> bool {
    // SAFETY: the game has room for a number.
    unsafe { *kind = 0 };
    true
}

/// Where a made-up callback has the number that it was given.
const NUMBER: usize = 0x18;

/// Stands in for `IStackCallbackSaveInterface::SaveStackCallback`. The result goes to a stack with the number that the
/// callback has, as the game would write that.
extern "win64" fn save_callback(_: usize, storage: *mut Storage, callback: *const usize) -> bool {
    const LATENT: u8 = 2;
    // SAFETY: the game passes its own pointer to a callback, or to none.
    let callback = unsafe { *callback };
    let mut bytes = vec![0];
    if callback != 0 {
        let number: u32 = original::get(callback, NUMBER);
        // SAFETY: the second field counts who has it. Now that is the save too, as the stack goes away with its machine.
        unsafe { *((callback + 8) as *mut u32) += 1 };
        CALLBACKS.with_borrow_mut(|callbacks| callbacks.insert(number, callback));
        bytes = [&[LATENT][..], &number.to_le_bytes(), &[1], &1_u32.to_le_bytes()].concat();
    }
    // SAFETY: as above.
    unsafe { write(storage, bytes.len(), bytes.as_ptr()) == 0 }
}

/// Stands in for `IStackCallbackSaveInterface::LoadStackCallback`.
extern "win64" fn load_callback(_: usize, storage: *mut Storage, _: *mut bool, callback: *mut usize) -> bool {
    let (mut kind, mut rest) = (0_u8, [0_u8; 9]);
    // SAFETY: as above.
    unsafe {
        assert_eq!(read(storage, 1, &raw mut kind), 0);
        *callback = 0;
        if kind != 0 {
            assert_eq!(read(storage, rest.len(), rest.as_mut_ptr()), 0);
            let number = u32::from_le_bytes(*rest.first_chunk().unwrap());
            let Some(found) = CALLBACKS.with_borrow(|callbacks| callbacks.get(&number).copied()) else { return true };
            // The second field counts who has it.
            *((found + 8) as *mut u32) += 1;
            *callback = found;
        }
    }
    true
}

/// Stands in for the function that writes which form is meant, with our own list of forms.
extern "win64" fn write_form(_: usize, storage: *mut Storage, form: u32) -> bool {
    let bytes = FORMS.with_borrow_mut(|forms| {
        let mut writer = Writer::new(forms);
        writer.form(FormId(form));
        writer.finish()
    });
    // SAFETY: as above.
    unsafe { write(storage, bytes.len(), bytes.as_ptr()) == 0 }
}

/// Stands in for the function that reads it.
extern "win64" fn read_form(_: usize, storage: *mut Storage, form: *mut u32) -> bool {
    let mut bytes = [0; 3];
    // SAFETY: as above, and the game has room for a number.
    unsafe {
        assert_eq!(read(storage, bytes.len(), bytes.as_mut_ptr()), 0);
        *form = FORMS.with_borrow(|forms| Reader::new(&bytes, forms, 68).form().unwrap()).0;
    }
    true
}

/// Knows that results go to a stack with the number of the ticket, as [`save_callback`] writes it.
#[derive(Default)]
pub struct Tickets {
    /// The class of the game that all things have, if there is one.
    pub class: Option<Name>,
    /// What the forms of things say.
    pub scripts: HashMap<FormId, Vec<Script>>,
}

impl Keeper for Tickets {
    fn given(&self, handle: Handle) -> Given<'_> {
        world::given(&self.scripts, handle)
    }

    fn callback(&self, ticket: Ticket) -> Option<Callback> {
        let latent = LatentCallback { stack: ticket.0, wants_result: true };
        Some(Callback { kind: GameCallback::Latent(latent), waiting_calls: 1 })
    }

    fn ticket(&mut self, callback: &Callback) -> Option<Ticket> {
        match &callback.kind {
            GameCallback::Latent(latent) => Some(Ticket(latent.stack)),
            GameCallback::Event(_) => None,
        }
    }

    fn moved_from(&self, handle: Handle) -> Option<Handle> {
        (handle == MOVED[1]).then_some(MOVED[0])
    }

    fn class_of(&self, _: Handle) -> Option<Name> {
        self.class
    }
}

/// Reads what a save says about scripts.
pub fn read_scripts(data: &[u8]) -> Scripts {
    FORMS.with_borrow(|forms| Scripts::read(Reader::new(data, forms, 68)).unwrap())
}

/// Names forms by their places in this list from now on, as a save does.
pub fn set_forms(forms: FormNumbers) {
    FORMS.set(forms);
}

/// Writes what a save says about scripts.
pub fn write_scripts(scripts: &Scripts) -> Vec<u8> {
    FORMS.with_borrow_mut(|forms| {
        let mut writer = Writer::new(forms);
        scripts.write(&mut writer);
        writer.finish()
    })
}

/// The game's own functions for the thing that a script is on, above ours for the number of a form.
fn handles() -> usize {
    /// Of `GameScript::BaseHandleReaderWriter`: `WriteHandle`, `ReadHandle` and `ReadHandleNoRemap`.
    const WRITE: usize = 0x1_412e_44a0;
    const READ: usize = 0x1_412e_4600;
    const READ_AS_IT_IS: usize = 0x1_412e_4690;
    let policy = fake(&[(6, no_handle as _), (11, no_handle as _)], [0; 7]);
    let functions = [
        (2, WRITE as *const c_void),
        (3, READ as _),
        (4, READ_AS_IT_IS as _),
        (5, write_form as _),
        (6, read_form as _),
    ];
    fake(&functions, [policy, 0, 0, 0, 0, 0, 0])
}

/// The function for the heap of a thread.
const SCRATCH_HEAP: usize = 0x1_41b0_e470;

/// Replaces what machines need before they can be saved.
pub fn prepare(game: &mut Game) {
    // SAFETY: it has no arguments that matter, and the result is used as said above.
    unsafe { game.replace(SCRATCH_HEAP, scratch_heap as _) };
}

/// Where the machine has those that it asks.
const HANDLES: usize = 0x90;
const BINDER: usize = 0x98;
const CLIENT: usize = 0xa0;
const CALLBACK_KEEPER: usize = 0xa8;

/// Where the game has its `CustomEventHandler`.
const CUSTOM_EVENTS: usize = 0x1_45ad_ccc0;

/// How many lists of what waits are before the custom events in a save, and how many behind them. Here all are empty.
const LISTS_BEFORE: usize = 14;
const LISTS_BEHIND: usize = 16;
const LIST: usize = size_of::<u32>();

/// Saves and loads the game's machine.
pub struct Saver {
    machine: usize,
    /// The `CustomEventHandler` that belongs to it, if the test has one.
    custom_events: Option<usize>,
}

impl Saver {
    /// Gives the machine what it asks while it is saved.
    pub fn new(original: &Original<'_>, has_custom_events: bool) -> Self {
        let machine = original.machine;
        let handles: usize = original::get(machine, HANDLES);
        // SAFETY: fields of the machine, and the table of the made-up object that it was given for handles. All that they
        // point to stays until the process ends.
        unsafe {
            *((machine + CLIENT) as *mut usize) = fake(&[(1, stands_still as _), (2, before_saving as _)], [0; 7]);
            *((machine + CALLBACK_KEEPER) as *mut usize) =
                fake(&[(1, save_callback as _), (2, load_callback as _)], [0; 7]);
        }
        set_function(handles, 10, moved_from as _);
        STANDS_STILL.set(false);
        let custom_events = has_custom_events.then(|| original::get(CUSTOM_EVENTS, 0));
        BEFORE_SAVING.set(custom_events.map(|handler| (handler, machine + SAVES)));
        Self { machine, custom_events }
    }

    /// Gives the machine an object that puts scripts on things, if the test has none of the game. All things are of the
    /// first kind then.
    pub fn make_binder(&self) {
        // SAFETY: as above.
        unsafe { *((self.machine + BINDER) as *mut usize) = fake(&[], [0, self.machine + OBJECTS, 0, 0, 0, 0, 0]) };
        set_function(original::get(self.machine, HANDLES), 2, kind_of_thing as _);
    }

    /// Lets the machine stop its stacks, as it does before it saves.
    fn freeze(&self, original: &Original<'_>) {
        /// Where the machine says how far it is, and that all stands still.
        const FREEZING: usize = 0xbdf4;
        const FROZEN: u32 = 2;
        STANDS_STILL.set(true);
        for _ in 0..10 {
            original.update(0.0);
            original.run_scripts(0.0);
            if original::get::<u32>(self.machine, FREEZING) == FROZEN {
                return;
            }
        }
        panic!("the original does not stand still: {:?}", original.log());
    }

    /// What a save would say, or nothing if the original cannot save.
    pub fn save(&self, original: &Original<'_>) -> Option<Vec<u8>> {
        const SAVE: usize = 1;
        const CLEAN_UP: usize = 5;
        /// `CustomEventHandler::SaveGame`.
        const SAVE_CUSTOM_EVENTS: usize = 0x1_4131_2cc0;
        const VERSION: u16 = 17;

        self.freeze(original);
        let mut storage = Storage::new(Vec::new());
        let interface = self.machine + SAVES;
        let mut is_saved = call_virtual!(interface, SAVE, &raw mut storage, handles(), false => bool);
        storage.data.extend(VERSION.to_le_bytes());
        storage.data.extend([0; LISTS_BEFORE * LIST]);
        match self.custom_events {
            Some(handler) => {
                is_saved &= call!(SAVE_CUSTOM_EVENTS, handler, interface, &raw mut storage => bool);
            }
            None => storage.data.extend([0; LIST]),
        }
        storage.data.extend([0; LISTS_BEHIND * LIST]);
        call_virtual!(interface, CLEAN_UP => usize);
        STANDS_STILL.set(false);
        is_saved.then_some(storage.data)
    }

    /// Loads what a save says. Returns whether all of it could be used.
    pub fn load(&self, original: &Original<'_>, data: &[u8]) -> bool {
        const LOAD: usize = 2;
        const CLEAN_UP: usize = 6;
        /// `CustomEventHandler::LoadGame`.
        const LOAD_CUSTOM_EVENTS: usize = 0x1_4131_2e60;
        /// `GetSaveRemappedHandle` of those that know handles.
        const TODAY: usize = 11;

        let handles_of_machine: usize = original::get(self.machine, HANDLES);
        let before = set_function(handles_of_machine, TODAY, no_handle as _);
        self.freeze(original);
        let mut storage = Storage::new(data.to_vec());
        let (mut is_valid, mut is_missing) = (true, false);
        let interface = self.machine + SAVES;
        let mut is_loaded = call_virtual!(
            interface, LOAD, &raw mut storage, handles(), &raw mut is_valid, &raw mut is_missing => bool
        );
        storage.position += size_of::<u16>() + LISTS_BEFORE * LIST;
        match self.custom_events {
            Some(handler) => {
                is_loaded &= call!(LOAD_CUSTOM_EVENTS, handler, interface, &raw mut storage, &raw mut is_valid => bool);
            }
            None => storage.position += LIST,
        }
        assert!(is_loaded && !is_missing, "{:?}", original.log());
        assert_eq!(storage.position + LISTS_BEHIND * LIST, data.len(), "the original has not read everything");
        call_virtual!(interface, CLEAN_UP => usize);
        STANDS_STILL.set(false);
        set_function(handles_of_machine, TODAY, before);
        self.count_frozen();
        is_valid
    }

    /// The original counts stopped stacks that it could not load, and then crashes when it saves with none of them left.
    fn count_frozen(&self) {
        /// The first stopped stack, and how many there are.
        const FIRST: usize = 0xbde8;
        const COUNT: usize = 0xbdf0;
        if original::get::<usize>(self.machine, FIRST) == 0 {
            // SAFETY: a number of the machine, which nobody uses now.
            unsafe { *((self.machine + COUNT) as *mut u32) = 0 };
        }
    }
}

/// Changes one of the virtual functions of an object of the test. Returns the one before.
fn set_function(object: usize, place: usize, function: *const c_void) -> *const c_void {
    let entry = original::get::<usize>(object, 0) + place * size_of::<usize>();
    // SAFETY: tests make these tables, which stay until the process ends.
    unsafe { ptr::replace(entry as *mut *const c_void, function) }
}
