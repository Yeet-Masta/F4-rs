//! The game's half of menus.
//!
//! `E` is the part of the game that menus work on, as in the functions for scripts.

use std::{borrow::Cow, collections::HashMap, fmt};

use bitflags::bitflags;
use f4_core::name::Name;
use f4_world::Message;

use crate::movie::{Movie, Value};

/// The game's half of a menu that is open.
pub trait Menu<E> {
    /// Answers a function that the movie calls, one of [`MenuKind::functions`].
    fn call(&mut self, function: &str, arguments: &[Value], movie: &mut dyn Movie, engine: &mut E) -> Value;

    /// Takes a message. The first one is what opens the menu, and comes when the movie is ready.
    fn receive(&mut self, _message: &Message, _movie: &mut dyn Movie, _engine: &mut E) -> Reaction {
        Reaction::Handled
    }

    /// Takes something that the player does, such as `Accept` or `Cancel`, and says whether that was for it.
    ///
    /// What no menu wants is for the game.
    fn act(&mut self, _action: &Action, _movie: &mut dyn Movie, _engine: &mut E) -> bool {
        false
    }

    /// Tells the movie what is new, right before its time goes on.
    fn update(&mut self, _seconds: f32, _movie: &mut dyn Movie, _engine: &mut E) {}
}

/// What a menu does with a [`Message`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reaction {
    /// It took the message.
    Handled,
    /// It does not open or close now.
    Refused,
    /// The message is for the menu below.
    PassOn,
}

/// Something that the player does, whatever key it is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Action {
    /// Its name in the settings of the controls.
    pub name: Name,
    /// How far the key is down, from 0 for up to 1.
    pub value: f32,
    /// For how many seconds it has been down.
    pub held: f32,
}

/// A kind of menu, which can be opened by its name.
///
/// The game's own are known from the start. Mods register more while the game runs, with names from their scripts.
pub struct MenuKind<E> {
    /// The name of the file with the movie, without folder and ending.
    pub movie: Cow<'static, str>,
    /// The path to what the menu is in the movie. `BGSCodeObj` is there.
    pub root: Cow<'static, str>,
    /// Which menus it is above of.
    pub depth: Depth,
    /// What it does to the game while it is open.
    pub features: Features,
    /// The functions of `BGSCodeObj` that the menu answers.
    pub functions: Vec<Cow<'static, str>>,
    /// Makes the game's half.
    pub open: Open<E>,
}

impl<E> MenuKind<E> {
    /// Describes a menu, in the order of the fields.
    pub fn new<F: Into<Cow<'static, str>>>(
        movie: impl Into<Cow<'static, str>>,
        root: impl Into<Cow<'static, str>>,
        depth: Depth,
        features: Features,
        functions: impl IntoIterator<Item = F>,
        open: impl Fn(&mut E) -> Box<dyn Menu<E>> + Send + Sync + 'static,
    ) -> Self {
        let functions = functions.into_iter().map(Into::into).collect();
        Self { movie: movie.into(), root: root.into(), depth, features, functions, open: Box::new(open) }
    }
}

/// Makes the game's half of a menu. It can keep what the menu was registered with.
pub type Open<E> = Box<dyn Fn(&mut E) -> Box<dyn Menu<E>> + Send + Sync>;

impl<E> fmt::Debug for MenuKind<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MenuKind")
            .field("movie", &self.movie)
            .field("root", &self.root)
            .field("depth", &self.depth)
            .field("features", &self.features)
            .field("functions", &self.functions)
            .finish_non_exhaustive()
    }
}

/// Which menus are above others, the lowest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Depth {
    /// Things in space below the HUD.
    UnderHud,
    /// Books.
    Book,
    /// The view through a scope.
    Scope,
    /// The HUD.
    Hud,
    /// Most menus.
    Standard,
    /// Things in space that a menu shows.
    StandardModel,
    /// The Pip-Boy.
    Pipboy,
    /// Terminals.
    Terminal,
    /// What the game tells the player.
    GameMessage,
    /// The menu that stops the game.
    Pause,
    /// What darkens the picture.
    Fader,
    /// Things in space that are shown while the game loads.
    LoadingModel,
    /// What is shown while the game loads.
    Loading,
    /// Questions that need an answer.
    Message,
    /// What the buttons do.
    ButtonBar,
    /// Menus that hide what the buttons do.
    AboveButtonBar,
    /// Help for who makes the game.
    Debug,
    /// The console.
    Console,
    /// The mouse.
    Cursor,
}

