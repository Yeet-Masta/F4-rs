//! `f4_ui::stack` and `f4_ui::cursor` against the game's own `UI`, `IMenu` and `MenuCursor`.
//!
//! The menus are made up. In the game they are its own `IMenu`, which only takes messages from here. Both sides get the
//! same messages, and [`World::answer`] says the same for both what a menu does with the one that it gets. Nobody here
//! has a movie, except for the tests of what the game calls in one: there, calls into Scaleform end here.

use std::{
    cell::RefCell,
    ffi::{CString, c_char, c_void},
    ptr, slice,
};

use f4_core::{name::Name, random::Random};
use f4_oracle::game::{Game, game, text};
use f4_platform::input::controls::Context;
use f4_ui::{
    Depth, Features, Menu, MenuKind, Menus, Reaction,
    cursor::{Cursor, CursorMenu, Margins},
    menu::{Action, Reach, Surface},
    movie::{Calls, Input, Movie, Object, Value},
    stack::{
        Change, Player, Stack, Surroundings,
        idle::{Activity, Idle},
    },
};
use f4_world::{Message, MessageKind, Payload};
use proptest::prelude::*;

type Address = *mut c_void;

/// Calls the game's function at an address.
///
/// It is `unsafe` in the same way as what it calls: the signature has to be right, and so have the arguments.
macro_rules! call {
    ($game:expr, $address:expr, ($($type:ty),*) $(-> $result:ty)?, $($argument:expr),* $(,)?) => {{
        let game: &Game = &$game;
        // SAFETY: the signatures in this file are those of the decompilation, and were compared with the machine code.
        // Objects are alive: the tests hold what they give to the game.
        unsafe { game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    }};
}

/// Where the game keeps the address of its queue of messages.
const QUEUE: usize = 0x1_458d_0ac8;
/// Where the game keeps the address of its `UI`.
const STACK: usize = 0x1_458d_0898;
/// Where the game keeps the addresses of two sources of events, which are never called here.
const SOURCES: [usize; 2] = [0x1_45ad_c510, 0x1_45a6_00f8];

/// The names of the menus, in the order in which they are registered.
const MENUS: [&str; 9] = [
    "HUDMenu",
    "CursorMenu",
    "PauseMenu",
    "ButtonBarMenu",
    "FirstMenu",
    "SecondMenu",
    "ThirdMenu",
    "FourthMenu",
    "FifthMenu",
];
const CURSOR: usize = 1;
const PAUSE: usize = 2;
/// A name that no menu has.
const UNKNOWN: &str = "UnknownMenu";
/// The thing in space that some menus are drawn on.
const MODEL: &str = "ModelForMenus";

/// The bits of the game for each feature.
const FEATURES: [(u32, Features); 20] = [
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
    (0x100_0000, Features::KEEPS_PICTURE),
    (0x800_0000, Features::WALKING_IS_DIRECTION),
];
/// One more, which goes together with [`Features::LEFT_OUT_OF_PICTURE`].
const LEFT_OUT: u32 = 0x200_0000;
/// Says that a menu is drawn on a [`MODEL`].
const ON_MODEL: u32 = 0x8000;
/// Says that a menu is open.
const IS_OPEN: u32 = 0x40;
/// What a menu can change while it is open, as the game does not count it.
const FREE: u32 = 0x2 | 0x4 | 0x10 | 0x100 | 0x200 | 0x4000 | 0x1_0000 | 0x10_0000 | 0x20_0000 | LEFT_OUT;

/// The game's numbers of depths, in our order. It has one more for videos, which no menu uses.
const DEPTHS: [(u8, Depth); 19] = [
    (1, Depth::UnderHud),
    (2, Depth::Book),
    (3, Depth::Scope),
    (5, Depth::Hud),
    (6, Depth::Standard),
    (7, Depth::StandardModel),
    (8, Depth::Pipboy),
    (9, Depth::Terminal),
    (10, Depth::GameMessage),
    (11, Depth::Pause),
    (12, Depth::Fader),
    (13, Depth::LoadingModel),
    (14, Depth::Loading),
    (15, Depth::Message),
    (16, Depth::ButtonBar),
    (17, Depth::AboveButtonBar),
    (18, Depth::Debug),
    (19, Depth::Console),
    (20, Depth::Cursor),
];

fn features(flags: u32) -> Features {
    let left_out = (LEFT_OUT, Features::LEFT_OUT_OF_PICTURE);
    let all = FEATURES.into_iter().chain([left_out]);
    all.filter(|(bit, _)| flags & bit != 0).map(|(_, feature)| feature).collect()
}

fn number_of(kind: MessageKind) -> u32 {
    match kind {
        MessageKind::Update => 0,
        MessageKind::Show => 1,
        MessageKind::ShowAgain => 2,
        MessageKind::Hide => 3,
        MessageKind::ForceHide => 4,
        MessageKind::Custom => 6,
        MessageKind::InventoryUpdate => 7,
        MessageKind::InputDeviceChanged => 11,
    }
}
/// The number of a message with something for a movie.
const INPUT: u32 = 5;

/// A menu as it is when it is made.
#[derive(Clone, Copy, Debug)]
struct Plan {
    flags: u32,
    depth: usize,
    keys: Option<Context>,
}

/// What a menu does when it gets a message.
#[derive(Clone, Copy, Debug)]
struct Answer {
    /// The game's number for it.
    reaction: u32,
    /// Features that it changes.
    flips: u32,
    depth: Option<usize>,
    hides: Option<bool>,
    pauses: Option<bool>,
    sends: Option<(usize, MessageKind)>,
}

/// What menus do, and what happened. Each side has its own.
#[derive(Clone, Debug, Default)]
struct World {
    seed: u64,
    plans: Vec<Plan>,
    /// How often each menu was asked.
    asked: [u64; MENUS.len()],
    /// Whether menus may change their depth.
    moves: bool,
    /// Whether menus answer each message with a new one for themselves.
    chatters: bool,
    log: Vec<String>,
    uses_gamepad: bool,
    knows_cursor: bool,
    keys: Vec<Context>,
}

impl World {
    /// What a menu does with its next message.
    fn answer(&mut self, menu: usize) -> Answer {
        self.asked[menu] += 1;
        if self.chatters {
            let sends = Some((menu, MessageKind::Custom));
            return Answer { reaction: 0, flips: 0, depth: None, hides: None, pauses: None, sends };
        }
        let mut random = Random::new((self.seed ^ self.asked[menu] << 8 ^ menu as u64).wrapping_mul(0x9e37) as u32);
        let mut is = |one_in: u32| random.below(one_in) == 0;
        let reaction = if is(3) {
            0
        } else if is(4) {
            1
        } else {
            2
        };
        let flips = if is(6) { FREE & !(is(2) as u32 * 0x204) } else { 0 };
        let pauses = is(8).then(|| is(2));
        let hides = is(8).then(|| is(2));
        let sends = is(4);
        // The mouse always stays above all others.
        let goes = self.moves && is(5) && menu != CURSOR;
        let flips = flips & random.below(1 << 28);
        let sends = sends.then(|| (random.below(MENUS.len() as u32) as usize, any_kind(&mut random)));
        let depth = goes.then(|| random.below(DEPTHS.len() as u32) as usize);
        Answer { reaction, flips, depth, hides, pauses, sends }
    }

    /// Whether a menu takes a key that went up.
    fn takes_key(&mut self, menu: usize, key: &str) -> bool {
        let takes = self.answer(menu).reaction == 0;
        self.log.push(format!("{} hears {key} and takes it: {takes}", MENUS[menu]));
        takes
    }

    fn got(&mut self, menu: usize, message: &str, kind: u32, what: &dyn std::fmt::Debug) {
        self.log.push(format!("{} gets {kind} for {message}: {what:?}", MENUS[menu]));
    }
}

fn any_kind(random: &mut Random) -> MessageKind {
    const KINDS: [MessageKind; 10] = [
        MessageKind::Show,
        MessageKind::Show,
        MessageKind::Show,
        MessageKind::Hide,
        MessageKind::Hide,
        MessageKind::ForceHide,
        MessageKind::Update,
        MessageKind::InventoryUpdate,
        MessageKind::InputDeviceChanged,
        MessageKind::Custom,
    ];
    KINDS[random.below(KINDS.len() as u32) as usize]
}

fn index_of(name: &str) -> usize {
    MENUS.iter().position(|menu| menu.eq_ignore_ascii_case(name)).expect("a menu of this test")
}

// Our side.

#[derive(Debug, Default)]
struct Engine {
    world: World,
    messages: Vec<Message>,
}

impl Surroundings for Engine {
    fn messages(&mut self) -> &mut Vec<Message> {
        &mut self.messages
    }

    fn add_keys(&mut self, context: Context) {
        self.world.log.push(format!("keys {context:?}"));
        self.world.keys.push(context);
    }

    fn remove_keys(&mut self, context: Context) -> bool {
        self.world.log.push(format!("no keys {context:?}"));
        let place = self.world.keys.iter().rposition(|other| *other == context);
        place.map(|place| self.world.keys.remove(place)).is_some()
    }

    fn has_button_for(&self, action: Name) -> bool {
        assert_eq!(action, Name::new("Cursor"));
        self.world.knows_cursor
    }

    fn uses_gamepad(&self) -> bool {
        self.world.uses_gamepad
    }

    fn tell(&mut self, change: Change) {
        self.world.log.push(match change {
            Change::Toggled(toggled) => format!("toggled {} {}", toggled.menu, toggled.is_open),
            Change::Pausing { menu, is_pausing } => format!("pausing {menu} {is_pausing}"),
            Change::Paused { menu, is_paused } => format!("paused {menu} {is_paused}"),
            Change::Blurred(is_blurred) => format!("blurred {is_blurred}"),
        });
    }
}

struct Ours(usize);

impl Ours {
    fn work(&self, reach: &mut Reach<'_, Engine>) -> Reaction {
        let answer = reach.engine.world.answer(self.0);
        reach.behavior.features.toggle(features(answer.flips));
        if let Some(depth) = answer.depth {
            reach.behavior.depth = DEPTHS[depth].1;
        }
        if let Some(hides) = answer.hides {
            reach.behavior.is_hidden = hides;
        }
        if let Some((menu, kind)) = answer.sends {
            reach.engine.messages.push(Message { menu: Name::new(MENUS[menu]), kind, payload: Payload::None });
        }
        if let Some(pauses) = answer.pauses {
            reach.behavior.features.set(Features::PAUSES, pauses);
        }
        [Reaction::Handled, Reaction::Refused, Reaction::PassOn][answer.reaction as usize]
    }
}

impl Menu<Engine> for Ours {
    fn call(&mut self, _: &str, _: &[Value], _: &mut Reach<'_, Engine>) -> Value {
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, Engine>) -> Reaction {
        let kind = number_of(message.kind);
        reach.engine.world.got(self.0, &message.menu, kind, &message.payload);
        self.work(reach)
    }

    fn point(&mut self, input: Input, reach: &mut Reach<'_, Engine>) -> Reaction {
        let Input::MouseMoved(place) = input else { panic!("only the mouse moves here") };
        reach.engine.world.got(self.0, "TopMenu", INPUT, &place);
        self.work(reach)
    }

    fn act(&mut self, action: &Action, reach: &mut Reach<'_, Engine>) -> bool {
        action.is_released() && reach.engine.world.takes_key(self.0, &action.name)
    }

    fn update(&mut self, _: f32, reach: &mut Reach<'_, Engine>) {
        reach.engine.world.log.push(format!("{} goes on", MENUS[self.0]));
    }
}

/// A movie that has nothing.
struct Nothing;

impl Movie for Nothing {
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
    fn advance(&mut self, _: f32, _: &mut dyn Calls) {}
    fn resize(&mut self, _: [u32; 2]) {}
}

struct NoMovies;

impl Player for NoMovies {
    fn open(&mut self, _: &str) -> Option<Box<dyn Movie>> {
        Some(Box::new(Nothing))
    }
}

// The game's side.

/// Everything that the game's code finds here while it runs. It runs in the thread that asks it.
#[derive(Default)]
struct Outside {
    world: World,
    /// Where each menu is, or 0.
    menus: [usize; MENUS.len()],
    /// What each menu's bar with buttons was told last.
    bars: [bool; MENUS.len()],
    functions: Vec<usize>,
    surfaces: [usize; 1],
    /// Stands for `UIBlurManager`, whose sink this is.
    blur: [usize; 8],
    /// What the game did in a movie.
    movie: Vec<String>,
    /// Members that the movie has.
    members: Vec<&'static str>,
    /// Whether the movie wants keys.
    takes_keys: bool,
}

thread_local! {
    static OUTSIDE: RefCell<Outside> = RefCell::default();
}

fn outside<R>(action: impl FnOnce(&mut Outside) -> R) -> R {
    OUTSIDE.with_borrow_mut(action)
}

/// Reads a field of an object of the game.
///
/// # Safety
///
/// There must be one of this type.
unsafe fn field<T: Copy>(object: usize, offset: usize) -> T {
    // SAFETY: the caller vouches for it.
    unsafe { ((object + offset) as *const T).read_unaligned() }
}

/// Changes a field of an object of the game.
///
/// # Safety
///
/// There must be one of this type, and nobody may refer to it.
unsafe fn set_field<T>(object: usize, offset: usize, value: T) {
    // SAFETY: the caller vouches for it.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

/// The text of the `BSFixedString` at an address, for functions that the game calls.
///
/// # Safety
///
/// There must be one.
unsafe fn name_at(address: usize) -> String {
    type Read = unsafe extern "win64" fn(usize) -> *const u8;
    // SAFETY: `BSFixedString::QString` has this signature, and the game is loaded, as it calls this.
    unsafe {
        let chars = std::mem::transmute::<usize, Read>(0x1_41b4_1fe0)(address);
        if chars.is_null() { String::new() } else { text(chars) }
    }
}

/// Makes a `BSFixedString`, which is never freed.
fn fixed(game: &Game, text: &str) -> usize {
    let text = CString::new(text).expect("no zero bytes");
    let mut made = 0;
    call!(game, 0x1_41b4_1d40, (*mut usize, *const c_char) -> Address, &mut made, text.as_ptr());
    made
}

/// What the game calls instead of its own functions, as what these need is not there.
mod instead {
    use super::*;

    pub unsafe extern "win64" fn nothing() -> usize {
        0
    }

    pub unsafe extern "win64" fn add_keys(_: Address, context: u32) {
        let context = Context::ALL[context as usize];
        outside(|outside| {
            outside.world.log.push(format!("keys {context:?}"));
            outside.world.keys.push(context);
        });
    }

    pub unsafe extern "win64" fn remove_keys(_: Address, context: u32) -> bool {
        let context = Context::ALL[context as usize];
        outside(|outside| {
            let world = &mut outside.world;
            world.log.push(format!("no keys {context:?}"));
            let place = world.keys.iter().rposition(|other| *other == context);
            place.map(|place| world.keys.remove(place)).is_some()
        })
    }

    pub unsafe extern "win64" fn has_button(_: Address, _: Address) -> bool {
        outside(|outside| outside.world.knows_cursor)
    }

    pub unsafe extern "win64" fn uses_gamepad(_: Address) -> bool {
        outside(|outside| outside.world.uses_gamepad)
    }

    /// Notes an event, which is a name and whether something is so.
    unsafe fn note(what: &str, event: usize) {
        // SAFETY: all three events look like this.
        let (name, is_so) = unsafe { (name_at(event), field::<bool>(event, 8)) };
        outside(|outside| outside.world.log.push(format!("{what} {name} {is_so}")));
    }

    pub unsafe extern "win64" fn toggled(_: Address, event: usize) {
        // SAFETY: the game gives its event.
        unsafe { note("toggled", event) };
    }

    pub unsafe extern "win64" fn pausing(_: Address, event: usize) {
        // SAFETY: the game gives its event.
        unsafe { note("pausing", event) };
    }

    pub unsafe extern "win64" fn paused(_: Address, event: usize) {
        // SAFETY: the game gives its event.
        unsafe { note("paused", event) };
    }

    /// Hands the event to the game's own manager for this, which is all that listens in the game.
    pub unsafe extern "win64" fn blur(_: Address, event: usize) {
        type Process = unsafe extern "win64" fn(usize, usize, usize) -> u32;
        let manager = outside(|outside| outside.blur.as_mut_ptr() as usize);
        // SAFETY: the signature of `UIBlurManager::ProcessEvent`. It uses two fields, for which there is room.
        unsafe { std::mem::transmute::<usize, Process>(0x1_412b_8390)(manager, event, 0) };
    }

    pub unsafe extern "win64" fn start_effect(_: Address, _: f32, _: Address) -> usize {
        outside(|outside| outside.world.log.push("blurred true".into()));
        0
    }

    pub unsafe extern "win64" fn stop_effect(_: Address) {
        outside(|outside| outside.world.log.push("blurred false".into()));
    }

    /// `ButtonHintBar::SetIsTopButtonBar`. Each menu stands for its own bar.
    pub unsafe extern "win64" fn show_buttons(bar: usize, is_shown: bool) {
        outside(|outside| {
            let menu = outside.menus.iter().position(|menu| *menu == bar);
            if let Some(menu) = menu {
                outside.bars[menu] = is_shown;
            }
        });
    }
}

/// The functions of a made-up menu.
mod theirs {
    use super::*;

    pub unsafe extern "win64" fn each_frame() {
        outside(|outside| outside.world.log.push("each frame".into()));
    }

    /// Makes the menu that a message names.
    pub unsafe extern "win64" fn create(message: usize) -> usize {
        // SAFETY: a message has the name there.
        let name = unsafe { name_at(message + 8) };
        let index = index_of(&name);
        let (plan, functions, uses_gamepad, model) = outside(|outside| {
            let functions = outside.functions.as_ptr() as usize + 8;
            (outside.world.plans[index], functions, outside.world.uses_gamepad, outside.surfaces[0])
        });
        let menu = Box::leak(Box::new([0_u64; 0x40])).as_mut_ptr() as usize;
        // SAFETY: the signature of the constructor of `IMenu`, and there is more room than it needs. Then the fields are
        // changed that menus of the game set after it.
        unsafe {
            std::mem::transmute::<usize, unsafe extern "win64" fn(usize) -> usize>(0x1_4210_ecf0)(menu);
            set_field(menu, 0, functions);
            set_field(menu, 0x90, menu);
            let has_cursor = plan.flags & 0x400 != 0 && !uses_gamepad;
            set_field(menu, 0x58, if has_cursor { plan.flags | 4 } else { plan.flags });
            set_field(menu, 0x64, DEPTHS[plan.depth].0);
            set_field(menu, 0x68, plan.keys.map_or(0x22, |keys| keys as u32));
            if plan.flags & ON_MODEL != 0 {
                set_field(menu, 0x48, model);
            }
        }
        outside(|outside| {
            outside.menus[index] = menu;
            outside.bars[index] = false;
        });
        menu
    }

    pub unsafe extern "win64" fn delete(menu: usize, _: u32) -> usize {
        outside(|outside| {
            let index = outside.menus.iter().position(|other| *other == menu).expect("a menu that was made");
            outside.menus[index] = 0;
        });
        menu
    }

    /// What belongs to a message, as we have it.
    unsafe fn payload(message: usize) -> Payload {
        /// The functions of `BSUIMessageData`.
        const WITH_DATA: usize = 0x1_42d2_13b8;
        // SAFETY: the fields of `BSUIMessageData`, if it is one.
        unsafe {
            if field::<usize>(message, 0) != WITH_DATA {
                return Payload::None;
            }
            let (name, flags) = (name_at(message + 0x20), field::<u32>(message, 0x28));
            match (name.as_str(), flags & 0x1_0000 != 0, flags & ON_MODEL != 0) {
                ("ClosingAllMenus", ..) => Payload::Text(name.into()),
                (_, false, _) => Payload::None,
                (_, true, false) => Payload::Bool(false),
                (_, true, true) => Payload::Named(Name::new(&name), Box::new(Payload::Bool(true))),
            }
        }
    }

    pub unsafe extern "win64" fn receive(menu: usize, message: usize) -> u32 {
        // SAFETY: the game gives a message, and events of the mouse have their place there.
        let (name, kind, payload) = unsafe { (name_at(message + 8), field::<u32>(message, 0x10), payload(message)) };
        // SAFETY: as above.
        let place = (kind == INPUT).then(|| unsafe { field::<[f32; 2]>(field(message, 0x18), 8) });
        let answer = outside(|outside| {
            let index = outside.menus.iter().position(|other| *other == menu).expect("a menu that was made");
            match place {
                Some(place) => outside.world.got(index, &name, kind, &place),
                None => outside.world.got(index, &name, kind, &payload),
            }
            outside.world.answer(index)
        });
        // SAFETY: the signatures of `UIMessageQueue::AddMessage`, `UI::UpdateMenuMode`, `IMenu::SetMenuCanBeVisible` and
        // `IMenu::RefreshPlatform`, with the game's own objects.
        unsafe {
            let own_name = menu + 0x50;
            set_field(menu, 0x58, field::<u32>(menu, 0x58) ^ answer.flips);
            if let Some(depth) = answer.depth {
                set_field(menu, 0x64, DEPTHS[depth].0);
            }
            if let Some(hides) = answer.hides {
                let set: unsafe extern "win64" fn(usize, bool) = std::mem::transmute(0x1_4210_f6c0_usize);
                set(menu, !hides);
            }
            if let Some((target, kind)) = answer.sends {
                let make: unsafe extern "win64" fn(*mut usize, *const c_char) -> Address =
                    std::mem::transmute(0x1_41b4_1d40_usize);
                let (mut target_name, text) = (0, CString::new(MENUS[target]).expect("no zero bytes"));
                make(&mut target_name, text.as_ptr());
                let add: unsafe extern "win64" fn(usize, *const usize, u32) = std::mem::transmute(0x1_4204_cb90_usize);
                add(field(QUEUE, 0), &target_name, number_of(kind));
            }
            if let Some(pauses) = answer.pauses {
                let flags: u32 = field(menu, 0x58);
                if flags & IS_OPEN == 0 {
                    set_field(menu, 0x58, flags & !1 | u32::from(pauses));
                } else {
                    let update: unsafe extern "win64" fn(usize, usize, bool) = std::mem::transmute(0x1_4204_40d0_usize);
                    update(field(STACK, 0), own_name, pauses);
                }
            }
            if kind == number_of(MessageKind::InputDeviceChanged) {
                let refresh: unsafe extern "win64" fn(usize) = std::mem::transmute(0x1_4210_ef40_usize);
                refresh(menu);
            }
        }
        answer.reaction
    }

    /// `IMenu::OnButtonEventRelease`.
    pub unsafe extern "win64" fn release(menu: usize, name: usize) -> bool {
        // SAFETY: the game gives a name.
        let name = unsafe { name_at(name) };
        outside(|outside| {
            let index = outside.menus.iter().position(|other| *other == menu).expect("a menu that was made");
            outside.world.takes_key(index, &name)
        })
    }

    pub unsafe extern "win64" fn advance(menu: usize, _: f32, _: u64) {
        const HAS_BEGUN: usize = 0x63;
        // SAFETY: the game gives one of its menus.
        unsafe { set_field(menu, HAS_BEGUN, true) };
        outside(|outside| {
            let index = outside.menus.iter().position(|other| *other == menu).expect("a menu that was made");
            outside.world.log.push(format!("{} goes on", MENUS[index]));
        });
    }
}

/// The game with its own `UI`, which is empty.
struct Theirs<'a> {
    game: &'a Game,
    stack: Box<[u64; 0x60]>,
    names: [usize; MENUS.len()],
    top: usize,
}

/// Functions that the game calls, and what it finds in their place.
fn replacements() -> [(usize, *const c_void); 14] {
    [
        (0x1_41b2_85a0, instead::add_keys as *const c_void),
        (0x1_41b2_8690, instead::remove_keys as *const c_void),
        (0x1_41b2_87d0, instead::has_button as *const c_void),
        (0x1_41b2_bf40, instead::uses_gamepad as *const c_void),
        (0x1_41b2_bf70, instead::uses_gamepad as *const c_void),
        (0x1_4204_99f0, instead::toggled as *const c_void),
        (0x1_4204_96f0, instead::pausing as *const c_void),
        (0x1_4204_93f0, instead::paused as *const c_void),
        (0x1_4204_8df0, instead::blur as *const c_void),
        (0x1_4204_90f0, instead::nothing as *const c_void),
        (0x1_4039_6840, instead::start_effect as *const c_void),
        (0x1_4039_6c50, instead::stop_effect as *const c_void),
        (0x1_40a0_1510, instead::show_buttons as *const c_void),
        // `GFx::Movie::Release`, as there are no movies.
        (0x1_4210_7210, instead::nothing as *const c_void),
    ]
}

/// Lets the game work with the [replaced functions](replacements).
fn with_replaced<R>(action: impl FnOnce(&Game) -> R) -> R {
    with_these_replaced(&replacements(), action)
}

/// Lets the game work with other functions in the place of its own.
fn with_these_replaced<R>(functions: &[(usize, *const c_void)], action: impl FnOnce(&Game) -> R) -> R {
    fn replace<R>(game: &mut Game, rest: &[(usize, *const c_void)], action: impl FnOnce(&Game) -> R) -> R {
        let Some(((address, function), rest)) = rest.split_first() else { return action(game) };
        let game: *mut Game = game;
        // SAFETY: the signatures fit. Only the start of other functions is replaced meanwhile, through the same game,
        // which nobody else has.
        unsafe { (*game).with_replaced(*address, *function, |_| replace_boxed(&mut *game, rest, Box::new(action))) }
    }
    /// Ends the recursion of types, which would have no end with a closure in each step.
    fn replace_boxed<'a, R>(
        game: &mut Game,
        rest: &[(usize, *const c_void)],
        action: Box<dyn FnOnce(&Game) -> R + 'a>,
    ) -> R {
        replace(game, rest, action)
    }

    OUTSIDE.set(Outside::default());
    replace(&mut game(), functions, action)
}

