//! Lets the game's own code read records of plugins, to compare what it understands.

use std::{
    ffi::{CStr, c_char, c_void},
    mem::{offset_of, size_of},
    ptr, slice,
    sync::{
        OnceLock,
        atomic::{AtomicU32, Ordering},
    },
};

use f4_formats::{
    plugin::{Record, Tag},
    reader,
};

use crate::game::Game;

/// The number of the next form that is loaded. The game keeps some things in lists by the number of the form.
static NEXT_ID: AtomicU32 = AtomicU32::new(0x800);

/// The functions of `NiFile` that the game reads records with, at their places in its virtual table.
#[repr(C)]
struct FileFunctions {
    before: [usize; 5],
    read: unsafe extern "win64" fn(*mut File, *mut u8, u32) -> u32,
    between: usize,
    seek: unsafe extern "win64" fn(*mut File, i32, i32),
}

/// Stands in for `NiFile`: a file in memory.
#[repr(C)]
struct File {
    functions: *const FileFunctions,
    /// What the game changes by itself.
    fields: [u64; 128],
    data: *const [u8],
    position: usize,
}

static FUNCTIONS: FileFunctions = FileFunctions { before: [0; 5], read, between: 0, seek };

unsafe extern "win64" fn read(file: *mut File, to: *mut u8, count: u32) -> u32 {
    // SAFETY: the game passes the file that it has from `Game::load_form`, whose data lives as long.
    let (file, data) = unsafe { (&mut *file, &*(*file).data) };
    let rest = data.get(file.position..).unwrap_or_default();
    let count = rest.len().min(count as usize);
    // SAFETY: the game wants to have `count` bytes there.
    unsafe { to.copy_from_nonoverlapping(rest.as_ptr(), count) };
    file.position += count;
    count as u32
}

unsafe extern "win64" fn seek(file: *mut File, position: i32, _from_start: i32) {
    // SAFETY: as for `read`.
    unsafe { (*file).position = position as usize };
}

/// The header of a record.
#[repr(C)]
#[derive(Clone, Copy)]
struct Head {
    tag: Tag,
    length: u32,
    flags: u32,
    id: u32,
    changes: u32,
    version: u16,
    other_changes: u16,
}

/// `TESFile`, as far as the game needs it to read one record.
#[repr(C)]
struct PluginFile {
    _a: [u64; 10],
    file: *mut File,
    _b: [u32; 145],
    head: Head,
    _c: [u32; 3],
    _file_offset: u32,
    _record_offset: u32,
    _d: [u32; 62],
}

const _: () = {
    assert!(offset_of!(PluginFile, file) == 0x50);
    assert!(offset_of!(PluginFile, head) == 0x29c);
    assert!(offset_of!(PluginFile, _file_offset) == 0x2c0);
    assert!(size_of::<PluginFile>() == 0x3c0);
};

/// A form that the game has read. It is never freed.
#[derive(Debug)]
pub struct GameForm {
    /// Where the object is.
    pub address: usize,
}

/// Where a form has its flags.
const FLAGS: usize = 0x10;
/// Keeps a form out of the game's table of all forms.
const IS_TEMPORARY: u32 = 0x4000;

impl GameForm {
    fn pointer(&self) -> *mut c_void {
        self.address as *mut c_void
    }

    /// The address of the function that a class has at this place of its table.
    fn virtual_function(&self, place: usize) -> usize {
        // SAFETY: all forms begin with a pointer to such a table, which has more than ten functions.
        unsafe { *(*self.pointer().cast::<*const usize>()).add(place) }
    }

    /// A part of the object at this offset.
    ///
    /// # Safety
    ///
    /// There must be a `T` in the object.
    pub unsafe fn get<T: Copy>(&self, offset: usize) -> T {
        // SAFETY: the caller vouches for it.
        unsafe { ((self.address + offset) as *const T).read_unaligned() }
    }

