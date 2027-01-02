//! What the player can say: the same answers in the same colors, and the same calls into the game.

use std::{
    collections::BTreeMap,
    ffi::{CStr, c_char, c_void},
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
};

use f4_core::{formulas::persuasion::Challenge, name::Name, random::Random};
use f4_oracle::game::{Game, game};
use f4_platform::input::controls::Context;
use f4_ui::{
    Calls, Features, Menu, Movie, Object, Value,
    cursor::Cursor,
    menu::{Action, Behavior, Reach, Surface},
    menus::dialogue::{
        self, Answer, ChallengeTints, Choice, DialogueMenu, Host, Looking, answer_changed, camera_changed,
        look_at_speaker, show_answers,
    },
    movie::Input,
    objects::color::GameColors,
};
use f4_world::{Message, MessageKind, Payload};

use super::{
    Address, THEIRS, call,
    flash::{Raw, Running},
    locked, log,
    movies::{FRAME, compare, connect, open_pairs, shown},
    read, rounds,
    shop::c_text,
    write, zeros,
};

const FILE: &str = r"Interface\DialogueMenu.swf";
const ROOT: &str = "root1.Menu_mc";
/// The functions that the game gives the movie, in the order of its numbers.
const FUNCTIONS: [&str; 3] = ["registerObjects", "onButtonRelease", "OnSpeechChallengeAnimComplete"];
/// What the game has for "no keys of its own".
const NO_KEYS: u32 = 0x22;
const WITH_ANSWERS: u32 = 0xf;
/// The size of the game's menu.
const SIZE: usize = 0x168;

/// Where the player talks.
static IS_IN_CAMERA: AtomicBool = AtomicBool::new(false);
static USES_GAMEPAD: AtomicBool = AtomicBool::new(false);
static HAS_CURSOR: AtomicBool = AtomicBool::new(false);
/// Whether there is a menu that shows that somebody was persuaded.
static IS_CELEBRATING: AtomicBool = AtomicBool::new(false);
/// The movie of the game's menu and the menu in it.
static THEIR_MOVIE: AtomicUsize = AtomicUsize::new(0);
static THEIR_ROOT: AtomicUsize = AtomicUsize::new(0);

