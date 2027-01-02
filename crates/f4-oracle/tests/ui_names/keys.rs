//! Who gets a key: the game's own `MenuControls` with all its handlers.
//!
//! The player, the Pip-Boy and the list of open menus are memory with the few values that the handlers read. What they
//! then call is noted here, and has to be the same as what ours asks for.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    ffi::{c_char, c_int, c_void},
    sync::OnceLock,
};

use f4_core::{name::Name, random::Random};
use f4_oracle::game::{Game, game};
use f4_platform::input::{
    self, Hardware, Input,
    buttons::{Button, Device},
    event::{Event, Meaning, Press, Signal},
    gamepad::{self, Direction, Side},
    keyboard::Keyboard,
    layers::{Actions, Features, LayerId, Sender},
    mouse::Mouse,
    rumble::Strength,
    tables::Tables,
};
use f4_ui::{
    controls::{Commanded, Keys, Known, Pipboy, Player, Request, Situation, moves_cursor},
    movie::Input as ForMovie,
    names::Named,
};

use super::{Address, bench, call, get, memory, name, set};

/// Where the game keeps the addresses of its parts.
mod place_of {
    pub const LAYERS: usize = 0x1_458d_0780;
    pub const STACK: usize = 0x1_458d_0898;
    pub const MESSAGES: usize = 0x1_458d_0ac8;
    pub const CONTROL_MAP: usize = 0x1_459d_a210;
    pub const PIPBOY: usize = 0x1_459d_9dd0;
    pub const DEVICES: usize = 0x1_45a5_f668;
    pub const CURSOR: usize = 0x1_45a6_7210;
    pub const PLAYER: usize = 0x1_45aa_4388;
    pub const MOVIE_EVENTS: usize = 0x1_45aa_46f8;
    pub const SAVES: usize = 0x1_45a7_35c8;
    pub const VATS: usize = 0x1_458e_2a30;
    pub const CAMERA: usize = 0x1_458c_eb28;
    pub const LIGHT: usize = 0x1_45ac_64f0;
    pub const PAUSED: usize = 0x1_45ad_c2e0;
    /// The list of all events that anybody can hear of.
    pub const EVENTS: usize = 0x1_458c_ec18;
    pub const VIDEO: usize = 0x1_4659_3be8;
    /// Not an address: whether a new game was chosen.
    pub const NEW_GAME: usize = 0x1_45ad_bfa4;
    /// Not an address: for how long a key was held when it repeated itself.
    pub const LAST_REPEAT: usize = 0x1_45ad_c2cc;
    /// Not an address: how long the frame takes.
    pub const SECONDS: usize = 0x1_45b5_b6d0;
    /// Not an address: the name of an event without a meaning.
    pub const NOTHING: usize = 0x1_45b5_cd78;
}

/// What the game asks, and what it did.
#[derive(Default)]
struct World {
    uses_gamepad: Cell<bool>,
    situation: Cell<Situation>,
    log: RefCell<Vec<String>>,
}
thread_local! {
    static WORLD: World = World::default();
}

/// A computer with a gamepad that nobody touches, or without one.
struct Untouched(bool);

impl Hardware for Untouched {
    fn read(&mut self, _: &mut Keyboard, _: &mut Mouse) -> Option<gamepad::State> {
        self.0.then(gamepad::State::default)
    }
    fn shake(&mut self, _: Strength) {}
    fn shine(&mut self, _: Option<[u32; 3]>) {}
}

/// Lets both sides believe that there is a gamepad, or that there is none.
pub fn connect_gamepad(input: &mut Input, is_connected: bool) {
    WORLD.with(|world| world.uses_gamepad.set(is_connected));
    input.poll(&mut Untouched(is_connected), 0.0);
    assert_eq!(input.gamepad.is_connected(), is_connected);
}

fn situation() -> Situation {
    WORLD.with(|world| world.situation.get())
}

fn player() -> Player {
    situation().player.unwrap_or_default()
}

fn note(what: impl Into<String>) {
    WORLD.with(|world| world.log.borrow_mut().push(what.into()));
}

/// The names of the menus that the game asks for here, as the game has them.
#[derive(Clone, Copy)]
struct Menus {
    vats: usize,
    terminal: usize,
    fader: usize,
    pause: usize,
}
static MENUS: OnceLock<Menus> = OnceLock::new();

/// Whether a menu is open. Other tests have their own answer.
pub unsafe fn is_open(_: Address, menu: *const usize) -> bool {
    let Some(menus) = MENUS.get() else { return false };
    let it = situation();
    // SAFETY: a name of the game.
    let menu = unsafe { *menu };
    menu == menus.vats && it.vats_is_open
        || menu == menus.terminal && it.terminal_is_open
        || menu == menus.fader && it.is_fading
        || menu == menus.pause && it.pause_menu_is_open
}

/// What stands for functions of the game.
mod stand_ins {
    use super::*;

