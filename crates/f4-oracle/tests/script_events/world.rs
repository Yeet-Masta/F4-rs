//! Both machines with things of a made-up game, and with the part of the original that gives them their scripts.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::{CString, c_void},
    time::Duration,
};

use f4_core::name::Name;
use f4_formats::archive::Archive;
use f4_forms::{FormId, script::Script};
use f4_oracle::{data, game::Game};
use f4_script::{Event, Given, Handle, Time, Value, add_scripts};

use super::{
    both::{Both, Twin, files_by_name},
    deeds::{self, OURS, THEIRS},
    forms,
    original::{self, Files, Object, Variable, functions, get, make_text, memory},
};

/// The classes of the game with their numbers in the original. The lowest byte of a handle has a bit for each.
pub const KINDS: [(u32, &str); 8] = [
    (0, "Form"),
    (0x40, "ObjectReference"),
    (0x41, "Actor"),
    (0x50, "Quest"),
    (0xa0, "Alias"),
    (0xa1, "ReferenceAlias"),
    (0xa3, "ActiveMagicEffect"),
    (0x4f, "TopicInfo"),
];

/// The bits of some kinds of things.
pub const BASE_FORM: u32 = 0b1;
pub const REFERENCE: u32 = 0b11;
pub const PERSON: u32 = 0b111;
pub const QUEST: u32 = 0b1001;
pub const ALIAS: u32 = 0b11_0000;

/// Where the machine has its policies for handles and for scripts of forms.
const HANDLES: usize = 0x90;
const SCRIPTS: usize = 0x98;