bitflags! {
    /// What a menu does to the game while it is open.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct Features: u32 {
        /// Time stands still.
        const PAUSES = 1;
        /// It is kept when it is closed, and opens again as it was.
        const STAYS = 1 << 1;
        /// The mouse is shown.
        const SHOWS_CURSOR = 1 << 2;
        /// The player's keys move through lists instead of the world.
        const NAVIGATES = 1 << 3;
        /// The world behind it is not drawn again.
        const FREEZES_WORLD = 1 << 4;
        /// The player cannot open the menu that stops the game.
        const BLOCKS_PAUSE_MENU = 1 << 5;
        /// The game can be saved.
        const ALLOWS_SAVING = 1 << 6;
        /// The world behind it is blurred.
        const BLURS_WORLD = 1 << 7;
        /// It shows the player's items.
        const SHOWS_ITEMS = 1 << 8;
    }
}

/// A function that movies can call, and that belongs to no menu of the game. It can keep values of its own.
pub type Function<E> = Box<dyn Fn(&mut E, &mut dyn Movie, &[Value]) -> Value + Send + Sync>;

/// A function that somebody added to movies.
pub struct AddedFunction<E> {
    /// The path to the object that has it, from the root of the movie. Objects that are missing are made.
    pub object: Box<str>,
    /// Its name.
    pub name: Box<str>,
    /// What it does.
    pub function: Function<E>,
}

impl<E> fmt::Debug for AddedFunction<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AddedFunction").field("object", &self.object).field("name", &self.name).finish_non_exhaustive()
    }
}

/// All menus that can be opened, and what was added to their movies.
///
/// What is added later takes the place of what has the same name, so mods can bring menus of their own.
#[derive(Debug)]
pub struct Menus<E> {
    kinds: HashMap<Name, MenuKind<E>>,
    for_all: Vec<AddedFunction<E>>,
}

/// Jobs that run side by side can look at it.
const _: () = {
    const fn can_be_shared<T: Send + Sync>() {}
    can_be_shared::<Menus<()>>();
};

impl<E> Default for Menus<E> {
    fn default() -> Self {
        Self { kinds: HashMap::new(), for_all: Vec::new() }
    }
}

impl<E> Menus<E> {
    /// Adds a menu.
    pub fn add(&mut self, name: Name, kind: MenuKind<E>) {
        self.kinds.insert(name, kind);
    }

    /// Adds a function to every movie that opens from now on, such as one of an extender of scripts.
    pub fn add_function(&mut self, added: AddedFunction<E>) {
        self.for_all.retain(|old| (&old.object, &old.name) != (&added.object, &added.name));
        self.for_all.push(added);
    }

    /// The menu with a name.
    pub fn get(&self, name: Name) -> Option<&MenuKind<E>> {
        self.kinds.get(&name)
    }

    /// The functions that were [added](Self::add_function).
    pub fn added_functions(&self) -> &[AddedFunction<E>] {
        &self.for_all
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;

    use super::{AddedFunction, Depth, Features, Menu, MenuKind, Menus};
    use crate::movie::{Calls, Input, Movie, Object, Value};

    /// The locks that were picked, as all that there is of the game.
    type Engine = Vec<u32>;

    struct Lock;

    impl Menu<Engine> for Lock {
        fn call(&mut self, function: &str, arguments: &[Value], _: &mut dyn Movie, engine: &mut Engine) -> Value {
            match (function, arguments) {
                ("pick", [Value::Unsigned(lock)]) => {
                    engine.push(*lock);
                    Value::Bool(true)
                }
                _ => Value::Undefined,
            }
        }
    }

    /// What lies between a movie and the game: the menu's own functions, then those that were added.
    struct Game<'a> {
        menu: &'a mut dyn Menu<Engine>,
        menus: &'a Menus<Engine>,
        name: Name,
        engine: &'a mut Engine,
    }