    /// An object of a movie that is never looked at.
    static SOMETHING: [usize; 8] = [0; 8];

    fn something() -> Address {
        (&raw const SOMETHING).cast_mut().cast()
    }

    pub unsafe extern "win64" fn scan(text: *const c_char, format: *const c_char, number: *mut c_int) -> c_int {
        // SAFETY: the game asks for one number each time.
        unsafe { libc::sscanf(text, format, number) }
    }
    pub unsafe extern "win64" fn find_byte(data: *const c_void, byte: c_int, size: usize) -> *mut c_void {
        // SAFETY: the game vouches for its arguments.
        unsafe { libc::memchr(data, byte, size) }
    }
    pub unsafe extern "win64" fn no_file(_: *const c_char, _: c_int) -> c_int {
        -1
    }
    pub unsafe extern "win64" fn nothing() -> usize {
        0
    }
    pub unsafe extern "win64" fn no_gamepad() -> u32 {
        1167
    }
    /// The American keyboard.
    pub unsafe extern "win64" fn layout(name: *mut u8) -> c_int {
        // SAFETY: Windows writes nine bytes as well.
        unsafe { name.copy_from(c"00000409".as_ptr().cast(), 9) };
        1
    }

    pub unsafe extern "win64" fn key(_: Address, kind: u32, code: u32, _: u32, _: u32, _: u8) -> Address {
        note(format!("key {code} {}", if kind == 5 { "down" } else { "up" }));
        something()
    }
    pub unsafe extern "win64" fn mouse(
        _: Address,
        kind: u32,
        button: u32,
        x: i32,
        y: i32,
        turn: f32,
        _: u32,
    ) -> Address {
        assert_eq!([x, y], [300, 200], "the place of the mouse");
        note(match kind {
            2 => format!("mouse {button} down"),
            3 => format!("mouse {button} up"),
            _ => format!("wheel {turn}"),
        });
        something()
    }
    pub unsafe extern "win64" fn letter(_: Address, letter: u32, _: u32) -> Address {
        note(format!("letter {letter}"));
        something()
    }
    pub unsafe extern "win64" fn stick(_: Address, code: u32, x: f32, y: f32) -> Address {
        note(format!("stick {} {x} {y}", code - 0xff1a));
        something()
    }
    pub unsafe extern "win64" fn uses_gamepad(_: Address) -> bool {
        WORLD.with(|world| world.uses_gamepad.get())
    }
    pub unsafe extern "win64" fn save_or_load(_: Address, task: u32) {
        note(format!("task {task}"));
    }
    pub unsafe extern "win64" fn can_save(_: Address) -> bool {
        situation().can_save
    }
    pub unsafe extern "win64" fn can_load(_: Address) -> bool {
        situation().can_load
    }
    pub unsafe extern "win64" fn difficulty(_: Address) -> u32 {
        if situation().is_survival { 6 } else { 2 }
    }
    pub unsafe extern "win64" fn files() -> *const *const unsafe extern "win64" fn(Address) -> bool {
        struct Table(
            #[expect(dead_code, reason = "the game reads it")] *const unsafe extern "win64" fn(Address) -> bool,
        );
        // SAFETY: it is never changed.
        unsafe impl Sync for Table {}
        static FUNCTIONS: [unsafe extern "win64" fn(Address) -> bool; 6] = [data_is_ready; 6];
        static OBJECT: Table = Table((&raw const FUNCTIONS).cast());
        (&raw const OBJECT).cast()
    }
    unsafe extern "win64" fn data_is_ready(_: Address) -> bool {
        situation().data_is_ready
    }
    pub unsafe extern "win64" fn toggle_console() {
        note("console");
    }
    pub unsafe extern "win64" fn setting_changed(_: Address) {
        note("camera path");
    }
    pub unsafe extern "win64" fn keep_picture(_: Address) {
        note("picture");
    }
    pub unsafe extern "win64" fn toggle_pause() {
        note("pause menu");
    }
    pub unsafe extern "win64" fn vats(event: Address) {
        note(format!("vats {} {}", get::<f32>(event, 0x38), get::<f32>(event, 0x3c)));
    }
    pub unsafe extern "win64" fn power_armor(_: Address) -> i8 {
        // 0 is without, 2 with. 7 is an exit that counts as being over. The others are on the way.
        if player().changes_power_armor { 4 } else { 7 }
    }
    pub unsafe extern "win64" fn is_pipboy_active(_: Address) -> bool {
        false
    }
    pub unsafe extern "win64" fn open_pipboy(_: Address, _: *const usize) {
        note("pipboy");
    }
    pub unsafe extern "win64" fn choose_page(action: *const usize) {
        // SAFETY: a name of the game.
        note(format!("page {}", unsafe { *action }));
    }
    pub unsafe extern "win64" fn is_camera(_: Address, kind: u32) -> bool {
        kind == 12 && situation().is_dialogue_camera
    }
    pub unsafe extern "win64" fn corner(a: *const c_char, b: *const c_char, c: bool, d: bool) {
        note("unavailable");
        // SAFETY: what the game passed.
        unsafe { bench::corner(a, b, c, d) };
    }
    pub unsafe extern "win64" fn is_led(_: Address) -> bool {
        player().is_led
    }
    pub unsafe extern "win64" fn always(_: Address) -> bool {
        true
    }
    pub unsafe extern "win64" fn has_light(_: Address, _: Address) -> bool {
        player().has_light
    }
    pub unsafe extern "win64" fn light(_: Address) {
        note("light");
    }
    pub unsafe extern "win64" fn commanded(_: Address) -> Address {
        static COMPANION: OnceLock<usize> = OnceLock::new();
        let companion = *COMPANION.get_or_init(|| memory(0x400) as usize);
        if player().commands == Commanded::Nobody { std::ptr::null_mut() } else { companion as Address }
    }
    pub unsafe extern "win64" fn command(_: Address) -> u32 {
        if player().commands == Commanded::Healer { 9 } else { 3 }
    }
    pub unsafe extern "win64" fn end_command(_: Address, _: bool, _: bool) {
        note("end command");
    }
    pub unsafe extern "win64" fn device_changed(is_gamepad: u8) {
        note(format!("gamepad {}", is_gamepad != 0));
    }
    pub unsafe extern "win64" fn paused(_: Address, is_paused: *const bool) {
        // SAFETY: the game passes its event.
        note(format!("paused {}", unsafe { *is_paused }));
    }
    pub unsafe extern "win64" fn message(queue: Address, menu: *const usize, kind: u32) {
        note(format!("message {kind}"));
        // SAFETY: what the game passed.
        unsafe { bench::message(queue, menu, kind) };
    }
    pub unsafe extern "win64" fn is_dead(_: Address, _: bool) -> bool {
        false
    }
    pub unsafe extern "win64" fn variable(_: Address, _: *const usize, result: *mut bool) -> bool {
        // SAFETY: the game has room for it.
        unsafe { result.write(player().blocks_pipboy) };
        true
    }