/// What an event says, as both machines can have it.
#[derive(Clone, Copy, Debug)]
pub enum Said {
    Integer(i32),
    Text(&'static str),
    Nothing,
    /// The script of this class on a thing.
    Thing(Handle, &'static str),
}

thread_local! {
    /// What the events of the original say.
    static SAID: RefCell<Vec<Said>> = RefCell::default();
    /// The address of its machine.
    static MACHINE: Cell<usize> = const { Cell::new(0) };
    /// The class of the scripts that an event is for.
    static WANTED: Cell<&'static str> = const { Cell::new("") };
}

/// The number of the base of a reference.
fn base_of(handle: u64) -> Option<u64> {
    (handle & 0b10 != 0 && handle >> 32 == 0xffff).then_some(handle & !0xff | 0x80_0000 | u64::from(BASE_FORM))
}

extern "win64" fn is_type(_: usize, kind: u32, handle: u64) -> bool {
    const BASE: u32 = u32::MAX;
    let bit = KINDS.iter().position(|&(number, _)| number == kind);
    handle != Handle::NONE && (kind == BASE || bit.is_some_and(|bit| handle >> bit & 1 == 1))
}

extern "win64" fn type_of(_: usize, handle: u64, kind: *mut u32) -> bool {
    let bit = (0..KINDS.len()).rev().find(|bit| handle >> bit & 1 == 1);
    let Some(bit) = bit.filter(|_| handle != Handle::NONE) else { return false };
    // SAFETY: the game passes a place for the number.
    unsafe { *kind = KINDS[bit].0 };
    true
}

extern "win64" fn has_base(_: usize, handle: u64) -> bool {
    handle != Handle::NONE && base_of(handle).is_some()
}

extern "win64" fn parent(_: usize, handle: u64) -> u64 {
    base_of(handle).filter(|_| handle != Handle::NONE).unwrap_or(Handle::NONE)
}

extern "win64" fn same(_: usize, handle: u64) -> u64 {
    handle
}

extern "win64" fn nothing() -> usize {
    0
}

/// Stands in for the `std::function` that puts arguments into an empty array, which the game frees.
extern "win64" fn say(_: usize, array: *mut usize) -> bool {
    let said: Vec<_> = SAID.with_borrow(|said| said.iter().map(Said::theirs).collect());
    // SAFETY: a `BSScrapArray`, whose items the game frees with `free` of the C library.
    unsafe {
        let items = libc::calloc(said.len().max(1), size_of::<Variable>()).cast::<Variable>();
        items.copy_from_nonoverlapping(said.as_ptr(), said.len());
        *array.add(1) = items.expose_provenance();
        *array.add(2) = said.len();
        *array.add(3).cast::<u32>() = said.len() as u32;
    }
    true
}

/// Stands in for the `std::function` that says which scripts an event is for.
extern "win64" fn is_wanted(_: usize, object: *const usize) -> bool {
    // SAFETY: the game passes a smart pointer to an object.
    class_of(unsafe { *object }).eq_ignore_ascii_case(WANTED.get())
}

fn class_of(object: usize) -> String {
    original::text((get::<usize>(object, 8) + 0x10) as *const usize)
}

impl Said {
    fn theirs(&self) -> Variable {
        match *self {
            Self::Integer(number) => Variable { kind: 3, value: number as u32 as usize },
            Self::Text(text) => Variable { kind: 2, value: make_text(text) },
            Self::Nothing => Variable::default(),
            Self::Thing(handle, class) => {
                // The variable counts as one who has it.
                let object = find(MACHINE.get(), handle, class).expect("the thing has this script");
                Variable { kind: get(object, 8), value: object }
            }
        }
    }

    fn ours(&self) -> Value {
        match *self {
            Self::Integer(number) => Value::Integer(number),
            Self::Text(text) => Value::Text(text.into()),
            Self::Nothing => Value::None,
            Self::Thing(handle, class) => Value::Object { handle, class: Name::new(class) },
        }
    }
}

/// Finds the script of exactly this class on a thing. Whoever asks counts as one who has it.
fn find(machine: usize, handle: Handle, class: &str) -> Option<usize> {
    let (class, mut found) = (CString::new(class).unwrap(), 0_usize);
    let is_there = call!(0x1_4273_4060, machine, handle.bits(), class.as_ptr(), true, &raw mut found, true => bool);
    is_there.then_some(found)
}

/// A `std::function` that calls this.
fn closure(call: *const c_void) -> [usize; 8] {
    /// Where it has the address of what it calls, and the place of the call in its table.
    const TARGET: usize = 3;
    const CALL: usize = 2;

    let object = memory(0x40);
    // SAFETY: the first field of the object is its table.
    unsafe { *(object as *mut usize) = functions(&[(CALL, call)]).expose_provenance() };
    let mut closure = [0; 8];
    closure[TARGET] = object;
    closure
}

/// A `BSStorage` with the field of a record.
#[repr(C)]
struct Storage {
    functions: *const [*const c_void; 24],
    data: *const [u8],
    position: usize,
}

unsafe extern "win64" fn size(storage: *const Storage) -> usize {
    // SAFETY: here and in the next two, the game passes the storage that it was given.
    unsafe { (*storage).data.len() }
}

unsafe extern "win64" fn position(storage: *const Storage) -> usize {
    // SAFETY: as above.
    unsafe { (*storage).position }
}

unsafe extern "win64" fn read(storage: *mut Storage, count: usize, to: *mut u8) -> u32 {
    // SAFETY: as above, and there is room for what the game asks for.
    unsafe {
        let storage = &mut *storage;
        let Some(bytes) = (&*storage.data).get(storage.position..storage.position + count) else { return 1 };
        to.copy_from_nonoverlapping(bytes.as_ptr(), count);
        storage.position += count;
    }
    0
}

/// Both machines, with things that have scripts.
pub struct World<'a> {
    pub both: Both<'a>,
    /// The `GameScript::ObjectBindPolicy` of the original.
    policy: usize,
    /// What the forms of things say.
    pub scripts: HashMap<FormId, Vec<Script>>,
}

impl<'a> World<'a> {
    /// New machines without things. `files` are the scripts besides `ScriptObject`, which is that of the game.
    pub fn new(game: &'a mut Game, files: impl IntoIterator<Item = (String, Vec<u8>)>) -> Self {
        let base = ("ScriptObject".to_owned(), base_script());
        let mut both = Both::with_files(game, files_by_name(files.into_iter().chain([base])), &[]);
        both.add_deeds();
        Self::around(both)
    }

    /// New machines without things and without functions of the made-up game, which find these scripts.
    pub fn with_files(game: &'a mut Game, files: Files) -> Self {
        Self::around(Both::with_files(game, files, &[]))
    }

