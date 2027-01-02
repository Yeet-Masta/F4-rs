//! The game's half of menus.
//!
//! `E` is the part of the game that menus work on, as in the functions for scripts.

use std::{borrow::Cow, fmt};

use bitflags::bitflags;
use f4_core::name::Name;
use f4_platform::input::controls::Context;
use f4_world::{Message, MessageKind};

use crate::{
    cursor::Cursor,
    movie::{Calls, Input, Movie, Object, Value},
};

/// The game's half of a menu that is in memory.
pub trait Menu<E> {
    /// Answers a function that the movie calls: one of [`MenuKind::functions`], or one that the menu made with
    /// [`Movie::create_function`].
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value;

    /// Takes a message. The first one is what opens the menu, and comes when the movie is ready.
    fn receive(&mut self, message: &Message, _reach: &mut Reach<'_, E>) -> Reaction {
        match message.kind {
            MessageKind::Show | MessageKind::Hide => Reaction::Handled,
            MessageKind::ShowAgain
            | MessageKind::ForceHide
            | MessageKind::Update
            | MessageKind::InventoryUpdate
            | MessageKind::InputDeviceChanged
            | MessageKind::Custom => Reaction::PassOn,
        }
    }

    /// Says what becomes of a movement of the mouse, or a key, that the movie is about to get.
    ///
    /// After [`Reaction::PassOn`], the movie below gets it too. After [`Reaction::Refused`], not even this one does.
    fn point(&mut self, _input: Input, _reach: &mut Reach<'_, E>) -> Reaction {
        Reaction::Handled
    }

    /// Whether the menu wants to hear of this. By default, that is when a button goes down or up, and the player may use
    /// it.
    fn wants(&self, action: &Action) -> bool {
        !action.is_forbidden && (action.is_new() || action.is_released())
    }

    /// Takes something that the player does, such as `Accept` or `Cancel`, and says whether that was for it.
    ///
    /// The movie was asked before, and did not want it. What no menu wants is for the game.
    fn act(&mut self, _action: &Action, _reach: &mut Reach<'_, E>) -> bool {
        false
    }

    /// Whether the time of the movie goes on now. While the game is paused by its own menu, others stop anyway: see
    /// [`Features::RUNS_UNDER_PAUSE`].
    fn goes_on(&self, _engine: &E) -> bool {
        true
    }

    /// Tells the movie what is new, right before its time goes on.
    fn update(&mut self, _seconds: f32, _reach: &mut Reach<'_, E>) {}

    /// Learns that one sees more or less of it than before.
    fn redisplay(&mut self, _display: Display, _reach: &mut Reach<'_, E>) {}
}

/// What a menu can use while it works.
pub struct Reach<'a, E> {
    /// Its movie.
    pub movie: &'a mut dyn Movie,
    /// The game.
    pub engine: &'a mut E,
    /// How the menu behaves among others. It can change that at any time.
    pub behavior: &'a mut Behavior,
    /// The mouse.
    pub cursor: &'a mut Cursor,
    /// The names of all menus that are open, the lowest first.
    pub open: &'a [Name],
    /// The names that the movie can call at this menu.
    pub functions: &'a [Cow<'static, str>],
    /// What was [added](Menus::add_function) to all movies.
    pub added: &'a [AddedFunction<E>],
}

impl<E> Reach<'_, E> {
    /// Whether a menu is open.
    pub fn is_open(&self, menu: Name) -> bool {
        self.open.contains(&menu)
    }

    /// Calls a function of the movie. What the movie calls meanwhile reaches `menu`, which is the one that asks.
    pub fn invoke(&mut self, menu: &mut dyn Menu<E>, object: &Object, function: &str, arguments: &[Value]) -> Value {
        self.with_movie(menu, |movie, answers| movie.invoke(object, function, arguments, answers))
    }

    /// Lets the movie do something, with `menu` to answer what it calls.
    pub(crate) fn with_movie<R>(
        &mut self,
        menu: &mut dyn Menu<E>,
        action: impl FnOnce(&mut dyn Movie, &mut Answers<'_, E>) -> R,
    ) -> R {
        let Self { movie, engine, behavior, cursor, open, functions, added } = self;
        action(*movie, &mut Answers { menu, engine, behavior, cursor, open, functions, added })
    }
}

