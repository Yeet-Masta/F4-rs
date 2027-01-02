//! A movie for tests of menus that only keeps what it is given.

use std::collections::HashMap;

use f4_core::name::Name;
use f4_platform::input::controls::Context;
use f4_world::Message;

use crate::{
    cursor::Cursor,
    menu::{Action, Behavior, Menu, MenuKind, Reach},
    movie::{Calls, Input, Movie, Object, Value},
};

/// Objects with members. Lists only know `push` and `splice`.
#[derive(Debug, Default)]
pub struct Tree {
    members: HashMap<(u64, String), Value>,
    made: u64,
    /// The functions that were called, with what they got.
    pub told: Vec<(String, Vec<Value>)>,
    /// What the functions of the movie answer, by their names. All others answer nothing.
    pub answers: HashMap<&'static str, Value>,
}

impl Tree {
    /// Puts something at a path from the root, with objects on the way.
    pub fn put(&mut self, path: &str, value: Value) {
        let mut object = Object::new(0);
        let mut names = path.split('.').peekable();
        while let Some(name) = names.next() {
            if names.peek().is_none() {
                self.set_member(&object, name, value);
                return;
            }
            let next = match self.member(&object, name) {
                Value::Object(next) => next,
                _ => {
                    let Value::Object(next) = self.create_object(None) else { return };
                    self.set_member(&object, name, next.clone().into());
                    next
                }
            };
            object = next;
        }
    }

    /// What the last call of a function got.
    pub fn last(&self, function: &str) -> Option<&[Value]> {
        self.told.iter().rfind(|(name, _)| name == function).map(|(_, arguments)| arguments.as_slice())
    }
}

impl Movie for Tree {
    fn variable(&mut self, path: &str) -> Value {
        let mut value = Value::Object(Object::new(0));
        for name in path.split('.') {
            let Value::Object(object) = value else { return Value::Undefined };
            value = self.member(&object, name);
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
        self.made += 1;
        Value::Object(Object::new(self.made))
    }

    fn create_array(&mut self, values: &[Value]) -> Value {
        let list = self.create_object(None);
        if let Value::Object(list) = &list {
            self.set_member(list, "length", 0.into());
            for value in values {
                self.invoke(list, "push", std::slice::from_ref(value), &mut crate::movie::Nobody);
            }
        }
        list
    }

    fn create_function(&mut self, _: &str) -> Value {
        self.create_object(None)
    }

    fn elements(&mut self, array: &Object) -> Vec<Value> {
        let length = self.member(array, "length").unsigned();
        (0..length).map(|place| self.member(array, &place.to_string())).collect()
    }

    fn invoke(&mut self, object: &Object, function: &str, arguments: &[Value], _: &mut dyn Calls) -> Value {
        match (function, arguments) {
            ("push", [value]) => {
                let length = self.member(object, "length").unsigned();
                self.set_member(object, &length.to_string(), value.clone());
                self.set_member(object, "length", (length + 1).into());
            }
            ("splice", _) => self.set_member(object, "length", 0.into()),
            _ => self.told.push((function.to_owned(), arguments.to_vec())),
        }
        self.answers.get(function).cloned().unwrap_or_default()
    }

    fn input(&mut self, _: Input, _: &mut dyn Calls) {}

    fn advance(&mut self, _: f32, _: &mut dyn Calls) {}

    fn resize(&mut self, _: [u32; 2]) {}
}

/// A menu in a [`Tree`].
pub struct Stage<E> {
    pub menu: Box<dyn Menu<E>>,
    pub movie: Tree,
    pub engine: E,
    pub behavior: Behavior,
    pub open: Vec<Name>,
}

impl<E> Stage<E> {
    pub fn new(kind: &MenuKind<E>, movie: Tree, mut engine: E) -> Self {
        let menu = (kind.open)(&mut engine);
        Self { menu, movie, engine, behavior: kind.behavior, open: Vec::new() }
    }

    pub fn with<R>(&mut self, action: impl FnOnce(&mut dyn Menu<E>, &mut Reach<'_, E>) -> R) -> R {
        let Self { menu, movie, engine, behavior, open } = self;
        let cursor = &mut Cursor::default();
        action(&mut **menu, &mut Reach { movie, engine, behavior, cursor, open, functions: &[], added: &[] })
    }

    pub fn call(&mut self, function: &str, arguments: &[Value]) -> Value {
        self.with(|menu, reach| menu.call(function, arguments, reach))
    }

    pub fn receive(&mut self, message: &Message) {
        let _ = self.with(|menu, reach| menu.receive(message, reach));
    }

    /// Lets the player press a key and let it go.
    pub fn press(&mut self, key: &str) {
        for (value, held) in [(1.0, 0.0), (0.0, 0.1)] {
            self.act(key, value, held);
        }
    }

    pub fn act(&mut self, key: &str, value: f32, held: f32) -> bool {
        let action = Action { name: Name::new(key), value, held, is_forbidden: false };
        self.with(|menu, reach| menu.wants(&action) && menu.act(&action, reach))
    }

    pub fn update(&mut self, seconds: f32) {
        self.with(|menu, reach| menu.update(seconds, reach));
    }
}

/// What all games of these tests have.
#[derive(Debug, Default)]
pub struct Basics {
    pub messages: Vec<Message>,
    pub keys: Vec<Context>,
    pub uses_gamepad: bool,
}

/// The traits that every menu asks for, by way of a field `basics`.
macro_rules! basics {
    ($engine:ty) => {
        impl crate::stack::Surroundings for $engine {
            fn messages(&mut self) -> &mut Vec<f4_world::Message> {
                &mut self.basics.messages
            }

            fn add_keys(&mut self, context: f4_platform::input::controls::Context) {
                self.basics.keys.push(context);
            }

            fn remove_keys(&mut self, context: f4_platform::input::controls::Context) -> bool {
                let count = self.basics.keys.len();
                self.basics.keys.retain(|other| *other != context);
                self.basics.keys.len() != count
            }

            fn has_button_for(&self, _: f4_core::name::Name) -> bool {
                true
            }

            fn uses_gamepad(&self) -> bool {
                self.basics.uses_gamepad
            }

            fn tell(&mut self, _: crate::stack::Change) {}
        }

        impl crate::menus::lock::BarHost for $engine {
            fn colors(&self) -> crate::objects::color::GameColors {
                crate::objects::color::GameColors::default()
            }

            fn ask_bar(&mut self, _: crate::buttons::Request) {}
        }
    };
}
pub(in crate::menus) use basics;