impl<'a> Theirs<'a> {
    fn new(game: &'a Game, world: World) -> Self {
        /// The functions of `IMenu`, with the information about the type in front of them.
        const FUNCTIONS: usize = 0x1_42eb_4bf0;
        const NUMBER: usize = 20;

        // SAFETY: the table is in the image.
        let mut functions = unsafe { slice::from_raw_parts(FUNCTIONS as *const usize, NUMBER) }.to_vec();
        functions[1] = theirs::delete as *const () as usize;
        functions[4] = theirs::receive as *const () as usize;
        functions[5] = theirs::advance as *const () as usize;
        functions[16] = theirs::release as *const () as usize;
        functions[9] = 0x1_40b3_2a50; // `GameMenuBase::SetIsTopButtonBar`
        functions[11] = 0x1_40b3_2ac0; // `GameMenuBase::OnMenuDisplayStateChanged`
        outside(|outside| {
            outside.world = world;
            outside.functions = functions;
            outside.surfaces = [fixed(game, MODEL)];
        });

        // SAFETY: global variables of the game. The sources are only handed to functions that are replaced.
        unsafe {
            for source in SOURCES {
                set_field(source, 0, source);
            }
        }
        call!(game, 0x1_40d4_e390, (),);
        // The queue could have messages from another test.
        // SAFETY: a global variable of the game, which its constructor sets again if it is empty.
        unsafe { set_field(QUEUE, 0, 0_usize) };
        let mut stack = Box::new([0; 0x60]);
        call!(game, 0x1_4204_19c0, (*mut u64) -> Address, stack.as_mut_ptr());

        let theirs = Self { game, stack, names: MENUS.map(|name| fixed(game, name)), top: fixed(game, "TopMenu") };
        for (index, name) in MENUS.iter().enumerate() {
            let name = CString::new(*name).expect("no zero bytes");
            let each_frame = if index == PAUSE { theirs::each_frame as *const () } else { ptr::null() };
            let create = theirs::create as *const ();
            type Function = *const ();
            let stack = theirs.address();
            call!(
                game,
                0x1_4204_3cf0,
                (usize, *const c_char, Function, Function),
                stack,
                name.as_ptr(),
                create,
                each_frame
            );
        }
        theirs
    }