extern "win64" fn nothing() -> usize {
    0
}
/// `BSScaleformManager::LoadMovie`
extern "win64" fn load_movie(_: Address, menu: Address) -> bool {
    /// Where a menu has the one in its movie, and the movie.
    const ROOT_VALUE: usize = 0x20;
    const MOVIE: usize = 0x40;
    write(menu, MOVIE, THEIR_MOVIE.load(Relaxed));
    write(menu, ROOT_VALUE, read::<[u64; 4]>(THEIR_ROOT.load(Relaxed), 0));
    true
}
/// `BSInputEnableManager::AllocateNewLayer`
extern "win64" fn make_layer(_: Address, layer: Address) -> Address {
    write(layer, 0, zeros(0x10));
    layer
}
/// `BSInputEnableLayer::DecRef`
extern "win64" fn drop_layer() -> u32 {
    1
}
/// `BSInputEnableManager::EnableUserEvent`
extern "win64" fn allow_actions(_: Address, _: u32, actions: u32, allows: bool) {
    log(format!("actions {actions:#x} {allows}"));
}
/// `ControlMap::PopInputContext`
extern "win64" fn pop_keys(_: Address, keys: u32) {
    if keys != NO_KEYS {
        log(format!("without keys {keys}"));
    }
}
/// `ControlMap::PushInputContext`
extern "win64" fn push_keys(_: Address, keys: u32) {
    if keys != NO_KEYS {
        log(format!("with keys {keys}"));
    }
}
/// `PlayerControls::ForceReleaseHeldStateHandlers`
extern "win64" fn let_go() {
    log("let go");
}
/// `SendHUDMessage::SetHUDMode`
extern "win64" fn set_hud_mode(_: Address, is_on: bool) {
    log(format!("hud {is_on}"));
}
/// `SendHUDMessage::PopHudMode`
extern "win64" fn drop_hud_mode() {
    log("hud false");
}
/// `TESAudio::ActivateCategoryDucking`
extern "win64" fn soften(kind: u32) {
    log(format!("soft {kind}"));
}
/// `TESAudio::DisableCategoryDucking`
extern "win64" fn harden(kind: u32) {
    log(format!("loud {kind}"));
}
/// `PlayerControls::SetCameraAutoRotation`
extern "win64" fn turn(_: Address, right: f32, up: f32) {
    log(format!("turn {right:?} {up:?}"));
}
/// `MenuCursor::ForceCenterCursor`
extern "win64" fn center() {
    log("center");
}
/// `UIUtils::PlayMenuSound`
unsafe extern "win64" fn play(sound: *const c_char) {
    // SAFETY: the game gives a text.
    log(format!("play {}", unsafe { CStr::from_ptr(sound) }.to_str().unwrap()));
}
/// What tells others that the movie shows a success, or that it does no longer.
extern "win64" fn tell_celebration(source: Address) {
    /// Whether it does, and whether that is known.
    const VALUE: usize = 0x8;
    const IS_KNOWN: usize = 0x9;
    log(format!("celebrates {}", read::<u8>(source, VALUE) != 0));
    IS_CELEBRATING.store(read::<u8>(source, VALUE) != 0 && read::<u8>(source, IS_KNOWN) != 0, Relaxed);
}
/// What does so at the end.
extern "win64" fn end_celebration(_: Address) {
    if IS_CELEBRATING.swap(false, Relaxed) {
        log("celebrates false");
    }
}
/// `MenuTopicManager::OnMenuButtonPress`
extern "win64" fn choose(_: Address, number: u32) {
    log(format!("choose {number}"));
}
/// `MenuTopicManager::TryToInterruptDialogueLine`
extern "win64" fn interrupt(_: Address, subtype: u32) {
    log(format!("interrupt with {}", subtype - 0x71));
}
extern "win64" fn is_camera(_: Address, kind: u32) -> bool {
    assert_eq!(kind, 0xc, "the camera for talking");
    IS_IN_CAMERA.load(Relaxed)
}
extern "win64" fn uses_gamepad() -> bool {
    USES_GAMEPAD.load(Relaxed)
}
extern "win64" fn is_open() -> bool {
    HAS_CURSOR.load(Relaxed)
}