/// Answers a movie: with what was added, or with the menu, to which all other functions belong.
pub(crate) struct Answers<'a, E> {
    menu: &'a mut dyn Menu<E>,
    engine: &'a mut E,
    behavior: &'a mut Behavior,
    cursor: &'a mut Cursor,
    open: &'a [Name],
    functions: &'a [Cow<'static, str>],
    added: &'a [AddedFunction<E>],
}

impl<E> Calls for Answers<'_, E> {
    fn call(&mut self, movie: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        let Self { menu, engine, behavior, cursor, open, functions, added } = self;
        if let Some(added) = added.iter().find(|added| added.is_called(function)) {
            return (added.function)(engine, movie, arguments);
        }
        menu.call(function, arguments, &mut Reach { movie, engine, behavior, cursor, open, functions, added })
    }
}

/// How a menu behaves among others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Behavior {
    /// Which menus it is above of. After a change, its place is the right one from the next frame on.
    pub depth: Depth,
    /// What it does to the game while it is open.
    pub features: Features,
    /// What keys mean while it is open, besides [`Features::NAVIGATES`].
    ///
    /// Unlike the others, this is not to be changed while the menu is open.
    pub keys: Option<Context>,
    /// Where one sees it.
    pub surface: Surface,
    /// Whether it does not want to be seen at the moment, although it is open.
    pub is_hidden: bool,
}

/// Where a menu is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Surface {
    /// On the screen.
    #[default]
    Screen,
    /// On something in space that has this name, such as the screen of the Pip-Boy.
    Model(Name),
}

/// What one sees of a menu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Display {
    /// Whether it is open, does not hide itself, and no menu above hides it.
    pub is_shown: bool,
    /// Whether it is the one that shows what the buttons do.
    pub has_buttons: bool,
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
    /// Whether the player may not do it now.
    pub is_forbidden: bool,
}

impl Action {
    /// Whether the key went down in this frame.
    pub fn is_new(&self) -> bool {
        self.value != 0.0 && self.held == 0.0
    }

    /// Whether the key was let go in this frame.
    pub fn is_released(&self) -> bool {
        self.value == 0.0 && self.held >= 0.0
    }
}

/// A kind of menu, which can be opened by its name.
///
/// The game's own are known from the start. Mods register more while the game runs, with names from their scripts.
pub struct MenuKind<E> {
    /// The name of the file with the movie, without folder and ending.
    pub movie: Cow<'static, str>,
    /// The path to what the menu is in the movie. `BGSCodeObj` is there.
    pub root: Cow<'static, str>,
    /// How it behaves among others when it is made.
    pub behavior: Behavior,
    /// The functions of `BGSCodeObj` that the menu answers.
    pub functions: Vec<Cow<'static, str>>,
    /// Makes the game's half.
    pub open: Open<E>,
    /// What happens in every frame, whether the menu is open or not. V.A.T.S. needs this.
    pub each_frame: Option<EachFrame<E>>,
}

impl<E> MenuKind<E> {
    /// Describes a menu that is drawn on the screen and has no keys of its own.
    pub fn new<F: Into<Cow<'static, str>>>(
        movie: impl Into<Cow<'static, str>>,
        root: impl Into<Cow<'static, str>>,
        depth: Depth,
        features: Features,
        functions: impl IntoIterator<Item = F>,
        open: impl Fn(&mut E) -> Box<dyn Menu<E>> + Send + Sync + 'static,
    ) -> Self {
        let functions = functions.into_iter().map(Into::into).collect();
        let behavior = Behavior { depth, features, keys: None, surface: Surface::Screen, is_hidden: false };
        Self { movie: movie.into(), root: root.into(), behavior, functions, open: Box::new(open), each_frame: None }
    }
}

/// Makes the game's half of a menu. It can keep what the menu was registered with.
pub type Open<E> = Box<dyn Fn(&mut E) -> Box<dyn Menu<E>> + Send + Sync>;

/// Work of a menu that does not depend on whether it is open.
pub type EachFrame<E> = Box<dyn Fn(&mut E) + Send + Sync>;