    fn address(&self) -> usize {
        self.stack.as_ptr() as usize
    }

    fn get<T: Copy>(&self, offset: usize) -> T {
        // SAFETY: the offsets are those of fields of `UI`, which is as large.
        unsafe { field(self.address(), offset) }
    }

    fn send(&self, menu: usize, kind: u32) {
        // SAFETY: a global variable of the game, which has a queue.
        let queue: usize = unsafe { field(QUEUE, 0) };
        call!(self.game, 0x1_4204_cb90, (usize, *const usize, u32), queue, &menu, kind);
    }

    /// Asks a function of `UI` that has no other arguments.
    fn ask(&self, function: usize) -> bool {
        call!(self.game, function, (usize) -> bool, self.address())
    }

    /// The names of the open menus, the lowest first.
    fn open(&self) -> Vec<String> {
        let (items, number): (usize, u32) = (self.get(0x190), self.get(0x1a0));
        // SAFETY: the list has so many addresses of menus, and each menu has its name there.
        (0..number as usize).map(|place| unsafe { name_at(field::<usize>(items, place * 8) + 0x50) }).collect()
    }

    /// The messages that wait, which begin at these addresses.
    fn waiting(&self) -> Vec<usize> {
        const IS_INSIDE: u32 = 1 << 31;
        // SAFETY: the fields of the game's queue: a list that has room for a few messages inside.
        unsafe {
            let queue: usize = field(QUEUE, 0);
            let is_inside = field::<u32>(queue, 8) & IS_INSIDE != 0;
            let items = if is_inside { queue + 0x10 } else { field(queue, 0x10) };
            (0..field::<u32>(queue, 0x210) as usize).map(|place| field(items, place * 8)).collect()
        }
    }