/// Puts functions of this test into the place of those of the game, for as long as `action` runs.
fn with_stand_ins<R>(game: &mut Game, action: impl FnOnce(&Game) -> R) -> R {
    fn replace<'a>(game: &mut Game, rest: &'a [(usize, *const c_void)], action: Box<dyn FnOnce(&Game) + 'a>) {
        let Some(((address, function), rest)) = rest.split_first() else { return action(game) };
        let again: *mut Game = game;
        // SAFETY: the signatures are those of the originals, or nothing is read of them. The outer borrow only waits.
        unsafe { game.with_replaced(*address, *function, |_| replace(&mut *again, rest, action)) };
    }
    let functions: [(usize, *const c_void); 31] = [
        (0x1_4211_0ad0, load_movie as *const c_void),
        (0x1_41b2_0a70, make_layer as *const c_void),
        (0x1_41b2_2460, drop_layer as *const c_void),
        (0x1_41b2_1ea0, allow_actions as *const c_void),
        (0x1_41b2_8690, pop_keys as *const c_void),
        (0x1_41b2_85a0, push_keys as *const c_void),
        (0x1_40f4_35a0, nothing as *const c_void),
        (0x1_40f4_3620, let_go as *const c_void),
        (0x1_40ae_2070, set_hud_mode as *const c_void),
        (0x1_40ae_2030, drop_hud_mode as *const c_void),
        (0x1_40c8_de10, soften as *const c_void),
        (0x1_40c8_de50, harden as *const c_void),
        (0x1_40f4_37d0, turn as *const c_void),
        (0x1_4211_3cd0, center as *const c_void),
        (0x1_412b_e320, play as *const c_void),
        (0x1_4126_c730, tell_celebration as *const c_void),
        (0x1_4126_c560, end_celebration as *const c_void),
        (0x1_40ca_3160, choose as *const c_void),
        (0x1_40ca_2e30, interrupt as *const c_void),
        (0x1_4124_e7f0, is_camera as *const c_void),
        (0x1_41b2_bf40, uses_gamepad as *const c_void),
        (0x1_4204_2160, is_open as *const c_void),
        // `UI::RefreshCursor`
        (0x1_4204_43b0, nothing as *const c_void),
        // What makes, finds and leaves the sources of news about experience points and this menu.
        (0x1_40a7_7cf0, nothing as *const c_void),
        (0x1_40a7_a9e0, nothing as *const c_void),
        (0x1_40a7_cc90, nothing as *const c_void),
        (0x1_4126_ce00, nothing as *const c_void),
        // What every menu does with keys, and its time, which goes on here.
        (0x1_4210_f730, nothing as *const c_void),
        (0x1_4210_eed0, nothing as *const c_void),
        // `IMenu::~IMenu`, which would also throw away the movie.
        (0x1_4210_ed80, nothing as *const c_void),
        (0x1_4210_ef40, nothing as *const c_void),
    ];
    let mut result = None;
    replace(game, &functions, Box::new(|game| result = Some(action(game))));
    result.unwrap()
}

/// The game's menu as the one that answers its movie.
struct Theirs<'g> {
    game: &'g Game,
    menu: Address,
    movie: *mut Running,
}

impl Calls for Theirs<'_> {
    fn call(&mut self, _: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        let number = FUNCTIONS.iter().position(|name| *name == function).unwrap();
        // SAFETY: this is the movie that calls, which waits for the answer.
        let movie = unsafe { &mut *self.movie };
        let arguments: Vec<Raw> = arguments.iter().map(|argument| movie.raw(argument)).collect();
        let about = zeros(0x38);
        write(about, 0x20, arguments.as_ptr());
        write(about, 0x28, arguments.len() as u32);
        write(about, 0x30, number);
        call!(self.game, 0x1_4126_bad0, fn(Address, Address), self.menu, about);
        Value::Undefined
    }
}

/// The rest of the game for the port.
#[derive(Default)]
struct Engine {
    log: Vec<String>,
    answers: [Answer; 4],
    tints: ChallengeTints,
    colors: GameColors,
    looking: Looking,
    screen: [u32; 2],
    can_choose: bool,
    has_success: bool,
}

impl Engine {
    fn log(&mut self, text: impl Into<String>) {
        self.log.push(text.into());
    }
}

impl Host for Engine {
    fn answer(&self, choice: Choice) -> Answer {
        self.answers[choice as usize].clone()
    }

    fn tints(&self) -> ChallengeTints {
        self.tints.clone()
    }

    fn colors(&self) -> GameColors {
        self.colors
    }

    fn looking(&self) -> Looking {
        self.looking.clone()
    }

    fn screen(&self) -> [u32; 2] {
        self.screen
    }

    fn is_in_camera(&self) -> bool {
        IS_IN_CAMERA.load(Relaxed)
    }

    fn uses_gamepad(&self) -> bool {
        USES_GAMEPAD.load(Relaxed)
    }

    fn set_keys(&mut self, old: Option<Context>, new: Option<Context>) {
        let number = |keys: Context| {
            assert_eq!(keys, Context::MultiActivate);
            WITH_ANSWERS
        };
        if let Some(old) = old {
            self.log(format!("without keys {}", number(old)));
        }
        if let Some(new) = new {
            self.log(format!("with keys {}", number(new)));
        }
        self.log(format!("actions 0x940 {}", new.is_none()));
        if new.is_some() {
            self.log("let go");
        }
    }

