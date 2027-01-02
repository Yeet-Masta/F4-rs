//! What the game's functions for clips and speeds are given, and what they give back.

use std::{
    ffi::{CString, c_char, c_void},
    marker::PhantomData,
    mem::offset_of,
    ptr,
    sync::OnceLock,
};

use f4_oracle::{
    game::{Game, text},
    shading::Memory,
};

/// An address of something of the game.
pub type Address = usize;

/// Reads a field of an object of the game.
///
/// # Safety
///
/// There must be a `T` at this offset.
pub unsafe fn field<T: Copy>(object: Address, offset: usize) -> T {
    // SAFETY: the caller vouches for it.
    unsafe { ptr::with_exposed_provenance::<T>(object + offset).read_unaligned() }
}

/// The items of a `BSTArray`, whose items are at the start and whose length is at 0x10.
///
/// # Safety
///
/// There must be an array of `T` there.
pub unsafe fn array<'a, T: Copy>(array: Address) -> &'a [T] {
    // SAFETY: the caller vouches for it. An array without items has no address of any.
    unsafe {
        let (items, length): (Address, u32) = (field(array, 0), field(array, 0x10));
        if length == 0 {
            return &[];
        }
        std::slice::from_raw_parts(ptr::with_exposed_provenance(items), length as usize)
    }
}

/// A `BSFixedString`, which the game keeps for as long as the process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct Text<'a> {
    entry: Address,
    game: PhantomData<&'a Game>,
}

impl<'a> Text<'a> {
    pub fn new(game: &'a Game, text: &str) -> Self {
        let text = CString::new(text).unwrap();
        let mut name = Self { entry: 0, game: PhantomData };
        // SAFETY: the signature of its constructor.
        unsafe {
            let create: unsafe extern "win64" fn(*mut Self, *const c_char) = game.function(0x1_41b4_1d40);
            create(&raw mut name, text.as_ptr());
        }
        name
    }

    pub fn read(self, game: &Game) -> String {
        // SAFETY: the signature of `QString`, and the name is one that the game has made.
        unsafe {
            let letters: unsafe extern "win64" fn(*const Self) -> *const u8 = game.function(0x1_41b4_1fe0);
            let letters = letters(&raw const self);
            if letters.is_null() { String::new() } else { text(letters) }
        }
    }
}

/// A `BSStaticStringT<260>`.
#[repr(C)]
pub struct Path {
    buffer: [u8; 264],
    letters: *const u8,
    length: u16,
    capacity: u16,
}

impl Path {
    /// A path, or an empty one for the game to write to. The text has to end with a zero.
    pub fn new(text: &std::ffi::CStr) -> Box<Self> {
        let mut path = Box::new(Self { buffer: [0; 264], letters: ptr::null(), length: 0, capacity: 260 });
        path.buffer[..=text.count_bytes()].copy_from_slice(text.to_bytes_with_nul());
        path.length = text.count_bytes().try_into().unwrap();
        path.letters = path.buffer.as_ptr();
        path
    }

    pub fn read(&self) -> String {
        if self.letters.is_null() {
            return String::new();
        }
        // SAFETY: the game ends its text with a zero.
        unsafe { text(self.letters) }
    }
}

/// A `BSScrapArray`, which is an array with its heap before it.
#[repr(C)]
pub struct Scrap<T> {
    heap: Address,
    items: *const T,
    capacity: u32,
    _a: u32,
    length: u32,
    _b: u32,
}

const _: () = assert!(offset_of!(Scrap<u32>, length) == 0x18);

impl<T: Copy> Scrap<T> {
    /// A list that the game only reads.
    pub fn of(items: &[T]) -> Self {
        let length = items.len().try_into().unwrap();
        Self { heap: 0, items: items.as_ptr(), capacity: length, _a: 0, length, _b: 0 }
    }

    /// An empty list, for the game to fill.
    pub const fn empty() -> Self {
        Self { heap: 0, items: ptr::null(), capacity: 0, _a: 0, length: 0, _b: 0 }
    }

    pub fn items(&self) -> &[T] {
        if self.length == 0 {
            return &[];
        }
        // SAFETY: either they come from `of`, or the game has put them there.
        unsafe { std::slice::from_raw_parts(self.items, self.length as usize) }
    }

    /// Makes the list use these items, which the game can change.
    ///
    /// # Safety
    ///
    /// The list must not be used after the items are gone, and the game must not add any.
    pub unsafe fn point_to(&mut self, items: &mut [T]) {
        self.items = items.as_mut_ptr();
        self.length = items.len().try_into().unwrap();
        self.capacity = self.length;
    }

    /// Puts items into a list for which the game has made enough room.
    ///
    /// # Safety
    ///
    /// The game must have made it, with room for all of them.
    pub unsafe fn fill(&mut self, items: &[T]) {
        assert!(items.len() <= self.capacity as usize, "no room");
        // SAFETY: the caller vouches for it.
        unsafe { ptr::copy_nonoverlapping(items.as_ptr(), self.items.cast_mut(), items.len()) };
        self.length = items.len().try_into().unwrap();
    }
}

/// A `BSTObjectArena` whose pages have 0x100 bytes of items each.
pub struct Arena(Box<Memory>);

impl Arena {
    /// The bytes of a page before the address of the next one.
    const PAGE: usize = 0x100;

