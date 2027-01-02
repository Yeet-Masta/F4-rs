//! What all menus of these tests share: how the game's menu is made and driven, how ours is, and what both movies show.

use std::{
    ffi::{CStr, c_char, c_void},
    sync::Mutex,
};

use f4_core::name::Name;
use f4_oracle::{
    game::{Game, game},
    scaleform::Files,
};
use f4_platform::input::controls::Context;
use f4_ui::{
    Calls, Depth, Menu, MenuKind, Movie, Object, Reaction, Value,
    cursor::Cursor,
    hud::message::Order,
    menu::{Action, Behavior, Features, Reach},
    movie::{Nobody, screen},
};
use f4_world::{Message, MessageKind, Payload};

use super::{
    player::{Replaced, Running},
    world::{Address, call, get, lock, memory, name, set, text, text_at},
};

/// What the game's menu wanted since this was last asked, in words that ours has to use, too.
static DEEDS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// The messages that it sent, which ours has in a list of their own.
static MESSAGES: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn note(deed: impl Into<String>) {
    lock(&DEEDS).push(deed.into());
}

fn note_message(message: String) {
    lock(&MESSAGES).push(message);
}

/// What one of the menus did in a step: what it wanted, and the messages that it sent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Done {
    pub deeds: Vec<String>,
    pub messages: Vec<String>,
}

/// Takes what the game's menu did since this was last asked.
pub fn take_done() -> Done {
    Done { deeds: std::mem::take(&mut lock(&DEEDS)), messages: std::mem::take(&mut lock(&MESSAGES)) }
}

/// The messages of our menus in the words of the tests.
pub fn words_of(messages: Vec<Message>) -> Vec<String> {
    let word = |message: Message| match &message.payload {
        Payload::Hud(Order::SetMode { mode, is_on }) => format!("mode {} {is_on}", &**mode),
        Payload::None => format!("{:?} {}", message.kind, &*message.menu),
        payload => format!("{:?} {} {payload:?}", message.kind, &*message.menu),
    };
    messages.into_iter().map(word).collect()
}

pub extern "win64" fn nothing() -> usize {
    0
}

pub extern "win64" fn yes() -> bool {
    true
}

/// `BSScaleformFileOpener::ExistsIn`, for the one file that all movies here are in.
unsafe extern "win64" fn exists(path: *const c_char) -> bool {
    // SAFETY: the game gives a path that ends with a zero.
    let path = unsafe { CStr::from_ptr(path) }.to_str().unwrap();
    path.replace('\\', "/").to_lowercase().starts_with("interface/")
}

extern "win64" fn push_keys(_: Address, context: u32) {
    note(format!("keys {context} true"));
}

extern "win64" fn pop_keys(_: Address, context: u32) -> bool {
    note(format!("keys {context} false"));
    true
}

/// `SendHUDMessage::PushHudMode` and `SendHUDMessage::PopHudMode`
unsafe extern "win64" fn change_mode<const IS_ON: bool>(mode: *const usize) {
    // SAFETY: the game gives a mode, which is a name.
    note_message(format!("mode {} {IS_ON}", text(unsafe { *mode })));
}

/// `UIMessageQueue::AddMessage`
unsafe extern "win64" fn send(_: Address, menu: *const usize, kind: u32) {
    let kind = match kind {
        0 => MessageKind::Update,
        1 => MessageKind::Show,
        2 => MessageKind::ShowAgain,
        3 => MessageKind::Hide,
        other => panic!("the kind {other}"),
    };
    // SAFETY: the game gives a name.
    note_message(format!("{kind:?} {}", text(unsafe { *menu })));
}

/// `UIUtils::PlayMenuSound`
unsafe extern "win64" fn play(sound: *const c_char) {
    note(format!("plays {}", text_at(sound)));
}

/// `BSInputDeviceManager::QUsingGamepad`, and `IsGamepadConnected`, which is the same here.
pub extern "win64" fn uses_gamepad(_: Address) -> bool {
    *lock(&USES_GAMEPAD)
}
static USES_GAMEPAD: Mutex<bool> = Mutex::new(false);