    fn set_shown(&mut self, is_shown: bool) {
        self.log(format!("hud {is_shown}"));
    }

    fn soften_sounds(&mut self, softens: bool) {
        self.log(if softens { "soft 2" } else { "loud 2" });
    }

    fn play(&mut self, sound: &str) {
        self.log(format!("play {sound}"));
    }

    fn turn_camera(&mut self, [right, up]: [f32; 2]) {
        self.log(format!("turn {right:?} {up:?}"));
    }

    fn take_success(&mut self) -> bool {
        std::mem::take(&mut self.has_success)
    }

    fn set_celebrating(&mut self, is_celebrating: bool) {
        self.log(format!("celebrates {is_celebrating}"));
    }

    fn choose(&mut self, choice: Choice) {
        self.log(format!("choose {}", choice as u32));
    }

    fn interrupt(&mut self, choice: Choice) {
        self.log(format!("interrupt with {}", choice as u32));
    }

    fn can_choose(&self) -> bool {
        self.can_choose
    }
}

struct Ours {
    menu: DialogueMenu,
    engine: Engine,
    behavior: Behavior,
    cursor: Cursor,
}

impl Ours {
    /// Does something with the menu, which can use the movie.
    fn with<R>(
        &mut self,
        movie: &mut dyn Movie,
        action: impl FnOnce(&mut DialogueMenu, &mut Reach<'_, Engine>) -> R,
    ) -> R {
        let Self { menu, engine, behavior, cursor } = self;
        let open = ["DialogueMenu", "CursorMenu"].map(Name::new);
        let open = if HAS_CURSOR.load(Relaxed) { &open[..] } else { &open[..1] };
        action(menu, &mut Reach { movie, engine, behavior, cursor, open, functions: &[], added: &[] })
    }
}

impl Calls for Ours {
    fn call(&mut self, movie: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        self.with(movie, |menu, reach| menu.call(function, arguments, reach))
    }
}

/// Both halves of the test.
struct Pair<'g> {
    game: &'g Game,
    ours: Ours,
    our_movie: Running,
    /// The game's menu.
    menu: Address,
    their_movie: Running,
    /// The menus in both movies.
    roots: [Object; 2],
    /// The game's `MenuTopicManager`.
    topics: Address,
}

/// Where the game has the address of its `MenuTopicManager`, `PlayerCamera` and `FlatScreenModel`.
const TOPICS: usize = 0x1_458c_eb30;
const CAMERA: usize = 0x1_458c_eb28;
const MODEL: usize = 0x1_45a6_00f0;
/// The same for `ControlMap` and `PlayerControls`, which only have to be there.
const CONTROLS: [usize; 2] = [0x1_459d_a210, 0x1_459d_a218];

fn bool_of(random: &mut Random) -> bool {
    random.below(2) == 0
}

