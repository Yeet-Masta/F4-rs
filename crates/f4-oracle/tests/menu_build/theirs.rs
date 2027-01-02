//! A menu of the game with its movie.

use std::{ffi::c_void, sync::OnceLock};

use f4_ui::{
    Movie, Object, Value,
    menu::{Action, Behavior, Depth, Features, Surface},
    menus::workshop::Hand,
    movie::{Input, Nobody},
};

use super::{
    border::{Address, WORLD, call, get, global, lock, memory, name, object_with, say, set},
    player::Running,
};
use f4_platform::input::controls::Context;

/// Numbers of messages.
pub mod message {
    pub const UPDATE: u32 = 0;
    pub const SHOW: u32 = 1;
    pub const HIDE: u32 = 3;
    pub const INPUT: u32 = 5;
    pub const CUSTOM: u32 = 6;
}

/// A `GFx::Event`, as far as it is used here.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
struct Event {
    kind: u32,
    modifiers: u32,
    content: [u32; 8],
}

impl Event {
    /// `mouse` is where the mouse is.
    fn new(input: Input, mouse: &mut [f32; 2]) -> Self {
        let at = |kind, [x, y]: [f32; 2]| (kind, [x.to_bits(), y.to_bits(), 0, 0, 0, 0, 0, 0]);
        let (kind, content) = match input {
            Input::MouseMoved(place) => {
                *mouse = place;
                at(1, place)
            }
            Input::MouseButton { button: 0, is_down } => at(if is_down { 2 } else { 3 }, *mouse),
            Input::Key { code, is_down } => (if is_down { 5 } else { 6 }, [code, 0, 0, 0, 0, 0, 0, 0]),
            other => unimplemented!("no test here uses {other:?}"),
        };
        Self { kind, modifiers: 0, content }
    }
}

/// Where a movie has its function `HandleEvent`.
const HANDLE: usize = 0x118;

/// Writes down from now on which keys get to a movie.
pub fn listen_to_keys(movie: &Running) {
    /// How many functions of a movie are taken over.
    const FUNCTIONS: usize = 0x100;
    /// The function of all movies.
    static HANDLES: OnceLock<usize> = OnceLock::new();

    extern "win64" fn hear(movie: Address, event: *const Event) -> u32 {
        // SAFETY: the game gives an event, and all begin with these numbers.
        let [kind, _, code] = unsafe { *event.cast::<[u32; 3]>() };
        if matches!(kind, 5 | 6) {
            say(format!("key {code} {kind}"));
        }
        call!(HANDLES.get().copied().unwrap(), (Address, *const Event) -> u32, movie, event)
    }

    let movie = movie.address() as Address;
    let (before, table) = (get::<Address>(movie, 0), memory(FUNCTIONS * 8));
    set(table, 0, get::<[usize; FUNCTIONS]>(before, 0));
    assert_eq!(*HANDLES.get_or_init(|| get(before, HANDLE)), get::<usize>(before, HANDLE));
    set(table, HANDLE, hear as *const c_void);
    set(movie, 0, table);
}

/// Gives something to a movie itself.
pub fn hand_to_movie(movie: &Running, input: Input, mouse: &mut [f32; 2]) {
    let movie = movie.address() as Address;
    let event = Event::new(input, mouse);
    call!(get::<usize>(get(movie, 0), HANDLE), (Address, *const Event) -> u32, movie, &event);
}

/// See the module.
pub struct Theirs {
    pub menu: Address,
    pub movie: Running,
    /// What the menu is in the movie.
    root: Option<Object>,
    /// Functions of a message that has data.
    table: Address,
    mouse: [f32; 2],
}

impl Theirs {
    const MOVIE: usize = 0x40;
    /// The part of a menu that gets what the player does.
    const USER: usize = 0x10;

    /// A menu that the game has made. `root` is the path to what it is in its movie.
    pub fn new(menu: Address, root: &str) -> Self {
        extern "win64" fn data(message: Address) -> Address {
            get(message, 0x18)
        }
        let mut movie = Running::of_game(get(menu, Self::MOVIE));
        let table = get(object_with(&[(0x10, data as *const _)]), 0);
        // The manager of menus tells the movie which buttons to show.
        let root = movie.variable(root).object().expect("the menu has a root").clone();
        if movie.member(&root, "SetPlatform") != Value::Undefined {
            let platform = [u32::from(lock(&WORLD).uses_gamepad).into(), false.into()];
            movie.invoke(&root, "SetPlatform", &platform, &mut Nobody);
        }
        Self { menu, movie, root: Some(root), table, mouse: [0.0; 2] }
    }