impl<E> fmt::Debug for MenuKind<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MenuKind")
            .field("movie", &self.movie)
            .field("root", &self.root)
            .field("behavior", &self.behavior)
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
    /// What a menu does to the game while it is open, and how it gets on with other menus.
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
        /// The game can be saved. Without this, it cannot.
        const ALLOWS_SAVING = 1 << 6;
        /// The world behind it is blurred.
        const BLURS_WORLD = 1 << 7;
        /// It shows the player's items.
        const SHOWS_ITEMS = 1 << 8;
        /// Menus below get no messages and keys that were meant for whatever is on top.
        const IS_MODAL = 1 << 9;
        /// It gets an [update](MessageKind::Update) in every frame, if no menu above keeps that to itself.
        const IS_UPDATED = 1 << 10;
        /// Menus below are not seen.
        const HIDES_OTHERS = 1 << 11;
        /// One sees it also if the menu that stops the game [hides](Self::HIDES_OTHERS) others.
        const SHOWN_UNDER_PAUSE = 1 << 12;
        /// Its movie goes on also while the menu that stops the game is open.
        const RUNS_UNDER_PAUSE = 1 << 13;
        /// It has [`SHOWS_CURSOR`](Self::SHOWS_CURSOR) whenever the player does not use a gamepad.
        const CURSOR_WITHOUT_GAMEPAD = 1 << 14;
        /// Whether the mouse is shown is up to the menu below.
        const LEAVES_CURSOR = 1 << 15;
        /// The mouse is drawn [where](Behavior::surface) the menu is.
        const DRAWS_CURSOR = 1 << 16;
        /// It can show what the buttons do. Only the highest such menu does.
        const HAS_BUTTONS = 1 << 17;
        /// The picture of the world behind is kept while the game is paused.
        const KEEPS_PICTURE = 1 << 18;
        /// It is not in the picture that is [kept](Self::KEEPS_PICTURE).
        const LEFT_OUT_OF_PICTURE = 1 << 19;
        /// Keys for walking count as directions.
        const WALKING_IS_DIRECTION = 1 << 20;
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

impl<E> AddedFunction<E> {
    /// What a movie says when it calls this, which no function of a menu is called.
    pub(crate) fn path(&self) -> String {
        format!("{}.{}", self.object, self.name)
    }

    fn is_called(&self, path: &str) -> bool {
        path.rsplit_once('.').is_some_and(|(object, name)| (object, name) == (&*self.object, &*self.name))
    }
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
    /// In the order in which they were added, as some have [work in every frame](MenuKind::each_frame).
    kinds: Vec<(Name, MenuKind<E>)>,
    for_all: Vec<AddedFunction<E>>,
}

/// Jobs that run side by side can look at it.
const _: () = {
    const fn can_be_shared<T: Send + Sync>() {}
    can_be_shared::<Menus<()>>();
};

impl<E> Default for Menus<E> {
    fn default() -> Self {
        Self { kinds: Vec::new(), for_all: Vec::new() }
    }
}

impl<E> Menus<E> {
    /// Adds a menu.
    pub fn add(&mut self, name: Name, kind: MenuKind<E>) {
        match self.kinds.iter_mut().find(|(other, _)| *other == name) {
            Some((_, old)) => *old = kind,
            None => self.kinds.push((name, kind)),
        }
    }

    /// Adds a function to every movie that opens from now on, such as one of an extender of scripts.
    pub fn add_function(&mut self, added: AddedFunction<E>) {
        self.for_all.retain(|old| (&old.object, &old.name) != (&added.object, &added.name));
        self.for_all.push(added);
    }

    /// The menu with a name.
    pub fn get(&self, name: Name) -> Option<&MenuKind<E>> {
        self.kinds.iter().find(|(other, _)| *other == name).map(|(_, kind)| kind)
    }

    /// Does what menus have to do in every frame.
    pub(crate) fn each_frame(&self, engine: &mut E) {
        for work in self.kinds.iter().filter_map(|(_, kind)| kind.each_frame.as_ref()) {
            work(engine);
        }
    }

    /// The names of all menus, in the order in which they were added.
    pub(crate) fn names(&self) -> impl Iterator<Item = Name> {
        self.kinds.iter().map(|(name, _)| *name)
    }

    /// The functions that were [added](Self::add_function).
    pub fn added_functions(&self) -> &[AddedFunction<E>] {
        &self.for_all
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;
    use f4_world::{Message, MessageKind, Payload};

    use super::{AddedFunction, Depth, Features, Menu, MenuKind, Menus, Reach, Reaction};
    use crate::{
        movie::{Object, Value},
        stack::{
            Stack,
            testing::{Engine, Scripts},
        },
    };

    struct Lock;

    impl Menu<Engine> for Lock {
        fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, Engine>) -> Value {
            match (function, arguments) {
                ("pick", [Value::Unsigned(lock)]) => {
                    reach.engine.locks.push(*lock);
                    Value::Bool(reach.is_open(Name::new("LockMenu")))
                }
                _ => Value::Undefined,
            }
        }
    }