pub fn set_gamepad(is_used: bool) {
    *lock(&USES_GAMEPAD) = is_used;
}

/// Says how long the last frame took, by `appTimer.fDelta`.
pub fn set_frame_time(seconds: f32) {
    // SAFETY: a number in the image, which nobody else uses meanwhile.
    unsafe { (0x1_45b5_b6d0 as *mut f32).write(seconds) };
}

/// `BSGraphics::gState`: width and height of the picture.
pub const SCREEN: usize = 0x1_4654_1f68;

/// Runs something while the game can open menus. `functions` stand for more of the game's.
pub fn with_menus<const N: usize>(functions: [(usize, *const c_void); N], action: impl FnOnce()) {
    /// Where the game has the address of its `FlatScreenModel`, from which menus take a name when they are made.
    const MODEL: usize = 0x1_45a6_00f0;

    let mut game: std::sync::MutexGuard<'_, Game> = game();
    // SAFETY: the signatures of the functions, without arguments that we do not look at.
    let _replaced = unsafe {
        (
            Replaced::new(
                &mut game,
                [
                    (0x1_4211_4c40, exists as *const c_void),
                    // `IMenu::RefreshPlatform`, which ours does by itself.
                    (0x1_4210_ef40, nothing as *const c_void),
                    (0x1_41b2_85a0, push_keys as *const c_void),
                    (0x1_41b2_8690, pop_keys as *const c_void),
                    (0x1_40ae_1ff0, change_mode::<true> as *const c_void),
                    (0x1_40ae_2030, change_mode::<false> as *const c_void),
                    (0x1_4204_cb90, send as *const c_void),
                    (0x1_412b_e320, play as *const c_void),
                    (0x1_41b2_bf40, uses_gamepad as *const c_void),
                    // The bar with buttons is compared in `scaleform`.
                    (0x1_40b3_26d0, nothing as *const c_void),
                ],
            ),
            Replaced::new(&mut game, functions),
        )
    };
    let model = memory(0x1000);
    // SAFETY: a pointer and a size in the image, which nobody else uses meanwhile.
    unsafe {
        *game.global::<Address>(MODEL) = model;
        *game.global::<[u32; 2]>(SCREEN) = [1920, 1080];
    }
    game.with_scaleform(Files::open(&["Fallout4 - Interface.ba2"]), |_| {
        call!(0x1_41b1_b4f0, (),);
        action();
    });
    // SAFETY: as above.
    unsafe { *game.global::<Address>(MODEL) = std::ptr::null_mut() };
}

/// Calls a function of the game with an object as its only argument.
pub extern "win64" fn part_of<const PLACE: usize>(object: Address) -> Address {
    get(object, PLACE)
}

