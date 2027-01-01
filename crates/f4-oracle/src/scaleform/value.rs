//! Values of scripts, as Scaleform passes them on.

use std::{
    cell::RefCell,
    ffi::{CStr, CString, c_char, c_void},
    ptr,
};

use crate::{
    game::Game,
    player::{Data, Place, Shown},
};

/// How many objects within each other are looked at.
const DEEPEST: u32 = 5;

/// A running movie of the game.
#[derive(Clone, Copy)]
pub(super) struct Player<'a> {
    pub game: &'a Game,
    /// A `GFx::Movie`.
    pub movie: *mut c_void,
}

/// A `GFx::Value`, as it is in memory.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(super) struct Raw {
    /// Knows how to work with objects. All values that Scaleform owns have one.
    interface: *mut c_void,
    kind: u32,
    content: Content,
    extra: usize,
}

const _: () = assert!(size_of::<Raw>() == 0x20);

#[derive(Clone, Copy)]
#[repr(C)]
union Content {
    bits: u64,
    truth: bool,
    signed: i32,
    unsigned: u32,
    number: f64,
    /// The text itself, or the address of its address if Scaleform owns it.
    text: *const c_char,
    owned_text: *const *const c_char,
    object: *mut c_void,
}

impl std::fmt::Debug for Content {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        // SAFETY: all its variants are plain bits.
        write!(formatter, "{:#x}", unsafe { self.bits })
    }
}

/// The kinds of values, `GFx::Value::ValueType`.
mod kind {
    pub const NOTHING: u32 = 0;
    pub const NULL: u32 = 1;
    pub const BOOL: u32 = 2;
    pub const SIGNED: u32 = 3;
    pub const UNSIGNED: u32 = 4;
    pub const NUMBER: u32 = 5;
    pub const TEXT: u32 = 6;
    pub const OBJECT: u32 = 8;
    pub const LIST: u32 = 9;
    pub const SHOWN: u32 = 10;
    pub const FUNCTION: u32 = 11;
    /// The bits that tell the kind.
    pub const MASK: u32 = 0x8f;
    /// Scaleform owns the value, and counts who uses it.
    pub const IS_OWNED: u32 = 0x40;
}

impl Raw {
    /// `undefined`
    pub const NOTHING: Self = Self::new(kind::NOTHING, Content { bits: 0 });

    const fn new(kind: u32, content: Content) -> Self {
        Self { interface: ptr::null_mut(), kind, content, extra: 0 }
    }
}

/// A value that is used as long as this exists.
pub(super) struct Value<'a> {
    player: Player<'a>,
    raw: Raw,
}

impl Drop for Value<'_> {
    fn drop(&mut self) {
        if self.raw.kind & kind::IS_OWNED != 0 {
            // SAFETY: the signature of `ObjectInterface::ObjectRelease`. The value is owned and not used again.
            unsafe {
                let release: unsafe extern "win64" fn(*mut c_void, *mut Raw, *mut c_void) =
                    self.player.game.function(0x1_420b_9c80);
                release(self.raw.interface, &mut self.raw, self.raw.content.object);
            }
        }
    }
}

fn zero_terminated(text: &str) -> CString {
    CString::new(text).expect("names and text have no zero byte")
}