    fn show(menu: Name) -> Message {
        Message { menu, kind: MessageKind::Show, payload: Payload::None }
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
                object: "root.mod.tools".into(),
                name: "count".into(),
                function: Box::new(move |engine: &mut Engine, _, _| Value::Integer(engine.locks.len() as i32 * factor)),
            });
        }

        let mut scripts = Scripts::default();
        scripts.log.borrow_mut().calls = vec![
            ("root.Menu_mc.BGSCodeObj.pick", vec![Value::Unsigned(7)]),
            ("root.mod.tools.count", vec![]),
            ("root.Menu_mc.BGSCodeObj.unknown", vec![]),
        ];
        let (mut stack, mut engine) = (Stack::default(), Engine::default());
        engine.messages.push(show(name));
        stack.process(&menus, &mut scripts, &mut engine);
        stack.advance(0.1, &menus, &mut engine);

        // The second function with the name took the place of the first.
        assert_eq!(scripts.log.borrow().answers, [Value::Bool(true), Value::Integer(10), Value::Undefined]);
        assert_eq!(engine.locks, [7]);
    }

    /// A menu that makes its function when it opens, as it does not know before how many it needs.
    struct Maker;

    impl Menu<Engine> for Maker {
        fn call(&mut self, function: &str, _: &[Value], _: &mut Reach<'_, Engine>) -> Value {
            function.strip_prefix("made.").map_or(Value::Undefined, |number| Value::Text(number.into()))
        }

        fn receive(&mut self, _: &Message, reach: &mut Reach<'_, Engine>) -> Reaction {
            let made = reach.movie.create_function("made.7");
            let Value::Object(root) = reach.movie.variable("root.Menu_mc") else { panic!("the movie has a menu") };
            reach.movie.set_member(&root, "onClick", made);
            Reaction::Handled
        }
    }

    #[test]
    fn a_menu_answers_what_it_made_itself() {
        let (name, mut menus) = (Name::new("MakerMenu"), Menus::default());
        let functions: [&str; 0] = [];
        let kind =
            MenuKind::new("Maker", "root.Menu_mc", Depth::Standard, Features::empty(), functions, |_| Box::new(Maker));
        menus.add(name, kind);
        let (mut stack, mut engine, mut scripts) = (Stack::default(), Engine::default(), Scripts::default());
        scripts.log.borrow_mut().calls = vec![("root.Menu_mc.onClick", vec![])];
        engine.messages.push(show(name));
        stack.process(&menus, &mut scripts, &mut engine);
        stack.advance(0.1, &menus, &mut engine);
        assert_eq!(scripts.log.borrow().answers, [Value::Text("7".into())]);
    }

    /// A menu of a mod, which answers its one function with what it was registered with.
    struct OfMod {
        function: String,
        answer: i32,
    }

    impl Menu<Engine> for OfMod {
        fn call(&mut self, function: &str, _: &[Value], _: &mut Reach<'_, Engine>) -> Value {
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
            let kind = MenuKind::new(
                format!("Mod/{menu}"),
                "root.Menu_mc",
                Depth::Standard,
                Features::empty(),
                [function],
                open,
            );
            menus.add(Name::new(&format!("{menu}Menu")), kind);
        }

        for (name, file, function, answer) in [
            ("RadioMenu", "Mod/Radio", "root.Menu_mc.BGSCodeObj.openRadio", 3),
            ("MapMenu", "Mod/Map", "root.Menu_mc.BGSCodeObj.openMap", 5),
        ] {
            let (mut stack, mut engine, mut scripts) = (Stack::default(), Engine::default(), Scripts::default());
            scripts.log.borrow_mut().calls = vec![(function, vec![])];
            engine.messages.push(show(Name::new(name)));
            stack.process(&menus, &mut scripts, &mut engine);
            stack.advance(0.1, &menus, &mut engine);
            assert_eq!(scripts.files, [file]);
            assert_eq!(scripts.log.borrow().answers, [Value::Integer(answer)]);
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