    /// The items of a `BSTArray` at this offset.
    ///
    /// # Safety
    ///
    /// There must be an array of `T` in the object.
    pub unsafe fn array<T: Copy>(&self, offset: usize) -> Vec<T> {
        // SAFETY: the caller vouches for the array, which begins with a pointer to its items and has
        // their number at 0x10.
        let (items, count): (*const T, u32) = unsafe { (self.get(offset), self.get(offset + 0x10)) };
        if count == 0 {
            return Vec::new();
        }
        // SAFETY: as above.
        unsafe { slice::from_raw_parts(items, count as usize) }.to_vec()
    }
}

impl Game {
    /// Lets the game read a record: makes a new form of its type and calls that form's `Load`.
    ///
    /// Links stay as they are in the record, because only a later step looks for the forms. Text counts as not
    /// translated.
    pub fn load_form(&self, tag: Tag, version: u16, data: &[u8]) -> GameForm {
        self.load_form_with(tag, 0, version, data)
    }

    /// The same as [`load_form`](Self::load_form) for a record with these flags.
    pub fn load_form_with(&self, tag: Tag, flags: u32, version: u16, data: &[u8]) -> GameForm {
        let form = self.create_form(tag).unwrap_or_else(|| panic!("the game cannot make a form {tag}"));
        // SAFETY: all forms have their flags there.
        unsafe { *form.pointer().byte_add(FLAGS).cast::<u32>() |= IS_TEMPORARY };
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let mut record = Record::new(tag, id, version, data);
        record.flags = flags;
        self.read_form(&form, &record);
        form
    }

    /// Makes an empty form of the type with this tag, or nothing if the game has no such type.
    pub fn create_form(&self, tag: Tag) -> Option<GameForm> {
        const TYPE_OF_TAG: usize = 0x1_4015_37f0;
        const CREATE_FORM: usize = 0x1_4011_9e10;
        /// The constructor of `BGSDefaultObjectManager`.
        const DEFAULT_OBJECTS: usize = 0x1_404a_8e80;
        const DEFAULT_OBJECTS_SIZE: usize = 0xe00;
        /// The constructor of `NavMeshInfoMap`.
        const NAVIGATION_MAP: usize = 0x1_4074_d9b0;
        const NAVIGATION_MAP_SIZE: usize = 0x110;
        /// The constructors of `Actor`, `GrenadeProjectile`, `MissileProjectile` and `Hazard`.
        const ACTOR: usize = 0x1_40d6_e9a0;
        const ACTOR_SIZE: usize = 0x490;
        const GRENADE: usize = 0x1_40fb_8760;
        const GRENADE_SIZE: usize = 0x280;
        const MISSILE: usize = 0x1_40fc_3130;
        const MISSILE_SIZE: usize = 0x2c0;
        const HAZARD: usize = 0x1_40fb_b230;
        const HAZARD_SIZE: usize = 0x150;
        // SAFETY: the signatures are those of the original.
        unsafe {
            let kind = self.function::<unsafe extern "win64" fn(Tag) -> u32>(TYPE_OF_TAG)(tag);
            let constructor = match &tag.0 {
                b"DOBJ" => Some((DEFAULT_OBJECTS, DEFAULT_OBJECTS_SIZE)),
                b"NAVI" => Some((NAVIGATION_MAP, NAVIGATION_MAP_SIZE)),
                b"ACHR" => Some((ACTOR, ACTOR_SIZE)),
                b"PGRE" => Some((GRENADE, GRENADE_SIZE)),
                b"PMIS" => Some((MISSILE, MISSILE_SIZE)),
                b"PHZD" => Some((HAZARD, HAZARD_SIZE)),
                _ => None,
            };
            if let Some((constructor, size)) = constructor {
                // The game makes these in other ways, and only one of the first two.
                let address = Box::leak(vec![0_u128; size / 16].into_boxed_slice()).as_mut_ptr().addr();
                // Only that of `Actor` has the second argument: whether the person begins to do something.
                let create = self.function::<unsafe extern "win64" fn(usize, bool) -> usize>(constructor);
                self.without_numbers(|| self.with_actor_values(|| create(address, false)));
                return Some(GameForm { address });
            }
            let create = self.function::<unsafe extern "win64" fn(u32) -> *mut c_void>(CREATE_FORM);
            // New people get some actor values.
            let form = self.without_numbers(|| self.with_actor_values(|| create(kind)));
            (!form.is_null()).then_some(GameForm { address: form as usize })
        }
    }