impl<'g> Pair<'g> {
    fn new(game: &'g Game, round: u32, random: &mut Random, [mut our_movie, mut their_movie]: [Running; 2]) -> Self {
        const SCREEN: usize = 0x1_4654_1f70;

        let roots = [&mut our_movie, &mut their_movie]
            .map(|movie| movie.variable(ROOT).object().expect("the movie has the menu").clone());
        let mut color = || std::array::from_fn(|_| random.below(256) as f32 / 255.0);
        let colors = GameColors { hud: color(), chosen: color(), ..GameColors::default() };
        let screen = [640 + random.below(2000), 480 + random.below(1000)];
        // SAFETY: the game has these numbers there.
        unsafe { *game.global::<[u32; 2]>(SCREEN) = screen };
        set_colors(game, &colors);
        let mut looking: Looking = game.settings(0);
        if round % 4 == 3 {
            looking = game.settings(round);
        }
        let engine = Engine { tints: game.settings(round % 3), looking, colors, screen, ..Engine::default() };
        let kind = dialogue::kind::<Engine>();
        assert_eq!(kind.functions, FUNCTIONS);
        let mut cursor = Cursor::default();
        cursor.set_bounds([0, 0], screen.map(u32::cast_signed));
        cursor.move_to([1, 1]);
        let ours = Ours { menu: DialogueMenu::default(), engine, behavior: kind.behavior, cursor };

        let topics = zeros(0x80);
        // SAFETY: the game has addresses there.
        unsafe { *game.global::<Address>(TOPICS) = topics };
        IS_IN_CAMERA.store(bool_of(random), Relaxed);
        USES_GAMEPAD.store(random.below(4) == 0, Relaxed);
        HAS_CURSOR.store(random.below(4) != 0, Relaxed);
        let root = their_movie.raw(&roots[1].clone().into());
        THEIR_ROOT.store((&raw const root).expose_provenance(), Relaxed);
        THEIR_MOVIE.store(their_movie.address().expose_provenance(), Relaxed);
        let menu = zeros(SIZE);
        let mut pair = Self { game, ours, our_movie, menu, their_movie, roots, topics };
        pair.open();
        pair
    }

    fn open(&mut self) {
        const FLAGS: usize = 0x58;
        /// Drawn on a model.
        const ON_MODEL: u32 = 0x8000;
        /// Saving is allowed, and something about the cursor.
        const OURS: u32 = 0x1_0800;
        let names = FUNCTIONS.map(str::to_owned);
        let (root, menu, game) = (self.roots[1].clone(), self.menu, self.game);
        self.there(|game, menu| {
            call!(game, 0x1_4126_b180, fn(Address) -> Address, menu);
        });
        let mut theirs = Theirs { game, menu, movie: &raw mut self.their_movie };
        connect(&mut self.their_movie, &root, &names, &mut theirs);

        connect(&mut self.our_movie, &self.roots[0], &names, &mut self.ours);
        let message = Message { menu: Name::new("DialogueMenu"), kind: MessageKind::Show, payload: Payload::None };
        self.tell_ours(&message);

        assert_eq!(read::<u32>(menu, FLAGS) & !4, ON_MODEL | OURS);
        let Behavior { features, surface, .. } = self.ours.behavior;
        assert_eq!(features - Features::SHOWS_CURSOR, Features::ALLOWS_SAVING | Features::DRAWS_CURSOR);
        assert!(matches!(surface, Surface::Model(_)));
        // The game says at the beginning that nobody is persuaded, and the cursor has no way to say what was done to it.
        locked(&THEIRS).retain(|line| line != "celebrates false");
        let [x, y] = self.ours.cursor.position();
        if [x, y] != [1, 1] {
            self.ours.engine.log("center");
        }
        locked(&THEIRS).sort_unstable();
        self.ours.engine.log.sort_unstable();
    }

    fn there<R>(&mut self, action: impl FnOnce(&Game, Address) -> R) -> R {
        let (game, menu) = (self.game, self.menu);
        let mut theirs = Theirs { game, menu, movie: &raw mut self.their_movie };
        self.their_movie.answering(&mut theirs, |_| action(game, menu))
    }

    fn tell_ours(&mut self, message: &Message) {
        self.ours.with(&mut self.our_movie, |menu, reach| menu.receive(message, reach));
    }