/// What a message of the game carries.
#[derive(Clone, Debug)]
pub enum Data {
    Nothing,
    Text(&'static str),
    Bool(bool),
}

/// A `UIMessage`.
pub fn message(menu: &str, kind: u32, data: &Data) -> Address {
    let (message, table) = (memory(0x20), memory(0x20));
    set(table, 0x10, part_of::<0x18> as *const c_void);
    set(message, 0, table);
    set(message, 0x8, name(menu));
    set(message, 0x10, kind);
    let (word, is) = match data {
        Data::Nothing => return message,
        Data::Text(text) => (name(text), false),
        Data::Bool(is) => (name(""), *is),
    };
    let data = memory(0x40);
    set(data, 0x20, word);
    set(data, 0x28, is);
    set(message, 0x18, data);
    message
}

pub fn reaction(number: u32) -> Reaction {
    match number {
        0 => Reaction::Handled,
        1 => Reaction::Refused,
        2 => Reaction::PassOn,
        other => panic!("the answer {other}"),
    }
}

/// A `ButtonEvent` for an action.
pub fn button_event(action: &Action) -> Address {
    let (event, table, word) = (memory(0x80), memory(0x40), memory(0x10));
    // `QUserEvent`
    set(table, 0x10, part_of::<0x60> as *const c_void);
    set(event, 0, table);
    set(word, 0, name(&action.name));
    set(event, 0x60, word);
    set(event, 0x38, [action.value, action.held]);
    event
}

/// What is shown in a movie: for each thing its name, place, size, frame and text.
pub type Picture = Vec<(String, Vec<Value>)>;

/// Reads what a movie shows, but for its bar with buttons, as only ours has taken that over.
pub fn read(movie: &mut Running) -> Picture {
    let root = movie.variable("root1").object().expect("the movie has a root").clone();
    let mut found = Vec::new();
    read_into(movie, &root, "", &mut found);
    found
}

fn read_into(movie: &mut Running, object: &Object, path: &str, found: &mut Picture) {
    const MEMBERS: [&str; 12] = [
        "x",
        "y",
        "rotation",
        "scaleX",
        "scaleY",
        "alpha",
        "visible",
        "width",
        "height",
        "currentFrame",
        "htmlText",
        "numChildren",
    ];
    let name = movie.member(object, "name").text();
    if &*name == "ButtonHintBar_mc" {
        return;
    }
    // Names that the player makes up have a number that goes on from movie to movie.
    let name = if name.starts_with("instance") { "?" } else { &name };
    let path = format!("{path}/{name}");
    let values: Vec<_> = MEMBERS.iter().map(|member| movie.member(object, member)).collect();
    let count = values[11].unsigned();
    found.push((path.clone(), values));
    for index in 0..count {
        if let Value::Object(child) = movie.invoke(object, "getChildAt", &[index.into()], &mut Nobody) {
            read_into(movie, &child, &path, found);
        }
    }
}

/// The first things that differ between two pictures.
pub fn differences(ours: &Picture, theirs: &Picture) -> Vec<String> {
    let paths = |picture: &Picture| picture.iter().map(|(path, _)| path.clone()).collect::<Vec<_>>();
    if paths(ours) != paths(theirs) {
        let (ours, theirs) = (paths(ours), paths(theirs));
        let first = ours.iter().zip(&theirs).position(|(ours, theirs)| ours != theirs);
        let place = first.unwrap_or(ours.len().min(theirs.len()));
        return vec![format!("thing {place}: {:?} and {:?}", ours.get(place), theirs.get(place))];
    }
    let different = ours.iter().zip(theirs).filter(|((_, ours), (_, theirs))| !are_same(ours, theirs));
    different.take(5).map(|((path, ours), (_, theirs))| format!("{path}: {ours:?} and {theirs:?}")).collect()
}

/// Whether two readings are the same. Numbers that are none count as the same.
fn are_same(ours: &[Value], theirs: &[Value]) -> bool {
    ours.iter().zip(theirs).all(|(ours, theirs)| match (ours, theirs) {
        (Value::Number(ours), Value::Number(theirs)) => ours.to_bits() == theirs.to_bits(),
        _ => ours == theirs,
    })
}

/// The state of `Math.random`, so that both movies can draw the same numbers.
#[derive(Clone, Copy)]
pub struct Dice([u32; 10]);

impl Dice {
    const PLACE: *mut [u32; 10] = 0x1_438a_0458 as *mut _;

    pub fn now() -> Self {
        // SAFETY: numbers in the image, which only Scaleform uses.
        Self(unsafe { Self::PLACE.read() })
    }

    pub fn put_back(self) {
        // SAFETY: as above.
        unsafe { Self::PLACE.write(self.0) };
    }
}

/// What the movie called while our menu changed one of its values, as [`Movie::set_member`] has nobody who answers.
static OVERHEARD: Mutex<Vec<(String, Vec<Value>)>> = Mutex::new(Vec::new());
/// What is answered to questions that come like that, by the name of the function.
pub static KNOWN_ANSWERS: Mutex<Vec<(&str, Value)>> = Mutex::new(Vec::new());

/// A movie whose setters reach somebody, although only functions have a game to call.
struct Talkative<'a> {
    movie: &'a mut Running,
    /// The menu in the movie, whose setters call the game.
    root: &'a Object,
    /// An array with one item, and a function for it that comes back to us.
    way: &'a [Value; 2],
}

