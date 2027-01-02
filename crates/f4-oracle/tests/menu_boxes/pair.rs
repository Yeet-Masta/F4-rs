//! The game's own menu and ours, each with the same movie in the game's player.

use f4_core::name::Name;
use f4_ui::{
    Calls, Depth, Features, Menu, MenuKind, Movie, Object, Reaction, Value,
    cursor::Cursor,
    menu::{Action, Behavior, Reach},
    movie::{
        Input, Nobody,
        screen::{Fit, SafeZone, Screen, Stage, begin, files},
    },
    objects,
};
use f4_world::{Message, MessageKind, Payload};

use super::{
    engine::Engine,
    player::Running,
    stage::{self, Address, call, facts, heard, number_of, read, text, text_at, write, zeros},
};

/// How long a frame is.
pub const FRAME: f32 = 1.0 / 32.0;

/// Where the game has the functions of a menu.
#[derive(Clone, Copy, Debug)]
pub struct Original {
    /// The constructor. Some look at the message.
    pub make: usize,
    /// The destructor.
    pub destroy: usize,
    /// `ProcessMessage`. Without one, the menu takes that of all menus.
    pub receive: Option<usize>,
    /// `AdvanceMovie`, in the same way.
    pub advance: Option<usize>,
    /// Says which functions the movie can call.
    pub functions: Option<usize>,
    /// Answers them.
    pub call: usize,
}

/// `IMenu::ProcessMessage` and `AdvanceMovie`.
const RECEIVE: usize = 0x1_4210_ee50;
const ADVANCE: usize = 0x1_4210_eed0;
/// `GameMenuBase::OnAddedToMenuStack` and `OnRemovedFromMenuStack`.
const ADDED: usize = 0x1_40b3_2b80;
const REMOVED: usize = 0x1_40b3_2bc0;
/// `GameMenuBase` has this after its own fields.
const MENU_SIZE: usize = 0x2a0;

/// Fields of `IMenu`.
pub mod field {
    pub const MOVIE: usize = 0x40;
    pub const FLAGS: usize = 0x58;
    /// Whether it does not hide itself.
    pub const CAN_BE_SEEN: usize = 0x61;
    pub const DEPTH: usize = 0x64;
    pub const KEYS: usize = 0x68;
}

/// A value that the game gets and that needs no movie.
#[repr(C)]
struct Plain {
    interface: usize,
    kind: u32,
    bits: u64,
    extra: u64,
}

impl Plain {
    fn new(value: &Value) -> Self {
        let (kind, bits) = match value {
            Value::Undefined => (0, 0),
            Value::Null => (1, 0),
            Value::Bool(truth) => (2, (*truth).into()),
            Value::Integer(number) => (3, number.cast_unsigned().into()),
            Value::Unsigned(number) => (4, (*number).into()),
            Value::Number(number) => (5, number.to_bits()),
            Value::Text(content) => (6, text(content) as u64),
            // No menu here looks at the objects that it gets.
            Value::Object(_) => (10, 0),
        };
        Self { interface: 0, kind, bits, extra: 0 }
    }

    fn value(&self) -> Value {
        match self.kind & 0xf {
            0 => Value::Undefined,
            6 => text_at(self.bits as usize).as_str().into(),
            other => panic!("no menu here answers with {other}"),
        }
    }
}

/// Answers the movie of the game's menu with the game's function.
struct Answers<'a> {
    menu: Address,
    call: usize,
    numbers: &'a [(String, usize)],
}

impl Calls for Answers<'_> {
    fn call(&mut self, _: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        let Some((_, number)) = self.numbers.iter().find(|(name, _)| name == function) else {
            return Value::Undefined;
        };
        let arguments: Vec<_> = arguments.iter().map(Plain::new).collect();
        let result = Plain::new(&Value::Undefined);
        let about = zeros(0x38);
        write(about, 0, &raw const result);
        write(about, 0x20, arguments.as_ptr());
        write(about, 0x28, arguments.len() as u32);
        write(about, 0x30, *number);
        call!(self.call, fn(Address, Address), self.menu, about);
        // SAFETY: the game wrote a value of this type, or left the one that was there.
        unsafe { (&raw const result).read_volatile() }.value()
    }
}