    /// Gives both menus a message with a name and what comes with it: a number, a text, how hard it is, and yes or no.
    fn tell(&mut self, message: &Message, name: &str, (number, text, challenge, is_so): (u8, &str, u8, bool)) {
        extern "win64" fn data_of(message: Address) -> Address {
            read(message, 0x20)
        }
        static TABLE: [extern "win64" fn(Address) -> Address; 3] = [data_of; 3];
        const CUSTOM: u32 = 6;
        let data = zeros(0x40);
        write(data, 0x18, number);
        write(data, 0x20, c_text(text));
        write(data, 0x30, self.name(name));
        write(data, 0x38, [challenge, is_so.into()]);
        let theirs = zeros(0x28);
        write(theirs, 0, TABLE.as_ptr());
        write(theirs, 0x8, self.name("DialogueMenu"));
        write(theirs, 0x10, CUSTOM);
        write(theirs, 0x20, data);
        self.there(|game, menu| call!(game, 0x1_4126_b510, fn(Address, Address) -> u32, menu, theirs));
        self.tell_ours(message);
    }

    /// A text that the game shares.
    fn name(&self, text: &str) -> Address {
        let name = zeros(8);
        call!(self.game, 0x1_41b4_1d40, fn(Address, *const c_char) -> Address, name, c_text(text));
        read(name, 0)
    }

    fn act(&mut self, name: &str, value: f32, held: f32) {
        extern "win64" fn action_of(event: Address) -> Address {
            event + 0x28
        }
        static TABLE: [extern "win64" fn(Address) -> Address; 4] = [action_of; 4];
        let event = zeros(0x40);
        write(event, 0, TABLE.as_ptr());
        write(event, 0x28, self.name(name));
        write(event, 0x38, [value, held]);
        // The functions for input belong to the second part of a menu.
        self.there(|game, menu| call!(game, 0x1_4126_b7c0, fn(Address, Address), menu + 0x10, event));
        let action = Action { name: Name::new(name), value, held, is_forbidden: false };
        self.ours.with(&mut self.our_movie, |menu, reach| menu.act(&action, reach));
    }

    fn point(&mut self, place: [i32; 2]) {
        let event = zeros(0x40);
        write(event, 0x10, 2_u32);
        write(event, 0x38, place);
        self.there(|game, menu| {
            if call!(game, 0x1_4126_b780, fn(Address, Address) -> bool, menu + 0x10, event) {
                call!(game, 0x1_4126_b8c0, fn(Address, Address), menu + 0x10, event);
            }
        });
        let moved = Input::MouseMoved(place.map(|part| part as f32));
        self.ours.with(&mut self.our_movie, |menu, reach| menu.point(moved, reach));
    }

    /// Lets time go on in both.
    fn advance(&mut self, frames: u32) {
        for _ in 0..frames {
            self.our_movie.advance(FRAME, &mut self.ours);
            self.ours.with(&mut self.our_movie, |menu, reach| menu.update(FRAME, reach));
            let movie = &raw mut self.their_movie;
            self.their_movie.advance(FRAME, &mut Theirs { game: self.game, menu: self.menu, movie });
            self.there(|game, menu| call!(game, 0x1_4126_bf80, fn(Address, f32, u64), menu, FRAME, 0));
        }
    }

    fn call(&mut self, function: &str, arguments: &[Value]) {
        Calls::call(&mut self.ours, &mut self.our_movie, function, arguments);
        let movie: *mut Running = &raw mut self.their_movie;
        let (game, menu) = (self.game, self.menu);
        self.their_movie.answering(&mut Theirs { game, menu, movie }, |running| {
            Theirs { game, menu, movie }.call(running, function, arguments);
        });
    }

    /// Whether nothing differs: what happened, whether one sees the mouse, and all that one sees.
    fn compare(&mut self, about: &str) {
        const FLAGS: usize = 0x58;
        const LOOKS: usize = 0x164;
        const SHOWS: usize = 0x165;
        let theirs = std::mem::take(&mut *locked(&THEIRS));
        let ours = std::mem::take(&mut self.ours.engine.log);
        assert_eq!(ours, theirs, "{about}");
        let has_cursor = self.ours.behavior.features.contains(Features::SHOWS_CURSOR);
        let flags = (read::<u8>(self.menu, LOOKS), read::<u8>(self.menu, SHOWS));
        assert_eq!(has_cursor, read::<u32>(self.menu, FLAGS) & 4 != 0, "{about} {flags:?}");
        let ours = shown(&mut self.our_movie, &self.roots[0]);
        let theirs = shown(&mut self.their_movie, &self.roots[1]);
        compare(&ours, &theirs, about);
    }