    /// Gives the machines things.
    fn around(mut both: Both<'a>) -> Self {
        both.world.kinds = KINDS.iter().map(|(_, name)| Name::new(name)).collect();
        for (number, name) in KINDS {
            both.original.register(number, name);
        }
        let machine = both.original.machine;
        MACHINE.set(machine);

        let handles: usize = get(get::<usize>(machine, HANDLES), 0);
        let named: [(usize, *const c_void); 6] = [
            (1, is_type as _),
            (2, type_of as _),
            (8, has_base as _),
            (9, parent as _),
            (11, same as _),
            (12, nothing as _),
        ];
        let policy = memory(0x100);
        call!(0x1_4137_dc70, policy => usize);
        let theirs: usize = get(policy, 0);
        // What comes after the scripts of some records, and the item that a reference was.
        const ELSEWHERE: [usize; 2] = [0x1_4131_d100, 0x1_4131_c9c0];
        let keep = |place| (place, get::<*const c_void>(theirs, place * size_of::<usize>()));
        let table: Vec<_> = (0..24).map(keep).filter(|(_, one)| !ELSEWHERE.contains(&one.addr())).collect();
        let table = functions(&table);
        // SAFETY: tables and fields of objects that the test has made.
        unsafe {
            for (place, function) in named {
                *((handles + place * 8) as *mut *const c_void) = function;
            }
            *(policy as *mut usize) = table.expose_provenance();
            *((policy + 8) as *mut usize) = machine;
            *((policy + 0x10) as *mut usize) = machine + 0x10;
            *((machine + SCRIPTS) as *mut usize) = policy;
        }
        both.original.add_listening();
        // The game has all of its classes from the start, and looks for events only in those that it has.
        for (_, name) in KINDS {
            both.link(name).ok();
        }
        // They name classes that are not there.
        both.machine.link(&mut both.world, Name::new("ScriptObject"));
        both.machine.take_log();
        both.original.log();

        let mut world = Self { both, policy, scripts: HashMap::new() };
        world.fill();
        world
    }

    /// Says what scripts a form has, besides those that it had before. If it is no reference, it gets them at once.
    pub fn load(&mut self, form: FormId, scripts: Vec<Script>) {
        let handle = Handle::Form(form);
        let data = forms::bytes(&scripts);
        let storage = Storage {
            functions: functions(&[(1, size as _), (2, position as _), (4, read as _)]),
            data: data.as_slice(),
            position: 0,
        };
        // A `TESFile`, which has its place in the load order here.
        let plugin = memory(0x400);
        // SAFETY: memory of the test.
        unsafe { *((plugin + 0x370) as *mut usize) = forms::PLUGIN as usize };
        let (reader, handles) = (memory(0x40), get::<usize>(self.both.original.machine, HANDLES));
        call!(0x1_412e_4830, reader, plugin, handles => usize);
        call!(0x1_426e_40e0, self.policy, handle.bits(), reader, &raw const storage => usize);
        let has_base = base_of(handle.bits()).is_some();
        add_scripts(self.scripts.entry(form).or_default(), &scripts, has_base);
        if !has_base {
            self.attach_ours(handle);
        }
        self.check("loading");
    }

    /// Gives a thing its scripts.
    pub fn attach(&mut self, form: FormId) {
        let handle = Handle::Form(form);
        call!(0x1_4131_bee0, self.policy, handle.bits() => usize);
        self.attach_ours(handle);
        self.check("giving scripts");
    }

    fn attach_ours(&mut self, handle: Handle) {
        let given = given(&self.scripts, handle);
        self.both.machine.attach(&mut self.both.world, handle, given);
    }

    /// Lets nobody get properties.
    pub fn hold(&mut self) {
        call!(0x1_4131_c310, self.policy => usize);
        self.both.machine.hold_properties();
    }

    /// Lets everybody get their properties.
    pub fn fill(&mut self) {
        call!(0x1_4131_c370, self.policy => usize);
        self.both.machine.fill_properties(&mut self.both.world);
        self.check("setting properties");
    }

    /// Lets the scripts of a thing begin anew.
    pub fn reset(&mut self, form: FormId) {
        let handle = Handle::Form(form);
        call!(0x1_4273_4530, self.both.original.machine, handle.bits() => usize);
        self.both.machine.reset(handle, given(&self.scripts, handle));
    }

    /// Takes all scripts off a thing.
    pub fn take_off(&mut self, form: FormId) {
        let handle = Handle::Form(form);
        // `RemoveAllBoundObjects`, which belongs to the second base class of the machine.
        call!(0x1_4273_81f0, self.both.original.machine + 0x10, handle.bits() => usize);
        self.both.machine.unbind_all(handle);
    }

