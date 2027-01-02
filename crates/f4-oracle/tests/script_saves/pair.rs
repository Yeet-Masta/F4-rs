//! The game's own machine and the port, both of which save and load.

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeSet, HashMap, HashSet},
    ffi::{CString, c_char, c_void},
    mem, ptr,
    rc::Rc,
    time::Duration,
};

use f4_core::name::Name;
use f4_formats::script::Script;
use f4_forms::FormId;
use f4_oracle::game::Game;
use f4_save::{
    FormNumbers, Reader, Writer,
    scripts::{self, Callback, GameCallback, LatentCallback},
};
use f4_script::{Handle, Keeper, Loaded, Machine, Natives, ObjectId, Run, StackId, Surroundings, Ticket, Time, Value};

use super::{
    deeds::{self, OURS, THEIRS},
    original::{self, Files, Object, Original, Variable},
};

/// Where the machine has its base class `IVMSaveLoadInterface`.
const SAVES: usize = 0x18;
/// The same for `IVMObjectBindInterface`.
const OBJECTS: usize = 0x10;

thread_local! {
    /// The machine that the game made last.
    static MACHINE: Cell<usize> = const { Cell::new(0) };
    /// Whether the game wants its machine to stand still.
    static STANDS_STILL: Cell<bool> = const { Cell::new(false) };
    /// Who waits for a result of the game's machine, by number.
    static CALLBACKS: RefCell<HashMap<u32, usize>> = RefCell::default();
    /// The numbers of the forms that the save names by their place.
    static FORMS: RefCell<FormNumbers> = RefCell::default();
}