    /// Gives the forms that are loaded from now on numbers from this one on. Tests that also load real plugins keep
    /// clear of the numbers in them with it.
    pub fn number_forms_from(&self, id: u32) {
        NEXT_ID.store(id, Ordering::Relaxed);
    }

    /// Lets the game read another record for the same form, as if a later plugin had it.
    pub fn load_form_again(&self, form: &GameForm, tag: Tag, version: u16, data: &[u8]) {
        const CLEAR_COMPONENTS: usize = 0x1_4015_2250;
        const INITIALIZE_COMPONENTS: usize = 0x1_4015_2150;
        const INITIALIZE: usize = 7;
        const CLEAR: usize = 8;

        type Step = unsafe extern "win64" fn(*mut c_void);
        // SAFETY: the original calls these four in this order. Some forms keep more if they are temporary, which those
        // of files are not.
        let steps = || unsafe {
            let flags = form.pointer().byte_add(FLAGS).cast::<u32>();
            *flags &= !IS_TEMPORARY;
            self.function::<Step>(CLEAR_COMPONENTS)(form.pointer());
            self.function::<Step>(form.virtual_function(CLEAR))(form.pointer());
            self.function::<Step>(INITIALIZE_COMPONENTS)(form.pointer());
            self.function::<Step>(form.virtual_function(INITIALIZE))(form.pointer());
            *flags |= IS_TEMPORARY;
        };
        self.without_numbers(|| self.with_actor_values(steps));
        // SAFETY: all forms have their number there.
        let id = unsafe { form.get(0x14) };
        self.read_form(form, &Record::new(tag, id, version, data));
    }

    fn read_form(&self, form: &GameForm, record: &Record<'_>) {
        /// The place of `Load` in the table of virtual functions.
        const LOAD: usize = 9;

        // SAFETY: the signature is that of the original. `Load` is a virtual function of all forms.
        self.with_record(record, |plugin| unsafe {
            let load = form.virtual_function(LOAD);
            let load = self.function::<unsafe extern "win64" fn(*mut c_void, *mut c_void) -> bool>(load);
            let is_read = load(form.pointer(), plugin);
            // For scenes, it says whether there is another field, so it always says no at the end.
            assert!(is_read || record.tag == Tag(*b"SCEN"), "the game cannot read this {}", record.tag);
        });
    }

    /// Does something with a plugin of the game that is at the start of a record.
    pub fn with_record(&self, record: &Record<'_>, action: impl FnOnce(*mut c_void)) {
        let &Record { tag, flags, id, version, .. } = record;
        let data = &*record.data().expect("a record that can be unpacked");
        let head = Head { tag, length: data.len() as u32, flags, id, changes: 0, version, other_changes: 0 };
        // SAFETY: a header is plain data without gaps.
        let bytes = unsafe { slice::from_raw_parts((&raw const head).cast::<u8>(), size_of::<Head>()) };
        let contents = [bytes, data].concat();
        let mut file = File {
            functions: &raw const FUNCTIONS,
            fields: [0; 128],
            data: &raw const *contents,
            position: bytes.len(),
        };
        // Forms keep a pointer to the plugin, so that is never freed. It is always the same one, because the game has a
        // list of all plugins, which it goes through for each record.
        static PLUGIN: OnceLock<usize> = OnceLock::new();
        let plugin = *PLUGIN.get_or_init(|| Box::into_raw(Box::<PluginFile>::new_zeroed()).expose_provenance());
        let plugin = ptr::with_exposed_provenance_mut::<PluginFile>(plugin);
        // SAFETY: zeros are valid for each of its fields. Nothing else uses it as long as `self` is locked.
        let plugin = unsafe {
            plugin.write_bytes(0, 1);
            &mut *plugin
        };
        plugin.file = &raw mut file;
        plugin.head = head;
        // While this is set, forms keep the numbers of others instead of looking for them.
        const IS_LOADING: usize = 0x6f9;
        let is_loading = self.thread_variable(IS_LOADING);
        // SAFETY: a byte that is the thread's own.
        unsafe { is_loading.write(1) };
        self.with_actor_values(|| action((&raw mut *plugin).cast()));
        // SAFETY: as above.
        unsafe { is_loading.write(0) };
        // Neither the file nor its contents live on.
        plugin.file = ptr::null_mut();
    }