    /// Forgets the messages from `first` on.
    fn forget(&self, first: usize) {
        // SAFETY: as above. The messages are never freed.
        unsafe { set_field(field::<usize>(QUEUE, 0), 0x210, first as u32) };
    }

    /// Whether a menu is drawn for this reason: 2 stands for the screen, and 4 for a model with this name.
    fn is_drawn(&self, menu: usize, reason: u32, model: usize) -> bool {
        const IS_VISIBLE: usize = 0x248;
        let passes = call!(self.game, 0x1_4210_f310, (usize, u32, *const usize) -> bool, menu, reason, &model);
        passes && call!(self.game, 0x1_4210_f680, (usize) -> bool, menu) && self.get::<bool>(IS_VISIBLE)
    }
}

/// Gives a `ButtonEvent` to the game, and says whether that stopped it.
fn with_event(name: usize, value: f32, held: f32, give: impl FnOnce(usize)) -> bool {
    /// The functions of `ButtonEvent`.
    const FUNCTIONS: usize = 0x1_42d1_e238;
    const STOPPED: u32 = 2;

    let mut event = [0_usize; 8];
    event[0] = FUNCTIONS;
    event[0x28 / 8] = name;
    let event = event.as_mut_ptr() as usize;
    // SAFETY: fields of `ButtonEvent`.
    unsafe { set_field(event, 0x38, [value, held]) };
    give(event);
    // SAFETY: as above.
    unsafe { field::<u32>(event, 0x24) == STOPPED }
}

/// Both sides with the same menus.
struct Pair<'a> {
    theirs: Theirs<'a>,
    stack: Stack<Engine>,
    menus: Menus<Engine>,
    engine: Engine,
}

impl<'a> Pair<'a> {
    fn new(game: &'a Game, world: World) -> Self {
        let mut menus = Menus::default();
        for (index, name) in MENUS.iter().enumerate() {
            let Plan { flags, depth, keys } = world.plans[index];
            let no_functions: [&str; 0] = [];
            let open = move |_: &mut Engine| Box::new(Ours(index)) as Box<dyn Menu<Engine>>;
            let mut kind = MenuKind::new("", "root", DEPTHS[depth].1, features(flags), no_functions, open);
            kind.behavior.keys = keys;
            if flags & ON_MODEL != 0 {
                kind.behavior.surface = Surface::Model(Name::new(MODEL));
            }
            if index == PAUSE {
                kind.each_frame = Some(Box::new(|engine| engine.world.log.push("each frame".into())));
            }
            menus.add(Name::new(name), kind);
        }
        let engine = Engine { world: world.clone(), messages: Vec::new() };
        Self { theirs: Theirs::new(game, world), stack: Stack::default(), menus, engine }
    }

    fn send(&mut self, menu: &str, kind: MessageKind) {
        let name = if menu == "TopMenu" { self.theirs.top } else { fixed(self.theirs.game, menu) };
        self.theirs.send(name, number_of(kind));
        self.engine.messages.push(Message { menu: Name::new(menu), kind, payload: Payload::None });
    }

    /// Lets a key go up or down.
    fn press(&mut self, key: &str, value: f32, held: f32) {
        let name = fixed(self.theirs.game, key);
        let theirs = with_event(name, value, held, |event| {
            call!(self.theirs.game, 0x1_4204_49c0, (usize, usize), self.theirs.address(), event);
        });
        let action = Action { name: Name::new(key), value, held, is_forbidden: false };
        assert_eq!(self.stack.act(&action, &self.menus, &mut self.engine), theirs);
        self.compare();
    }

    /// Moves the mouse for the movies.
    fn point(&mut self, place: [f32; 2]) {
        let event = Box::leak(Box::new([0.0_f32, 0.0, place[0], place[1], 0.0, 0.0, 0.0, 0.0]));
        let event = event.as_ptr();
        call!(self.theirs.game, 0x1_4204_fd90, (*const usize, *const f32), &self.theirs.top, event);
        self.stack.input(Input::MouseMoved(place), &mut self.engine);
    }

    /// Closes everything. The game asks its menus in an order of its own, so the messages are compared as a set.
    fn close_all(&mut self) {
        let before = self.theirs.waiting().len();
        call!(self.theirs.game, 0x1_4204_3f30, (usize), self.theirs.address());
        let messages = self.theirs.waiting().split_off(before);
        self.theirs.forget(before);
        // SAFETY: all of these are messages with data.
        let describe =
            |message: usize| unsafe { (name_at(message + 8), field::<u32>(message, 0x10), name_at(message + 0x20)) };
        let mut theirs: Vec<_> = messages.into_iter().map(describe).collect();
        theirs.sort();

        let before = self.engine.messages.len();
        self.stack.close_all(&self.menus, &mut self.engine);
        let new = &self.engine.messages[before..];
        let mut ours: Vec<_> = new
            .iter()
            .map(|message| {
                let Payload::Text(text) = &message.payload else { panic!("a reason") };
                (message.menu.to_string(), number_of(message.kind), text.to_string())
            })
            .collect();
        for (name, kind, reason) in &ours {
            let (name, reason) = (fixed(self.theirs.game, name), fixed(self.theirs.game, reason));
            call!(self.theirs.game, 0x1_4204_f6a0, (*const usize, u32, *const usize), &name, *kind, &reason);
        }
        ours.sort();
        assert_eq!(ours, theirs);
        assert!(self.stack.is_closing_all() && self.theirs.get::<bool>(0x249));
    }

    fn process(&mut self) {
        call!(self.theirs.game, 0x1_4204_2430, (usize), self.theirs.address());
        self.stack.process(&self.menus, &mut NoMovies, &mut self.engine);
        self.compare();
    }

    fn advance(&mut self) {
        call!(self.theirs.game, 0x1_4204_3530, (usize), self.theirs.address());
        self.stack.advance(0.1, &self.menus, &mut self.engine);
        self.compare();
    }

    fn let_go(&mut self) {
        call!(self.theirs.game, 0x1_4204_4c80, (usize), self.theirs.address());
        self.stack.let_go(&self.menus, &mut self.engine);
        self.compare();
    }

    fn compare(&mut self) {
        let (log, menus, bars) =
            outside(|outside| (std::mem::take(&mut outside.world.log), outside.menus, outside.bars));
        pretty(&std::mem::take(&mut self.engine.world.log), &log);
        let ours: Vec<_> = self.stack.open().iter().map(|name| name.to_string()).collect();
        assert_eq!(ours, self.theirs.open());

        let stack = &self.stack;
        for (function, ours) in [
            (0x1_4204_2030, stack.shows_items()),
            (0x1_4204_22c0, stack.freezes_world()),
            (0x1_4204_22e0, stack.keeps_picture()),
            (0x1_4204_2300, stack.allows_saving()),
        ] {
            assert_eq!(ours, self.theirs.ask(function), "{function:#x}");
        }
        for (offset, ours) in [
            (0x1e0, stack.is_paused()),
            (0x1e8, stack.blocks_pause_menu()),
            (0x200, stack.takes_walking_as_direction()),
        ] {
            assert_eq!(ours, self.theirs.get::<u32>(offset) > 0, "{offset:#x}");
        }
        assert_eq!(stack.is_closing_all(), self.theirs.get::<bool>(0x249));

        for (index, menu) in MENUS.iter().enumerate() {
            self.compare_menu(Name::new(menu), self.theirs.names[index], menus[index], bars[index]);
        }
        self.compare_picture(&menus);

        // Whether any of some menus is open.
        let asked = [self.theirs.names[0], self.theirs.names[4]];
        let list = [asked.as_ptr() as usize, 2, asked.len()];
        let is_any =
            call!(self.theirs.game, 0x1_4204_2250, (usize, *const usize) -> bool, self.theirs.address(), list.as_ptr());
        assert_eq!([0, 4].iter().any(|menu| stack.is_open(Name::new(MENUS[*menu]))), is_any);
    }

    fn compare_menu(&self, name: Name, their_name: usize, menu: usize, bar: bool) {
        let (stack, game, address) = (&self.stack, self.theirs.game, self.theirs.address());
        assert_eq!(stack.is_loaded(name), menu != 0, "{name}");
        let is_open = call!(game, 0x1_4204_2160, (usize, *const usize) -> bool, address, &their_name);
        assert_eq!(stack.is_open(name), is_open, "{name}");
        let shows_itself = call!(game, 0x1_4204_2070, (usize, *const usize) -> bool, address, &their_name);
        assert_eq!(stack.shows_itself(name), shows_itself, "{name}");
        let Some(behavior) = stack.behavior(name) else { return };

        // SAFETY: fields of `IMenu`.
        let (flags, depth, is_visible) =
            unsafe { (field::<u32>(menu, 0x58), field::<u8>(menu, 0x64), field::<bool>(menu, 0x61)) };
        assert_eq!(behavior.features, features(flags), "{name}");
        assert_eq!(DEPTHS.iter().find(|other| other.0 == depth).map(|other| other.1), Some(behavior.depth), "{name}");
        assert_eq!(behavior.is_hidden, !is_visible, "{name}");
        let is_shown = call!(game, 0x1_4210_f680, (usize) -> bool, menu);
        if is_open {
            assert_eq!(stack.display(name).is_shown, is_shown, "{name}");
        }
        // The game does not take it back from a menu that goes above the bar with buttons, which none of its own does.
        if is_open && behavior.features.contains(Features::HAS_BUTTONS) && !self.engine.world.moves {
            assert_eq!(stack.display(name).has_buttons, bar, "{name}");
        }
    }

