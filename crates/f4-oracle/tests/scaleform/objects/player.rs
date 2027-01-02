//! The game's own player behind [`f4_ui::Movie`], so that our menus can run on it, and functions of the game on the same
//! movie.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::{CStr, CString, c_char, c_void},
    mem::{self, ManuallyDrop},
    ptr, slice,
};

use f4_oracle::game::Game;
use f4_ui::{
    Calls, Movie, Object, Value,
    movie::{
        Input,
        screen::{Fit, Rect, Stage, View},
    },
};

/// The game's function at an address.
///
/// # Safety
///
/// Scaleform has to be started, and `F` must be the type of the function.
pub unsafe fn original<F: Copy>(address: usize) -> F {
    const { assert!(size_of::<F>() == size_of::<usize>(), "a function pointer") };
    // SAFETY: function pointers are addresses, and the caller vouches for the type.
    unsafe { mem::transmute_copy(&address) }
}

/// The function at a place in the table of an object, by its distance from the beginning.
///
/// # Safety
///
/// The object must have such a table, and the function this type.
unsafe fn method<F: Copy>(object: *mut c_void, distance: usize) -> F {
    // SAFETY: the caller vouches for both.
    unsafe { original(*(*object.cast::<usize>() as *const usize).byte_add(distance)) }
}

/// A `GFx::Value`, as it is in memory.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Raw {
    interface: *mut c_void,
    kind: u32,
    bits: u64,
    extra: u64,
}

mod kind {
    pub const NOTHING: u32 = 0;
    pub const NULL: u32 = 1;
    pub const BOOL: u32 = 2;
    pub const SIGNED: u32 = 3;
    pub const UNSIGNED: u32 = 4;
    pub const NUMBER: u32 = 5;
    pub const TEXT: u32 = 6;
    pub const SHOWN: u32 = 10;
    /// Objects, lists, things that are shown, and functions.
    pub const OBJECTS: std::ops::RangeInclusive<u32> = 8..=11;
    pub const MASK: u32 = 0x8f;
    /// Scaleform owns the value, and counts who uses it.
    pub const IS_OWNED: u32 = 0x40;
}

impl Raw {
    pub const NOTHING: Self = Self { interface: ptr::null_mut(), kind: kind::NOTHING, bits: 0, extra: 0 };

    const fn plain(kind: u32, bits: u64) -> Self {
        Self { kind, bits, ..Self::NOTHING }
    }

    fn object(&self) -> *mut c_void {
        self.bits as *mut c_void
    }

    fn is_shown(&self) -> bool {
        self.kind & kind::MASK == kind::SHOWN
    }

    fn share(&mut self) {
        if self.kind & kind::IS_OWNED != 0 {
            // SAFETY: the signature of `ObjectInterface::ObjectAddRef`, for a value that is owned.
            unsafe {
                original::<unsafe extern "win64" fn(*mut c_void, *mut Self, *mut c_void)>(0x1_420b_9c30)(
                    self.interface,
                    self,
                    self.object(),
                );
            }
        }
    }

    fn release(&mut self) {
        if self.kind & kind::IS_OWNED != 0 {
            // SAFETY: the signature of `ObjectInterface::ObjectRelease`, for a value that is owned.
            unsafe {
                original::<unsafe extern "win64" fn(*mut c_void, *mut Self, *mut c_void)>(0x1_420b_9c80)(
                    self.interface,
                    self,
                    self.object(),
                );
            }
        }
        *self = Self::NOTHING;
    }
}

fn zero_terminated(text: &str) -> CString {
    CString::new(text).expect("names and text have no zero byte")
}

/// The functions of the game that a movie calls, a `GFx::FunctionHandler`.
#[repr(C)]
struct Handler {
    table: *const HandlerTable,
    users: Cell<u32>,
    names: RefCell<Vec<String>>,
    /// Who calls the movie now: the player, and the game that answers.
    now: Cell<Option<(*mut Running, *mut dyn Calls)>>,
}