    /// Functions of Windows, by their places in the table of imports.
    pub const IMPORTS: [(usize, *const c_void); 7] = [
        (0x1_42c1_7fd8, scan as *const c_void),
        (0x1_42c1_7ad0, find_byte as *const c_void),
        (0x1_42c1_83e0, no_gamepad as *const c_void),
        (0x1_42c1_83e8, no_gamepad as *const c_void),
        (0x1_42c1_8130, layout as *const c_void),
        (0x1_42c1_8100, nothing as *const c_void),
        (0x1_42c1_7ab8, no_file as *const c_void),
    ];
    pub const REPLACED: [(usize, *const c_void); 40] = [
        // The file with what the player changed.
        (0x1_41b2_8080, nothing as *const c_void),
        (0x1_41b3_2bf0, nothing as *const c_void),
        (0x1_4211_cda0, key as *const c_void),
        (0x1_4211_ce70, mouse as *const c_void),
        (0x1_4211_ce20, letter as *const c_void),
        (0x1_4211_cf20, stick as *const c_void),
        (0x1_4204_fd90, nothing as *const c_void),
        (0x1_41b2_bf40, uses_gamepad as *const c_void),
        (0x1_40cf_1220, save_or_load as *const c_void),
        (0x1_40ce_e3d0, can_save as *const c_void),
        (0x1_40ce_e590, can_load as *const c_void),
        (0x1_40eb_06b0, difficulty as *const c_void),
        (0x1_4292_d0e0, files as *const c_void),
        (0x1_4125_bd40, toggle_console as *const c_void),
        (0x1_41c9_1e10, setting_changed as *const c_void),
        (0x1_40cf_1130, keep_picture as *const c_void),
        (0x1_40b7_f980, toggle_pause as *const c_void),
        (0x1_40bd_3c90, vats as *const c_void),
        (0x1_4009_9c90, power_armor as *const c_void),
        (0x1_40c1_ffd0, is_pipboy_active as *const c_void),
        (0x1_40c1_f010, open_pipboy as *const c_void),
        (0x1_40b9_57c0, choose_page as *const c_void),
        (0x1_4124_e7f0, is_camera as *const c_void),
        (0x1_40ae_1e90, corner as *const c_void),
        (0x1_40ea_d9f0, is_led as *const c_void),
        (0x1_409c_c980, always as *const c_void),
        (0x1_401e_29f0, nothing as *const c_void),
        (0x1_4040_0050, has_light as *const c_void),
        (0x1_40d5_e6d0, light as *const c_void),
        (0x1_40eb_5ce0, commanded as *const c_void),
        (0x1_40e3_b0b0, command as *const c_void),
        (0x1_40d8_a3b0, end_command as *const c_void),
        (0x1_4204_3f00, nothing as *const c_void),
        (0x1_412c_05b0, device_changed as *const c_void),
        (0x1_412a_ba50, paused as *const c_void),
        (0x1_4204_cb90, message as *const c_void),
        (0x1_41b3_2d20, nothing as *const c_void),
        (0x1_41b3_1f60, nothing as *const c_void),
        (0x1_41b3_1f80, nothing as *const c_void),
        (0x1_412c_0b80, nothing as *const c_void),
    ];
}