    pub fn new(game: &Game) -> Self {
        let arena = Memory::new();
        // SAFETY: the signature of its constructor, which is the same whatever is in it.
        unsafe { game.function::<unsafe extern "win64" fn(*const Memory)>(0x1_4003_8c50)(&raw const *arena) };
        Self(arena)
    }

    pub fn address(&self) -> Address {
        ptr::from_ref(&*self.0).expose_provenance()
    }

    /// Copies of all items.
    ///
    /// # Safety
    ///
    /// The items must be of this type.
    pub unsafe fn items<T: Copy>(&self) -> Vec<T> {
        let on_page = Self::PAGE / size_of::<T>();
        let mut page: Address = self.0.get(0x8);
        (0..self.0.get::<u32>(0x38) as usize)
            .map(|index| {
                if index > 0 && index % on_page == 0 {
                    // SAFETY: each page ends with the address of the next one.
                    page = unsafe { field(page, Self::PAGE) };
                }
                // SAFETY: there are so many items, and the caller vouches for their type.
                unsafe { field(page, index % on_page * size_of::<T>()) }
            })
            .collect()
    }

    /// Adds a text.
    pub fn add_text(&self, game: &Game, text: &str) {
        let text = CString::new(text).unwrap();
        // SAFETY: the signature of `Add` for an arena of names.
        unsafe {
            let add: unsafe extern "win64" fn(Address, *const c_char) = game.function(0x1_4060_9120);
            add(self.address(), text.as_ptr());
        }
    }

    /// Adds an item of 16 bytes.
    pub fn add<T>(&self, game: &Game, item: T) {
        const { assert!(size_of::<T>() == 0x10) };
        // SAFETY: the signature of `Reserve` for an arena with items of this size, which gives a place for one.
        unsafe {
            game.function::<unsafe extern "win64" fn(Address) -> *mut T>(0x1_40e6_dba0)(self.address()).write(item);
        };
    }
}

/// Number of virtual functions that a `BSResource::Stream` has.
const STREAM_FUNCTIONS: usize = 20;

/// A `BSResource::Stream` that reads from memory.
#[repr(C)]
struct Stream {
    functions: *const [Address; STREAM_FUNCTIONS],
    size: u32,
    /// How many use it, above the lowest 12 bits. One is this test, so that the game never deletes it.
    flags: u32,
    position: usize,
    contents: *const [u8],
}

unsafe extern "win64" fn open(stream: *mut Stream) -> u32 {
    // SAFETY: the game passes the stream that it got.
    unsafe { (*stream).position = 0 };
    0
}

extern "win64" fn close(_: *mut Stream) {}

unsafe extern "win64" fn read(stream: *mut Stream, to: *mut u8, count: u64, done: *mut u64) -> u32 {
    // SAFETY: the game passes the stream that it got, room for so many bytes, and a place for their number.
    unsafe {
        let stream = &mut *stream;
        let left = &(&*stream.contents)[stream.position..];
        let count = left.len().min(count as usize);
        ptr::copy_nonoverlapping(left.as_ptr(), to, count);
        stream.position += count;
        *done = count as u64;
    }
    0
}

/// Gives the address of a smart pointer to a stream with these contents to `action`.
pub fn with_stream<R>(game: &Game, contents: &[u8], action: impl FnOnce(Address) -> R) -> R {
    /// The functions of a stream that never has anything.
    const EMPTY_STREAM: usize = 0x1_42e1_39a8;
    static FUNCTIONS: OnceLock<[Address; STREAM_FUNCTIONS]> = OnceLock::new();

    let functions = FUNCTIONS.get_or_init(|| {
        // SAFETY: a table of this many functions in the image.
        let mut functions = unsafe { *game.global::<[Address; STREAM_FUNCTIONS]>(EMPTY_STREAM) };
        functions[1] = open as *const () as Address;
        functions[2] = close as *const () as Address;
        functions[6] = read as *const () as Address;
        functions
    });
    let size = contents.len().try_into().unwrap();
    let mut stream = Stream { functions, size, flags: 0x1000, position: 0, contents };
    let pointer = &raw mut stream;
    action((&raw const pointer).expose_provenance())
}

/// Gives the address of a `BSResourceNiBinaryStream` with these contents to `action`, as readers of files want to have
/// it.
pub fn with_reader<R>(game: &Game, contents: &[u8], action: impl FnOnce(Address) -> R) -> R {
    with_stream(game, contents, |stream| {
        let reader = Memory::new();
        let address = ptr::from_ref(&*reader).expose_provenance();
        // SAFETY: the signatures of its constructor, and of its destructor.
        unsafe {
            let create: unsafe extern "win64" fn(Address, Address, bool, bool) = game.function(0x1_41b9_3840);
            create(address, stream, true, false);
            let result = action(address);
            game.function::<unsafe extern "win64" fn(Address)>(0x1_41b9_3a00)(address);
            result
        }
    })
}

/// A table of virtual functions that all do nothing and say no, but for those that are given by their offsets.
pub fn functions(given: &[(usize, *const c_void)]) -> &'static [Address; 0x80] {
    extern "win64" fn nothing() -> usize {
        0
    }
    let mut functions = Box::new([nothing as *const () as Address; 0x80]);
    for &(offset, function) in given {
        functions[offset / 8] = function.expose_provenance();
    }
    Box::leak(functions)
}
