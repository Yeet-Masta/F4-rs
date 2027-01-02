//! What ties the two halves of a menu together.
//!
//! These names are in the movies of the game and of mods, so they have to stay.

use crate::{
    menu::{Action, Menu, Reach},
    movie::{Movie, Object, Value},
};

/// The member of a menu's root that has the functions of the game.
const FUNCTIONS: &str = "BGSCodeObj";
/// What the movie does when it has these functions.
const CONNECTED: &str = "onCodeObjCreate";
/// What the movie does before they are taken away.
const DISCONNECTED: &str = "onCodeObjDestruction";

/// Finds what the menu is in its movie.
pub fn root(movie: &mut dyn Movie, path: &str) -> Option<Object> {
    object(movie.variable(path))
}

fn object(value: Value) -> Option<Object> {
    match value {
        Value::Object(object) => Some(object),
        _ => None,
    }
}

/// Gives the movie the functions that the menu answers. A movie that has no place for them gets none.
pub fn connect<E>(menu: &mut dyn Menu<E>, root: &Object, reach: &mut Reach<'_, E>) {
    let code = reach.movie.member(root, FUNCTIONS);
    if code == Value::Undefined {
        return;
    }
    if let Some(code) = object(code) {
        for name in reach.functions {
            let function = reach.movie.create_function(name);
            reach.movie.set_member(&code, name, function);
        }
    }
    invoke_if_there(menu, root, CONNECTED, &[], reach);
}

/// Takes the functions away again, before the movie goes.
pub fn disconnect<E>(menu: &mut dyn Menu<E>, root: &Object, reach: &mut Reach<'_, E>) {
    if reach.movie.member(root, FUNCTIONS) == Value::Undefined {
        return;
    }
    invoke_if_there(menu, root, DISCONNECTED, &[], reach);
    reach.movie.set_member(root, FUNCTIONS, Value::Undefined);
}

/// Gives the movie what was added to all movies, and makes the objects on the way.
pub fn add_functions<E>(reach: &mut Reach<'_, E>) {
    for added in reach.added {
        let Some(owner) = object_at(reach.movie, &added.object) else { continue };
        let function = reach.movie.create_function(&added.path());
        reach.movie.set_member(&owner, &added.name, function);
    }
}

fn object_at(movie: &mut dyn Movie, path: &str) -> Option<Object> {
    let mut steps = path.split('.');
    let mut owner = object(movie.variable(steps.next()?))?;
    for step in steps {
        if movie.member(&owner, step) == Value::Undefined {
            let made = movie.create_object(None);
            movie.set_member(&owner, step, made);
        }
        owner = object(movie.member(&owner, step))?;
    }
    Some(owner)
}

/// Tells the movie which buttons to show. The second argument is for one console and means nothing here.
pub fn tell_platform<E>(menu: &mut dyn Menu<E>, root: &Object, uses_gamepad: bool, reach: &mut Reach<'_, E>) {
    let arguments = [Value::Unsigned(u32::from(uses_gamepad)), Value::Bool(false)];
    invoke_if_there(menu, root, "SetPlatform", &arguments, reach);
}

/// Offers something that the player does to the movie, then to the menu. Says whether one of them took it.
pub fn act<E>(menu: &mut dyn Menu<E>, root: Option<&Object>, action: &Action, reach: &mut Reach<'_, E>) -> bool {
    if !menu.wants(action) {
        return false;
    }
    let is_taken = root.is_some_and(|root| {
        let arguments = [Value::Text((&*action.name).into()), Value::Bool(action.is_new())];
        invoke_if_there(menu, root, "ProcessUserEvent", &arguments, reach) == Value::Bool(true)
    });
    is_taken || menu.act(action, reach)
}

fn invoke_if_there<E>(
    menu: &mut dyn Menu<E>,
    root: &Object,
    function: &str,
    arguments: &[Value],
    reach: &mut Reach<'_, E>,
) -> Value {
    if reach.movie.member(root, function) == Value::Undefined {
        return Value::Undefined;
    }
    reach.invoke(menu, root, function, arguments)
}