    fn compare_picture(&self, menus: &[usize; MENUS.len()]) {
        const PICTURE_IS_READY: usize = 0x24a;
        let model = outside(|outside| outside.surfaces[0]);
        for is_ready in [false, true] {
            // SAFETY: a field of `UI`, which only the game's functions use.
            unsafe { set_field(self.theirs.address(), PICTURE_IS_READY, is_ready) };
            let surfaces =
                [(Surface::Screen, 2, fixed(self.theirs.game, "")), (Surface::Model(Name::new(MODEL)), 4, model)];
            for (surface, reason, name) in surfaces {
                let ours: Vec<_> = self.stack.drawn_on(surface, is_ready).map(|name| index_of(&name)).collect();
                let open = self.theirs.open().into_iter().map(|name| index_of(&name));
                let theirs: Vec<_> = open.filter(|menu| self.theirs.is_drawn(menus[*menu], reason, name)).collect();
                assert_eq!(ours, theirs, "{surface:?}");
            }
        }
    }
}

/// Compares two logs, and shows where they part.
fn pretty(ours: &[String], theirs: &[String]) {
    let place = ours.iter().zip(theirs).take_while(|(ours, theirs)| ours == theirs).count();
    let from = place.saturating_sub(6);
    assert!(ours == theirs, "ours {:#?}\ntheirs {:#?}", &ours[from..], &theirs[from..]);
}

fn plans(random: &mut Random) -> Vec<Plan> {
    const KEYS: [Context; 4] = [Context::Console, Context::Book, Context::Pause, Context::Cursor];
    let mut plan = |index| {
        let known: u32 = FEATURES.iter().map(|(bit, _)| bit).sum();
        // About a quarter of all features, so that not everything is hidden and blocked.
        let flags = random.below(1 << 28) & random.below(1 << 28) & (known | LEFT_OUT);
        let flags = if random.below(6) == 0 { flags | ON_MODEL } else { flags };
        let depth = match index {
            CURSOR => DEPTHS.len() - 1,
            _ => random.below(DEPTHS.len() as u32 - 1) as usize,
        };
        let keys = (random.below(3) == 0).then(|| KEYS[random.below(4) as usize]);
        // Menus with this feature have the other one only while there is no gamepad.
        let flags = if flags & 0x400 != 0 { flags & !0x4 } else { flags };
        // The mouse does not ask for itself.
        let flags = if index == CURSOR { flags & !0x404 } else { flags };
        Plan { flags, depth, keys }
    };
    (0..MENUS.len()).map(&mut plan).collect()
}