impl<'a> Player<'a> {
    /// Takes over a value that Scaleform has made for us.
    pub fn own(self, raw: Raw) -> Value<'a> {
        Value { player: self, raw }
    }

    /// What is at a path of names, such as `root1.Menu_mc`.
    pub fn variable(self, path: &str) -> Option<Value<'a>> {
        let path = zero_terminated(path);
        let mut value = self.own(Raw::NOTHING);
        // SAFETY: the signature of `Movie::GetVariable`, for a movie that runs.
        let is_found = unsafe {
            let find: unsafe extern "win64" fn(*mut c_void, *mut Raw, *const c_char) -> bool =
                self.game.function(0x1_4210_1df0);
            find(self.movie, &mut value.raw, path.as_ptr())
        };
        is_found.then_some(value)
    }

    /// Lets Scaleform make an object of the script with the function at `address`, which needs nothing but the movie.
    ///
    /// # Safety
    ///
    /// It must be `Movie::CreateArray` or `Movie::CreateObject`.
    unsafe fn make(self, address: usize) -> Value<'a> {
        type Make = unsafe extern "win64" fn(*mut c_void, *mut Raw, *const c_char, *const Raw, u32);
        let mut value = self.own(Raw::NOTHING);
        // SAFETY: the caller vouches for the function. The class, the arguments and their number are for objects only.
        unsafe { self.game.function::<Make>(address)(self.movie, &mut value.raw, ptr::null(), ptr::null(), 0) };
        value
    }

    /// A function of scripts that calls `handler`, a `GFx::FunctionHandler`, and gives it this number.
    ///
    /// # Safety
    ///
    /// The handler must work like one of the game's, and last as long as the movie.
    pub unsafe fn function(self, handler: *const c_void, number: usize) -> Value<'a> {
        let mut value = self.own(Raw::NOTHING);
        // SAFETY: the signature of `Movie::CreateFunction`. The caller vouches for the handler.
        unsafe {
            let make: unsafe extern "win64" fn(*mut c_void, *mut Raw, *const c_void, usize) =
                self.game.function(0x1_420f_f120);
            make(self.movie, &mut value.raw, handler, number);
        }
        value
    }

    /// Makes a value of the script.
    ///
    /// # Panics
    ///
    /// For what can only come from the movie itself: something shown, or a function.
    pub fn value(self, data: &Data) -> Value<'a> {
        const CREATE_ARRAY: usize = 0x1_420f_f050;
        const CREATE_OBJECT: usize = 0x1_420f_f480;

        match data {
            Data::Nothing => self.own(Raw::NOTHING),
            Data::Null => self.own(Raw::new(kind::NULL, Content { bits: 0 })),
            Data::Bool(truth) => self.own(Raw::new(kind::BOOL, Content { bits: u64::from(*truth) })),
            Data::Number(number) => self.own(Raw::new(kind::NUMBER, Content { number: *number })),
            Data::NotANumber => self.own(Raw::new(kind::NUMBER, Content { number: f64::NAN })),
            Data::Text(text) => {
                let text = zero_terminated(text);
                let mut value = self.own(Raw::NOTHING);
                // SAFETY: the signature of `Movie::CreateString`, which copies the text.
                unsafe {
                    let make: unsafe extern "win64" fn(*mut c_void, *mut Raw, *const c_char) =
                        self.game.function(0x1_420f_f490);
                    make(self.movie, &mut value.raw, text.as_ptr());
                }
                value
            }
            Data::List(items) => {
                // SAFETY: the address is that of `Movie::CreateArray`.
                let list = unsafe { self.make(CREATE_ARRAY) };
                for item in items {
                    list.push(&self.value(item));
                }
                list
            }
            Data::Object(members) => {
                // SAFETY: the address is that of `Movie::CreateObject`.
                let object = unsafe { self.make(CREATE_OBJECT) };
                for (name, member) in members {
                    object.set_member(name, &self.value(member));
                }
                object
            }
            Data::Shown(_) | Data::Function | Data::TooDeep => panic!("{data:?} cannot be given to a movie"),
        }
    }
}

impl<'a> Value<'a> {
    fn kind(&self) -> u32 {
        self.raw.kind & kind::MASK
    }

    fn is_shown(&self) -> bool {
        self.kind() == kind::SHOWN
    }

    /// Whether it has variables and functions of its own.
    pub fn is_object(&self) -> bool {
        matches!(self.kind(), kind::OBJECT | kind::LIST | kind::SHOWN)
    }

    fn object(&self) -> *mut c_void {
        assert!(self.is_object(), "only objects have parts");
        // SAFETY: just checked that it is an object.
        unsafe { self.raw.content.object }
    }

    /// Gives the value away, for Scaleform to release.
    pub fn into_raw(self) -> Raw {
        std::mem::ManuallyDrop::new(self).raw
    }

    /// Whether it is an object with a variable or function of this name.
    pub fn has_member(&self, name: &str) -> bool {
        let name = zero_terminated(name);
        // SAFETY: the signature of `ObjectInterface::HasMember`, which is asked of objects only.
        self.is_object()
            && unsafe {
                let has: unsafe extern "win64" fn(*mut c_void, *mut c_void, *const c_char, bool) -> bool =
                    self.player.game.function(0x1_420a_fcb0);
                has(self.raw.interface, self.object(), name.as_ptr(), self.is_shown())
            }
    }