/// The game's objects that take part.
#[derive(Clone, Copy)]
pub struct Original {
    pub layers: Address,
    pub controls: Address,
    keys: Address,
    stack: Address,
    pipboy: Address,
    vats: Address,
    player: Address,
    video: Address,
    video_state: Address,
}
// SAFETY: they are only used by whoever holds the game.
unsafe impl Send for Original {}
// SAFETY: as above.
unsafe impl Sync for Original {}

/// Lets the game make its parts, once for all tests.
pub fn original(game: &mut Game) -> Original {
    static ORIGINAL: OnceLock<Original> = OnceLock::new();
    super::replace_is_open(game);
    for (place, function) in stand_ins::IMPORTS {
        // SAFETY: a place in the game's table of imports. The functions have the signatures of those they stand for.
        unsafe { *game.global(place) = function };
    }
    for (address, function) in stand_ins::REPLACED {
        // SAFETY: the signatures are those of the originals, as far as the game and these look at arguments.
        unsafe { game.replace(address, function) };
    }
    let original = *ORIGINAL.get_or_init(|| make(game));
    let objects = [(place_of::PLAYER, original.player), (place_of::STACK, original.stack)];
    for (place, object) in objects {
        // SAFETY: other tests put their own there.
        unsafe { *game.global(place) = object };
    }
    original
}

fn make(game: &Game) -> Original {
    let layers = memory(0x200);
    call!(game, 0x1_41b2_0510, (Address, bool) -> Address, layers, true);
    call!(game, 0x1_41b2_17d0, (Address), layers);
    let controls = memory(0x150);
    call!(game, 0x1_41b2_7830, (Address) -> Address, controls);
    call!(game, 0x1_41b2_c360, (Address) -> Address, memory(0xf00));
    let devices = memory(0x40);
    call!(game, 0x1_41b2_bd10, (Address) -> Address, devices);

    let (stack, pipboy, vats, player, cursor) =
        (memory(0x400), memory(0x400), memory(0x200), memory(0x1000), memory(0x100));
    // SAFETY: nobody else in this program makes them.
    unsafe {
        *game.global(place_of::LAYERS) = layers;
        *game.global(place_of::CONTROL_MAP) = controls;
        *game.global(place_of::DEVICES) = devices;
        *game.global(place_of::PIPBOY) = pipboy;
        *game.global(place_of::VATS) = vats;
        *game.global(place_of::CURSOR) = cursor;
        for place in [
            place_of::MESSAGES,
            place_of::MOVIE_EVENTS,
            place_of::SAVES,
            place_of::CAMERA,
            place_of::LIGHT,
            place_of::PAUSED,
            place_of::EVENTS,
        ] {
            *game.global(place) = memory(0x400);
        }
    }
    set(cursor, 0x24, [300i32, 200]);
    // Two tables of functions: that of the player, and that of their animations.
    let functions = memory(0x1000);
    set(functions, 0x600, stand_ins::is_dead as *const c_void);
    set(player, 0, functions);
    let functions = memory(0x200);
    set(functions, 0xa8, stand_ins::variable as *const c_void);
    set(player, 0x48, functions);

    let keys = memory(0x100);
    call!(game, 0x1_412a_7af0, (Address) -> Address, keys);
    MENUS.get_or_init(|| Menus {
        vats: name(game, "VATSMenu"),
        terminal: name(game, "TerminalMenu"),
        fader: name(game, "FaderMenu"),
        pause: name(game, "PauseMenu"),
    });
    Original { layers, controls, keys, stack, pipboy, vats, player, video: memory(0x40), video_state: memory(0x40) }
}

impl Original {
    /// Writes what the game reads itself.
    fn set_situation(&self, game: &Game, it: &Situation, random: &mut Random) {
        WORLD.with(|world| world.situation.set(*it));
        set(self.controls, 0x140, u8::from(it.is_typing));
        set(self.stack, 0x1e0, u32::from(it.is_paused));
        set(self.stack, 0x1e8, u32::from(it.blocks_pause_menu));
        set(self.stack, 0x200, u32::from(it.walking_is_direction));
        set(self.vats, 0x40, u32::from(it.vats_is_busy));
        let in_use = if it.pipboy == Pipboy::InUse { random.below(2) + 1 } else { 0 };
        set(self.pipboy, 0x1c6, it.pipboy == Pipboy::Opening);
        set(self.pipboy, 0x1c7, in_use == 1);
        set(self.pipboy, 0x1a8, u32::from(in_use == 2));
        let player = it.player.unwrap_or_default();
        let life = if player.is_dying { random.below(2) + 1 } else { 0 };
        let weapon = if player.is_aiming { 6 + 2 * random.below(2) } else { 7 };
        set(self.player, 0x130, life << 17);
        set(self.player, 0x134, weapon << 14);
        // A video that is being closed, or none, does not keep keys.
        let state = if it.plays_video { 1 } else { 2 * random.below(2) };
        set(self.video_state, 0x30, state);
        set(self.video, 0x18, self.video_state);
        // SAFETY: variables of the game.
        unsafe {
            *game.global(place_of::VIDEO) =
                if it.plays_video || state == 2 { self.video } else { std::ptr::null_mut() };
            *game.global(place_of::NEW_GAME) = it.starts_new_game;
            *game.global(place_of::PLAYER) = if it.player.is_some() { self.player } else { std::ptr::null_mut() };
        }
    }