/// The game's menu.
pub struct Theirs {
    original: Original,
    pub menu: Address,
    pub movie: Running,
    numbers: Vec<(String, usize)>,
}

thread_local! {
    static NUMBERS: std::cell::RefCell<Vec<(String, usize)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// `SWFToCodeFunctionHandler::MapCodeMethodToASFunction`, for the list of functions.
pub extern "win64" fn note_function(_: Address, name: Address, number: usize) {
    NUMBERS.with_borrow_mut(|numbers| numbers.push((text_at(name), number)));
}

/// A message for the game's menus, with what belongs to it.
pub fn message_there(menu: &str, kind: MessageKind, data: Address) -> Address {
    extern "win64" fn data_of(message: Address) -> Address {
        read(message, 0x20)
    }
    static TABLE: [extern "win64" fn(Address) -> Address; 3] = [data_of; 3];
    let message = zeros(0x28);
    write(message, 0, TABLE.as_ptr());
    write(message, 8, read::<Address>(stage::name(menu), 0));
    write(message, 0x10, number_of(kind));
    write(message, 0x20, data);
    message
}

impl Theirs {
    /// Makes the menu, without any message yet.
    pub fn new(original: Original, menu: &str, data: Address) -> Self {
        let address = zeros(MENU_SIZE);
        call!(original.make, fn(Address, Address) -> Address, address, message_there(menu, MessageKind::Show, data));
        let movie = Running::of_game(std::ptr::with_exposed_provenance_mut(read(address, field::MOVIE)));
        NUMBERS.with_borrow_mut(Vec::clear);
        if let Some(functions) = original.functions {
            call!(functions, fn(Address), address);
        }
        Self { original, menu: address, movie, numbers: NUMBERS.take() }
    }

    /// Runs something of the game that may use the movie.
    pub fn run<R>(&mut self, action: impl FnOnce(Address) -> R) -> R {
        let Self { original, menu, movie, numbers } = self;
        let menu = *menu;
        let result = movie.answering(&mut Answers { menu, call: original.call, numbers }, |_| action(menu));
        if let Some(is_pausing) = stage::take_pausing() {
            write(menu, field::FLAGS, read::<u32>(menu, field::FLAGS) & !1 | u32::from(is_pausing));
        }
        result
    }

    fn receive(&mut self, menu: &str, kind: MessageKind, data: Address) -> Reaction {
        let message = message_there(menu, kind, data);
        let receive = self.original.receive.unwrap_or(RECEIVE);
        match self.run(|menu| call!(receive, fn(Address, Address) -> u32, menu, message)) {
            0 => Reaction::Handled,
            1 => Reaction::Refused,
            2 => Reaction::PassOn,
            other => panic!("the result {other}"),
        }
    }
}

/// Both menus.
pub struct Pair {
    name: &'static str,
    pub theirs: Theirs,
    ours: Box<dyn Menu<Engine>>,
    our_movie: Running,
    behavior: Behavior,
    cursor: Cursor,
    functions: Vec<std::borrow::Cow<'static, str>>,
    pub engine: Engine,
    path: String,
    time: u64,
    /// How often something was compared.
    pub compared: u32,
}

/// Gives the movie functions, as the stack of menus does it.
fn connect(movie: &mut Running, root: &str, functions: &[&str], game: &mut dyn Calls) {
    let Value::Object(root) = movie.variable(root) else { panic!("the movie has no menu") };
    if let Value::Object(code) = movie.member(&root, "BGSCodeObj") {
        for name in functions {
            let function = movie.create_function(name);
            movie.set_member(&code, name, function);
        }
    }
    if movie.member(&root, "onCodeObjCreate") != Value::Undefined {
        movie.invoke(&root, "onCodeObjCreate", &[], game);
    }
}

/// Prepares a movie as whoever opens it does.
pub fn begin_movie(movie: &mut Running, root: &str, fit: Fit, screen: Screen) {
    begin(movie, fit, 0.0, &mut Nobody);
    let view = screen.view(&SafeZone::default());
    movie.set_view(&view);
    // `IMenu::OnSetSafeRect`
    if let Value::Object(root) = movie.variable(root)
        && movie.member(&root, "SetSafeRect") != Value::Undefined
    {
        movie.invoke(&root, "SetSafeRect", &[view.safe.left.into(), view.safe.top.into()], &mut Nobody);
    }
}

impl Pair {
    /// Makes both menus, and lets both movies have the same functions. Ours hears of `engine`, and neither was told to
    /// open yet.
    pub fn new(
        (name, fit): (&'static str, Fit),
        original: Original,
        kind: MenuKind<Engine>,
        mut engine: Engine,
        data: Address,
    ) -> Self {
        let mut theirs = Theirs::new(original, name, data);
        let MenuKind { movie, root, behavior, functions, open, .. } = kind;
        let ours = open(&mut engine);
        let mut our_movie = Running::open(&files(&movie)[0]);
        begin_movie(&mut our_movie, &root, fit, Screen { size: engine.size, ..stage::SCREEN });
        assert_eq!(our_movie.stage(), theirs.movie.stage(), "where {name} is");

        let their_names: Vec<_> = theirs.numbers.iter().map(|(name, _)| name.clone()).collect();
        assert_eq!(functions, their_names, "the functions of {name}");
        let Theirs { movie, menu, numbers, .. } = &mut theirs;
        let names: Vec<_> = their_names.iter().map(String::as_str).collect();
        connect(movie, &root, &names, &mut Answers { menu: *menu, call: original.call, numbers });
        let path = root.to_string();
        let mut pair = Self {
            name,
            theirs,
            ours,
            our_movie,
            behavior,
            cursor: Cursor::default(),
            functions,
            engine,
            path,
            time: 1_000_000,
            compared: 0,
        };
        pair.reach(|ours, reach| {
            // As above, but what the movie calls is for our menu.
            let Value::Object(root) = reach.movie.variable(&root) else { panic!("the movie has no menu") };
            if let Value::Object(code) = reach.movie.member(&root, "BGSCodeObj") {
                for name in reach.functions {
                    let function = reach.movie.create_function(name);
                    reach.movie.set_member(&code, name, function);
                }
            }
            if reach.movie.member(&root, "onCodeObjCreate") != Value::Undefined {
                reach.invoke(ours, &root, "onCodeObjCreate", &[]);
            }
        });
        pair
    }

    /// Lets our menu work.
    pub fn reach<R>(&mut self, work: impl FnOnce(&mut dyn Menu<Engine>, &mut Reach<'_, Engine>) -> R) -> R {
        let open: Vec<_> = facts(|facts| facts.open.iter().map(|menu| Name::new(menu)).collect());
        let Self { ours, our_movie, behavior, cursor, functions, engine, .. } = self;
        work(&mut **ours, &mut Reach { movie: our_movie, engine, behavior, cursor, open: &open, functions, added: &[] })
    }

    fn our_part(&mut self, kind: MessageKind, payload: Payload) -> Reaction {
        let message = Message { menu: Name::new(self.name), kind, payload };
        self.reach(|ours, reach| ours.receive(&message, reach))
    }

    /// Opens both, with what belongs to the message, and says what both answered.
    pub fn open(&mut self, data: Address, payload: Payload) -> Reaction {
        let (menu, name) = (self.theirs.menu, self.name);
        let theirs = self.theirs.receive(name, MessageKind::Show, data);
        if theirs != Reaction::Refused {
            write(menu, field::FLAGS, read::<u32>(menu, field::FLAGS) | 0x40);
            self.theirs.run(|menu| call!(ADDED, fn(Address), menu));
        }
        let mut theirs_did = heard();
        let ours = self.our_part(MessageKind::Show, payload);
        let mut ours_did = heard();
        if theirs == Reaction::Refused {
            // Ours does nothing for a menu that does not open, where the constructor of the game's has colored it.
            assert_eq!((ours, ours_did), (theirs, theirs_did), "{name} does not open");
            return ours;
        }
        // What happens in the constructor, before or behind the message, is one thing for us.
        theirs_did.sort();
        ours_did.sort();
        assert_eq!(ours_did, theirs_did, "{name} opens");
        self.agree(ours, theirs, "opening");
        ours
    }

    /// Tells both the same.
    pub fn tell(&mut self, kind: MessageKind, data: Address, payload: Payload) -> Reaction {
        let theirs = self.theirs.receive(self.name, kind, data);
        let theirs_did = heard();
        let ours = self.our_part(kind, payload);
        assert_eq!(heard(), theirs_did, "{} gets {kind:?}", self.name);
        self.agree(ours, theirs, &format!("{kind:?}"));
        ours
    }

    fn agree(&mut self, ours: Reaction, theirs: Reaction, about: &str) {
        assert_eq!(ours, theirs, "{}: {about}", self.name);
        self.compare(about);
    }

    /// Closes both, after they agreed to it, and compares what they do to the game.
    pub fn close(self, data: Address, payload: Payload) {
        let name = self.name;
        let (mut ours, mut theirs) = self.close_by(MessageKind::Hide, data, payload);
        theirs.sort();
        ours.sort();
        assert_eq!(ours, theirs, "{name} closes");
    }

    /// Closes both, and gives back what ours and theirs did to the game.
    pub fn close_by(mut self, kind: MessageKind, data: Address, payload: Payload) -> (Vec<String>, Vec<String>) {
        let name = self.name;
        let theirs = self.theirs.receive(name, kind, data);
        assert_ne!(theirs, Reaction::Refused, "{name} stays");
        self.theirs.run(|menu| call!(REMOVED, fn(Address), menu));
        let destroy = self.theirs.original.destroy;
        self.theirs.run(|menu| call!(destroy, fn(Address), menu));
        let theirs_did = heard();
        let ours = self.our_part(kind, payload);
        assert_ne!(ours, Reaction::Refused, "{name} of ours stays");
        (heard(), theirs_did)
    }

    /// Does something with both, and compares what they did.
    pub fn both<R: PartialEq + std::fmt::Debug>(
        &mut self,
        about: &str,
        theirs: impl FnOnce(Address) -> R,
        ours: impl FnOnce(&mut dyn Menu<Engine>, &mut Reach<'_, Engine>) -> R,
    ) -> R {
        let their_result = self.theirs.run(theirs);
        let theirs_did = heard();
        let our_result = self.reach(ours);
        assert_eq!(heard(), theirs_did, "{}: {about}", self.name);
        assert_eq!(our_result, their_result, "{}: {about}", self.name);
        self.compare(about);
        our_result
    }

    /// Lets the time of both movies go on. What the game's menu did before counts as well.
    pub fn advance(&mut self, seconds: f32) {
        self.advance_with(seconds, |_| {});
    }

    /// The same, with something that happens before ours goes on.
    pub fn advance_with(&mut self, seconds: f32, between: impl FnOnce(&mut Engine)) {
        self.time += (seconds * 1000.0) as u64;
        let (time, name) = (self.time, self.name);
        write(stage::global::SECONDS, 0, seconds);
        write(stage::global::REAL_SECONDS, 0, seconds);
        let advance = self.theirs.original.advance.unwrap_or(ADVANCE);
        self.theirs.run(|menu| call!(advance, fn(Address, f32, u64), menu, seconds, time));
        let theirs_did = heard();
        between(&mut self.engine);
        self.advance_ours(seconds);
        assert_eq!(heard(), theirs_did, "{name} goes on");
        self.compare("going on");
    }

    /// A frame in which the menu is on top: it is told so, and then the time of its movie goes on.
    pub fn frame(&mut self, seconds: f32) {
        write(stage::global::SECONDS, 0, seconds);
        self.theirs.receive("TopMenu", MessageKind::Update, 0);
        let told = heard();
        self.our_part(MessageKind::Update, Payload::None);
        let ours = heard();
        assert_eq!(ours, [""; 0], "ours waits for its time");
        told.into_iter().for_each(stage::say);
        self.advance(seconds);
    }

    fn advance_ours(&mut self, seconds: f32) {
        let open: Vec<_> = facts(|facts| facts.open.iter().map(|menu| Name::new(menu)).collect());
        let Self { ours, our_movie, behavior, cursor, functions, engine, .. } = self;
        ours.update(
            seconds,
            &mut Reach { movie: our_movie, engine, behavior, cursor, open: &open, functions, added: &[] },
        );
        let mut answers = OurAnswers { ours: &mut **ours, engine, behavior, cursor, open: &open, functions };
        our_movie.advance(seconds, &mut answers);
    }

    /// Lets both movies call a function of the game.
    pub fn call(&mut self, function: &str, arguments: &[Value]) {
        let path = format!("{}.BGSCodeObj", self.path);
        let about = format!("{function}{arguments:?}");
        {
            let Theirs { original, menu, movie, numbers } = &mut self.theirs;
            let Value::Object(code) = movie.variable(&path) else { panic!("no place for functions") };
            let mut answers = Answers { menu: *menu, call: original.call, numbers };
            movie.invoke(&code, function, arguments, &mut answers);
        }
        let theirs_did = heard();
        self.reach(|ours, reach| {
            let Value::Object(code) = reach.movie.variable(&path) else { panic!("no place for functions") };
            reach.invoke(ours, &code, function, arguments);
        });
        assert_eq!(heard(), theirs_did, "{}: {about}", self.name);
        self.compare(&about);
    }

    /// Changes a value in both movies.
    pub fn set(&mut self, name: &str, value: Value) {
        for movie in [&mut self.theirs.movie, &mut self.our_movie] {
            let Value::Object(root) = movie.variable(&self.path) else { panic!("the movie has no menu") };
            movie.set_member(&root, name, value.clone());
        }
    }

    /// A value of our movie.
    pub fn value(&mut self, name: &str) -> Value {
        let Value::Object(root) = self.our_movie.variable(&self.path) else { panic!("the movie has no menu") };
        self.our_movie.member(&root, name)
    }

    /// Whether both movies show the same, and both menus behave in the same way among others.
    pub fn compare(&mut self, about: &str) {
        self.compared += 1;
        let (menu, name) = (self.theirs.menu, self.name);
        let (ours, theirs) = (read_all(&mut self.our_movie), read_all(&mut self.theirs.movie));
        let different: Vec<_> = ours.iter().zip(&theirs).filter(|(ours, theirs)| !is_same(ours, theirs)).collect();
        assert!(ours.len() == theirs.len() && different.is_empty(), "{name}, {about}: {different:?}");

        let (flags, depth) = (read::<u32>(menu, field::FLAGS), read::<u8>(menu, field::DEPTH));
        assert_eq!(self.behavior.depth, depth_of(depth), "{name}, {about}");
        let features: Features =
            FEATURES.into_iter().filter(|(bit, _)| flags & bit != 0).map(|(_, feature)| feature).collect();
        // Whether the mouse is shown is up to the stack of menus, and some menus of the game set it by themselves.
        let mouse = Features::SHOWS_CURSOR | Features::CURSOR_WITHOUT_GAMEPAD;
        assert_eq!(self.behavior.features - mouse, features - mouse, "{name}, {about}");
        assert_eq!(!self.behavior.is_hidden, read::<bool>(menu, field::CAN_BE_SEEN), "{name}, {about}");
        const NO_KEYS: u32 = 0x22;
        let keys = self.behavior.keys.map_or(NO_KEYS, |keys| {
            f4_platform::input::controls::Context::ALL.iter().position(|other| *other == keys).unwrap() as u32
        });
        assert_eq!(keys, read::<u32>(menu, field::KEYS), "{name}, {about}: keys");
        let is_on_model = self.behavior.surface != f4_ui::menu::Surface::Screen;
        assert_eq!(is_on_model, flags & 0x8000 != 0, "{name}, {about}: surface");
    }

    /// Gives both a key, if they want it, as `ButtonEvent`. Says whether ours took it.
    pub fn press(&mut self, original: Keys, action: &Action) -> bool {
        let event = zeros(0x80);
        static TABLE: [extern "win64" fn(Address) -> Address; 5] = [yes, yes, event_name, yes, yes];
        extern "win64" fn yes(_: Address) -> Address {
            1
        }
        extern "win64" fn event_name(event: Address) -> Address {
            event + 0x28
        }
        const GAMEPAD: u32 = 2;
        write(event, 0, TABLE.as_ptr());
        write(event, 8, GAMEPAD);
        write(event, 0x28, read::<Address>(stage::name(&action.name), 0));
        write(event, 0x38, action.value);
        write(event, 0x3c, action.held);
        self.both(
            &format!("{action:?}"),
            |menu| match original {
                Keys::Released(release) => {
                    action.is_released() && call!(release, fn(Address, Address) -> bool, menu, event + 0x28)
                }
                Keys::Event { wants, handle, tells } => {
                    let user = menu + 0x10;
                    if !call!(wants, fn(Address, Address) -> bool, user, event) {
                        return !tells;
                    }
                    call!(handle, fn(Address, Address), user, event);
                    !tells || read::<u32>(event, 0x24) != 0
                }
            },
            |ours, reach| {
                let is_taken = ours.wants(action) && ours.act(action, reach);
                is_taken || matches!(original, Keys::Event { tells: false, .. })
            },
        )
    }

    /// Moves the mouse over our menu.
    pub fn point(&mut self, input: Input) {
        self.reach(|ours, reach| ours.point(input, reach));
    }
}

/// How a menu of the game gets keys.
#[derive(Clone, Copy, Debug)]
pub enum Keys {
    /// `OnButtonEventRelease`, with the name of the action.
    Released(usize),
    /// `ShouldHandleEvent` and `HandleEvent`.
    Event {
        wants: usize,
        handle: usize,
        /// Whether the original says that it took the key.
        tells: bool,
    },
}

struct OurAnswers<'a> {
    ours: &'a mut dyn Menu<Engine>,
    engine: &'a mut Engine,
    behavior: &'a mut Behavior,
    cursor: &'a mut Cursor,
    open: &'a [Name],
    functions: &'a [std::borrow::Cow<'static, str>],
}

impl Calls for OurAnswers<'_> {
    fn call(&mut self, movie: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        let Self { ours, engine, behavior, cursor, open, functions } = self;
        ours.call(function, arguments, &mut Reach { movie, engine, behavior, cursor, open, functions, added: &[] })
    }
}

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
    (0x4_0000, Features::HAS_BUTTONS),
    (0x10_0000, Features::RUNS_UNDER_PAUSE),
    (0x20_0000, Features::SHOWN_UNDER_PAUSE),
    (0x40_0000, Features::BLURS_WORLD),
    (0x800_0000, Features::WALKING_IS_DIRECTION),
];

