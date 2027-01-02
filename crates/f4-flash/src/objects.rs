//! The objects of a movie that the game has, and what it does with them.

use std::{cell::RefCell, collections::HashMap};

use f4_ui::{Calls, Movie, Object, Value, movie::Input, objects::items};
use ruffle_core::{
    ViewportDimensions,
    context::UpdateContext,
    host::{self, Host, ObjectHandle},
};

use crate::values::{all_to_movie, from_movie, to_movie};

/// The objects that the game has, by their numbers. They stay in the movie for as long as they are here.
#[derive(Debug, Default)]
pub struct Objects(HashMap<u64, (Object, ObjectHandle)>);

impl Objects {
    /// What the game knows an object by, which is the same as long as anybody has it.
    pub fn number(&mut self, handle: ObjectHandle) -> Object {
        let number = handle.address() as u64;
        self.0.entry(number).or_insert_with(|| (Object::new(number), handle)).0.clone()
    }

    /// The object that the game means, if it is one of this movie.
    pub fn find(&self, object: &Object) -> Option<&ObjectHandle> {
        self.0.get(&object.number()).map(|(_, handle)| handle)
    }

    /// Lets everything go that only we have.
    pub fn let_go(&mut self) {
        self.0.retain(|_, (object, _)| !object.is_last());
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.0.len()
    }
}

/// A movie that waits in the middle of something, such as a call to the game. The player itself cannot be asked then.
pub struct Inside<'a, 'gc> {
    pub context: &'a mut UpdateContext<'gc>,
    pub objects: &'a RefCell<Objects>,
}

impl Inside<'_, '_> {
    fn take(&self, value: host::Value) -> Value {
        from_movie(value, self.objects)
    }

    /// The object as the movie has it, if it is one of this movie.
    fn handle(&self, object: &Object) -> Option<ObjectHandle> {
        self.objects.borrow().find(object).cloned()
    }
}

impl Movie for Inside<'_, '_> {
    fn variable(&mut self, path: &str) -> Value {
        let value = host::variable(self.context, path);
        self.take(value)
    }

    fn member(&mut self, object: &Object, name: &str) -> Value {
        let Some(object) = self.handle(object) else { return Value::Undefined };
        let value = host::member(self.context, &object, name);
        self.take(value)
    }

    fn set_member(&mut self, object: &Object, name: &str, value: Value) {
        if let Some(object) = self.handle(object) {
            host::set_member(self.context, &object, name, &to_movie(&value, self.objects));
        }
    }

    fn create_object(&mut self, class: Option<&str>) -> Value {
        self.construct(class.unwrap_or("Object"), &[])
    }

    fn construct(&mut self, class: &str, arguments: &[Value]) -> Value {
        let value = host::construct(self.context, class, &all_to_movie(arguments, self.objects));
        self.take(value)
    }

    fn create_array(&mut self, values: &[Value]) -> Value {
        let value = host::array(self.context, &all_to_movie(values, self.objects));
        self.take(value)
    }

    fn create_function(&mut self, name: &str) -> Value {
        let value = host::function(self.context, name);
        self.take(value)
    }

    fn elements(&mut self, array: &Object) -> Vec<Value> {
        items(self, array)
    }

    fn invoke(&mut self, object: &Object, function: &str, arguments: &[Value], game: &mut dyn Calls) -> Value {
        let Some(object) = self.handle(object) else { return Value::Undefined };
        let arguments = all_to_movie(arguments, self.objects);
        let mut answering = Answering { game, objects: self.objects };
        let value = host::with_host(self.context, &mut answering, |context| {
            host::invoke(context, &object, function, &arguments)
        });
        self.take(value)
    }

    /// Nothing, as a movie cannot listen while it waits. The game does not do this either.
    fn input(&mut self, _: Input, _: &mut dyn Calls) {}

    /// Nothing, as time stands still for a movie that waits. The game does not do this either.
    fn advance(&mut self, _: f32, _: &mut dyn Calls) {}

    fn resize(&mut self, size: [u32; 2]) {
        let [width, height] = size;
        self.context.renderer.set_viewport_dimensions(ViewportDimensions { width, height, scale_factor: 1.0 });
        self.context.stage.build_matrices(self.context);
    }
}

/// The game, while a movie does something that can call it.
pub struct Answering<'a> {
    pub game: &'a mut dyn Calls,
    pub objects: &'a RefCell<Objects>,
}

impl Host for Answering<'_> {
    fn call(&mut self, context: &mut UpdateContext<'_>, function: &str, arguments: Vec<host::Value>) -> host::Value {
        let arguments: Vec<_> = arguments.into_iter().map(|argument| from_movie(argument, self.objects)).collect();
        let mut movie = Inside { context, objects: self.objects };
        let result = self.game.call(&mut movie, function, &arguments);
        to_movie(&result, self.objects)
    }
}