/// Changes a value in the middle of a call, and listens to what the movie calls meanwhile. It has nothing of its own, as
/// it is called again before it is done.
struct Setting;
static SET: Mutex<Option<(Object, String, Value)>> = Mutex::new(None);
const SET_NOW: &str = "set now";

impl Calls for Setting {
    fn call(&mut self, movie: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        if function == SET_NOW {
            let (object, name, value) = lock(&SET).take().unwrap();
            movie.set_member(&object, &name, value);
            return Value::Undefined;
        }
        lock(&OVERHEARD).push((function.to_owned(), arguments.to_vec()));
        let answers = lock(&KNOWN_ANSWERS);
        answers.iter().find(|(name, _)| *name == function).map_or(Value::Undefined, |(_, value)| value.clone())
    }
}

impl Movie for Talkative<'_> {
    fn variable(&mut self, path: &str) -> Value {
        self.movie.variable(path)
    }
    fn member(&mut self, object: &Object, name: &str) -> Value {
        self.movie.member(object, name)
    }
    fn set_member(&mut self, object: &Object, name: &str, value: Value) {
        // Only setters that are known to call are worth it: for all of them, this would take too long.
        if object.number() != self.root.number() && name != "selectedIndex" {
            self.movie.set_member(object, name, value);
            return;
        }
        *lock(&SET) = Some((object.clone(), name.to_owned(), value));
        let [Value::Object(array), function] = self.way else { panic!("there is an array") };
        self.movie.invoke(array, "forEach", std::slice::from_ref(function), &mut Setting);
    }
    fn create_object(&mut self, class: Option<&str>) -> Value {
        self.movie.create_object(class)
    }
    fn construct(&mut self, class: &str, arguments: &[Value]) -> Value {
        self.movie.construct(class, arguments)
    }
    fn create_array(&mut self, values: &[Value]) -> Value {
        self.movie.create_array(values)
    }
    fn create_function(&mut self, name: &str) -> Value {
        self.movie.create_function(name)
    }
    fn elements(&mut self, array: &Object) -> Vec<Value> {
        self.movie.elements(array)
    }
    fn invoke(&mut self, object: &Object, function: &str, arguments: &[Value], game: &mut dyn Calls) -> Value {
        self.movie.invoke(object, function, arguments, game)
    }
    fn input(&mut self, input: f4_ui::movie::Input, game: &mut dyn Calls) {
        self.movie.input(input, game);
    }
    fn advance(&mut self, seconds: f32, game: &mut dyn Calls) {
        self.movie.advance(seconds, game);
    }
    fn resize(&mut self, size: [u32; 2]) {
        self.movie.resize(size);
    }
}

/// Our menu with its movie.
pub struct Ours<E: 'static> {
    pub menu: Box<dyn Menu<E>>,
    pub movie: Running,
    pub engine: E,
    pub behavior: Behavior,
    pub cursor: Cursor,
    pub root: Object,
    functions: Vec<std::borrow::Cow<'static, str>>,
    way: [Value; 2],
}