fn depth_of(number: u8) -> Depth {
    match number {
        3 => Depth::Scope,
        5 => Depth::Hud,
        6 => Depth::Standard,
        10 => Depth::GameMessage,
        12 => Depth::Fader,
        14 => Depth::Loading,
        17 => Depth::AboveButtonBar,
        other => panic!("depth {other}"),
    }
}

/// Something that can be read about a thing in a movie, with its name.
pub type Reading = (&'static str, Value);

/// Everything that a movie shows. What has no name gets one when it is first asked for, so that such names say nothing.
pub fn read_all(movie: &mut Running) -> Vec<Reading> {
    const NAMES: [&str; 14] = [
        "name",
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
        "text",
        "htmlText",
        "numChildren",
    ];
    const COLORS: [&str; 7] = [
        "redMultiplier",
        "greenMultiplier",
        "blueMultiplier",
        "alphaMultiplier",
        "redOffset",
        "greenOffset",
        "blueOffset",
    ];
    let root = movie.variable("root1").object().expect("the movie has a root").clone();
    let mut found = vec![root];
    let mut next = 0;
    let mut readings = Vec::new();
    while let Some(object) = found.get(next).cloned() {
        next += 1;
        for index in 0..movie.member(&object, "numChildren").unsigned() {
            let child = movie.invoke(&object, "getChildAt", &[index.into()], &mut Nobody);
            found.extend(child.object().cloned());
        }
        readings.extend(read_one(movie, &object, &NAMES));
        let colors = objects::find(movie, &object, "transform.colorTransform");
        if let Value::Object(colors) = colors {
            readings.extend(COLORS.iter().map(|name| (*name, movie.member(&colors, name))));
        }
    }
    readings
}

fn read_one(movie: &mut Running, object: &Object, names: &[&'static str]) -> Vec<Reading> {
    let mut values: Vec<_> = names.iter().map(|name| (*name, movie.member(object, name))).collect();
    if values[0].1 == Value::Null || values[0].1.text().starts_with("instance") {
        values[0].1 = Value::Undefined;
    }
    values
}

fn is_same((name, ours): &Reading, (_, theirs): &Reading) -> bool {
    /// Text in a thing can be a 20th of a pixel beside its place on both of its sides.
    const TWO_TWIPS: f32 = 0.1001;
    match *name {
        "width" | "height" => (ours.number() - theirs.number()).abs() <= TWO_TWIPS,
        _ => ours == theirs,
    }
}