#[repr(C)]
struct HandlerTable {
    destroy: extern "win64" fn(),
    call: unsafe extern "win64" fn(&Handler, &Parameters),
}

/// `FunctionHandler::Params`
#[repr(C)]
struct Parameters {
    result: *mut Raw,
    movie: *mut c_void,
    this: *const Raw,
    arguments_with_this: *const Raw,
    arguments: *const Raw,
    count: u32,
    function: usize,
}

static HANDLER: HandlerTable = HandlerTable { destroy: nothing, call: answer };

extern "win64" fn nothing() {}

/// # Safety
///
/// Only for the game, while [`Running::with_game`] runs.
unsafe extern "win64" fn answer(handler: &Handler, parameters: &Parameters) {
    let Some((player, game)) = handler.now.get() else { return };
    // SAFETY: both are borrowed by `with_game`, which does nothing with them while the movie runs. The game gives so many
    // arguments, and a place for the result.
    unsafe {
        let player = &mut *player;
        let arguments = match parameters.count {
            0 => &[],
            count => slice::from_raw_parts(parameters.arguments, count as usize),
        };
        let arguments: Vec<_> = arguments.iter().map(|argument| player.borrow(*argument)).collect();
        let name = handler.names.borrow()[parameters.function].clone();
        let result = (*game).call(player, &name, &arguments);
        let result = player.raw(&result);
        if !parameters.result.is_null() {
            let mut result = result;
            result.share();
            parameters.result.write(result);
        }
    }
}

/// Functions of the game that others stand for, until this is dropped.
pub struct Replaced(Vec<(usize, [u8; 12])>);

impl Replaced {
    /// # Safety
    ///
    /// As for [`Game::replace`], for each.
    pub unsafe fn new<const N: usize>(game: &mut Game, functions: [(usize, *const c_void); N]) -> Self {
        let mut originals = Self(Vec::new());
        for (address, function) in functions {
            // SAFETY: the address is that of a function, and the caller vouches for the signature.
            unsafe {
                originals.0.push((address, *game.global(address)));
                game.replace(address, function);
            }
        }
        originals
    }
}

impl Drop for Replaced {
    fn drop(&mut self) {
        for (address, start) in &self.0 {
            // SAFETY: the code can be written, and whoever has this holds the game.
            unsafe { (*address as *mut [u8; 12]).write(*start) };
        }
    }
}

/// A movie that runs in the game's player.
pub struct Running {
    movie: *mut c_void,
    handler: *mut Handler,
    /// What the movie gave to us, by its address. We hold all of it until the end.
    objects: HashMap<u64, Raw>,
    /// Texts that we made for the movie.
    texts: Vec<Raw>,
}

impl Running {
    /// Opens a movie. Scaleform has to be started, and find it.
    pub fn open(path: &str) -> Self {
        /// Wait until all of it is read, and run its first frame.
        const OPTIONS: u32 = 0x82;
        const MANAGER: usize = 0x1_458d_e410;
        /// What the game says about the memory of its menus, `GFx::MemoryParams`.
        const MEMORY: [u64; 12] =
            [0, 0x10, 0x2000, 0x2000, u64::MAX, 0, 0, 0, 0xffff_ffff_3e80_0000, u64::MAX, u64::MAX, 0xffff_ffff];
        type Read = unsafe extern "win64" fn(*mut c_void, *const c_char, u32, u64) -> *mut c_void;
        type Start =
            unsafe extern "win64" fn(*mut c_void, *const [u64; 12], bool, *const c_void, *const c_void) -> *mut c_void;

        let name = zero_terminated(path);
        // SAFETY: the signatures of `Loader::CreateMovie`, `MovieDef::CreateInstance` and `Resource::Release`. The start has
        // set the address of the `BSScaleformManager`, which has the loader.
        let movie = unsafe {
            let loader = (*(MANAGER as *const *const *mut c_void)).add(2).read();
            let definition = original::<Read>(0x1_4204_1120)(loader, name.as_ptr(), OPTIONS, 0);
            assert!(!definition.is_null(), "{path} cannot be opened");
            let movie = method::<Start>(definition, 0xc0)(definition, &MEMORY, true, ptr::null(), ptr::null());
            original::<unsafe extern "win64" fn(*mut c_void)>(0x1_4212_8e20)(definition);
            movie
        };
        assert!(!movie.is_null(), "{path} does not run");
        Self::with(movie)
    }