    fn hand_out(&self, game: &Game, events: &mut [OriginalEvent]) {
        OriginalEvent::link(events);
        let first = if events.is_empty() { std::ptr::null_mut() } else { events.as_mut_ptr() };
        call!(game, 0x1_412a_7e90, (Address, *mut OriginalEvent), self.keys, first);
    }
}

/// Any event of the game, as in `input.rs`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct OriginalEvent {
    functions: usize,
    device: i32,
    device_id: i32,
    kind: u32,
    next: *const Self,
    time: u32,
    handled: u32,
    action: usize,
    button: i32,
    is_disabled: bool,
    values: [u32; 4],
}

impl OriginalEvent {
    /// What no other receiver gets.
    const IS_OVER: u32 = 2;

    /// Puts events into a list, in which each has the address of the next one.
    pub fn link(events: &mut [Self]) {
        for index in 1..events.len() {
            events[index - 1].next = &raw const events[index];
        }
    }

    pub fn new(game: &Game, event: &Event) -> Self {
        let (action, is_disabled) = match event.meaning {
            // SAFETY: a name of the game.
            Meaning::Nothing => (unsafe { *game.global(place_of::NOTHING) }, false),
            Meaning::Action(action) => (name(game, &action), false),
            Meaning::Forbidden(action) => (name(game, &action), true),
        };
        let direction = |direction: Option<Direction>| direction.map_or(0, |it| it as u32 + 1);
        let (functions, kind, device, button, values) = match event.signal {
            Signal::Button(Press { device, button, value, held }) => {
                (0x1_42d1_e238, 0, device as i32, button.0, [value.to_bits(), held.to_bits(), 0, 0])
            }
            Signal::MouseMove([x, y]) => (0x1_42e0_d7c0, 1, 1, 0xa00, [x as u32, y as u32, 0, 0]),
            Signal::Cursor([x, y]) => (0x1_42e0_d7e0, 2, 1, 0xa00, [x as u32, y as u32, 0, 0]),
            Signal::Typed(_) => (0x1_42e0_d820, 3, 0, 0, [0; 4]),
            Signal::Stick { side, position: [x, y], before, now } => {
                let button = if side == Side::Left { 0xb } else { 0xc };
                (0x1_42e0_d800, 4, 2, button, [x.to_bits(), y.to_bits(), direction(before), direction(now)])
            }
            Signal::Connection(_) => (0x1_42e0_d840, 5, 2, 0, [0; 4]),
        };
        let action = match event.signal {
            Signal::Typed(letter) => letter as usize,
            Signal::Connection(is_gamepad) => is_gamepad.into(),
            _ => action,
        };
        let next = std::ptr::null();
        Self { functions, device, device_id: 0, kind, next, time: 0, handled: 0, action, button, is_disabled, values }
    }
}

/// What ours asks for, in the words of the stand-ins.
fn told(game: &Game, request: &Request) -> Vec<String> {
    let one = |text: &str| vec![text.to_owned()];
    let up_or_down = |is_down| if is_down { "down" } else { "up" };
    match *request {
        Request::Movie(ForMovie::Key { code, is_down }) => vec![format!("key {code} {}", up_or_down(is_down))],
        Request::Movie(ForMovie::MouseButton { button, is_down }) => {
            vec![format!("mouse {button} {}", up_or_down(is_down))]
        }
        Request::Movie(ForMovie::Wheel(turn)) => vec![format!("wheel {turn}")],
        Request::Movie(ForMovie::Letter(letter)) => vec![format!("letter {}", letter as u32)],
        Request::Movie(ForMovie::MouseMoved(_)) => panic!("the mouse moves elsewhere"),
        Request::Stick { side, position: [x, y] } => vec![format!("stick {} {x} {y}", u32::from(side == Side::Left))],
        Request::DeviceChanged { is_gamepad } => vec![format!("gamepad {is_gamepad}")],
        Request::QuickSave => vec!["task 8".into(), "task 8192".into()],
        Request::QuickLoad => one("task 16"),
        Request::Vats(press) => vec![format!("vats {} {}", press.value, press.held)],
        Request::ToggleConsole => one("console"),
        Request::StartCameraPath => one("camera path"),
        Request::TogglePauseMenu { keeps_picture: true } => vec!["picture".into(), "pause menu".into()],
        Request::TogglePauseMenu { keeps_picture: false } => one("pause menu"),
        Request::ShowPauseMenuAgain => one("message 1"),
        Request::Paused(is_paused) => vec![format!("paused {is_paused}")],
        Request::PipboyUnavailable => one("unavailable"),
        Request::ToggleLight => one("light"),
        Request::EndCommand => one("end command"),
        Request::OpenPipboy(action) => {
            vec!["picture".into(), format!("page {}", name(game, action.text())), "pipboy".into()]
        }
    }
}

