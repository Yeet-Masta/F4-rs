//! Values of a movie without a movie: they stand in for Scaleform, and for the player behind [`Movie`].

use std::{
    collections::BTreeMap,
    ffi::{CStr, c_char, c_void},
    sync::Mutex,
};

use f4_oracle::game::Game;
use f4_ui::movie::{Calls, Input, Movie, Object, Value};

use super::{Address, locked};

/// A value with all that is in it.
#[derive(Clone, Debug, PartialEq)]
pub enum Tree {
    Nothing,
    Bool(bool),
    Signed(i32),
    Unsigned(u32),
    Number(f64),
    Text(String),
    List(Vec<Tree>),
    Object(BTreeMap<String, Tree>),
}

/// A value in a [`Store`].
#[derive(Clone, Debug, PartialEq)]
enum Plain {
    /// No object.
    Simple(Tree),
    /// An object, by its place.
    Node(usize),
}

#[derive(Clone, Debug)]
enum Node {
    List(Vec<Plain>),
    Object(BTreeMap<String, Plain>),
}

/// The objects of a movie.
#[derive(Debug, Default)]
pub struct Store {
    nodes: Vec<Node>,
}

impl Store {
    pub const fn new() -> Self {
        Self { nodes: Vec::new() }
    }

    fn add(&mut self, node: Node) -> usize {
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    fn member(&self, object: usize, name: &str) -> Option<&Plain> {
        let Node::Object(members) = &self.nodes[object] else { return None };
        members.get(name)
    }

    fn set_member(&mut self, object: usize, name: &str, value: Plain) {
        let Node::Object(members) = &mut self.nodes[object] else { panic!("only objects have members") };
        members.insert(name.to_owned(), value);
    }

    fn list(&mut self, list: usize) -> &mut Vec<Plain> {
        let Node::List(items) = &mut self.nodes[list] else { panic!("only lists have items") };
        items
    }

    fn tree(&self, value: &Plain) -> Tree {
        match value {
            Plain::Simple(tree) => tree.clone(),
            Plain::Node(node) => match &self.nodes[*node] {
                Node::List(items) => Tree::List(items.iter().map(|item| self.tree(item)).collect()),
                Node::Object(members) => {
                    Tree::Object(members.iter().map(|(name, value)| (name.clone(), self.tree(value))).collect())
                }
            },
        }
    }

    /// An object with all that is in it.
    pub fn object(&self, number: u64) -> Tree {
        self.tree(&Plain::Node(number as usize))
    }

    fn plain(value: Value) -> Plain {
        Plain::Simple(match value {
            Value::Undefined | Value::Null => Tree::Nothing,
            Value::Bool(value) => Tree::Bool(value),
            Value::Integer(value) => Tree::Signed(value),
            Value::Unsigned(value) => Tree::Unsigned(value),
            Value::Number(value) => Tree::Number(value),
            Value::Text(text) => Tree::Text(text.to_string()),
            Value::Object(object) => return Plain::Node(object.number() as usize),
        })
    }

    fn value(plain: &Plain) -> Value {
        match plain {
            Plain::Node(node) => Value::Object(Object::new(*node as u64)),
            Plain::Simple(Tree::Nothing | Tree::List(_) | Tree::Object(_)) => Value::Undefined,
            Plain::Simple(Tree::Bool(value)) => Value::Bool(*value),
            Plain::Simple(Tree::Signed(value)) => Value::Integer(*value),
            Plain::Simple(Tree::Unsigned(value)) => Value::Unsigned(*value),
            Plain::Simple(Tree::Number(value)) => Value::Number(*value),
            Plain::Simple(Tree::Text(text)) => Value::Text(text.as_str().into()),
        }
    }
}

impl Movie for Store {
    fn variable(&mut self, path: &str) -> Value {
        panic!("nobody asks for {path}")
    }

    fn member(&mut self, object: &Object, name: &str) -> Value {
        Store::member(self, object.number() as usize, name).map_or(Value::Undefined, Self::value)
    }

    fn set_member(&mut self, object: &Object, name: &str, value: Value) {
        Store::set_member(self, object.number() as usize, name, Self::plain(value));
    }

    fn create_object(&mut self, class: Option<&str>) -> Value {
        assert_eq!(class, None);
        let node = self.add(Node::Object(BTreeMap::new()));
        Self::value(&Plain::Node(node))
    }

    fn create_array(&mut self, values: &[Value]) -> Value {
        let items = values.iter().cloned().map(Self::plain).collect();
        let node = self.add(Node::List(items));
        Self::value(&Plain::Node(node))
    }

    fn create_function(&mut self, name: &str) -> Value {
        panic!("nobody makes {name}")
    }

    fn elements(&mut self, array: &Object) -> Vec<Value> {
        self.list(array.number() as usize).iter().map(Self::value).collect()
    }

    fn invoke(&mut self, _: &Object, function: &str, _: &[Value], _: &mut dyn Calls) -> Value {
        panic!("nobody calls {function}")
    }

    fn input(&mut self, _: Input, _: &mut dyn Calls) {}

    fn advance(&mut self, _: f32, _: &mut dyn Calls) {}

