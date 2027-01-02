//! A menu of ours with its movie, among the menus that are open.

use std::{cell::RefCell, rc::Rc, sync::Mutex};

use f4_core::name::Name;
use f4_ui::{
    Calls, Depth, Features, Menu, MenuKind, Menus, Movie, Object, Value,
    menu::{Action, Behavior, Reach},
    movie::{
        Input, Nobody,
        screen::{Fit, SafeZone, Screen, Stage, begin, files},
    },
    names::{GameMenu, Named},
    stack::{Player, Stack, Surroundings},
};
use f4_world::{Message, MessageKind, Payload};

use super::{
    border::{SCREEN, WORLD, is_movie, lock, say},
    player::Running,
    theirs::hand_to_movie,
};

/// A movie that the test can look into while the menu has it.
struct Shared {
    movie: Rc<RefCell<Running>>,
    mouse: [f32; 2],
}

impl Movie for Shared {
    fn variable(&mut self, path: &str) -> Value {
        self.movie.borrow_mut().variable(path)
    }
    fn member(&mut self, object: &Object, name: &str) -> Value {
        self.movie.borrow_mut().member(object, name)
    }
    fn set_member(&mut self, object: &Object, name: &str, value: Value) {
        // `Movie` has nobody here who could answer what the movie calls meanwhile, so that the sounds in it get lost. They
        // are written down all the same, as all else about them is right.
        self.movie.borrow_mut().answering(&mut Unanswered, |movie| movie.set_member(object, name, value));
    }
    fn create_object(&mut self, class: Option<&str>) -> Value {
        self.movie.borrow_mut().create_object(class)
    }
    fn construct(&mut self, class: &str, arguments: &[Value]) -> Value {
        self.movie.borrow_mut().construct(class, arguments)
    }
    fn create_array(&mut self, values: &[Value]) -> Value {
        self.movie.borrow_mut().create_array(values)
    }
    fn create_function(&mut self, name: &str) -> Value {
        self.movie.borrow_mut().create_function(name)
    }
    fn elements(&mut self, array: &Object) -> Vec<Value> {
        self.movie.borrow_mut().elements(array)
    }
    fn invoke(&mut self, object: &Object, function: &str, arguments: &[Value], game: &mut dyn Calls) -> Value {
        self.movie.borrow_mut().invoke(object, function, arguments, game)
    }
    fn input(&mut self, input: Input, game: &mut dyn Calls) {
        let mouse = &mut self.mouse;
        self.movie.borrow_mut().answering(game, |movie| hand_to_movie(movie, input, mouse));
    }
    fn advance(&mut self, seconds: f32, game: &mut dyn Calls) {
        self.movie.borrow_mut().advance(seconds, game);
    }
    fn resize(&mut self, size: [u32; 2]) {
        self.movie.borrow_mut().resize(size);
    }
}

/// Writes down the sounds that a movie wants while a value is set.
struct Unanswered;

impl Calls for Unanswered {
    fn call(&mut self, _: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        assert_eq!(function, "PlaySound");
        say(format!("sound {}", arguments[0].text()));
        Value::Undefined
    }
}

/// Opens the movie of the menu.
struct Opener {
    /// The path to what the menu is in the movie.
    root: String,
    fit: Fit,
    opened: Option<Rc<RefCell<Running>>>,
}

impl Player for Opener {
    fn open(&mut self, file: &str) -> Option<Box<dyn Movie>> {
        let path = files(file).into_iter().find(|path| is_movie(path))?;
        let mut movie = Running::open(&path);
        begin(&mut movie, self.fit, 0.0, &mut Nobody);
        let view = Screen { size: SCREEN, drawn: [1.0; 2], letterbox: None }.view(&SafeZone::default());
        movie.set_view(&view);
        // `IMenu::OnSetSafeRect`
        if let Value::Object(root) = movie.variable(&self.root)
            && movie.member(&root, "SetSafeRect") != Value::Undefined
        {
            movie.invoke(&root, "SetSafeRect", &[view.safe.left.into(), view.safe.top.into()], &mut Nobody);
        }
        let movie = Rc::new(RefCell::new(movie));
        self.opened = Some(Rc::clone(&movie));
        Some(Box::new(Shared { movie, mouse: [0.0; 2] }))
    }
}