    /// The actor values that the game itself defines.
    pub fn actor_values(&self) -> Vec<GameForm> {
        const MAKE_ACTOR_VALUES: usize = 0x1_4006_b1f0;
        const BUILT_IN: usize = 0x420;
        // SAFETY: the signature is that of the original, which ignores its argument.
        let values = unsafe {
            let made = self.function::<unsafe extern "win64" fn(usize) -> usize>(MAKE_ACTOR_VALUES)(0);
            GameForm { address: made }.array::<usize>(BUILT_IN)
        };
        values.into_iter().map(|address| GameForm { address }).collect()
    }

    /// Does something while the game gives new forms no number. It would look for a free one, and has no list of them.
    fn without_numbers<R>(&self, action: impl FnOnce() -> R) -> R {
        const HAS_NO_NUMBER: usize = 0x6fa;
        let has_no_number = self.thread_variable(HAS_NO_NUMBER);
        // SAFETY: a byte of the thread that has the game.
        unsafe { has_no_number.write(1) };
        let result = action();
        // SAFETY: the same.
        unsafe { has_no_number.write(0) };
        result
    }

    /// Does something while the game finds its built-in actor values among all forms.
    ///
    /// Then there are no other forms, and the game cannot make any.
    pub fn with_actor_values<R>(&self, action: impl FnOnce() -> R) -> R {
        /// Where the game keeps the object with all forms, and where that has its list of actor values.
        const FORMS: usize = 0x1_458c_f080;
        const SIZE: usize = 0x1020;
        const ACTOR_VALUES: usize = 0x998;
        /// Where it has what reads the parts of regions, the constructor of that, and its size.
        const REGION_MANAGER: usize = 0x1018;
        const CREATE_REGION_MANAGER: usize = 0x1_4028_e030;
        const REGION_MANAGER_SIZE: usize = 0x10;
        static ALL_FORMS: OnceLock<Vec<usize>> = OnceLock::new();

        let forms = ALL_FORMS.get_or_init(|| {
            let values: Vec<_> = self.actor_values().iter().map(|value| value.address).collect();
            // The game only uses its lists, for which zeros mean that there is nothing.
            let mut forms = vec![0; SIZE / 8];
            forms[ACTOR_VALUES / 8 + 1] = values.len();
            forms[ACTOR_VALUES / 8 + 2] = values.len();
            forms[ACTOR_VALUES / 8] = values.leak().as_ptr().addr();
            let manager = vec![0_u64; REGION_MANAGER_SIZE / 8].leak().as_mut_ptr().expose_provenance();
            // SAFETY: the signature is that of the constructor, which fills the object.
            unsafe { self.function::<unsafe extern "win64" fn(usize) -> usize>(CREATE_REGION_MANAGER)(manager) };
            forms[REGION_MANAGER / 8] = manager;
            forms
        });
        let place = self.global::<usize>(FORMS);
        // SAFETY: the game has a pointer there, and does not change this object.
        unsafe { *place = forms.as_ptr().expose_provenance() };
        let result = action();
        // SAFETY: as above. Without this object, new forms have no numbers, and the game does not look for one.
        unsafe { *place = 0 };
        result
    }

    /// The text of a `BSFixedString` or a `BGSLocalizedString`.
    ///
    /// # Safety
    ///
    /// There must be one at this address.
    pub unsafe fn text(&self, address: usize) -> String {
        const TEXT: usize = 0x1_401b_2e10;
        // SAFETY: the caller vouches for it, and both types begin with the same pointer.
        unsafe {
            let text = self.function::<unsafe extern "win64" fn(usize) -> *const c_char>(TEXT)(address);
            if text.is_null() { String::new() } else { reader::text(CStr::from_ptr(text).to_bytes()).into_owned() }
        }
    }
}
