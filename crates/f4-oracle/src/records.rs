//! Lets the game's own code read records of plugins, to compare what it understands.

use std::{
    ffi::c_void,
    mem::{offset_of, size_of},
    ptr, slice,
};

use f4_formats::plugin::Tag;

use crate::game::Game;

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
    address: usize,
}

impl GameForm {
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
        const TYPE_OF_TAG: usize = 0x1_4015_37f0;
        const CREATE_FORM: usize = 0x1_4011_9e10;
        const FLAGS: usize = 0x10;
        /// The place of `Load` in the table of virtual functions.
        const LOAD: usize = 9;
        /// Keeps the form out of the game's table of all forms.
        const TEMPORARY: u32 = 0x4000;

        let head = Head { tag, length: data.len() as u32, flags: 0, id: 0x800, changes: 0, version, other_changes: 0 };
        // SAFETY: a header is plain data without gaps.
        let bytes = unsafe { slice::from_raw_parts((&raw const head).cast::<u8>(), size_of::<Head>()) };
        let contents = [bytes, data].concat();
        let mut file = File {
            functions: &raw const FUNCTIONS,
            fields: [0; 128],
            data: &raw const *contents,
            position: bytes.len(),
        };
        // The form may keep a pointer to the plugin, so that is never freed.
        // SAFETY: zeros are valid for each of its fields.
        let plugin = Box::leak(Box::new(unsafe { std::mem::zeroed::<PluginFile>() }));
        plugin.file = &raw mut file;
        plugin.head = head;

        // SAFETY: the signatures are those of the original. `Load` is a virtual function of all forms.
        unsafe {
            let kind = self.function::<unsafe extern "win64" fn(Tag) -> u32>(TYPE_OF_TAG)(tag);
            let form = self.function::<unsafe extern "win64" fn(u32) -> *mut c_void>(CREATE_FORM)(kind);
            assert!(!form.is_null(), "the game cannot make a form {tag}");
            *form.byte_add(FLAGS).cast::<u32>() |= TEMPORARY;
            let load = *(*form.cast::<*const usize>()).add(LOAD);
            let load = self.function::<unsafe extern "win64" fn(*mut c_void, *mut PluginFile) -> bool>(load);
            assert!(load(form, plugin), "the game cannot read this {tag}");
            // Neither the file nor its contents live on.
            plugin.file = ptr::null_mut();
            GameForm { address: form as usize }
        }
    }
}