    /// A variable of an object.
    pub fn member(&self, name: &str) -> Option<Self> {
        if !self.is_object() {
            return None;
        }
        let name = zero_terminated(name);
        let mut value = self.player.own(Raw::NOTHING);
        // SAFETY: the signature of `ObjectInterface::GetMember`, for an object.
        let is_found = unsafe {
            let find: unsafe extern "win64" fn(*mut c_void, *mut c_void, *const c_char, *mut Raw, bool) -> bool =
                self.player.game.function(0x1_420a_8060);
            find(self.raw.interface, self.object(), name.as_ptr(), &mut value.raw, self.is_shown())
        };
        is_found.then_some(value)
    }

    /// Sets a variable of an object. Returns whether the object can have it.
    pub fn set_member(&self, name: &str, value: &Self) -> bool {
        let name = zero_terminated(name);
        // SAFETY: the signature of `ObjectInterface::SetMember`. `object` checks that this is one.
        unsafe {
            let set: unsafe extern "win64" fn(*mut c_void, *mut c_void, *const c_char, *const Raw, bool) -> bool =
                self.player.game.function(0x1_420d_05e0);
            set(self.raw.interface, self.object(), name.as_ptr(), &value.raw, self.is_shown())
        }
    }

    /// Calls a function of an object, if it has one of this name.
    pub fn call(&self, name: &str, arguments: &[Data]) -> Option<Self> {
        type Invoke = unsafe extern "win64" fn(
            *mut c_void,
            *mut c_void,
            *mut Raw,
            *const c_char,
            *const Raw,
            usize,
            bool,
        ) -> bool;

        if !self.has_member(name) {
            return None;
        }
        let name = zero_terminated(name);
        let arguments: Vec<_> = arguments.iter().map(|argument| self.player.value(argument)).collect();
        let raw_arguments: Vec<_> = arguments.iter().map(|argument| argument.raw).collect();
        let mut result = self.player.own(Raw::NOTHING);
        // SAFETY: the signature of `ObjectInterface::Invoke`, for an object. The arguments outlive the call.
        let is_called = unsafe {
            self.player.game.function::<Invoke>(0x1_420b_1d20)(
                self.raw.interface,
                self.object(),
                &mut result.raw,
                name.as_ptr(),
                raw_arguments.as_ptr(),
                raw_arguments.len(),
                self.is_shown(),
            )
        };
        is_called.then_some(result)
    }

    /// Adds an item to the end of a list.
    fn push(&self, item: &Self) {
        assert_eq!(self.kind(), kind::LIST, "only lists have items");
        // SAFETY: the signature of `ObjectInterface::PushBack`, for a list.
        unsafe {
            let push: unsafe extern "win64" fn(*mut c_void, *mut c_void, *const Raw) -> bool =
                self.player.game.function(0x1_420c_2970);
            push(self.raw.interface, self.object(), &item.raw);
        }
    }

    /// The items of a list.
    fn items(&self) -> impl Iterator<Item = Self> {
        assert_eq!(self.kind(), kind::LIST, "only lists have items");
        // SAFETY: the signature of `ObjectInterface::GetArraySize`, for a list.
        let count = unsafe {
            let count: unsafe extern "win64" fn(*mut c_void, *mut c_void) -> u32 =
                self.player.game.function(0x1_420a_1e60);
            count(self.raw.interface, self.object())
        };
        (0..count).map(|index| {
            let mut item = self.player.own(Raw::NOTHING);
            // SAFETY: the signature of `ObjectInterface::GetElement`, for a list.
            unsafe {
                let find: unsafe extern "win64" fn(*mut c_void, *mut c_void, u32, *mut Raw) -> bool =
                    self.player.game.function(0x1_420a_5b50);
                find(self.raw.interface, self.object(), index, &mut item.raw);
            }
            item
        })
    }

    /// The variables of an object, by name.
    fn members(&self, depth: u32) -> Vec<(String, Data)> {
        type Visit = unsafe extern "win64" fn(*mut c_void, *mut c_void, *const Visitor, u32, bool);

        let visitor = Visitor { table: &VISITOR, player: self.player, depth, members: RefCell::default() };
        // SAFETY: the signature of `ObjectInterface::VisitMembers`, for an object. The visitor has the functions of a
        // `Value::ObjectVisitor`.
        unsafe {
            let visit: Visit = self.player.game.function(0x1_420d_b210);
            visit(self.raw.interface, self.object(), &raw const visitor, 0, self.is_shown());
        }
        let mut members = visitor.members.into_inner();
        members.sort_by(|(left, _), (right, _)| left.cmp(right));
        members
    }

    /// What it is, as plain data.
    pub fn data(&self) -> Data {
        self.data_at(0)
    }