/// Lets the engine of a test be one for the stack of menus. What menus send is only written down.
macro_rules! surroundings {
    ($engine:ty) => {
        impl f4_ui::stack::Surroundings for $engine {
            fn messages(&mut self) -> &mut Vec<f4_world::Message> {
                &mut self.messages
            }
            fn add_keys(&mut self, _: f4_platform::input::controls::Context) {}
            fn remove_keys(&mut self, _: f4_platform::input::controls::Context) -> bool {
                true
            }
            fn has_button_for(&self, _: f4_core::name::Name) -> bool {
                false
            }
            fn uses_gamepad(&self) -> bool {
                $crate::border::lock(&$crate::border::WORLD).uses_gamepad
            }
            fn tell(&mut self, _: f4_ui::stack::Change) {}
        }
    };
}
pub(super) use surroundings;

/// Writes down what one of our menus sends, as [`super::border`] does for the game.
pub fn note(message: &Message) {
    match &message.payload {
        Payload::Hud(f4_world::message::Order::SetMode { mode, is_on }) => say(format!("mode {mode} {is_on}")),
        payload => say(format!("{} {:?} {payload:?}", message.menu, message.kind)),
    }
}

/// See the module.
pub struct Ours<E> {
    pub engine: E,
    pub movie: Rc<RefCell<Running>>,
    pub stack: Stack<E>,
    menus: Menus<E>,
    opener: Opener,
    menu: Name,
}

impl<E: Surroundings> Ours<E> {
    pub fn open(kind: MenuKind<E>, fit: Fit, show: Message, engine: E) -> Self
    where
        E: 'static,
    {
        Self::open_beside(&[], kind, fit, show, engine)
    }

    /// Opens a menu while others are open.
    pub fn open_beside(others: &[GameMenu], kind: MenuKind<E>, fit: Fit, show: Message, mut engine: E) -> Self
    where
        E: 'static,
    {
        struct Other;
        impl<E> Menu<E> for Other {
            fn call(&mut self, _: &str, _: &[Value], _: &mut Reach<'_, E>) -> Value {
                Value::Undefined
            }
        }
        let (mut menus, mut stack) = (Menus::default(), Stack::default());
        let mut opener = Opener { root: kind.root.to_string(), fit, opened: None };
        for other in others {
            let features = Features::empty();
            let kind = MenuKind::new("VignetteMenu", "root1", Depth::UnderHud, features, [""; 0], |_| Box::new(Other));
            menus.add(other.name(), kind);
            engine.messages().push(Message { menu: other.name(), kind: MessageKind::Show, payload: Payload::None });
        }
        let menu = show.menu;
        menus.add(menu, kind);
        engine.messages().push(show);
        stack.process(&menus, &mut opener, &mut engine);
        let movie = opener.opened.clone().expect("the movie is there");
        Self { engine, movie, stack, menus, opener, menu }
    }

    /// Hands out what waits, and lets the movie go on.
    pub fn frame(&mut self, seconds: f32) {
        self.process();
        self.advance(seconds);
    }

    pub fn process(&mut self) {
        self.stack.process(&self.menus, &mut self.opener, &mut self.engine);
    }

    pub fn advance(&mut self, seconds: f32) {
        self.stack.advance(seconds, &self.menus, &mut self.engine);
    }

    pub fn input(&mut self, input: Input) {
        self.stack.input(input, &mut self.engine);
    }

    pub fn act(&mut self, name: &str, value: f32, held: f32) -> bool {
        let action = Action { name: Name::new(name), value, held, is_forbidden: false };
        self.stack.act(&action, &self.menus, &mut self.engine)
    }

    /// How the menu behaves when it is made.
    pub fn behavior(&self) -> Behavior {
        self.menus.get(self.menu).expect("it is registered").behavior
    }

    /// Closes the menu.
    pub fn close(mut self) {
        let hide = Message { menu: self.menu, kind: MessageKind::Hide, payload: Payload::None };
        self.engine.messages().push(hide);
        self.process();
        assert!(!lock(&WORLD).open.contains(&self.menu.to_string()));
        self.stack.let_go(&self.menus, &mut self.engine);
    }
}

/// What [`Told`] answers to everything, if anything.
pub static ANSWER: Mutex<Option<bool>> = Mutex::new(None);

/// A movie that only notes what it is told.
pub struct Told;

impl Movie for Told {
    fn variable(&mut self, _: &str) -> Value {
        Value::Object(Object::new(1))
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
    fn invoke(&mut self, _: &Object, function: &str, arguments: &[Value], _: &mut dyn Calls) -> Value {
        let arguments: Vec<_> = arguments.iter().map(|argument| format!("{argument:?}")).collect();
        say(format!("movie {function}({arguments:?})"));
        lock(&ANSWER).map_or(Value::Undefined, Value::from)
    }
    fn input(&mut self, _: Input, _: &mut dyn Calls) {}
    fn advance(&mut self, _: f32, _: &mut dyn Calls) {}
    fn resize(&mut self, _: [u32; 2]) {}
}