    /// A movie that the game has opened. It can be used for as long as this exists.
    pub fn of_game(movie: *mut c_void) -> Self {
        assert!(!movie.is_null(), "the game has no movie");
        // SAFETY: the signature of `RefCountImpl::AddRef`, for a movie that runs.
        unsafe { original::<unsafe extern "win64" fn(*mut c_void)>(0x1_4210_ebf0)(movie) };
        Self::with(movie)
    }

    fn with(movie: *mut c_void) -> Self {
        let handler = Handler { table: &HANDLER, users: Cell::new(1), names: RefCell::default(), now: Cell::new(None) };
        let handler = Box::into_raw(Box::new(handler));
        Self { movie, handler, objects: HashMap::new(), texts: Vec::new() }
    }

    /// The `GFx::Movie`, for functions of the game.
    pub fn address(&self) -> *mut c_void {
        self.movie
    }

    /// The value as the game has it. It stays valid as long as this does.
    pub fn raw(&mut self, value: &Value) -> Raw {
        match value {
            Value::Undefined => Raw::NOTHING,
            Value::Null => Raw::plain(kind::NULL, 0),
            Value::Bool(truth) => Raw::plain(kind::BOOL, (*truth).into()),
            Value::Integer(number) => Raw::plain(kind::SIGNED, number.cast_unsigned().into()),
            Value::Unsigned(number) => Raw::plain(kind::UNSIGNED, (*number).into()),
            Value::Number(number) => Raw::plain(kind::NUMBER, number.to_bits()),
            Value::Text(text) => {
                let text = zero_terminated(text);
                let mut value = Raw::NOTHING;
                // SAFETY: the signature of `Movie::CreateString`, which copies the text.
                unsafe {
                    original::<unsafe extern "win64" fn(*mut c_void, *mut Raw, *const c_char)>(0x1_420f_f490)(
                        self.movie,
                        &mut value,
                        text.as_ptr(),
                    );
                }
                self.texts.push(value);
                value
            }
            Value::Object(object) => self.objects[&object.number()],
        }
    }

    /// Takes over a value that the game has made.
    pub fn own(&mut self, mut raw: Raw) -> Value {
        let value = self.borrow(raw);
        raw.release();
        value
    }

    /// Reads a value that stays the game's.
    fn borrow(&mut self, raw: Raw) -> Value {
        match raw.kind & kind::MASK {
            kind::NOTHING => Value::Undefined,
            kind::NULL => Value::Null,
            kind::BOOL => Value::Bool(raw.bits as u8 != 0),
            kind::SIGNED => Value::Integer(raw.bits as u32 as i32),
            kind::UNSIGNED => Value::Unsigned(raw.bits as u32),
            kind::NUMBER => Value::Number(f64::from_bits(raw.bits)),
            kind::TEXT => {
                // SAFETY: the text itself, or the address of its address if Scaleform owns it.
                let text = unsafe {
                    let text = raw.bits as *const c_char;
                    if raw.kind & kind::IS_OWNED != 0 { *text.cast::<*const c_char>() } else { text }
                };
                // SAFETY: texts end with a zero byte.
                unsafe { CStr::from_ptr(text) }.to_string_lossy().as_ref().into()
            }
            known if kind::OBJECTS.contains(&known) => {
                self.objects.entry(raw.bits).or_insert_with(|| {
                    let mut ours = raw;
                    ours.share();
                    ours
                });
                Object::new(raw.bits).into()
            }
            other => panic!("the unknown kind {other}"),
        }
    }