    fn data_at(&self, depth: u32) -> Data {
        // SAFETY: each kind has its own variant of the content.
        unsafe {
            match self.kind() {
                kind::NOTHING => Data::Nothing,
                kind::NULL => Data::Null,
                kind::BOOL => Data::Bool(self.raw.content.truth),
                kind::SIGNED => Data::Number(self.raw.content.signed.into()),
                kind::UNSIGNED => Data::Number(self.raw.content.unsigned.into()),
                kind::NUMBER => self.raw.content.number.into(),
                kind::TEXT => {
                    let text = match self.raw.kind & kind::IS_OWNED {
                        0 => self.raw.content.text,
                        _ => *self.raw.content.owned_text,
                    };
                    Data::Text(CStr::from_ptr(text).to_string_lossy().into_owned())
                }
                kind::SHOWN => Data::Shown(self.text_member("name").unwrap_or_default()),
                kind::FUNCTION => Data::Function,
                kind::LIST | kind::OBJECT if depth == DEEPEST => Data::TooDeep,
                kind::LIST => Data::List(self.items().map(|item| item.data_at(depth + 1)).collect()),
                kind::OBJECT => Data::Object(self.members(depth + 1)),
                other => panic!("Scaleform gave a value of the unknown kind {other}"),
            }
        }
    }

    fn text_member(&self, name: &str) -> Option<String> {
        match self.member(name)?.data() {
            Data::Text(text) => Some(text),
            _ => None,
        }
    }

    fn number_member(&self, name: &str) -> Option<f64> {
        match self.member(name)?.data() {
            Data::Number(number) => Some(number),
            _ => None,
        }
    }

    /// What is shown here and in it, or nothing if this is not on the screen.
    pub fn shown(&self) -> Option<Shown> {
        if !self.is_shown() {
            return None;
        }
        let number = |name| self.number_member(name).unwrap_or_else(|| panic!("what is shown has a {name}"));
        let place = Place {
            x: number("x"),
            y: number("y"),
            scale_x: number("scaleX"),
            scale_y: number("scaleY"),
            rotation: number("rotation"),
            alpha: number("alpha"),
        };
        let count = self.number_member("numChildren").unwrap_or(0.0) as u32;
        let child = |index: u32| self.call("getChildAt", &[f64::from(index).into()])?.shown();
        Some(Shown {
            name: self.text_member("name").unwrap_or_default(),
            class: self.class(),
            is_visible: self.member("visible").is_some_and(|visible| visible.data() == Data::Bool(true)),
            place,
            text: self.text_member("text"),
            frame: self.number_member("currentFrame").map(|frame| frame as u32),
            children: (0..count).filter_map(child).collect(),
        })
    }

    /// The name of an object's class. Scripts show objects as `[object HUDMenu]`.
    fn class(&self) -> String {
        let shown = self.call("toString", &[]).map(|text| text.data());
        match shown {
            Some(Data::Text(text)) => text.trim_start_matches("[object ").trim_end_matches(']').to_owned(),
            _ => String::new(),
        }
    }
}

/// A `Value::ObjectVisitor` that collects the variables of an object.
#[repr(C)]
struct Visitor<'a> {
    table: *const VisitorTable,
    player: Player<'a>,
    /// How deep the variables are.
    depth: u32,
    members: RefCell<Vec<(String, Data)>>,
}

/// The functions of a visitor, in the order in which the game has them.
#[repr(C)]
struct VisitorTable {
    destroy: extern "win64" fn(),
    includes_public_members: extern "win64" fn() -> bool,
    visit: unsafe extern "win64" fn(&Visitor, *const c_char, *const Raw),
}

static VISITOR: VisitorTable = VisitorTable { destroy: nothing, includes_public_members: yes, visit };

extern "win64" fn nothing() {}

/// Variables that a class declares count as well as those that a script has added.
extern "win64" fn yes() -> bool {
    true
}

/// # Safety
///
/// Only for the game, which gives a name and a value that last for the call.
unsafe extern "win64" fn visit(visitor: &Visitor, name: *const c_char, value: *const Raw) {
    // SAFETY: the game gives both, and keeps the value, so that it must not be released here.
    let (name, value) = unsafe {
        (CStr::from_ptr(name).to_string_lossy().into_owned(), std::mem::ManuallyDrop::new(visitor.player.own(*value)))
    };
    visitor.members.borrow_mut().push((name, value.data_at(visitor.depth)));
}