impl<E: 'static> Ours<E> {
    /// Opens it as `f4_ui::stack` does, but for the first message.
    pub fn open(kind: MenuKind<E>, fit: screen::Fit, mut engine: E) -> Self {
        let mut movie = Running::open(&screen::files(&kind.movie)[0]);
        screen::begin(&mut movie, fit, 0.0, &mut Nobody);
        let menu = (kind.open)(&mut engine);
        let root = movie.variable(&kind.root).object().expect("the movie has the menu").clone();
        let code = movie.member(&root, "BGSCodeObj").object().expect("there is a place for functions").clone();
        for function in &kind.functions {
            let made = movie.create_function(function);
            movie.set_member(&code, function, made);
        }
        let way = [movie.create_array(&[Value::Null]), movie.create_function(SET_NOW)];
        let MenuKind { behavior, functions, .. } = kind;
        let mut ours = Self { menu, movie, engine, behavior, cursor: Cursor::default(), root, functions, way };
        ours.invoke("onCodeObjCreate", &[]);
        ours
    }

    pub fn with<R>(&mut self, action: impl FnOnce(&mut dyn Menu<E>, &mut Reach<'_, E>) -> R) -> R {
        let result = self.with_movie(action);
        // What a setter called reaches the menu as soon as it is done with its own work.
        for (function, arguments) in std::mem::take(&mut *lock(&OVERHEARD)) {
            self.with_movie(|menu, reach| menu.call(&function, &arguments, reach));
        }
        result
    }

    fn with_movie<R>(&mut self, action: impl FnOnce(&mut dyn Menu<E>, &mut Reach<'_, E>) -> R) -> R {
        let Self { menu, movie, engine, behavior, cursor, functions, root, way } = self;
        let movie = &mut Talkative { movie, root, way };
        let reach = &mut Reach { movie, engine, behavior, cursor, open: &[], functions, added: &[] };
        action(&mut **menu, reach)
    }

    /// Calls a function of the menu in the movie, as the game does, and as scripts do.
    pub fn invoke(&mut self, function: &str, arguments: &[Value]) -> Value {
        let root = self.root.clone();
        self.with(|menu, reach| reach.invoke(menu, &root, function, arguments))
    }

    /// Lets the movie call a function of the game.
    pub fn call(&mut self, function: &str, arguments: &[Value]) -> Value {
        let code = self.movie.member(&self.root, "BGSCodeObj").object().unwrap().clone();
        self.with(|menu, reach| reach.invoke(menu, &code, function, arguments))
    }

    pub fn receive(&mut self, message: &Message) -> Reaction {
        self.with(|menu, reach| menu.receive(message, reach))
    }

    /// What the stack does with a key.
    pub fn act(&mut self, action: &Action) -> bool {
        let root = self.root.clone();
        self.with(|menu, reach| {
            if !menu.wants(action) {
                return false;
            }
            let has_function = reach.movie.member(&root, "ProcessUserEvent") != Value::Undefined;
            let arguments = [(&*action.name).into(), action.is_new().into()];
            let is_taken =
                has_function && reach.invoke(menu, &root, "ProcessUserEvent", &arguments) == Value::Bool(true);
            is_taken || menu.act(action, reach)
        })
    }

    pub fn advance(&mut self, seconds: f32) {
        struct Answers<'a, E>(&'a mut dyn Menu<E>, &'a mut E, &'a mut Behavior, &'a mut Cursor);
        impl<E> Calls for Answers<'_, E> {
            fn call(&mut self, movie: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
                let Self(menu, engine, behavior, cursor) = self;
                let (engine, behavior, cursor) = (&mut **engine, &mut **behavior, &mut **cursor);
                let reach = &mut Reach { movie, engine, behavior, cursor, open: &[], functions: &[], added: &[] };
                menu.call(function, arguments, reach)
            }
        }
        self.with(|menu, reach| menu.update(seconds, reach));
        let Self { menu, movie, engine, behavior, cursor, .. } = self;
        movie.advance(seconds, &mut Answers(&mut **menu, engine, behavior, cursor));
    }
}

/// The game's menu with its movie, which it has opened itself.
pub struct Theirs {
    pub menu: Address,
    pub movie: Running,
    pub root: Object,
}

impl Theirs {
    /// Calls the constructor of a menu, which opens the movie and offers the functions of the menu to it.
    pub fn open(constructor: usize, size: usize, path: &str) -> Self {
        let menu = memory(size);
        call!(constructor, (Address, Address) -> Address, menu, message("", 1, &Data::Nothing));
        let mut movie = Running::of_game(get(menu, 0x40));
        let root = movie.variable(path).object().expect("the movie has the menu").clone();
        Self { menu, movie, root }
    }

    pub fn call(&mut self, function: &str, arguments: &[Value]) -> Value {
        let code = self.movie.member(&self.root, "BGSCodeObj").object().unwrap().clone();
        self.movie.invoke(&code, function, arguments, &mut Nobody)
    }

    /// `IMenu::uiDepthPriority` in our words, for the depths that matter here.
    pub fn depth(&self) -> Depth {
        match get::<u8>(self.menu, 0x64) {
            6 => Depth::Standard,
            8 => Depth::Pipboy,
            9 => Depth::Terminal,
            other => panic!("the depth {other}"),
        }
    }