    impl Calls for Game<'_> {
        fn call(&mut self, movie: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
            if self.menus.get(self.name).is_some_and(|kind| kind.functions.iter().any(|name| name == function)) {
                return self.menu.call(function, arguments, movie, self.engine);
            }
            let added = self.menus.added_functions().iter().find(|added| *added.name == *function);
            added.map_or(Value::Undefined, |added| (added.function)(self.engine, movie, arguments))
        }
    }

    /// Calls the same functions in every frame, and keeps the answers.
    #[derive(Default)]
    struct Script {
        calls: Vec<(&'static str, Vec<Value>)>,
        answers: Vec<Value>,
    }

    impl Movie for Script {
        fn variable(&mut self, _: &str) -> Value {
            Value::Undefined
        }

        fn member(&mut self, _: &Object, _: &str) -> Value {
            Value::Undefined
        }

        fn set_member(&mut self, _: &Object, _: &str, _: Value) {}

        fn create_object(&mut self, _: Option<&str>) -> Value {
            Value::Undefined
        }

        fn create_array(&mut self, _: &[Value]) -> Value {
            Value::Undefined
        }

        fn create_function(&mut self, _: &str) -> Value {
            Value::Undefined
        }

        fn elements(&mut self, _: &Object) -> Vec<Value> {
            Vec::new()
        }

        fn invoke(&mut self, _: &Object, _: &str, _: &[Value], _: &mut dyn Calls) -> Value {
            Value::Undefined
        }

        fn input(&mut self, _: Input, _: &mut dyn Calls) {}

        fn advance(&mut self, _: f32, game: &mut dyn Calls) {
            for (function, arguments) in self.calls.clone() {
                let answer = game.call(self, function, &arguments);
                self.answers.push(answer);
            }
        }

        fn resize(&mut self, _: [u32; 2]) {}
    }

    #[test]
    fn a_movie_reaches_the_menu_and_what_was_added() {
        let name = Name::new("LockMenu");
        let mut menus = Menus::default();
        let features = Features::PAUSES | Features::SHOWS_CURSOR;
        let kind = MenuKind::new("LockMenu", "root.Menu_mc", Depth::Standard, features, ["pick"], |_| Box::new(Lock));
        menus.add(name, kind);
        for factor in [1, 10] {
            menus.add_function(AddedFunction {
                object: "root.mod".into(),
                name: "count".into(),
                function: Box::new(move |engine: &mut Engine, _, _| Value::Integer(engine.len() as i32 * factor)),
            });
        }

        let mut engine = Engine::new();
        let mut menu = (menus.get(name).unwrap().open)(&mut engine);
        let calls = vec![("pick", vec![Value::Unsigned(7)]), ("count", vec![]), ("unknown", vec![])];
        let mut movie = Script { calls, ..Script::default() };
        movie.advance(0.1, &mut Game { menu: &mut *menu, menus: &menus, name, engine: &mut engine });

        // The second function with the name took the place of the first.
        assert_eq!(movie.answers, [Value::Bool(true), Value::Integer(10), Value::Undefined]);
        assert_eq!(engine, [7]);
    }

    /// A menu of a mod, which answers its one function with what it was registered with.
    struct OfMod {
        function: String,
        answer: i32,
    }

    impl Menu<Engine> for OfMod {
        fn call(&mut self, function: &str, _: &[Value], _: &mut dyn Movie, _: &mut Engine) -> Value {
            if function == self.function { Value::Integer(self.answer) } else { Value::Undefined }
        }
    }

    #[test]
    fn a_mod_registers_menus_while_the_game_runs() {
        let mut menus = Menus::default();
        // What a script gives: the names of a menu, and a value to keep. The second map takes the place of the first.
        for (menu, answer) in [("Radio", 3), ("Map", 4), ("Map", 5)] {
            let function = format!("open{menu}");
            let open = {
                let function = function.clone();
                move |_: &mut Engine| Box::new(OfMod { function: function.clone(), answer }) as Box<dyn Menu<Engine>>
            };
            let (movie, root) = (format!("Mod/{menu}"), format!("root.{menu}_mc"));
            let kind = MenuKind::new(movie, root, Depth::Standard, Features::empty(), [function], open);
            menus.add(Name::new(&format!("{menu}Menu")), kind);
        }

        let mut engine = Engine::new();
        for (name, movie, root, function, answer) in [
            ("RadioMenu", "Mod/Radio", "root.Radio_mc", "openRadio", 3),
            ("MapMenu", "Mod/Map", "root.Map_mc", "openMap", 5),
        ] {
            let name = Name::new(name);
            let kind = menus.get(name).unwrap();
            assert_eq!((&*kind.movie, &*kind.root), (movie, root));

            // Each time it is opened, there is a new one.
            for _ in 0..2 {
                let mut menu = (kind.open)(&mut engine);
                let mut script = Script { calls: vec![(function, vec![]), ("other", vec![])], ..Script::default() };
                script.advance(0.1, &mut Game { menu: &mut *menu, menus: &menus, name, engine: &mut engine });
                assert_eq!(script.answers, [Value::Integer(answer), Value::Undefined]);
            }
        }
    }

    #[test]
    fn the_game_can_let_go_of_objects() {
        let kept_by_player = Object::new(3);
        let value = Value::Object(kept_by_player.clone());
        assert!(!kept_by_player.is_last());
        drop(value);
        assert!(kept_by_player.is_last());
    }
}