/// Keys that Flash does not have. The original tells them to movies whenever a stick is moved and points nowhere new.
const NO_DIRECTION: [&str; 2] = ["key 229 up", "key 229 down"];

/// Makes up what happens.
struct Choices {
    random: Random,
    /// An action that comes more often than others.
    favorite: Known,
    /// How many times rarer something special is that keeps keys from doing anything.
    calm: u32,
}

impl Choices {
    fn new(seed: u32) -> Self {
        let mut choices = Self { random: Random::new(seed), favorite: Known::Accept, calm: 1 + 7 * (seed % 2) };
        let any = choices.of(Known::ALL);
        choices.favorite =
            choices.of(&[any, any, Known::Pipboy, Known::Pipboy, Known::QuickMap, Known::ZoomIn, Known::Vats]);
        choices
    }

    /// Whether something special is the case, which is rarer in calm series.
    fn is_odd(&mut self, one_in: u32) -> bool {
        let calm = self.calm;
        self.is(one_in * calm)
    }
    fn is(&mut self, one_in: u32) -> bool {
        self.random.below(one_in) == 0
    }

    fn of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.random.below(all.len() as u32) as usize]
    }

    fn situation(&mut self) -> Situation {
        let player = (!self.is_odd(12)).then(|| Player {
            is_dying: self.is_odd(10),
            is_aiming: self.is_odd(10),
            changes_power_armor: self.is_odd(8),
            is_led: self.is_odd(10),
            blocks_pipboy: self.is_odd(8),
            has_light: !self.is(4),
            commands: self.of(&[Commanded::Nobody, Commanded::Nobody, Commanded::Somebody, Commanded::Healer]),
        });
        Situation {
            is_typing: self.is_odd(5),
            plays_video: self.is_odd(20),
            is_paused: self.is_odd(3),
            blocks_pause_menu: self.is_odd(6),
            walking_is_direction: self.is(2),
            vats_is_open: self.is_odd(10),
            vats_is_busy: self.is_odd(6),
            terminal_is_open: self.is_odd(5),
            is_fading: self.is_odd(5),
            pause_menu_is_open: self.is(3),
            data_is_ready: !self.is_odd(5),
            starts_new_game: self.is_odd(12),
            can_save: !self.is(4),
            can_load: !self.is(4),
            is_survival: player.is_some() && self.is(4),
            pipboy: if self.is_odd(3) { self.of(&[Pipboy::Opening, Pipboy::InUse]) } else { Pipboy::Away },
            is_dialogue_camera: self.is_odd(10),
            player,
        }
    }

    fn meaning(&mut self) -> Meaning {
        let known = self.of(Known::ALL);
        let known = if self.is(2) { self.favorite } else { known };
        match self.random.below(12) {
            0 => Meaning::Nothing,
            1 => Meaning::Action(Name::new("Jump")),
            2 => Meaning::Forbidden(known.name()),
            _ => Meaning::Action(known.name()),
        }
    }

    fn press(&mut self) -> Press {
        let device = self.of(&Device::ALL);
        let button = match device {
            Device::Keyboard => self.of(&[0x08, 0x0d, 0x1b, 0x20, 0x26, 0x41, 0x45, 0x70, 0xa0, 0xba, 0xff, 0x777]),
            Device::Mouse => self.of(&[0, 1, 2, 3, 0x800, 0x900, 0xa00]),
            Device::Gamepad => self.of(&[1, 2, 0x8, 0x9, 0xa, 0x10, 0x20, 0x1000, 0x2000]),
        };
        let held = self.of(&[0.0, 0.1, 0.299, 0.3, 0.35, 0.4, 1.0]);
        let value = if self.is(3) { 0.0 } else { self.of(&[1.0, 1.0, 0.4]) };
        Press { device, button: Button(button), value, held }
    }

    fn event(&mut self) -> Event {
        let directions =
            [None, Some(Direction::Up), Some(Direction::Right), Some(Direction::Down), Some(Direction::Left)];
        let meaning = self.meaning();
        match self.random.below(14) {
            0 => Event { signal: Signal::Typed(self.of(&['a', 'é', '\r', '語'])), meaning: Meaning::Nothing },
            1 => Event { signal: Signal::Connection(self.is(2)), meaning: Meaning::Nothing },
            2 => Event { signal: Signal::MouseMove([3, -4]), meaning },
            3 => Event { signal: Signal::Cursor([30, 40]), meaning },
            4 | 5 => {
                let side = self.of(&[Side::Left, Side::Right]);
                let position = [self.random.signed_unit(), self.random.signed_unit()];
                let (before, now) = (self.of(&directions), self.of(&directions));
                let meaning = if self.is(3) { meaning } else { Meaning::Action(Known::LeftStick.name()) };
                Event { signal: Signal::Stick { side, position, before, now }, meaning }
            }
            _ => Event { signal: Signal::Button(self.press()), meaning },
        }
    }
}