    /// Gives one thing the scripts of another.
    pub fn move_scripts(&mut self, from: FormId, to: FormId) {
        let (from, to) = (Handle::Form(from), Handle::Form(to));
        call!(0x1_4273_4110, self.both.original.machine, from.bits(), to.bits() => usize);
        self.both.machine.move_scripts(from, to, given(&self.scripts, to));
    }

    /// Tells the scripts on a thing something, or only those of one class.
    pub fn send(&mut self, target: FormId, name: &str, said: &[Said], wanted: Option<&'static str>) {
        let target = Handle::Form(target);
        SAID.set(said.to_vec());
        WANTED.set(wanted.unwrap_or_default());
        let (event, callback) = (make_text(name), 0_usize);
        let arguments = closure(say as _);
        let filter = if wanted.is_some() { closure(is_wanted as _) } else { [0; 8] };
        let machine = self.both.original.machine;
        call!(
            0x1_4273_5d50, machine, target.bits(), &raw const event, &raw const arguments, &raw const filter,
            &raw const callback => usize
        );
        let event = Event::new(target, Name::new(name), said.iter().map(Said::ours).collect());
        let wants = |class: Name, _| wanted.is_none_or(|wanted| class == Name::new(wanted));
        self.both.machine.send_to_some(&mut self.both.world, event, wants);
        self.check(name);
    }

    /// As [`Both::frame`], for frames in which the original has no order that it always keeps: what happens need not
    /// be in the same order, or by stacks with the same numbers. Returns that without these numbers.
    pub fn frame_in_any_order(&mut self, scripts: f32, update: f32) -> Vec<String> {
        let length = |milliseconds: f32| Duration::from_secs_f32(milliseconds / 1000.0);
        let mut clock = deeds::clock(&OURS);
        self.both.original.run_scripts(scripts);
        self.both.machine.run_scripts(&self.both.natives, &mut self.both.world, Time::new(length(scripts), &mut clock));
        self.both.original.update(update);
        self.both.machine.update(&self.both.natives, &mut self.both.world, Time::new(length(update), &mut clock));
        for diary in [&OURS, &THEIRS] {
            diary.with_borrow_mut(|diary| {
                for event in &mut diary.events {
                    *event = event.split_once(": ").unwrap().1.to_owned();
                }
                diary.events.sort();
            });
        }
        self.both.compare_progress("frames without an order").unwrap().events
    }

    /// The script of a class that a thing has in both machines.
    pub fn script(&self, form: FormId, class: &str) -> Option<Twin> {
        let (handle, machine) = (Handle::Form(form), &self.both.machine);
        let of_class = |&&id: &&_| machine.class_of(id) == Some(Name::new(class));
        let ours = machine.objects_on(handle).iter().find(of_class).copied();
        let theirs = find(self.both.original.machine, handle, class).map(|object| {
            self.both.original.let_go(Object(object));
            Object(object)
        });
        assert_eq!(ours.is_some(), theirs.is_some(), "{class} on {form:?}");
        Some(Twin { theirs: theirs?, ours: ours? })
    }

    /// Compares what both have done.
    pub fn check(&mut self, what: &str) {
        self.both.compare_progress(what).unwrap();
    }

    /// Compares all scripts of these classes on things.
    pub fn compare(&self, things: &[FormId], classes: &[&str], what: &str) {
        for &form in things {
            for class in classes {
                if let Some(script) = self.script(form, class) {
                    self.both.compare_object(script, &format!("{what}, {class} on {form:?}")).unwrap();
                }
            }
        }
    }
}

/// What the forms say about a thing.
pub fn given(scripts: &HashMap<FormId, Vec<Script>>, handle: Handle) -> Given<'_> {
    let of = |bits: u64| scripts.get(&FormId(bits as u32)).map_or(&[][..], Vec::as_slice);
    Given { own: of(handle.bits()), base: base_of(handle.bits()).map(of) }
}

/// The script that all others extend, from the game's archives.
fn base_script() -> Vec<u8> {
    let archive = Archive::open(data::folder().join("Fallout4 - Misc.ba2")).unwrap();
    let entry = archive
        .entries()
        .iter()
        .find(|entry| data::path_of(entry).replace('\\', "/").eq_ignore_ascii_case("scripts/scriptobject.pex"));
    archive.read(entry.expect("the script")).unwrap()
}
