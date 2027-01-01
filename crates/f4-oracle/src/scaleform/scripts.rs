//! Conversations with menus of the game, in which a made-up game answers.
//!
//! What the game does is from its C++ (`src/game/interface` and `src/bsmenu`): the names, kinds and order of what it
//! sets, and which functions of the movie it calls. The values are made up. Nothing here depends on Scaleform, so that
//! another player can be asked the same.

mod container;
mod hud;
mod pipboy;
mod saves;

pub use self::{
    container::container,
    hud::hud,
    pipboy::{PAGES, pipboy},
    saves::saves,
};
use crate::player::{Action, Data, Input, Step, Target};

/// The key Enter.
const ENTER: u32 = 13;

/// What the script extender F4SE puts at the root of each movie as `f4se`, in version 0.6.23, the last one for the version
/// of the game that the tests use. `plugins` has an object for each of its plugins that adds something to menus.
///
/// The names and numbers are from its source, `f4se/Hooks_Scaleform.cpp`. Calls are noted as `f4se.` and the name.
pub fn f4se(plugins: Data) -> Data {
    const FUNCTIONS: [&str; 8] = [
        "GetMembers",
        "AllowTextInput",
        "SendExternalEvent",
        "CallFunctionNoWait",
        "CallGlobalFunctionNoWait",
        "GetDirectoryListing",
        "MountImage",
        "UnmountImage",
    ];
    let functions = FUNCTIONS.iter().map(|name| ((*name).to_owned(), Data::GameFunction(format!("f4se.{name}"))));
    let version =
        Data::from([("major", 0.0.into()), ("minor", 6.0.into()), ("beta", 23.0.into()), ("releaseIdx", 25.0.into())]);
    let others = [("version".to_owned(), version), ("plugins".to_owned(), plugins)];
    Data::Object(functions.chain(others).collect())
}

/// Puts an item into a list at a place. The game keeps its lists of items like this.
fn insert(list: Target, index: usize, item: Data) -> Action {
    Action::call(list, "splice", vec![whole(index), whole(0), item])
}

/// Takes the item at a place out of a list.
fn remove(list: Target, index: usize) -> Action {
    Action::call(list, "splice", vec![whole(index), whole(1)])
}

fn whole(number: usize) -> Data {
    Data::Number(number as f64)
}

/// Somebody presses what stands for an action, and lets go of it. Menus do most things when it is let go.
fn press(menu: &Target, name: &str) -> impl Iterator<Item = Step> {
    [true, false]
        .into_iter()
        .flat_map(move |is_pressed| [Step::Game(Action::user_event(menu.clone(), name, is_pressed)), Step::Frames(1)])
}

/// Somebody presses a key of the keyboard, and lets go of it. Lists listen to keys, also if a gamepad sends them.
fn press_key(key: u32) -> [Step; 4] {
    [Step::Input(Input::KeyDown(key)), Step::Frames(1), Step::Input(Input::KeyUp(key)), Step::Frames(1)]
}