/// Our half of the input, with the tables of the original.
pub fn our_input() -> Input {
    let program = std::fs::read(program()).unwrap();
    Input::new(&Tables::find(&program).unwrap(), None, input::Settings::default()).unwrap()
}

fn program() -> std::path::PathBuf {
    std::env::var_os("F4_EXE").map_or_else(
        || std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/kit/game/Fallout4.exe"),
        Into::into,
    )
}

/// The original and ours, which get the same.
struct Both<'a> {
    game: &'a Game,
    original: Original,
    input: &'a mut Input,
    keys: Keys,
    /// A layer that only this test has, by its number and as the object of the game.
    layer: (LayerId, Address),
}

impl<'a> Both<'a> {
    fn new(game: &'a Game, original: Original, input: &'a mut Input, seed: u32) -> Self {
        let mut keys = Keys::default();
        keys.settings = game.settings(seed % 4);
        // SAFETY: a variable of the game.
        unsafe { *game.global(place_of::LAST_REPEAT) = 0.0f32 };
        // The handlers of the game are made anew.
        call!(game, 0x1_412a_8630, (Address), original.keys);
        call!(game, 0x1_412a_80f0, (Address), original.keys);

        let mut layer: Address = std::ptr::null_mut();
        let label = c"Test".as_ptr();
        let layers = original.layers;
        call!(game, 0x1_41b2_0a70, (Address, *mut Address, *const c_char) -> Address, layers, &mut layer, label);
        let number = LayerId(get(layer, 0));
        assert_eq!(input.layers.allocate("Test"), Some(number), "{seed}");
        Self { game, original, input, keys, layer: (number, layer) }
    }

    /// Lets the layer allow or forbid something.
    fn change_layer(&mut self, random: &mut Choices) {
        type Change = (Address, LayerId, u32, bool, u32);
        const SCRIPT: u32 = 3;

        let actions = random.of(&[Actions::PIPBOY, Actions::MENU, Actions::VATS, Actions::FIGHTING]);
        let features = random.of(&[Features::VATS, Features::PIPBOY_LIGHT]);
        let is_allowed = !random.is(3);
        let (number, _) = self.layer;
        self.input.layers.set_actions(number, actions, is_allowed, Sender::Script);
        self.input.layers.set_features(number, features, is_allowed, Sender::Script);
        let changes: [(usize, Change); 2] = [
            (0x1_41b2_1ea0, (self.original.layers, number, actions.bits(), is_allowed, SCRIPT)),
            (0x1_41b2_1fc0, (self.original.layers, number, features.bits(), is_allowed, SCRIPT)),
        ];
        for (address, (layers, number, bits, is_allowed, sender)) in changes {
            call!(self.game, address, (Address, u32, u32, bool, u32), layers, number.0, bits, is_allowed, sender);
        }
    }

    /// Hands out the events of a frame on both sides. Returns what both did.
    fn hand_out(&mut self, events: &[Event], seconds: f32, situation: &Situation) -> Vec<String> {
        // SAFETY: a variable of the game.
        unsafe { *self.game.global(place_of::SECONDS) = seconds };
        let mut theirs: Vec<_> = events.iter().map(|event| OriginalEvent::new(self.game, event)).collect();
        self.original.hand_out(self.game, &mut theirs);
        let mut log = WORLD.with(|world| world.log.take());
        log.retain(|line| !NO_DIRECTION.contains(&&**line));
        let rest = events.iter().zip(&theirs).filter(|(_, theirs)| theirs.handled != OriginalEvent::IS_OVER);
        let rest: Vec<_> = rest.map(|(event, _)| *event).collect();

        let ours = self.keys.hand_out(events, seconds, situation, self.input);
        assert_eq!(self.told(&ours.requests), log, "{events:#?} {situation:#?}");
        assert_eq!(ours.rest, rest, "{events:#?} {situation:#?}");

        let (layers, pipboy) = (self.original.layers, Actions::PIPBOY);
        let allows = call!(self.game, 0x1_41b2_0ce0, (Address, u32) -> bool, layers, pipboy.bits());
        assert_eq!(self.input.layers.allow_actions(pipboy), allows);
        log
    }

    fn told(&self, requests: &[Request]) -> Vec<String> {
        requests.iter().flat_map(|request| told(self.game, request)).collect()
    }