/// Lets both sides live through the same frames.
fn live(seed: u32, frames: u32, moves: bool) {
    let mut random = Random::new(seed);
    let world = World { seed: u64::from(seed), plans: plans(&mut random), moves, ..World::default() };
    with_replaced(|game| {
        let mut pair = Pair::new(game, world);
        for _ in 0..frames {
            if random.below(6) == 0 {
                let uses_gamepad = random.below(2) == 0;
                pair.engine.world.uses_gamepad = uses_gamepad;
                outside(|outside| outside.world.uses_gamepad = uses_gamepad);
            }
            for _ in 0..random.below(7) {
                let menu = match random.below(12) {
                    0 => "TopMenu",
                    1 => UNKNOWN,
                    _ => MENUS[random.below(MENUS.len() as u32) as usize],
                };
                match random.below(20) {
                    0 => pair.close_all(),
                    1 | 2 => pair.point([random.below(1920) as f32, random.below(1080) as f32]),
                    _ => pair.send(menu, any_kind(&mut random)),
                }
            }
            pair.process();
            if random.below(4) > 0 {
                pair.advance();
            }
            if random.below(3) == 0 {
                let [value, held] = [[1.0, 0.0], [0.0, 0.3], [0.0, 0.0]][random.below(3) as usize];
                pair.press("Accept", value, held);
            }
            pair.let_go();
        }
    });
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn menus_open_and_close_as_in_the_game(seed in any::<u32>()) {
        live(seed, 30, false);
    }

    /// Here menus also change their depth while they are open.
    #[test]
    #[ignore = "needs the game's executable"]
    fn menus_that_change_their_depth_find_their_place(seed in any::<u32>()) {
        live(seed, 30, true);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_mouse_goes_where_it_goes_in_the_game(seed in any::<u32>()) {
        move_mouse(seed);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn doing_nothing_becomes_idle_at_the_same_time(seed in any::<u32>()) {
        do_nothing(seed);
    }
}

/// Lets both sides move the mouse in the same ways, and hands the movements to menus.
fn move_mouse(seed: u32) {
    let mut random = Random::new(seed);
    let world = World { seed: u64::from(seed), plans: plans(&mut random), ..World::default() };
    with_replaced(|game| {
        let mut pair = Pair::new(game, world);
        for menu in [0, PAUSE, 4, 5] {
            pair.send(MENUS[menu], MessageKind::Show);
        }
        pair.process();

        let mut theirs = Box::new([0_u64; 16]);
        let theirs = theirs.as_mut_ptr() as usize;
        call!(game, 0x1_4211_3b00, (usize) -> usize, theirs);
        for _ in 0..40 {
            // The game has room for 16 movements in a frame.
            for _ in 0..random.below(9) {
                let ours = &mut pair.stack.cursor;
                if random.below(6) > 0 {
                    place_both(game, theirs, ours, &mut random);
                } else if random.below(2) == 0 {
                    let has_gamepad = random.below(2) == 0;
                    outside(|outside| outside.world.uses_gamepad = has_gamepad);
                    pair.engine.world.uses_gamepad = has_gamepad;
                    point_both(game, theirs, ours, &mut random, has_gamepad);
                } else {
                    push_both(game, theirs, ours, &mut random);
                }
                // SAFETY: fields of `MenuCursor`.
                unsafe {
                    assert_eq!(ours.position(), field::<[i32; 2]>(theirs, 0x24));
                    let Margins { before, behind } = ours.margins();
                    let margins = [before[0], behind[0], before[1], behind[1]].map(f32::to_bits);
                    assert_eq!(margins, field::<[u32; 4]>(theirs, 0x3c));
                    let speed = ours.own_speed.unwrap_or(ours.settings.gamepad_speed);
                    assert_eq!(speed, field::<f32>(theirs, 0x4c));
                    assert_eq!(ours.moves_pointer, field::<bool>(theirs, 0x54));
                }
            }
            pair.process();
        }
    });
}

fn any_place(random: &mut Random) -> [i32; 2] {
    [random.integer_between(-200, 2500), random.integer_between(-200, 1500)]
}

/// Calls one of the functions that say where the mouse is, or can be.
fn place_both(game: &Game, theirs: usize, ours: &mut Cursor, random: &mut Random) {
    let (first, second) = (any_place(random), any_place(random));
    let [a, b, c, d] = [first[0], first[1], second[0], second[1]];
    match random.below(10) {
        0 => {
            call!(game, 0x1_4211_3c20, (usize, i32, i32, i32, i32), theirs, a, b, c, d);
            ours.set_bounds(first, second);
        }
        1 => {
            call!(game, 0x1_4211_3b70, (usize), theirs);
            ours.center();
        }
        2 => {
            call!(game, 0x1_4211_3cd0, (usize), theirs);
            ours.center_on_screen();
        }
        3 | 4 => {
            call!(game, 0x1_4211_40d0, (usize, i32, i32), theirs, a, b);
            ours.move_to(first);
        }
        5 => {
            let [left, right, top, bottom] = [(); 4].map(|()| random.between(-0.1, 0.6));
            call!(game, 0x1_4211_3d40, (usize, f32, f32, f32, f32), theirs, left, right, top, bottom);
            ours.set_margins(Margins { before: [left, top], behind: [right, bottom] });
        }
        6 => {
            let [x, y, width, height] = [a, b, c, d].map(i32::cast_unsigned);
            call!(game, 0x1_4211_3d70, (usize, u32, u32, u32, u32), theirs, x, y, width, height);
            ours.keep_within([x, y], [width, height]);
        }
        7 => {
            call!(game, 0x1_4211_3e30, (usize), theirs);
            ours.clear_margins();
        }
        8 if random.below(2) == 0 => {
            call!(game, 0x1_4211_3fc0, (usize), theirs);
            ours.show();
        }
        8 => {
            call!(game, 0x1_4211_4030, (usize), theirs);
            ours.hide();
        }
        _ => {
            call!(game, 0x1_4211_3c40, (usize), theirs);
            ours.refresh();
        }
    }
}

/// Moves the system's pointer, mostly only a little, as that may count for nothing beside a gamepad.
fn point_both(game: &Game, theirs: usize, ours: &mut Cursor, random: &mut Random, has_gamepad: bool) {
    ours.follows_mouse_beside_gamepad = random.below(3) > 0;
    let near = ours.position().map(|place| place.wrapping_add(random.integer_between(-2, 3)));
    let place = if random.below(4) == 0 { any_place(random) } else { near };
    let mut event = [0_i32; 16];
    event[0x38 / 4..][..2].copy_from_slice(&place);
    // SAFETY: a field of `MenuCursor`.
    unsafe { set_field(theirs, 0x55, ours.follows_mouse_beside_gamepad) };
    call!(game, 0x1_4211_3ec0, (usize, *const i32), theirs + 0x10, event.as_ptr());
    ours.follow_mouse(place, has_gamepad);
}

/// Moves a stick, which is often near its middle.
fn push_both(game: &Game, theirs: usize, ours: &mut Cursor, random: &mut Random) {
    /// How long the last frame took, in seconds.
    const SECONDS: usize = 0x1_45b5_b6d0;
    const SPEED: usize = 0x4c;

    ours.own_speed = (random.below(2) == 0).then(|| random.between(100.0, 3000.0));
    match ours.own_speed {
        // SAFETY: a field of `MenuCursor`.
        Some(speed) => unsafe { set_field(theirs, SPEED, speed) },
        None => call!(game, 0x1_4211_40b0, (usize), theirs),
    }
    let farthest = if random.below(2) == 0 { 1.0 } else { 0.1 };
    let stick = [random.signed_unit(), random.signed_unit()].map(|way| way * farthest);
    let seconds = random.between(0.0, 0.1);
    let mut event = [0.0_f32; 16];
    event[0x38 / 4..][..2].copy_from_slice(&stick);
    // SAFETY: a global variable of the game.
    unsafe { set_field(SECONDS, 0, seconds) };
    call!(game, 0x1_4211_3f30, (usize, *const f32), theirs + 0x10, event.as_ptr());
    ours.follow_stick(stick, seconds);
}

thread_local! {
    /// What Windows says how long it runs, in milliseconds.
    static NOW: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Lets both sides wait, press keys, and open menus.
fn do_nothing(seed: u32) {
    /// Where the game has the address of `GetTickCount64`.
    const CLOCK: usize = 0x1_42c1_7510;
    /// Where it has the address of the player of videos.
    const VIDEO: usize = 0x1_4659_3be8;
    /// Whether it has to count anew.
    const WAS_OFF: usize = 0x1_45a5_f898;
    /// `fSecsBeforeIdle:General`.
    const SECONDS: usize = 0x1_4375_9740;
    /// What the player may do.
    const ALLOWED: usize = 0x1_41b2_0ce0;

    unsafe extern "win64" fn now() -> u64 {
        NOW.get()
    }
    unsafe extern "win64" fn is_allowed(_: Address, _: u32) -> bool {
        outside(|outside| outside.world.knows_cursor)
    }
    unsafe extern "win64" fn changed(_: Address, event: *const bool) {
        // SAFETY: the game gives its event, which is only this.
        let is_idle = unsafe { *event };
        outside(|outside| outside.world.log.push(format!("idle {is_idle}")));
    }
    unsafe extern "win64" fn meaning(event: usize) -> usize {
        event + 0x28
    }

    let mut random = Random::new(seed);
    OUTSIDE.set(Outside::default());
    let mut game = game();
    // SAFETY: the signature of what listens to it, and of `UserEventEnabled`.
    unsafe {
        game.with_replaced(ALLOWED, is_allowed as *const c_void, |game| {
            let game = ptr::from_ref(game).cast_mut();
            (*game).with_replaced(0x1_409e_6910, changed as *const c_void, |game| {
                let game = ptr::from_ref(game).cast_mut();
                (*game).with_replaced(0x1_41b2_bf70, instead::uses_gamepad as *const c_void, |game| {
                    let clock = field::<usize>(CLOCK, 0);
                    let video = [0_usize; 8];
                    set_field(CLOCK, 0, now as *const () as usize);
                    set_field(VIDEO, 0, video.as_ptr() as usize);
                    set_field(WAS_OFF, 0, false);
                    wait(game, &mut random, field(SECONDS, 0), meaning as *const () as usize);
                    set_field(CLOCK, 0, clock);
                    set_field(VIDEO, 0, 0_usize);
                });
            });
        });
    }
}

fn wait(game: &Game, random: &mut Random, seconds: f32, meaning: usize) {
    let mut watcher = Box::new([0_u64; 0x20]);
    let watcher = watcher.as_mut_ptr() as usize;
    call!(game, 0x1_409e_5f40, (usize) -> usize, watcher);
    let (functions, names) = ([0, 0, meaning], ["LoadingMenu", "Console", "MainMenu", "HUDMenu"]);
    let (key, no_key) = (fixed(game, "Jump"), fixed(game, ""));

    let mut idle = Idle::default();
    for _ in 0..200 {
        // Often about as long as it takes.
        NOW.set(NOW.get() + u64::from([16_u32, 1000, 59_999, 60_000, 60_001, 119_999][random.below(6) as usize]));
        let now = NOW.get();
        match random.below(12) {
            0 | 1 => {
                let (name, is_open) = (names[random.below(4) as usize], random.below(2) == 0);
                let event = [fixed(game, name), usize::from(is_open)];
                call!(game, 0x1_409e_6010, (usize, *const usize) -> u32, watcher + 0x10, event.as_ptr());
                idle.menu_toggled(name, is_open, now);
            }
            2 => {
                call!(game, 0x1_409e_6090, (usize), watcher);
                idle.restart(now);
            }
            _ => {}
        }

        let (is_allowed, has_gamepad) = (random.below(8) > 0, random.below(2) == 0);
        let (presses, means_something, device) = (random.below(4) == 0, random.below(3) > 0, random.below(3));
        outside(|outside| {
            outside.world.knows_cursor = is_allowed;
            outside.world.uses_gamepad = has_gamepad;
        });
        let mut event = [0_usize; 8];
        event[0] = functions.as_ptr() as usize;
        event[1] = device as usize;
        event[5] = if means_something { key } else { no_key };
        let head = if presses { event.as_ptr() } else { ptr::null() };
        call!(game, 0x1_409e_60c0, (usize, *const usize), watcher, head);

        const GAMEPAD: u32 = 2;
        let counts = presses && means_something && (!has_gamepad || device == GAMEPAD);
        let activity = match (is_allowed, counts) {
            (false, _) => Activity::Off,
            (true, false) => Activity::Nothing,
            (true, true) => Activity::Something,
        };
        let change = idle.follow(activity, now, seconds);
        let ours: Vec<_> = change.map(|is_idle| format!("idle {is_idle}")).into_iter().collect();
        assert_eq!(ours, outside(|outside| std::mem::take(&mut outside.world.log)));
        // SAFETY: a field of `BSIdleInputWatcher`.
        assert_eq!(idle.is_idle(), unsafe { field::<bool>(watcher, 0x81) });
    }
}

/// What a menu does with messages that it knows nothing about, and with parts of the HUD that count like one.
#[test]
#[ignore = "needs the game's executable"]
fn plain_menus_answer_the_same() {
    /// A menu with nothing of its own.
    struct Plain;

    impl Menu<Engine> for Plain {
        fn call(&mut self, _: &str, _: &[Value], _: &mut Reach<'_, Engine>) -> Value {
            Value::Undefined
        }
    }

    /// Notes what the plain menu answers.
    struct Noting(Plain);

    impl Menu<Engine> for Noting {
        fn call(&mut self, _: &str, _: &[Value], _: &mut Reach<'_, Engine>) -> Value {
            Value::Undefined
        }

        fn receive(&mut self, message: &Message, reach: &mut Reach<'_, Engine>) -> Reaction {
            let reaction = self.0.receive(message, reach);
            reach.engine.world.log.push(format!("{} {reaction:?}", number_of(message.kind)));
            reaction
        }
    }

    with_replaced(|game| {
        let world = World { plans: plans(&mut Random::new(1)), ..World::default() };
        let mut pair = Pair::new(game, world);
        for lists in [1, 2, 1, 0] {
            let more = lists > pair.stack.item_lists;
            call!(game, 0x1_4204_2050, (usize, bool), pair.theirs.address(), more);
            pair.stack.item_lists = lists;
            assert_eq!(pair.stack.shows_items(), pair.theirs.ask(0x1_4204_2030));
        }

        let menu = Box::leak(Box::new([0_u64; 0x40])).as_mut_ptr() as usize;
        call!(game, 0x1_4210_ecf0, (usize) -> usize, menu);
        let name = Name::new("FirstMenu");
        let functions: [&str; 0] = [];
        let open = |_: &mut Engine| Box::new(Noting(Plain)) as Box<dyn Menu<Engine>>;
        pair.menus.add(name, MenuKind::new("", "root", Depth::Standard, Features::empty(), functions, open));
        let kinds = [
            MessageKind::Show,
            MessageKind::Update,
            MessageKind::InventoryUpdate,
            MessageKind::InputDeviceChanged,
            MessageKind::Custom,
            MessageKind::Hide,
        ];
        let theirs = kinds.map(|kind| {
            let message = [0, 0, u64::from(number_of(kind)), 0];
            let number = call!(game, 0x1_4210_ee50, (usize, *const u64) -> u32, menu, message.as_ptr());
            let reaction = [Reaction::Handled, Reaction::Refused, Reaction::PassOn][number as usize];
            format!("{} {reaction:?}", number_of(kind))
        });
        pair.engine.messages.extend(kinds.map(|kind| Message { menu: name, kind, payload: Payload::None }));
        pair.stack.process(&pair.menus, &mut NoMovies, &mut pair.engine);
        let log = pair.engine.world.log.into_iter();
        let ours: Vec<_> = log.filter(|line| line.starts_with(|first: char| first.is_ascii_digit())).collect();
        assert_eq!(ours, theirs);
    });
}

/// A menu that always has an answer stops after some rounds, also in the next frame.
#[test]
#[ignore = "needs the game's executable"]
fn menus_cannot_talk_for_ever() {
    let world = World { plans: plans(&mut Random::new(1)), chatters: true, ..World::default() };
    with_replaced(|game| {
        let mut pair = Pair::new(game, world);
        pair.send("FirstMenu", MessageKind::Show);
        for _ in 0..3 {
            pair.process();
        }
    });
}

/// A movie whose menu and functions say what happens to them. In the game, calls into Scaleform end here as well.
mod talking {
    use super::*;

    /// The object of the menu.
    pub const MENU: u64 = 8;
    /// The object that takes the game's functions.
    pub const CODE: u64 = 9;
    /// The first function that the game makes. Others have the numbers after it.
    pub const FUNCTION: u64 = 100;
    /// The functions of our menu, and of the one in the game.
    pub const FUNCTIONS: [&str; 2] = ["pick", "drop"];

    pub struct Talking {
        pub members: Vec<&'static str>,
        pub takes_keys: bool,
        made: u64,
    }

    impl Talking {
        pub fn new(members: &[&'static str], takes_keys: bool) -> Self {
            Self { members: members.to_vec(), takes_keys, made: 0 }
        }
    }

    thread_local! {
        /// What our side says.
        pub static OURS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    fn say(what: String) {
        OURS.with_borrow_mut(|log| log.push(what));
    }

    impl Movie for Talking {
        fn variable(&mut self, path: &str) -> Value {
            assert_eq!(path, "root.Menu_mc");
            Value::Object(Object::new(MENU))
        }
        fn member(&mut self, object: &Object, name: &str) -> Value {
            match (object.number(), name) {
                (MENU, "BGSCodeObj") if self.members.contains(&name) => Value::Object(Object::new(CODE)),
                (MENU, name) if self.members.contains(&name) => Value::Bool(true),
                _ => Value::Undefined,
            }
        }
        fn set_member(&mut self, object: &Object, name: &str, value: Value) {
            let value = match value {
                Value::Object(object) => object.number(),
                _ => 0,
            };
            say(format!("{} {name} = {value}", object.number()));
        }
        fn create_object(&mut self, _: Option<&str>) -> Value {
            panic!("nobody added anything")
        }
        fn create_array(&mut self, _: &[Value]) -> Value {
            panic!("nobody wants arrays")
        }
        fn create_function(&mut self, name: &str) -> Value {
            assert_eq!(name, FUNCTIONS[self.made as usize]);
            self.made += 1;
            Value::Object(Object::new(FUNCTION + self.made - 1))
        }
        fn elements(&mut self, _: &Object) -> Vec<Value> {
            Vec::new()
        }
        fn invoke(&mut self, object: &Object, function: &str, arguments: &[Value], _: &mut dyn Calls) -> Value {
            let arguments: Vec<_> = arguments
                .iter()
                .map(|argument| match argument {
                    Value::Bool(is_so) => is_so.to_string(),
                    Value::Unsigned(number) => number.to_string(),
                    Value::Text(text) => text.to_string(),
                    other => panic!("{other:?} is no argument here"),
                })
                .collect();
            say(format!("{} {function}({})", object.number(), arguments.join(", ")));
            if function == "ProcessUserEvent" { Value::Bool(self.takes_keys) } else { Value::Undefined }
        }
        fn input(&mut self, _: Input, _: &mut dyn Calls) {}
        fn advance(&mut self, _: f32, _: &mut dyn Calls) {}
        fn resize(&mut self, _: [u32; 2]) {}
    }

    /// The fields of `GFx::Value` that matter here: its type, and a number for what it is.
    const TYPE: usize = 8;
    const CONTENT: usize = 0x10;
    const OBJECT: u32 = 8;

    pub unsafe extern "win64" fn has_member(_: usize, object: u64, name: *const u8, _: bool) -> bool {
        // SAFETY: the game gives a name.
        let name = unsafe { text(name) };
        outside(|outside| object == MENU && outside.members.contains(&&*name))
    }

    pub unsafe extern "win64" fn member(_: usize, object: u64, name: *const u8, value: usize, _: bool) -> bool {
        // SAFETY: the game gives a name.
        let name = unsafe { text(name) };
        let is_there = outside(|outside| object == MENU && outside.members.contains(&&*name));
        if is_there {
            // SAFETY: the game gives a value to fill.
            unsafe {
                set_field(value, TYPE, OBJECT);
                set_field(value, CONTENT, CODE);
            }
        }
        is_there
    }

    pub unsafe extern "win64" fn set_member(_: usize, object: u64, name: *const u8, value: usize, _: bool) -> bool {
        // SAFETY: the game gives a name and a value.
        let (name, kind, number) =
            unsafe { (text(name), field::<u32>(value, TYPE) & 0xf, field::<u64>(value, CONTENT)) };
        let number = if kind == OBJECT { number } else { 0 };
        outside(|outside| outside.movie.push(format!("{object} {name} = {number}")));
        true
    }

    /// `GFx::Movie::CreateFunction`.
    pub unsafe extern "win64" fn create_function(_: usize, value: usize, _: usize, number: usize) {
        // SAFETY: the game gives a value to fill.
        unsafe {
            set_field(value, TYPE, OBJECT);
            set_field(value, CONTENT, FUNCTION + number as u64);
        }
    }

    pub unsafe extern "win64" fn invoke(
        _: usize,
        object: u64,
        result: usize,
        name: *const u8,
        arguments: usize,
        number: u64,
        _: bool,
    ) -> bool {
        const SIZE: usize = 0x20;
        let describe = |index: u64| {
            let value = arguments + index as usize * SIZE;
            // SAFETY: the game gives so many values.
            unsafe {
                match field::<u32>(value, TYPE) & 0xf {
                    2 => field::<bool>(value, CONTENT).to_string(),
                    4 => field::<u32>(value, CONTENT).to_string(),
                    6 => text(field(value, CONTENT)),
                    other => stop(other),
                }
            }
        };
        let arguments: Vec<_> = (0..number).map(describe).collect();
        // SAFETY: the game gives a name.
        let name = unsafe { text(name) };
        let takes_keys = outside(|outside| {
            outside.movie.push(format!("{object} {name}({})", arguments.join(", ")));
            outside.takes_keys
        });
        if result != 0 {
            // SAFETY: the game gives a value to fill.
            unsafe {
                set_field(result, TYPE, 2_u32);
                set_field(result, CONTENT, takes_keys);
            }
        }
        true
    }

    /// A panic could not leave the game's code.
    fn stop(kind: u32) -> String {
        eprintln!("the game gave a value of type {kind}");
        std::process::abort()
    }

    /// `SWFToCodeFunctionHandler::MapCodeObjectFunctions` of a menu with our [`FUNCTIONS`].
    pub unsafe extern "win64" fn map_functions(menu: usize) {
        for (number, name) in FUNCTIONS.iter().enumerate() {
            let name = CString::new(*name).expect("no zero bytes");
            let map: unsafe extern "win64" fn(usize, *const c_char, i32) =
                // SAFETY: the signature of `MapCodeMethodToASFunction`.
                unsafe { std::mem::transmute(0x1_4211_0390_usize) };
            // SAFETY: as above.
            unsafe { map(menu, name.as_ptr(), number as i32) };
        }
    }

    /// `IMenu::OnButtonEventRelease`.
    pub unsafe extern "win64" fn release(_: usize, name: usize) -> bool {
        // SAFETY: the game gives a name.
        let name = unsafe { name_at(name) };
        outside(|outside| {
            outside.movie.push(format!("released {name}"));
            outside.knows(&name)
        })
    }

    /// Our menu, which does the same.
    pub struct Releasing(pub &'static str);

    impl Menu<Engine> for Releasing {
        fn call(&mut self, _: &str, _: &[Value], _: &mut Reach<'_, Engine>) -> Value {
            Value::Undefined
        }

        fn act(&mut self, action: &Action, _: &mut Reach<'_, Engine>) -> bool {
            action.is_released() && {
                say(format!("released {}", action.name));
                action.name == Name::new(self.0)
            }
        }
    }

    pub struct Player(pub Vec<&'static str>, pub bool);

    impl super::Player for Player {
        fn open(&mut self, _: &str) -> Option<Box<dyn Movie>> {
            Some(Box::new(Talking::new(&self.0, self.1)))
        }
    }
}

impl Outside {
    /// Whether the menu of the game wants this key when it goes up.
    fn knows(&self, key: &str) -> bool {
        key == "Accept"
    }
}

/// What the game says to a movie, and who gets a key, for movies with all sorts of functions.
#[test]
#[ignore = "needs the game's executable"]
fn movies_hear_the_same() {
    const MEMBERS: [&str; 5] =
        ["BGSCodeObj", "onCodeObjCreate", "onCodeObjDestruction", "SetPlatform", "ProcessUserEvent"];
    let scaleform: [(usize, *const c_void); 6] = [
        (0x1_420a_fcb0, talking::has_member as *const c_void),
        (0x1_420a_8060, talking::member as *const c_void),
        (0x1_420d_05e0, talking::set_member as *const c_void),
        (0x1_420f_f120, talking::create_function as *const c_void),
        (0x1_420b_1d20, talking::invoke as *const c_void),
        // `GFx::Value::ObjectInterface::ObjectRelease`, as these objects need no care.
        (0x1_420b_9c80, instead::nothing as *const c_void),
    ];
    let replacements: Vec<_> = replacements().into_iter().chain(scaleform).collect();
    for chosen in 0..1_u32 << MEMBERS.len() {
        let members: Vec<_> = MEMBERS
            .into_iter()
            .enumerate()
            .filter(|(index, _)| chosen & 1 << index != 0)
            .map(|(_, name)| name)
            .collect();
        for (uses_gamepad, takes_keys) in [(false, false), (true, false), (false, true)] {
            talking::OURS.set(Vec::new());
            let world = World { plans: plans(&mut Random::new(1)), uses_gamepad, ..World::default() };
            with_these_replaced(&replacements, |game| hear(game, world, &members, takes_keys));
        }
    }
}

fn hear(game: &Game, world: World, members: &[&'static str], takes_keys: bool) {
    const OBJECT: u32 = 8;
    let uses_gamepad = world.uses_gamepad;
    let engine = Engine { world: world.clone(), messages: Vec::new() };
    let theirs = Theirs::new(game, world);
    outside(|outside| {
        outside.members = members.to_vec();
        outside.takes_keys = takes_keys;
        // The game's own `IMenu`, but for these two functions.
        outside.functions[3] = talking::map_functions as *const () as usize;
        outside.functions[16] = talking::release as *const () as usize;
    });
    let (menu, movie) = (Box::new([0_u64; 0x40]), Box::new([0_u64; 8]));
    let (menu, movie) = (menu.as_ptr() as usize, movie.as_ptr() as usize);
    call!(game, 0x1_4210_ecf0, (usize) -> usize, menu);
    // SAFETY: fields of `IMenu`: its functions, and the object of the menu in the movie.
    unsafe {
        set_field(menu, 0, outside(|outside| outside.functions.as_ptr() as usize + 8));
        set_field(menu, 0x28, OBJECT);
        set_field(menu, 0x30, talking::MENU);
    }
    call!(game, 0x1_4211_00b0, (usize, usize, usize), menu, movie, menu + 0x20);
    call!(game, 0x1_4210_ef40, (usize), menu);

    let keys = [
        ("Accept", 1.0, 0.0),
        ("Accept", 1.0, 0.25),
        ("Accept", 0.0, 0.25),
        ("Cancel", 0.5, 0.0),
        ("Cancel", 0.0, 0.0),
    ];
    let their_taken = keys.map(|(name, value, held)| {
        with_event(fixed(game, name), value, held, |event| {
            call!(game, 0x1_409f_5280, (usize, usize), menu + 0x10, event);
        })
    });
    call!(game, 0x1_4211_0220, (usize, usize), menu, menu + 0x20);

    let mut menus = Menus::default();
    let name = Name::new("FirstMenu");
    let open = |_: &mut Engine| Box::new(talking::Releasing("Accept")) as Box<dyn Menu<Engine>>;
    let kind = MenuKind::new("", "root.Menu_mc", Depth::Standard, Features::empty(), talking::FUNCTIONS, open);
    menus.add(name, kind);
    let (mut stack, mut engine) = (Stack::default(), engine);
    let message = |kind| Message { menu: name, kind, payload: Payload::None };
    engine.messages.push(message(MessageKind::Show));
    stack.process(&menus, &mut talking::Player(members.to_vec(), takes_keys), &mut engine);
    let taken = keys.map(|(name, value, held)| {
        let action = Action { name: Name::new(name), value, held, is_forbidden: false };
        stack.act(&action, &menus, &mut engine)
    });
    engine.messages.push(message(MessageKind::Hide));
    stack.process(&menus, &mut talking::Player(Vec::new(), false), &mut engine);
    stack.let_go(&menus, &mut engine);

    assert_eq!(taken, their_taken, "{members:?}");
    assert_eq!(
        talking::OURS.take(),
        outside(|outside| std::mem::take(&mut outside.movie)),
        "{members:?} {uses_gamepad}"
    );
    drop(theirs);
}

/// The menu with the picture of the mouse, which the game has as well.
#[test]
#[ignore = "needs the game's executable"]
fn the_picture_of_the_mouse_goes_where_it_is_wanted() {
    const ON_MODEL_BIT: u32 = 0x8000;
    let mut random = Random::new(3);
    for _ in 0..40 {
        let world = World { plans: plans(&mut random), ..World::default() };
        with_these_replaced(
            &replacements().into_iter().chain([(0x1_420f_1d90, instead::nothing as *const c_void)]).collect::<Vec<_>>(),
            |game| follow(game, &mut random, world, ON_MODEL_BIT),
        );
    }
}

fn follow(game: &Game, random: &mut Random, world: World, on_model: u32) {
    let engine = Engine { world: world.clone(), messages: Vec::new() };
    let theirs = Theirs::new(game, world);
    let menu = Box::leak(Box::new([0_u64; 0x40])).as_mut_ptr() as usize;
    call!(game, 0x1_4210_ecf0, (usize) -> usize, menu);
    let (cursor, model) = (fixed(game, "CursorMenu"), fixed(game, MODEL));

    // Without a menu that wants the mouse, ours would close at once.
    let wants_mouse = Name::new("HUDMenu");
    let mut menus = Menus::default();
    menus.add(Name::new("CursorMenu"), CursorMenu::kind());
    let open = |_: &mut Engine| Box::new(talking::Releasing("")) as Box<dyn Menu<Engine>>;
    let functions: [&str; 0] = [];
    menus.add(wants_mouse, MenuKind::new("", "root", Depth::Hud, Features::SHOWS_CURSOR, functions, open));
    let (mut stack, mut engine) = (Stack::default(), engine);
    let messages = [
        MessageKind::Show,
        MessageKind::ShowAgain,
        MessageKind::Update,
        MessageKind::Update,
        MessageKind::Custom,
        MessageKind::ShowAgain,
        MessageKind::Update,
        MessageKind::Hide,
    ];
    for kind in messages {
        let (is_known, stray) = (random.below(2) == 0, random.below(3) as usize);
        outside(|outside| {
            outside.world.knows_cursor = is_known;
            outside.world.keys = vec![Context::Cursor; stray];
        });
        engine.world.knows_cursor = is_known;
        engine.world.keys = vec![Context::Cursor; stray];

        // Sent with the same function that the game uses, and taken out of its queue.
        let (flags, payload) = [
            (0, Payload::None),
            (on_model, Payload::None),
            (0x1_0000, Payload::Bool(false)),
            (0x1_0000 | on_model, Payload::Named(Name::new(MODEL), Box::new(Payload::Bool(true)))),
        ][random.below(4) as usize]
            .clone();
        call!(game, 0x1_4204_f8f0, (*const usize, u32, *const usize, u32), &cursor, number_of(kind), &model, flags);
        let message = theirs.waiting()[0];
        theirs.forget(0);
        if kind == MessageKind::Show {
            // What the constructor does, which also opens a movie.
            call!(game, 0x1_4126_ae10, (),);
        }
        let reaction = call!(game, 0x1_4126_ac50, (usize, usize) -> u32, menu, message);
        assert_eq!(reaction, 2, "it passes everything on");

        // The stack makes the second kind itself, of messages that open a menu that is open. And it closes the mouse when
        // nobody wants it any more.
        let cursor_menu = Name::new("CursorMenu");
        let none = Payload::None;
        match kind {
            MessageKind::Show => {
                engine.messages.push(Message { menu: wants_mouse, kind, payload: none });
                engine.messages.push(Message { menu: cursor_menu, kind, payload });
            }
            MessageKind::ShowAgain => {
                engine.messages.push(Message { menu: cursor_menu, kind: MessageKind::Show, payload });
            }
            MessageKind::Hide => engine.messages.push(Message { menu: wants_mouse, kind, payload: none }),
            _ => engine.messages.push(Message { menu: cursor_menu, kind, payload }),
        }
        stack.process(&menus, &mut NoMovies, &mut engine);
        assert_eq!(stack.is_open(cursor_menu), kind != MessageKind::Hide);
        assert_eq!(engine.world.keys, outside(|outside| outside.world.keys.clone()), "{kind:?}");
        // SAFETY: fields of `IMenu`.
        let (flags, name) = unsafe { (field::<u32>(menu, 0x58), name_at(menu + 0x48)) };
        let surface = if flags & on_model != 0 { Surface::Model(Name::new(&name)) } else { Surface::Screen };
        let ours = stack.behavior(Name::new("CursorMenu")).expect("it stays until the next picture");
        assert_eq!(ours.surface, surface, "{kind:?}");
    }
}

/// What is in a message of the game, from functions that send one.
#[test]
#[ignore = "needs the game's executable"]
fn messages_and_menus_have_what_they_were_given() {
    with_replaced(|game| {
        let world = World { plans: plans(&mut Random::new(1)), ..World::default() };
        let pair = Pair::new(game, world);
        for name in MENUS.into_iter().chain([UNKNOWN, "TopMenu"]) {
            let (address, their_name) = (pair.theirs.address(), fixed(game, name));
            let is_known = call!(game, 0x1_4204_3e20, (usize, *const usize) -> bool, address, &their_name);
            assert_eq!(pair.menus.get(Name::new(name)).is_some(), is_known, "{name}");
        }
        let (menu, name) = (fixed(game, "FirstMenu"), fixed(game, "volume"));
        let number = 0x1234_5678_u32;
        let form = 0xdead_0000_usize;

        call!(game, 0x1_4204_f590, (*const usize, u32, u32), &menu, 1, number);
        call!(game, 0x1_4204_f6a0, (*const usize, u32, *const usize), &menu, 3, &name);
        call!(game, 0x1_4204_f7c0, (*const usize, u32, *const usize, bool), &menu, 0, &name, true);
        call!(game, 0x1_4204_f8f0, (*const usize, u32, *const usize, u32), &menu, 0, &name, number);
        call!(game, 0x1_4204_fa20, (*const usize, u32, *const usize, f32), &menu, 0, &name, 0.3);
        call!(game, 0x1_4204_fb60, (*const usize, u32, bool), &menu, 4, true);
        call!(game, 0x1_412b_9a70, (*const usize, u32, usize), &menu, 1, form);
        call!(game, 0x1_4204_3f00, (usize), pair.theirs.address());
        let handle = 0x0012_3456_u32;
        call!(game, 0x1_412b_9970, (*const usize, u32, *const u32), &menu, 1, &handle);

        let volume = |value| Payload::Named(Name::new("volume"), Box::new(value));
        let ours = [
            (MessageKind::Show, Payload::Unsigned(number)),
            (MessageKind::Hide, Payload::Text("volume".into())),
            (MessageKind::Update, volume(Payload::Bool(true))),
            (MessageKind::Update, volume(Payload::Unsigned(number))),
            (MessageKind::Update, volume(Payload::Number(0.3))),
            (MessageKind::ForceHide, Payload::Bool(true)),
        ];
        let theirs = pair.theirs.waiting();
        assert_eq!(theirs.len(), ours.len() + 3);
        for (message, (kind, payload)) in theirs.iter().zip(ours) {
            // SAFETY: these are all `BSUIMessageData`, with a name and four bytes that depend on the sender.
            let (menu, their_kind, name, data) = unsafe {
                (
                    name_at(message + 8),
                    field::<u32>(*message, 0x10),
                    name_at(message + 0x20),
                    field::<u32>(*message, 0x28),
                )
            };
            assert_eq!((menu.as_str(), their_kind), ("FirstMenu", number_of(kind)));
            let value = match &payload {
                Payload::Named(_, value) => value,
                other => other,
            };
            let (our_name, our_data, mask) = match (value, &payload) {
                (Payload::Text(text), _) => (&**text, 0, u32::MAX),
                (Payload::Bool(is_so), _) => ("", u32::from(*is_so), 0xff),
                (Payload::Unsigned(number), _) => ("", *number, u32::MAX),
                (Payload::Number(number), _) => ("", number.to_bits(), u32::MAX),
                other => panic!("{other:?} is not sent here"),
            };
            let our_name = if let Payload::Named(name, _) = &payload { &**name } else { our_name };
            assert_eq!((name.as_str(), data & mask), (our_name, our_data), "{payload:?}");
        }
        // SAFETY: a `TESFormUIData` has the address of its form there, the next message has nothing, and a
        // `RefHandleUIData` has its handle there.
        unsafe {
            assert_eq!(field::<usize>(theirs[6], 0x18), form);
            assert_eq!((name_at(theirs[7] + 8), field::<u32>(theirs[7], 0x10)), ("TopMenu".into(), 11));
            assert_eq!(field::<u32>(theirs[8], 0x18), handle);
        }
    });
}