    /// Does something with the movie, while `game` answers what it calls. What a movie calls when a value is set has nobody
    /// to answer it otherwise.
    pub fn answering<R>(&mut self, game: &mut dyn Calls, action: impl FnOnce(&mut Self) -> R) -> R {
        let player: *mut Self = self;
        // SAFETY: as for every call, the movie uses the player only while nobody else does.
        self.with_game(game, |_| action(unsafe { &mut *player }))
    }

    /// Runs something in the movie, while `game` answers what it calls.
    fn with_game<R>(&mut self, game: &mut dyn Calls, action: impl FnOnce(&Self) -> R) -> R {
        let player: *mut Self = self;
        // SAFETY: only the lifetime changes, and the address is forgotten before this returns.
        let game = unsafe { mem::transmute::<*mut dyn Calls, *mut (dyn Calls + 'static)>(ptr::from_mut(game)) };
        // SAFETY: the handler lives as long as this.
        let now = unsafe { &(*self.handler).now };
        let before = now.replace(Some((player, game)));
        let result = action(self);
        now.set(before);
        result
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        for raw in self.objects.values_mut().chain(&mut self.texts) {
            raw.release();
        }
        // SAFETY: the signature of `Movie::Release`. If a function of a script is still there, the handler has to stay.
        unsafe {
            original::<unsafe extern "win64" fn(*mut c_void)>(0x1_4210_7210)(self.movie);
            if (*self.handler).users.get() == 1 {
                drop(Box::from_raw(self.handler));
            }
        }
    }
}

impl Movie for Running {
    fn variable(&mut self, path: &str) -> Value {
        let path = zero_terminated(path);
        let mut raw = Raw::NOTHING;
        // SAFETY: the signature of `Movie::GetVariable`.
        unsafe {
            original::<unsafe extern "win64" fn(*mut c_void, *mut Raw, *const c_char) -> bool>(0x1_4210_1df0)(
                self.movie,
                &mut raw,
                path.as_ptr(),
            );
        }
        self.own(raw)
    }

    fn member(&mut self, object: &Object, name: &str) -> Value {
        type Find = unsafe extern "win64" fn(*mut c_void, *mut c_void, *const c_char, *mut Raw, bool) -> bool;

        let (object, name) = (self.objects[&object.number()], zero_terminated(name));
        let mut raw = Raw::NOTHING;
        // SAFETY: the signature of `ObjectInterface::GetMember`, for an object.
        unsafe {
            original::<Find>(0x1_420a_8060)(
                object.interface,
                object.object(),
                name.as_ptr(),
                &mut raw,
                object.is_shown(),
            );
        }
        self.own(raw)
    }

    fn set_member(&mut self, object: &Object, name: &str, value: Value) {
        type Set = unsafe extern "win64" fn(*mut c_void, *mut c_void, *const c_char, *const Raw, bool) -> bool;

        let (object, name) = (self.objects[&object.number()], zero_terminated(name));
        let value = self.raw(&value);
        // SAFETY: the signature of `ObjectInterface::SetMember`, for an object.
        unsafe {
            original::<Set>(0x1_420d_05e0)(object.interface, object.object(), name.as_ptr(), &value, object.is_shown());
        }
    }

    fn create_object(&mut self, class: Option<&str>) -> Value {
        self.construct(class.unwrap_or("Object"), &[])
    }

    fn construct(&mut self, class: &str, arguments: &[Value]) -> Value {
        type Make = unsafe extern "win64" fn(*mut c_void, *mut Raw, *const c_char, *const Raw, u32);

        let class = zero_terminated(class);
        let arguments: Vec<_> = arguments.iter().map(|argument| self.raw(argument)).collect();
        let mut raw = Raw::NOTHING;
        // SAFETY: the signature of `Movie::CreateObject`. There are only a few arguments.
        unsafe {
            original::<Make>(0x1_420f_f480)(
                self.movie,
                &mut raw,
                class.as_ptr(),
                arguments.as_ptr(),
                arguments.len() as u32,
            );
        }
        self.own(raw)
    }

    fn create_array(&mut self, values: &[Value]) -> Value {
        let mut raw = Raw::NOTHING;
        // SAFETY: the signature of `Movie::CreateArray`.
        unsafe { original::<unsafe extern "win64" fn(*mut c_void, *mut Raw)>(0x1_420f_f050)(self.movie, &mut raw) };
        let array = self.own(raw);
        for value in values {
            let value = self.raw(value);
            // SAFETY: the signature of `ObjectInterface::PushBack`, for a list.
            unsafe {
                original::<unsafe extern "win64" fn(*mut c_void, *mut c_void, *const Raw) -> bool>(0x1_420c_2970)(
                    raw.interface,
                    raw.object(),
                    &value,
                );
            }
        }
        array
    }

    fn create_function(&mut self, name: &str) -> Value {
        type Make = unsafe extern "win64" fn(*mut c_void, *mut Raw, *const Handler, usize);

        // SAFETY: the handler lives as long as this.
        let names = unsafe { &(*self.handler).names };
        names.borrow_mut().push(name.to_owned());
        let number = names.borrow().len() - 1;
        let mut raw = Raw::NOTHING;
        // SAFETY: the signature of `Movie::CreateFunction`.
        unsafe { original::<Make>(0x1_420f_f120)(self.movie, &mut raw, self.handler, number) };
        self.own(raw)
    }

    fn elements(&mut self, array: &Object) -> Vec<Value> {
        f4_ui::objects::items(self, array)
    }

    fn invoke(&mut self, object: &Object, function: &str, arguments: &[Value], game: &mut dyn Calls) -> Value {
        type Invoke = unsafe extern "win64" fn(
            *mut c_void,
            *mut c_void,
            *mut Raw,
            *const c_char,
            *const Raw,
            usize,
            bool,
        ) -> bool;

        let (object, function) = (self.objects[&object.number()], zero_terminated(function));
        let arguments: Vec<_> = arguments.iter().map(|argument| self.raw(argument)).collect();
        let mut raw = Raw::NOTHING;
        self.with_game(game, |_| {
            // SAFETY: the signature of `ObjectInterface::Invoke`, for an object. The arguments outlive the call.
            unsafe {
                original::<Invoke>(0x1_420b_1d20)(
                    object.interface,
                    object.object(),
                    &mut raw,
                    function.as_ptr(),
                    arguments.as_ptr(),
                    arguments.len(),
                    object.is_shown(),
                );
            }
        });
        self.own(raw)
    }

    fn input(&mut self, _: Input, _: &mut dyn Calls) {
        unimplemented!("no test here uses mouse or keys");
    }

    fn advance(&mut self, seconds: f32, game: &mut dyn Calls) {
        self.with_game(game, |player| {
            // SAFETY: the signature of `Movie::Advance`.
            unsafe {
                method::<unsafe extern "win64" fn(*mut c_void, f32, u32, bool) -> f32>(player.movie, 0xc0)(
                    player.movie,
                    seconds,
                    2,
                    true,
                );
            }
        });
    }

    fn resize(&mut self, _: [u32; 2]) {
        unimplemented!("`set_view` does this");
    }
}

/// What the game tells a player about where a movie is, `GFx::Viewport`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Viewport {
    pub buffer: [i32; 2],
    pub left: i32,
    pub top: i32,
    pub size: [i32; 2],
    scissors: [i32; 4],
    flags: u32,
    scale: f32,
    aspect: f32,
    /// More than any version of it has.
    unused: [u32; 8],
}

impl Running {
    /// How the movie fits the screen, its background, where it is, and its safe part.
    pub fn stage(&self) -> (u32, f32, Viewport, [f32; 4]) {
        let (mut viewport, mut safe) = (Viewport::default(), [0.0; 4]);
        // SAFETY: the signatures of `GetViewScaleMode`, `GetBackgroundAlpha`, `GetViewport` and `GetSafeRect`.
        unsafe {
            let scale = method::<unsafe extern "win64" fn(*mut c_void) -> u32>(self.movie, 0x78)(self.movie);
            let alpha = method::<unsafe extern "win64" fn(*mut c_void) -> f32>(self.movie, 0x110)(self.movie);
            method::<unsafe extern "win64" fn(*mut c_void, *mut Viewport)>(self.movie, 0x68)(self.movie, &mut viewport);
            method::<unsafe extern "win64" fn(*mut c_void, *mut [f32; 4])>(self.movie, 0x98)(self.movie, &mut safe);
            (scale, alpha, viewport, safe)
        }
    }
}

impl Stage for Running {
    fn set_fit(&mut self, fit: Fit) {
        let number = match fit {
            Fit::AsMade => 0,
            Fit::ShowAll => 1,
            Fit::Stretch => 2,
            Fit::Fill => 3,
        };
        // SAFETY: the signature of `Movie::SetViewScaleMode`.
        unsafe { method::<unsafe extern "win64" fn(*mut c_void, u32)>(self.movie, 0x70)(self.movie, number) };
    }