    /// The bits of `IMenu::uiMenuFlags` in our words, but for the bar with buttons, which these tests leave out.
    pub fn features(&self) -> Features {
        const FEATURES: [(u32, Features); 19] = [
            (0x1, Features::PAUSES),
            (0x2, Features::STAYS),
            (0x4, Features::SHOWS_CURSOR),
            (0x8, Features::NAVIGATES),
            (0x10, Features::IS_MODAL),
            (0x20, Features::FREEZES_WORLD),
            (0x80, Features::BLOCKS_PAUSE_MENU),
            (0x100, Features::IS_UPDATED),
            (0x200, Features::HIDES_OTHERS),
            (0x400, Features::CURSOR_WITHOUT_GAMEPAD),
            (0x800, Features::ALLOWS_SAVING),
            (0x2000, Features::SHOWS_ITEMS),
            (0x4000, Features::LEAVES_CURSOR),
            (0x1_0000, Features::DRAWS_CURSOR),
            (0x10_0000, Features::RUNS_UNDER_PAUSE),
            (0x20_0000, Features::SHOWN_UNDER_PAUSE),
            (0x40_0000, Features::BLURS_WORLD),
            (0x100_0000, Features::KEEPS_PICTURE),
            (0x800_0000, Features::WALKING_IS_DIRECTION),
        ];
        let bits: u32 = get(self.menu, 0x58);
        FEATURES.iter().filter(|(bit, _)| bits & bit != 0).map(|(_, feature)| *feature).collect()
    }
}

/// Lets both menus do the same, with the same random numbers for their movies.
pub fn both<E, A, B>(
    ours: &mut Ours<E>,
    theirs: &mut Theirs,
    our_part: impl FnOnce(&mut Ours<E>) -> A,
    their_part: impl FnOnce(&mut Theirs) -> B,
) -> (A, B) {
    let dice = Dice::now();
    let our_result = our_part(ours);
    dice.put_back();
    (our_result, their_part(theirs))
}

/// What our made-up games do for all menus.
#[derive(Default)]
pub struct Basics {
    pub messages: Vec<Message>,
    pub deeds: Vec<String>,
    pub uses_gamepad: bool,
}

impl Basics {
    pub fn note(&mut self, deed: impl Into<String>) {
        self.deeds.push(deed.into());
    }

    pub fn take_done(&mut self) -> Done {
        let messages = words_of(std::mem::take(&mut self.messages));
        Done { deeds: std::mem::take(&mut self.deeds), messages }
    }
}

/// The traits that every menu asks for, by way of a field `basics`.
macro_rules! basics {
    ($engine:ty) => {
        impl f4_ui::stack::Surroundings for $engine {
            fn messages(&mut self) -> &mut Vec<f4_world::Message> {
                &mut self.basics.messages
            }

            fn add_keys(&mut self, context: f4_platform::input::controls::Context) {
                self.basics.note($crate::stage::keys(context, true));
            }

            fn remove_keys(&mut self, context: f4_platform::input::controls::Context) -> bool {
                self.basics.note($crate::stage::keys(context, false));
                true
            }

            fn has_button_for(&self, _: f4_core::name::Name) -> bool {
                false
            }

            fn uses_gamepad(&self) -> bool {
                self.basics.uses_gamepad
            }

            fn tell(&mut self, _: f4_ui::stack::Change) {}
        }

        impl f4_ui::menus::lock::BarHost for $engine {
            fn colors(&self) -> f4_ui::objects::color::GameColors {
                f4_ui::objects::color::GameColors::default()
            }

            fn ask_bar(&mut self, _: f4_ui::buttons::Request) {}
        }
    };
}
pub(crate) use basics;

pub fn keys(context: Context, is_on: bool) -> String {
    format!("keys {} {is_on}", context as u32)
}

pub fn action(name: &str, value: f32, held: f32) -> Action {
    Action { name: Name::new(name), value, held, is_forbidden: false }
}