    /// Lets a constructor make the menu. It gets the address for it and that of the message that wants it.
    pub fn made_by(constructor: usize, root: &str) -> Self {
        let menu = memory(0x1000);
        call!(constructor, (Address, Address) -> Address, menu, memory(0x20));
        Self::new(menu, root)
    }

    /// Gives a message to the menu, and says what became of it. `data` is where its data begin.
    pub fn receive(&self, kind: u32, menu: &str, data: Address) -> u32 {
        /// Where a menu has `ProcessMessage`.
        const RECEIVE: usize = 0x18;
        let message = memory(0x20);
        set(message, 0, self.table);
        set(message, 8, name(menu));
        set(message, 0x10, kind);
        set(message, 0x18, data);
        call!(get::<usize>(get(self.menu, 0), RECEIVE), (Address, Address) -> u32, self.menu, message)
    }

    /// The mouse moves, or a key for movies goes down or up. It says what became of it.
    pub fn input(&mut self, input: Input) -> u32 {
        let event = Event::new(input, &mut self.mouse);
        let data = memory(0x20);
        set(data, 0x18, &raw const event);
        self.receive(message::INPUT, "", data)
    }

    /// The player does something. It says whether the menu took it.
    pub fn act(&self, action: &str, value: f32, held: f32) -> bool {
        act_on(self.menu, action, value, held)
    }

    /// The same for a whole action.
    pub fn press(&self, action: &Action) -> bool {
        press_on(self.menu, &action.name, action.value, action.held, action.is_forbidden)
    }

    /// The player moves a stick or the mouse.
    pub fn feel(&self, hand: Hand) {
        /// `INPUT_EVENT_TYPE` for a stick, and the numbers of both.
        const STICK: u32 = 4;
        const MOUSE: usize = 0x30;
        let event = memory(0x50);
        set(event, 0x10, STICK);
        match hand {
            Hand::LeftStick(stick) => {
                set(event, 0x30, 0xb_u32);
                set(event, 0x38, [stick.x, stick.y]);
            }
            Hand::RightStick(stick) => {
                set(event, 0x30, 0xc_u32);
                set(event, 0x38, [stick.x, stick.y]);
            }
            Hand::Mouse(moved) => {
                set(event, 0x38, moved);
                return self.hear(event, MOUSE);
            }
        }
        self.hear_stick(event);
    }

    /// Data of a message that is a text.
    pub fn text(&self, text: &str) -> Address {
        const TEXT: usize = 0x20;
        let data = memory(0x30);
        set(data, TEXT, name(text));
        data
    }

    /// Gives a message with a text to the menu.
    pub fn tell(&self, menu: &str, text: &str) {
        self.receive(message::CUSTOM, menu, self.text(text));
    }

    /// The same, but the movie is asked before, as the game does it.
    pub fn offer(&mut self, action: &str, value: f32, held: f32) -> bool {
        let is_taken = self.root.clone().is_some_and(|root| {
            let arguments = [action.into(), (value != 0.0 && held == 0.0).into()];
            self.movie.member(&root, "ProcessUserEvent") != Value::Undefined
                && self.movie.invoke(&root, "ProcessUserEvent", &arguments, &mut Nobody) == Value::Bool(true)
        });
        is_taken || self.act(action, value, held)
    }

    /// The player moves a stick, which an event says.
    pub fn hear_stick(&self, event: Address) {
        const TAKE: usize = 0x20;
        self.hear(event, TAKE);
    }

    /// Gives an event to the function of the menu that is at this place.
    fn hear(&self, event: Address, take: usize) {
        const WANTS: usize = 8;
        let (user, table) = (self.menu + Self::USER, get::<usize>(self.menu, Self::USER));
        if call!(get::<usize>(table, WANTS), (Address, Address) -> bool, user, event) {
            call!(get::<usize>(table, take), (Address, Address), user, event);
        }
    }

    /// Whether the menu wants something also if the player may not do it.
    pub fn wants_forbidden(&self, action: &str) -> bool {
        const WANTS: usize = 0x70;
        let event = memory(0x40);
        set(event, 0x28, name(action));
        call!(get::<usize>(get(self.menu, 0), WANTS), (Address, Address) -> bool, self.menu, event)
    }

