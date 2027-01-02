//! A made-up game and player for tests.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use f4_core::name::Name;
use f4_platform::input::controls::Context;
use f4_world::Message;

use super::{Change, Player, Surroundings};
use crate::movie::{Calls, Input, Movie, Object, Value};

/// All that there is of the game.
#[derive(Default)]
pub struct Engine {
    pub messages: Vec<Message>,
    pub keys: Vec<Context>,
    pub uses_gamepad: bool,
    pub changes: Vec<Change>,
    /// The locks that were picked.
    pub locks: Vec<u32>,
}

impl Surroundings for Engine {
    fn messages(&mut self) -> &mut Vec<Message> {
        &mut self.messages
    }

    fn add_keys(&mut self, context: Context) {
        self.keys.push(context);
    }

    fn remove_keys(&mut self, context: Context) -> bool {
        let place = self.keys.iter().rposition(|other| *other == context);
        place.map(|place| self.keys.remove(place)).is_some()
    }

    fn has_button_for(&self, _: Name) -> bool {
        false
    }

    fn uses_gamepad(&self) -> bool {
        self.uses_gamepad
    }

    fn tell(&mut self, change: Change) {
        self.changes.push(change);
    }
}

/// What movies went through.
#[derive(Default)]
pub struct Log {
    /// Functions that the movie calls whenever its time goes on.
    pub calls: Vec<(&'static str, Vec<Value>)>,
    /// What the game answered.
    pub answers: Vec<Value>,
    /// What the game called or gave.
    pub got: Vec<String>,
}

/// A movie with a menu at `root.Menu_mc`, which has all functions that the game calls.
pub struct Script {
    log: Rc<RefCell<Log>>,
    members: HashMap<(u64, String), Value>,
    names: Vec<String>,
}

impl Script {
    const ROOT: u64 = 0;
    const MENU: u64 = 1;
    const CODE: u64 = 2;

    fn new(log: Rc<RefCell<Log>>) -> Self {
        let there = |name: &str| ((Self::MENU, name.to_owned()), Value::Bool(true));
        let functions = ["onCodeObjCreate", "onCodeObjDestruction", "SetPlatform", "ProcessUserEvent"];
        let mut members: HashMap<_, _> = functions.map(there).into();
        members.insert((Self::ROOT, "Menu_mc".to_owned()), Value::Object(Object::new(Self::MENU)));
        members.insert((Self::MENU, "BGSCodeObj".to_owned()), Value::Object(Object::new(Self::CODE)));
        Self { log, members, names: vec!["root".into(), "menu".into(), "code".into()] }
    }

    fn make(&mut self, name: &str) -> Value {
        self.names.push(name.to_owned());
        Value::Object(Object::new(self.names.len() as u64 - 1))
    }

    /// The name of the function that a path leads to.
    fn function(&mut self, path: &str) -> Option<String> {
        match self.variable(path) {
            Value::Object(object) => self.names.get(object.number() as usize).cloned(),
            _ => None,
        }
    }
}

impl Movie for Script {
    fn variable(&mut self, path: &str) -> Value {
        let mut value = Value::Object(Object::new(Self::ROOT));
        for step in path.split('.').skip(1) {
            let Value::Object(object) = value else { return Value::Undefined };
            value = self.member(&object, step);
        }
        value
    }

    fn member(&mut self, object: &Object, name: &str) -> Value {
        self.members.get(&(object.number(), name.to_owned())).cloned().unwrap_or_default()
    }

    fn set_member(&mut self, object: &Object, name: &str, value: Value) {
        self.members.insert((object.number(), name.to_owned()), value);
    }

    fn create_object(&mut self, _: Option<&str>) -> Value {
        self.make("object")
    }

    fn create_array(&mut self, _: &[Value]) -> Value {
        Value::Undefined
    }

    fn create_function(&mut self, name: &str) -> Value {
        self.make(name)
    }

    fn elements(&mut self, _: &Object) -> Vec<Value> {
        Vec::new()
    }

    fn invoke(&mut self, _: &Object, function: &str, arguments: &[Value], _: &mut dyn Calls) -> Value {
        self.log.borrow_mut().got.push(format!("{function} {arguments:?}"));
        Value::Undefined
    }

    fn input(&mut self, input: Input, _: &mut dyn Calls) {
        self.log.borrow_mut().got.push(format!("{input:?}"));
    }

    fn advance(&mut self, _: f32, game: &mut dyn Calls) {
        let calls = self.log.borrow().calls.clone();
        for (path, arguments) in calls {
            let answer = match self.function(path) {
                Some(function) => game.call(self, &function, &arguments),
                None => Value::Undefined,
            };
            self.log.borrow_mut().answers.push(answer);
        }
    }

    fn resize(&mut self, _: [u32; 2]) {}
}

/// Opens a [`Script`] for each file, and keeps what they do in one log.
#[derive(Default)]
pub struct Scripts {
    pub log: Rc<RefCell<Log>>,
    /// The files that were opened.
    pub files: Vec<String>,
}

impl Player for Scripts {
    fn open(&mut self, file: &str) -> Option<Box<dyn Movie>> {
        self.files.push(file.to_owned());
        (file != "Missing").then(|| Box::new(Script::new(Rc::clone(&self.log))) as Box<dyn Movie>)
    }
}