    fn close(mut self) {
        /// Where the menu has the one in its movie, and its kind, which is nothing then.
        const ROOT_KIND: usize = 0x28;
        let message = Message { menu: Name::new("DialogueMenu"), kind: MessageKind::Hide, payload: Payload::None };
        self.tell_ours(&message);
        write(self.menu, ROOT_KIND, 0_u32);
        self.there(|game, menu| call!(game, 0x1_4126_b350, fn(Address), menu));
        let mut ours = std::mem::take(&mut self.ours.engine.log);
        // With the layer, the game allows all actions again that it forbade.
        ours.retain(|line| line != "actions 0x940 true");
        assert_eq!(ours, std::mem::take(&mut *locked(&THEIRS)), "the end");
    }
}

/// Gives the game these colors, which tells everything that has one.
fn set_colors(game: &Game, colors: &GameColors) {
    let GameColors { hud, chosen, power_armor, warning, other_warning, .. } = *colors;
    let all = [
        hud,
        chosen,
        power_armor,
        warning,
        other_warning,
        colors.chosen_background,
        colors.power_armor_background,
        colors.hud_background,
    ];
    call!(game, 0x1_420f_1f40, fn(Address), (&raw const all).expose_provenance());
}

/// What the game has for how hard it is to persuade somebody. The last ones are those that were tried before.
const CHALLENGES: [Option<Challenge>; 8] = [
    None,
    Some(Challenge::Easy),
    Some(Challenge::Medium),
    Some(Challenge::Hard),
    Some(Challenge::Easy),
    Some(Challenge::Easy),
    Some(Challenge::Medium),
    Some(Challenge::Hard),
];
const TEXTS: [&str; 7] = [
    "",
    "Yes.",
    "Tell me more about the settlement.",
    "No",
    "I would rather not say what I think about that, if it is all the same to you.",
    "$CANCEL",
    "W\u{e4}hlen <b>Sie</b> & gehen",
];