    /// A frame passes for the movie.
    pub fn advance(&self, seconds: f32) {
        const ADVANCE: usize = 0x20;
        call!(get::<usize>(get(self.menu, 0), ADVANCE), (Address, f32, u64), self.menu, seconds, 0);
    }

    /// The manager of menus says that the menu is open now, and that it is the one that shows its buttons.
    pub fn come_on_top(&self) {
        const ADDED: usize = 0x58;
        const SHOW_BUTTONS: usize = 0x40;
        call!(get::<usize>(get(self.menu, 0), ADDED), (Address), self.menu);
        call!(get::<usize>(get(self.menu, 0), SHOW_BUTTONS), (Address, bool), self.menu, true);
    }

    /// How the menu behaves among others, from its fields, without where it is drawn.
    pub fn behavior(&self) -> Behavior {
        const FEATURES: [(u32, Features); 12] = [
            (0x1, Features::PAUSES),
            (0x8, Features::NAVIGATES),
            (0x20, Features::FREEZES_WORLD),
            (0x100, Features::IS_UPDATED),
            (0x400, Features::CURSOR_WITHOUT_GAMEPAD),
            (0x2000, Features::SHOWS_ITEMS),
            (0x1_0000, Features::DRAWS_CURSOR),
            (0x4_0000, Features::HAS_BUTTONS),
            (0x20_0000, Features::SHOWN_UNDER_PAUSE),
            (0x40_0000, Features::BLURS_WORLD),
            (0x100_0000, Features::KEEPS_PICTURE),
            (0x800_0000, Features::WALKING_IS_DIRECTION),
        ];
        const ON_MODEL: u32 = 0x8000;
        const IS_OPEN: u32 = 0x40;
        /// It was also shown on a phone.
        const ON_PHONE: u32 = 0x80_0000;
        const NO_KEYS: u32 = 0x22;

        let (flags, keys): (u32, u32) = (get(self.menu, 0x58), get(self.menu, 0x68));
        let known = FEATURES.iter().fold(ON_MODEL | IS_OPEN | ON_PHONE, |known, (bit, _)| known | bit);
        assert_eq!(flags & !known, 0, "flags of the menu");
        assert_ne!(flags & ON_MODEL, 0);
        Behavior {
            depth: match get::<u8>(self.menu, 0x64) {
                6 => Depth::Standard,
                9 => Depth::Terminal,
                other => panic!("depth {other}"),
            },
            features: FEATURES.into_iter().filter(|(bit, _)| flags & bit != 0).map(|(_, feature)| feature).collect(),
            keys: (keys != NO_KEYS).then(|| Context::ALL[keys as usize]),
            surface: Surface::Screen,
            is_hidden: false,
        }
    }

    /// Lets go of the menu, which closes its movie for the game.
    pub fn close(self) {
        call!(get::<usize>(get(self.menu, 0), 0), (Address, u32) -> Address, self.menu, 0);
    }
}

/// The same for a menu that may have no movie.
pub fn act_on(menu: Address, action: &str, value: f32, held: f32) -> bool {
    press_on(menu, action, value, held, false)
}

fn press_on(menu: Address, action: &str, value: f32, held: f32, is_forbidden: bool) -> bool {
    /// The functions of `ButtonEvent`.
    const BUTTON: usize = 0x1_42d1_e238;
    const WANTS: usize = 8;
    const TAKE: usize = 0x40;
    const TAKEN: u32 = 2;

    let event = memory(0x40);
    set(event, 0, BUTTON);
    set(event, 0x28, name(action));
    set(event, 0x34, is_forbidden);
    set(event, 0x38, [value, held]);
    let (user, table) = (menu + Theirs::USER, get::<usize>(menu, Theirs::USER));
    if call!(get::<usize>(table, WANTS), (Address, Address) -> bool, user, event) {
        call!(get::<usize>(table, TAKE), (Address, Address), user, event);
    }
    get::<u32>(event, 0x24) == TAKEN
}

/// Lets time pass for the game.
pub fn pass(milliseconds: u64) {
    set(global::NOW, 0, get::<u64>(global::NOW, 0) + milliseconds);
    for seconds in global::SECONDS {
        set(seconds, 0, milliseconds as f32 / 1000.0);
    }
}