    fn resize(&mut self, _: [u32; 2]) {}
}

/// The objects of the game.
pub static THEIRS: Mutex<Store> = Mutex::new(Store::new());

/// A `GFx::Value` in memory.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Raw {
    interface: *const Interface,
    kind: u32,
    content: u64,
    extra: u64,
}

/// What values that Scaleform owns have: a table of functions that nobody calls, and the movie.
#[repr(C)]
struct Interface {
    table: usize,
    movie: usize,
}

static INTERFACE: Interface = Interface { table: 0, movie: 0x10 };

const OBJECT: u32 = 8;
const LIST: u32 = 9;
const IS_OWNED: u32 = 0x40;

impl Raw {
    pub const NOTHING: Self = Self { interface: std::ptr::null(), kind: 0, content: 0, extra: 0 };

    fn node(node: usize, kind: u32) -> Self {
        Self { interface: &raw const INTERFACE, kind: kind | IS_OWNED, content: node as u64, extra: 0 }
    }

    /// A new object.
    pub fn object() -> Self {
        Self::node(locked(&THEIRS).add(Node::Object(BTreeMap::new())), OBJECT)
    }

    /// The object with all that is in it.
    pub fn tree(&self) -> Tree {
        locked(&THEIRS).tree(&self.plain())
    }

    fn plain(&self) -> Plain {
        const KIND: u32 = 0x8f;
        Plain::Simple(match self.kind & KIND {
            0 => Tree::Nothing,
            2 => Tree::Bool(self.content as u8 != 0),
            3 => Tree::Signed(self.content as i32),
            4 => Tree::Unsigned(self.content as u32),
            5 => Tree::Number(f64::from_bits(self.content)),
            // SAFETY: the game gives its own text, which lasts as long as the call.
            6 => Tree::Text(unsafe { text(self.content as *const c_char) }),
            OBJECT | LIST => return Plain::Node(self.content as usize),
            other => panic!("the game made a value of kind {other}"),
        })
    }
}

/// # Safety
///
/// There has to be text of the game.
unsafe fn text(text: *const c_char) -> String {
    // SAFETY: the caller vouches for it.
    unsafe { CStr::from_ptr(text) }.to_str().expect("only text of these tests").to_owned()
}

extern "win64" fn create_object(_: Address, to: &mut Raw, _: Address, _: Address, _: u32) {
    *to = Raw::object();
}

extern "win64" fn create_list(_: Address, to: &mut Raw) {
    *to = Raw::node(locked(&THEIRS).add(Node::List(Vec::new())), LIST);
}

unsafe extern "win64" fn set_member(_: Address, object: u64, name: *const c_char, value: &Raw, _: bool) -> bool {
    // SAFETY: names of members are text.
    let name = unsafe { text(name) };
    locked(&THEIRS).set_member(object as usize, &name, value.plain());
    true
}

unsafe extern "win64" fn member(_: Address, object: u64, name: *const c_char, to: &mut Raw, _: bool) -> bool {
    // SAFETY: names of members are text.
    let name = unsafe { text(name) };
    let theirs = locked(&THEIRS);
    let Some(Plain::Node(node)) = theirs.member(object as usize, &name) else { return false };
    *to = Raw::node(*node, if matches!(theirs.nodes[*node], Node::List(_)) { LIST } else { OBJECT });
    true
}

unsafe extern "win64" fn has_member(_: Address, object: u64, name: *const c_char, _: bool) -> bool {
    // SAFETY: names of members are text.
    locked(&THEIRS).member(object as usize, &unsafe { text(name) }).is_some()
}

extern "win64" fn push(_: Address, list: u64, item: &Raw) -> bool {
    locked(&THEIRS).list(list as usize).push(item.plain());
    true
}

extern "win64" fn clear(_: Address, list: u64, _: u32, _: i32) -> bool {
    locked(&THEIRS).list(list as usize).clear();
    true
}

extern "win64" fn nothing() {}

/// Lets the game work with the values here in place of Scaleform.
pub fn replace_scaleform(game: &mut Game) {
    let functions: [(usize, *const c_void); 11] = [
        // `Movie::CreateObject` and `CreateArray`, and counting who uses a movie.
        (0x1_420f_f480, create_object as *const c_void),
        (0x1_420f_f050, create_list as *const c_void),
        (0x1_4210_ebf0, nothing as *const c_void),
        (0x1_4210_7210, nothing as *const c_void),
        // `ObjectInterface`: `SetMember`, `GetMember`, `HasMember`, `PushBack`, `RemoveElements`, and who uses an object.
        (0x1_420d_05e0, set_member as *const c_void),
        (0x1_420a_8060, member as *const c_void),
        (0x1_420a_fcb0, has_member as *const c_void),
        (0x1_420c_2970, push as *const c_void),
        (0x1_420c_74f0, clear as *const c_void),
        (0x1_420b_9c80, nothing as *const c_void),
        (0x1_420b_9c30, nothing as *const c_void),
    ];
    for (address, function) in functions {
        // SAFETY: the signatures are those of the originals, or nothing is read of them.
        unsafe { game.replace(address, function) };
    }
}