/// Does something with both, and says what.
fn one_step(pair: &mut Pair<'_>, random: &mut Random) -> String {
    const ACTIONS: [&str; 7] =
        ["PrimaryAttack", "MultiActivateA", "MultiActivateB", "MultiActivateX", "MultiActivateY", "Jump", "Cancel"];
    match random.below(16) {
        0..=3 => {
            let number = random.below(4) as u8;
            let text = TEXTS[random.below(TEXTS.len() as u32) as usize];
            let challenge = random.below(CHALLENGES.len() as u32);
            let is_said = bool_of(random);
            pair.ours.engine.answers[usize::from(number)] =
                Answer { text: text.into(), challenge: CHALLENGES[challenge as usize], is_said };
            let choice = Choice::of_number(number.into()).unwrap();
            pair.tell(&answer_changed(choice), "DialogueSetButtonText", (number, text, challenge as u8, is_said));
            "answer".to_owned()
        }
        4 | 5 => {
            pair.tell(&show_answers(true), "DialogueShowButtons", (0, "", 0, false));
            "show".to_owned()
        }
        6 => {
            pair.tell(&show_answers(false), "DialogueHideButtons", (0, "", 0, false));
            "hide".to_owned()
        }
        7 | 8 => {
            let looks = bool_of(random);
            pair.tell(&look_at_speaker(looks), "DialogueLookingAtSpeaker", (0, "", 0, looks));
            format!("look {looks}")
        }
        9 => {
            IS_IN_CAMERA.store(bool_of(random), Relaxed);
            USES_GAMEPAD.store(random.below(4) == 0, Relaxed);
            HAS_CURSOR.store(random.below(4) != 0, Relaxed);
            pair.tell(&camera_changed(), "DialogueInDialogueCamera", (0, "", 0, false));
            "camera".to_owned()
        }
        10 | 11 => {
            let can_choose = bool_of(random);
            pair.ours.engine.can_choose = can_choose;
            write(pair.topics, 0x55, can_choose);
            let name = ACTIONS[random.below(ACTIONS.len() as u32) as usize];
            let (value, held) = [(0.0, 0.1), (0.0, 0.0), (1.0, 0.0), (1.0, 0.3)][random.below(4) as usize];
            pair.act(name, value, held);
            format!("action {name}")
        }
        12 | 13 => {
            let place = pair.ours.engine.screen.map(|size| random.below(size) as i32);
            pair.point(place);
            "mouse".to_owned()
        }
        14 => {
            /// What the menu has of the news that the player has got experience points: a text, a number, and whether
            /// this is for persuading somebody. Then whether there are any, and whether they are new.
            const IS_SUCCESS: usize = 0x122;
            const IS_THERE: usize = 0x128;
            const IS_NEW: usize = 0x130;
            let is_success = bool_of(random);
            write(pair.menu, IS_SUCCESS, is_success);
            write(pair.menu, IS_THERE, true);
            write(pair.menu, IS_NEW, true);
            pair.ours.engine.has_success = is_success;
            format!("experience {is_success}")
        }
        _ => {
            let number = random.below(6);
            pair.call("onButtonRelease", &[number.into()]);
            "click".to_owned()
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn talk_looks_the_same() {
    /// Scaleform has no room for many more movies at a time.
    const AT_ONCE: u32 = 8;
    static MODEL_OF_MENUS: OnceLock<Address> = OnceLock::new();

    let mut seen: BTreeMap<String, u32> = BTreeMap::new();
    let first = std::env::var("F4_FROM").map_or(0, |from| from.parse().unwrap());
    for start in (first..first + rounds(96)).step_by(AT_ONCE as usize) {
        let mut movies = open_pairs(FILE, AT_ONCE);
        with_stand_ins(&mut game(), |game| {
            // SAFETY: the game has addresses there, which nobody else uses meanwhile.
            unsafe {
                for controls in CONTROLS {
                    *game.global::<Address>(controls) = zeros(0x10);
                }
                *game.global::<Address>(CAMERA) = zeros(0x100);
                *game.global::<Address>(MODEL) = *MODEL_OF_MENUS.get_or_init(|| zeros(0x1000));
            }
            // What hands out news about colors.
            call!(game, 0x1_41b1_b4f0, fn());
            for round in start..start + AT_ONCE {
                let mut random = Random::new(round + 1);
                locked(&THEIRS).clear();
                let mut pair = Pair::new(game, round, &mut random, movies.pop().unwrap());
                pair.compare(&format!("{round}: open"));
                for step in 0..30 {
                    let what = one_step(&mut pair, &mut random);
                    pair.advance(random.below(6));
                    for line in locked(&THEIRS).iter() {
                        let start = line.split(' ').next().unwrap();
                        *seen.entry(format!("calls {start}")).or_default() += 1;
                    }
                    pair.compare(&format!("{round}, {step}: {what}"));
                    *seen.entry(what).or_default() += 1;
                }
                pair.close();
            }
            // SAFETY: as above.
            unsafe {
                for controls in CONTROLS {
                    *game.global::<Address>(controls) = 0;
                }
                *game.global::<Address>(CAMERA) = 0;
                *game.global::<Address>(MODEL) = 0;
                *game.global::<Address>(TOPICS) = 0;
            }
        });
    }
    println!("{seen:?}");
    for call in ["choose", "interrupt", "celebrates", "turn", "with", "without", "let", "hud", "play"] {
        assert!(seen.contains_key(&format!("calls {call}")), "nobody called {call}");
    }
}