    fn set_background_alpha(&mut self, alpha: f32) {
        // SAFETY: the signature of `Movie::SetBackgroundAlpha`.
        unsafe { method::<unsafe extern "win64" fn(*mut c_void, f32)>(self.movie, 0x108)(self.movie, alpha) };
    }

    fn set_view(&mut self, view: &View) {
        let size = view.size.map(u32::cast_signed);
        let top = view.top.cast_signed();
        let viewport = Viewport { buffer: size, left: 0, top, size, scale: 1.0, aspect: 1.0, ..Viewport::default() };
        let safe = [view.safe.left, view.safe.top, view.safe.right, view.safe.bottom];
        // SAFETY: the signatures of `Movie::SetSafeRect` and `Movie::SetViewport`.
        unsafe {
            method::<unsafe extern "win64" fn(*mut c_void, *const [f32; 4])>(self.movie, 0xa0)(self.movie, &safe);
            method::<unsafe extern "win64" fn(*mut c_void, *const Viewport)>(self.movie, 0x60)(self.movie, &viewport);
        }
    }

    fn visible_frame(&mut self) -> Rect {
        let mut edges = [0.0; 4];
        // SAFETY: the signature of `Movie::GetVisibleFrameRect`.
        unsafe {
            let find: unsafe extern "win64" fn(*const c_void, *mut [f32; 4]) = method(self.movie, 0x90);
            find(self.movie, &mut edges);
        }
        let [left, top, right, bottom] = edges;
        Rect { left, top, right, bottom }
    }
}

/// Memory for an object of the game, which its own functions fill and read.
#[repr(C, align(16))]
pub struct Block<const N: usize>(ManuallyDrop<[u8; N]>);

impl<const N: usize> Block<N> {
    pub fn zeroed() -> Box<Self> {
        Box::new(Self(ManuallyDrop::new([0; N])))
    }

    pub fn address(&mut self) -> *mut c_void {
        ptr::from_mut(self).cast()
    }

    /// Reads what is so many bytes from its beginning.
    ///
    /// # Safety
    ///
    /// There must be a `T`.
    pub unsafe fn read<T: Copy>(&self, distance: usize) -> T {
        assert!(distance + size_of::<T>() <= N);
        // SAFETY: it lies within the block, and the caller vouches for the type.
        unsafe { ptr::from_ref(self).byte_add(distance).cast::<T>().read_unaligned() }
    }

    /// Writes something so many bytes from its beginning.
    pub fn write<T: Copy>(&mut self, distance: usize, value: T) {
        assert!(distance + size_of::<T>() <= N);
        // SAFETY: it lies within the block, which is bytes.
        unsafe { ptr::from_mut(self).byte_add(distance).cast::<T>().write_unaligned(value) };
    }
}