    /// Takes the picture that somebody wants, and may ask for the next one.
    fn take_screenshot(&mut self, asks: bool) {
        let keys = self.original.keys;
        assert_eq!(call!(self.game, 0x1_412a_7bf0, (Address) -> bool, keys), self.keys.take_screenshot());
        if asks {
            for _ in 0..2 {
                assert_eq!(call!(self.game, 0x1_412a_7c30, (Address) -> bool, keys), self.keys.ask_for_screenshot());
            }
        }
    }

    fn change_window(&mut self, is_in_front: bool, situation: &Situation) {
        let address = if is_in_front { 0x1_412a_7e40 } else { 0x1_412a_7c50 };
        call!(self.game, address, (Address), self.original.keys);
        let requests = self.keys.window_changed(is_in_front, situation);
        let theirs = WORLD.with(|world| world.log.take());
        assert_eq!(self.told(&requests), theirs, "{is_in_front} {situation:#?}");
    }

    /// Lets both sides give back their layers, also that of the camera.
    fn finish(mut self, random: &mut Random) {
        /// Long enough for everything to be over.
        const LONG: f32 = 100.0;

        self.original.set_situation(self.game, &Situation::default(), random);
        self.hand_out(&[], LONG, &Situation::default());
        let (number, layer) = self.layer;
        call!(self.game, 0x1_41b2_2460, (Address) -> i32, layer);
        self.input.layers.release(number);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_keys_do_the_same() {
    const SERIES: u32 = 6_000;
    const FRAMES: u32 = 50;
    /// How the notes of everything begin that has to happen often enough.
    const ALL: &str = "key mouse wheel letter stick gamepad task vats console camera pause picture page pipboy \
                       unavailable light end";

    let mut game = game();
    let original = original(&mut game);
    let mut input = our_input();
    let mut counts = BTreeMap::<String, u32>::new();
    for seed in 0..SERIES {
        let mut random = Choices::new(seed);
        let mut both = Both::new(&game, original, &mut input, seed);
        let mut situation = random.situation();
        for _ in 0..FRAMES {
            if random.is(3) {
                situation = random.situation();
                connect_gamepad(both.input, random.is(3));
            }
            original.set_situation(&game, &situation, &mut random.random);
            if random.is(4) {
                both.change_layer(&mut random);
            }
            let events: Vec<_> = (0..random.random.below(4)).map(|_| random.event()).collect();
            for line in both.hand_out(&events, random.of(&[0.016, 0.05, 0.18]), &situation) {
                *counts.entry(line.split(' ').next().unwrap().to_owned()).or_default() += 1;
            }
            both.take_screenshot(random.is(8));
            // The original asks for the difficulty of the player without looking whether there is one.
            if random.is(6) && situation.player.is_some() {
                both.change_window(random.is(3), &situation);
            }
        }
        both.finish(&mut random.random);
    }
    println!("{counts:?}");
    for what in ALL.split_whitespace() {
        assert!(counts.get(what).is_some_and(|count| *count > 100), "{what} is too rare: {counts:?}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn every_key_has_the_same_number_in_flash() {
    let mut game = game();
    let original = original(&mut game);
    let mut input = our_input();
    connect_gamepad(&mut input, false);
    let situation = Situation { player: Some(Player::default()), ..Situation::default() };
    original.set_situation(&game, &situation, &mut Random::new(1));
    let mut found = 0;
    for button in 0..0x1_0000 {
        for (value, held) in [(1.0, 0.0), (0.0, 0.2)] {
            let press = Press { device: Device::Keyboard, button: Button(button), value, held };
            let event = Event { signal: Signal::Button(press), meaning: Meaning::Nothing };
            original.hand_out(&game, &mut [OriginalEvent::new(&game, &event)]);
            let ours = Keys::default().hand_out(&[event], 0.01, &situation, &mut input);
            let requests: Vec<_> = ours.requests.iter().flat_map(|request| told(&game, request)).collect();
            let theirs = WORLD.with(|world| world.log.take());
            found += theirs.len();
            assert_eq!(requests, theirs, "{button:#x}");
        }
    }
    assert!(found > 150, "{found}");
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_events_move_the_mouse() {
    let mut game = game();
    original(&mut game);
    let mut random = Choices::new(5);
    let mut counts = [0; 2];
    for _ in 0..5_000 {
        let mut event = random.event();
        if random.is(3) && event.meaning != Meaning::Nothing {
            event.meaning = Meaning::Action(Known::Cursor.name());
        }
        let theirs = OriginalEvent::new(&game, &event);
        let theirs = call!(game, 0x1_4211_3e50, (Address, *const OriginalEvent) -> bool, memory(0x10), &theirs);
        assert_eq!(moves_cursor(&event), theirs, "{event:?}");
        counts[usize::from(theirs)] += 1;
    }
    assert!(counts.iter().all(|count| *count > 300), "{counts:?}");
}