/// Stands in for the function that tells the game how many stacks there are. It only is the first to hear of a machine.
extern "win64" fn remember_machine(numbers: usize, _: usize) {
    const NUMBERS: usize = 0x28;
    MACHINE.set(numbers - NUMBERS);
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

/// The files of scripts, and what the things are that they are on: each class of the game has a bit in the number of a
/// form.
pub struct World {
    files: Files,
    kinds: Vec<Name>,
}

impl Surroundings for World {
    fn script(&mut self, class: Name) -> Option<Script> {
        Some(Script::read(self.files.get(&class.to_lowercase())?).unwrap())
    }

    fn describe(&self, handle: Option<Handle>) -> String {
        describe(handle)
    }

    fn is_kind(&self, handle: Handle, class: Name) -> Option<bool> {
        let bit = self.kinds.iter().position(|&kind| kind == class)?;
        Some(handle.bits() >> bit & 1 == 1)
    }
}

pub fn describe(handle: Option<Handle>) -> String {
    format!("{:08X}", handle.map_or(Handle::NONE, Handle::bits))
}

/// Knows that results go to a stack with the number of the ticket, as [`save_callback`] writes it.
#[derive(Default)]
pub struct Tickets {
    /// The scripts that come from a plugin, as a save said.
    from_plugins: HashSet<ObjectId>,
    /// The class of the game that all things have, if there is one.
    class: Option<Name>,
}

impl Keeper for Tickets {
    fn is_from_plugin(&self, object: ObjectId) -> bool {
        self.from_plugins.contains(&object)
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

/// The same object in both machines.
#[derive(Clone, Copy, Debug)]
pub struct Twin {
    pub theirs: Object,
    pub ours: ObjectId,
}

/// Both machines, which know the same scripts.
pub struct Pair<'a> {
    original: Original<'a>,
    /// Where the original has its machine.
    address: usize,
    pub machine: Machine,
    pub world: World,
    pub natives: Natives<World>,
    keeper: Tickets,
}

/// The function that tells the game how many stacks there are, see [`remember_machine`].
const ADD_LISTENER: usize = 0x1_4276_8a70;
const SCRATCH_HEAP: usize = 0x1_41b0_e470;

impl<'a> Pair<'a> {
    /// New machines without objects. `kinds` are the classes of the game.
    pub fn new(game: &'a mut Game, files: &Files, kinds: &[&str]) -> Self {
        // SAFETY: both take the same arguments as what they stand in for. Nothing in these tests needs to hear how many
        // stacks there are.
        unsafe {
            game.replace(ADD_LISTENER, remember_machine as _);
            game.replace(SCRATCH_HEAP, scratch_heap as _);
        }
        OURS.take();
        let original = Original::new(game, Files::clone(files));
        let address = MACHINE.get();
        for (number, kind) in (0..).zip(kinds) {
            original.register(number, kind);
        }
        original.add_deeds();

        /// Where the machine has those that it asks.
        const HANDLES: usize = 0x90;
        const BINDER: usize = 0x98;
        const CLIENT: usize = 0xa0;
        const CALLBACK_KEEPER: usize = 0xa8;
        let handles: usize = original::get(address, HANDLES);
        let mut known: Vec<_> = {
            let functions: [*const c_void; 24] = original::get(original::get(handles, 0), 0);
            functions.into_iter().enumerate().collect()
        };
        // `GetHandleScriptsMovedFrom` and `GetSaveRemappedHandle`.
        known.extend([(2, kind_of_thing as _), (10, moved_from as _), (11, no_handle as _)]);
        // SAFETY: fields of the machine that was just made and of the made-up object that it was given. All that they point
        // to stays until the process ends.
        unsafe {
            *(handles as *mut usize) = table::<24>(&known).expose_provenance();
            *((address + BINDER) as *mut usize) = fake(&[], [0, address + OBJECTS, 0, 0, 0, 0, 0]);
            *((address + CLIENT) as *mut usize) = fake(&[(1, stands_still as _)], [0; 7]);
            *((address + CALLBACK_KEEPER) as *mut usize) =
                fake(&[(1, save_callback as _), (2, load_callback as _)], [0; 7]);
        }
        STANDS_STILL.set(false);

        let world = World { files: Files::clone(files), kinds: kinds.iter().map(|kind| Name::new(kind)).collect() };
        let keeper = Tickets { class: world.kinds.first().copied(), ..Tickets::default() };
        Self { original, address, machine: Machine::default(), world, natives: deeds::natives(), keeper }
    }

    /// Makes an object with both, and puts it on a form.
    pub fn object(&mut self, class: &str, form: u32) -> Twin {
        let theirs = self.original.object(class).unwrap_or_else(|| panic!("{class}: {:?}", self.original.log()));
        let ours = self.machine.create(&mut self.world, Name::new(class)).unwrap();
        let handle = Handle::Form(FormId(form));
        self.original.bind(theirs, handle.bits());
        self.machine.bind(ours, handle);
        Twin { theirs, ours }
    }

    /// Takes an object off its thing.
    pub fn unbind(&mut self, object: Twin) {
        self.original.unbind(object.theirs);
        self.machine.unbind(object.ours);
        self.original.let_go(object.theirs);
    }

    /// The object of this class on a form in both, if they have it.
    pub fn find(&self, class: &str, handle: Handle) -> Option<Twin> {
        /// `VirtualMachine::FindBoundObject`.
        const FIND: usize = 0x1_4273_4060;
        let (name, mut theirs) = (CString::new(class).unwrap(), 0_usize);
        // SAFETY: the function has these arguments. It counts us among those that have the object, which is right.
        let is_found = unsafe {
            let find: unsafe extern "win64" fn(usize, u64, *const c_char, bool, *mut usize, bool) -> bool =
                mem::transmute(FIND);
            find(self.address, handle.bits(), name.as_ptr(), true, &raw mut theirs, true)
        };
        let ours = self.machine.objects_on(handle).iter().copied();
        let ours = ours.clone().find(|&object| self.machine.class_of(object) == Some(Name::new(class)));
        assert_eq!(is_found, ours.is_some(), "{class} on {handle:?}");
        ours.map(|ours| Twin { theirs: Object(theirs), ours })
    }

    /// Puts one object into a property of another.
    pub fn give(&mut self, object: Twin, name: &str, other: Twin) {
        let theirs = Variable { kind: original::get(other.theirs.0, 8), value: other.theirs.0 };
        assert!(self.original.set_property(object.theirs, name, &theirs));
        let class = self.machine.class_of(other.ours).unwrap();
        let ours = Value::Object { handle: self.machine.handle(other.ours).unwrap(), class };
        self.machine.set_property(&self.natives, &mut self.world, object.ours, Name::new(name), ours).unwrap();
    }

    /// Lets both machines call a function with a text and a number in the next update. The result gets this number.
    pub fn start(&mut self, number: u32, class: &str, object: Option<Twin>, function: &str, (who, with): (&str, i32)) {
        let given =
            [Variable { kind: 2, value: original::make_text(who) }, Variable { kind: 3, value: with as u32 as usize }];
        self.original.start(number, class, object.map(|object| object.theirs), function, &given);
        let run = Run {
            target: object.map(|object| self.machine.handle(object.ours).unwrap()),
            class: Name::new(class),
            function: Name::new(function),
            arguments: vec![Value::Text(who.into()), Value::Integer(with)],
            ticket: Some(Ticket(number)),
        };
        assert!(self.machine.run(&mut self.world, run), "{class} has no {function}");
    }

    /// Ends the wait of a stack.
    pub fn end_wait(&mut self, stack: u32, result: i32) {
        for diary in [&OURS, &THEIRS] {
            diary.with_borrow_mut(|diary| diary.waiting.retain(|&other| other != stack));
        }
        self.original.end_wait(stack, &Variable { kind: 3, value: result as u32 as usize });
        self.machine.resume(&self.natives, &mut self.world, StackId(stack), Value::Integer(result));
    }

    /// Lets scripts run, and then updates, in this many milliseconds each. Returns what happened, which has to be the same.
    pub fn frame(&mut self, scripts: f32, update: f32, what: &str) -> Vec<String> {
        let length = |milliseconds: f32| Duration::from_secs_f32(milliseconds / 1000.0);
        let mut clock = deeds::clock(&OURS);
        self.original.run_scripts(scripts);
        self.machine.run_scripts(&self.natives, &mut self.world, Time::new(length(scripts), &mut clock));
        self.original.update(update);
        self.machine.update(&self.natives, &mut self.world, Time::new(length(update), &mut clock));

        let [mut ours, mut theirs] =
            [&OURS, &THEIRS].map(|diary| diary.with_borrow_mut(|diary| mem::take(&mut diary.events)));
        ours.extend(self.machine.take_finished().iter().map(|one| format!("{} gave {:?}", one.ticket.0, one.value)));
        theirs.extend(self.original.ended().iter().map(|(number, value)| format!("{number} gave {value:?}")));
        assert_eq!(ours, theirs, "{what}");
        let log = self.take_logs();
        assert_eq!(log[0], log[1], "the log of {what}");
        ours
    }

    /// What both logs say, without what the original only says for information.
    pub fn take_logs(&mut self) -> [Vec<String>; 2] {
        let ours = self.machine.take_log().into_iter().map(|report| report.text(describe).to_lowercase()).collect();
        let theirs = self.original.log().into_iter().filter(|&(severity, _)| severity > 0);
        let theirs = theirs.map(|(_, text)| text.to_lowercase());
        // The port says this once somebody calls the function.
        [ours, theirs.filter(|text| !text.contains("could find no matching static function")).collect()]
    }

    /// Compares the state and the variables of an object.
    pub fn compare_object(&self, object: Twin, what: &str) {
        let ours = self.machine.state(object.ours).unwrap().to_lowercase();
        assert_eq!(ours, self.original.state(object.theirs).to_lowercase(), "the state after {what}");
        // The original sorts the variables of each class by name.
        let sorted = |values: Vec<Value>| {
            let mut values: Vec<_> = values.iter().map(|value| format!("{value:?}").to_lowercase()).collect();
            values.sort();
            values
        };
        let ours = self.machine.variables(object.ours).into_iter().map(|(_, value)| value).collect();
        let theirs = self.original.variables(object.theirs);
        assert_eq!(sorted(ours), sorted(theirs), "the variables after {what}");
    }

    /// Loads the same bytes into both machines, which have to say the same about it. Returns how many problems there are.
    pub fn load_with_log(&mut self, data: &[u8], what: &str) -> usize {
        self.take_logs();
        let loaded = self.load(data);
        let [mut ours, mut theirs] = self.take_logs();
        ours.extend(loaded.problems.iter().map(|problem| problem.to_string().to_lowercase()));
        // The original says everything as often as it finds it, and this twice in other words.
        theirs.retain(|text| !text.starts_with("error: failed to read stack frame"));
        // The game's own functions do not know the names of their parameters. This one is not there in the test, so that the
        // original takes that in the script, which does.
        theirs.retain(|text| !(text.contains("function utility..wait in") && text.contains(" differs from ")));
        // The original always says this, and forgets the result. The port only does if the result is of no use.
        for texts in [&mut ours, &mut theirs] {
            texts.retain(|text| !text.starts_with("error: failed to load return value"));
        }
        let count = ours.len();
        let [ours, theirs] = [ours, theirs].map(BTreeSet::from_iter);
        let differences = [&ours - &theirs, &theirs - &ours];
        assert!(differences.iter().all(BTreeSet::is_empty), "only ours and only theirs for {what}: {differences:#?}");
        count
    }

    /// Lets the original stop its stacks, as it does before it saves.
    fn freeze_original(&self) {
        /// Where the machine says how far it is, and that all stands still.
        const FREEZING: usize = 0xbdf4;
        const FROZEN: u32 = 2;
        STANDS_STILL.set(true);
        for _ in 0..10 {
            self.original.update(0.0);
            self.original.run_scripts(0.0);
            if original::get::<u32>(self.address, FREEZING) == FROZEN {
                return;
            }
        }
        panic!("the original does not stand still: {:?}", self.original.log());
    }

    /// Saves both machines. Gives the bytes of the original, and then those of the port.
    pub fn save(&mut self) -> [Vec<u8>; 2] {
        self.try_save().unwrap_or_else(|| panic!("{:?}", self.original.log()))
    }

    /// As [`save`](Self::save), but gives nothing if the original cannot save.
    pub fn try_save(&mut self) -> Option<[Vec<u8>; 2]> {
        const SAVE: usize = 1;
        const CLEAN_UP: usize = 5;

        self.freeze_original();
        let mut storage = Storage::new(Vec::new());
        let interface = self.address + SAVES;
        let is_saved = call_virtual!(interface, SAVE, &raw mut storage, handles(), false => bool);
        call_virtual!(interface, CLEAN_UP => usize);
        STANDS_STILL.set(false);

        let ours = self.machine.save(&self.natives, &mut self.world, &self.keeper);
        is_saved.then(|| [storage.data, write_machine(&ours)])
    }

    /// The original counts stopped stacks that it could not load, and then crashes when it saves with none of them left.
    fn count_frozen(&self) {
        /// The first stopped stack, and how many there are.
        const FIRST: usize = 0xbde8;
        const COUNT: usize = 0xbdf0;
        if original::get::<usize>(self.address, FIRST) == 0 {
            // SAFETY: a number of the machine, which nobody uses now.
            unsafe { *((self.address + COUNT) as *mut u32) = 0 };
        }
    }

    /// Loads the same bytes into both machines. Returns what became of them in the port.
    pub fn load(&mut self, data: &[u8]) -> Loaded {
        const LOAD: usize = 2;
        const CLEAN_UP: usize = 6;

        self.freeze_original();
        let mut storage = Storage::new(data.to_vec());
        let (mut is_valid, mut is_missing) = (true, false);
        let interface = self.address + SAVES;
        let is_loaded = call_virtual!(
            interface, LOAD, &raw mut storage, handles(), &raw mut is_valid, &raw mut is_missing => bool
        );
        assert!(is_loaded && !is_missing, "{:?}", self.original.log());
        assert_eq!(storage.position, data.len(), "the original has not read everything");
        call_virtual!(interface, CLEAN_UP => usize);
        STANDS_STILL.set(false);
        self.count_frozen();

        let saved = read_machine(data);
        let loaded = self.machine.load(&self.natives, &mut self.world, &mut self.keeper, &saved);
        self.keeper.from_plugins.extend(&loaded.from_plugins);
        // The original only says so for some of the problems, and for all results. The texts are in its log.
        let is_explained = !loaded.problems.is_empty() || !saved.returns.0.is_empty();
        assert!(is_valid || is_explained, "{:?}", self.original.log());
        loaded
    }
}

/// Reads the machine of a save.
pub fn read_machine(data: &[u8]) -> scripts::Machine {
    FORMS.with_borrow(|forms| scripts::Machine::read(Reader::new(data, forms, 68)).unwrap())
}

/// Names forms by their places in this list from now on, as a save does.
pub fn set_forms(forms: FormNumbers) {
    FORMS.set(forms);
}

/// Writes the machine of a save.
pub fn write_machine(machine: &scripts::Machine) -> Vec<u8> {
    FORMS.with_borrow_mut(|forms| {
        let mut writer = Writer::new(forms);
        machine.write(&mut writer);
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

/// Files of classes, by name in small letters.
pub fn files_by_name(files: impl IntoIterator<Item = (String, Vec<u8>)>) -> Files {
    Rc::new(files.into_iter().map(|(name, data)| (name.to_lowercase(), data)).collect())
}
