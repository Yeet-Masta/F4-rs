//! `f4_platform::input` against the game's own control map, devices, layers and rumble.
//!
//! The game makes its objects with its own constructors. Only what it asks Windows for comes from here: the gamepad, the
//! kind of keyboard, and the file with the player's controls.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::{CStr, CString, c_char, c_int, c_void},
    fs,
    path::Path,
    ptr, slice,
    sync::LazyLock,
};

use f4_core::{name::Name, random::Random};
use f4_formats::save::Save;
use f4_oracle::game::{Game, game, text};
use f4_platform::input::{
    Hardware, Input, Settings,
    buttons::{Button, Device},
    controls::{Context, Controls},
    event::{Event, Meaning, Signal},
    gamepad::{self, Direction, Pointing, Repeat, Side},
    keyboard::{Keyboard, key_of_windows},
    layers::{Actions, Allowed, Change, Features, LayerId, Layers, Sender},
    mouse::Mouse,
    rumble::{Motor, Pattern, Strength},
    tables::{Layout, Tables},
};
use f4_save::{FormNumbers, Part, PartContents, Reader, Writer, player::InputLayers};
use proptest::prelude::*;

/// Where the game has its table of controls.
const CONTROLS: usize = 0x1_42e0_b7e0;
/// Where the game has the value of `bGamepadEnable:General`.
const GAMEPAD_IS_ON: usize = 0x1_4384_6340;
/// Where the game keeps the address of its queue of events.
const QUEUE: usize = 0x1_45a5_fa60;

type Address = *mut c_void;

/// What Windows and the file system say, and what the game told them. The game runs in the thread that asks it.
#[derive(Default)]
struct Outside {
    gamepad: Cell<Option<gamepad::State>>,
    layout: Cell<u16>,
    file: RefCell<Vec<u8>>,
    file_position: Cell<usize>,
    strength: Cell<Option<Strength>>,
    color: Cell<Option<Option<[u32; 3]>>>,
    changes: RefCell<Vec<Change>>,
}

thread_local! {
    static OUTSIDE: Outside = Outside::default();
}

/// Functions of Windows, of the C library and of the file system that the game calls here.
mod outside {
    use super::{Address, OUTSIDE, Strength, c_char, c_int, c_void, gamepad, slice};

    const NOT_CONNECTED: u32 = 1167;

    pub unsafe extern "win64" fn scan(text: *const c_char, format: *const c_char, number: *mut c_int) -> c_int {
        // SAFETY: the game asks for one number each time.
        unsafe { libc::sscanf(text, format, number) }
    }

    pub unsafe extern "win64" fn find_byte(data: *const c_void, byte: c_int, size: usize) -> *mut c_void {
        // SAFETY: the game vouches for its arguments.
        unsafe { libc::memchr(data, byte, size) }
    }

    pub unsafe extern "win64" fn gamepad_exists(index: u32, _: u32, _: Address) -> u32 {
        if index == 0 && OUTSIDE.with(|outside| outside.gamepad.get()).is_some() { 0 } else { NOT_CONNECTED }
    }

    pub unsafe extern "win64" fn gamepad_state(_: u32, state: *mut u8) -> u32 {
        let Some(gamepad::State { buttons, triggers, left, right }) = OUTSIDE.with(|outside| outside.gamepad.get())
        else {
            return NOT_CONNECTED;
        };
        // SAFETY: `XINPUT_STATE` has a counter of 4 bytes, and then these.
        unsafe {
            state.add(4).cast::<u16>().write(buttons.bits());
            state.add(6).cast::<[u8; 2]>().write(triggers);
            state.add(8).cast::<[[i16; 2]; 2]>().write([left, right]);
        }
        0
    }

    pub unsafe extern "win64" fn shake(_: u32, speeds: *const [u16; 2]) -> u32 {
        // SAFETY: this is all that `XINPUT_VIBRATION` has.
        let [heavy, light] = unsafe { *speeds };
        OUTSIDE.with(|outside| outside.strength.set(Some(Strength { heavy, light })));
        0
    }

    pub unsafe extern "win64" fn keyboard_layout(name: *mut u8) -> c_int {
        let layout = format!("{:08X}\0", OUTSIDE.with(|outside| outside.layout.get()));
        // SAFETY: Windows writes nine bytes as well.
        unsafe { name.copy_from(layout.as_ptr(), layout.len()) };
        1
    }

    /// Windows' `MAPVK_VSC_TO_VK_EX` for the two keys that the game asks for.
    pub unsafe extern "win64" fn map_key(code: u32, _: u32) -> u32 {
        match code {
            0x2a => 0xa0,
            0x36 => 0xa1,
            _ => 0xff00,
        }
    }

    pub unsafe extern "win64" fn no_file(_: *const c_char, _: c_int) -> c_int {
        -1
    }

    pub unsafe extern "win64" fn open(file: *mut usize, _: *const c_char, _: u32, _: usize, _: bool) -> *mut usize {
        #[repr(C)]
        struct Functions(
            [usize; 5],
            unsafe extern "win64" fn(Address, *mut u8, u64) -> u64,
            unsafe extern "win64" fn(Address, *const u8, u64) -> u64,
        );
        static FUNCTIONS: Functions = Functions([0; 5], read, write);

        OUTSIDE.with(|outside| outside.file_position.set(0));
        // SAFETY: a file begins with its functions, of which the game calls these two, and has its position behind them.
        unsafe { file.cast::<[usize; 2]>().write([&raw const FUNCTIONS as usize, 0]) };
        file
    }

    unsafe extern "win64" fn read(_: Address, buffer: *mut u8, size: u64) -> u64 {
        OUTSIDE.with(|outside| {
            let file = outside.file.borrow();
            let rest = &file[outside.file_position.get()..];
            let size = rest.len().min(size as usize);
            outside.file_position.update(|position| position + size);
            // SAFETY: the game has room for what it asks for.
            unsafe { buffer.copy_from(rest.as_ptr(), size) };
            size as u64
        })
    }

    unsafe extern "win64" fn write(_: Address, data: *const u8, size: u64) -> u64 {
        // SAFETY: the game vouches for its arguments.
        let data = unsafe { slice::from_raw_parts(data, size as usize) };
        OUTSIDE.with(|outside| outside.file.borrow_mut().extend(data));
        size
    }

    pub unsafe extern "win64" fn open_to_write(_: Address, _: bool, _: bool) -> bool {
        OUTSIDE.with(|outside| outside.file.borrow_mut().clear());
        true
    }

    pub unsafe extern "win64" fn file_size(_: Address) -> u64 {
        OUTSIDE.with(|outside| outside.file.borrow().len() as u64)
    }

    pub unsafe extern "win64" fn nothing(_: Address) -> usize {
        0
    }

    pub unsafe extern "win64" fn no_other_gamepad(_: c_int, _: c_int, _: c_int, _: Address) -> c_int {
        -1
    }

    pub unsafe extern "win64" fn shine(_: Address, color: *const [u32; 3]) {
        // SAFETY: the game passes three numbers.
        OUTSIDE.with(|outside| outside.color.set(Some(Some(unsafe { *color }))));
    }

    pub unsafe extern "win64" fn shine_as_usual(_: Address) {
        OUTSIDE.with(|outside| outside.color.set(Some(None)));
    }
}

/// Lets the game get what it asks for from [`outside`].
fn connect(game: &mut Game) {
    let imports: [(usize, *const c_void); 9] = [
        (0x1_42c1_7fd8, outside::scan as *const c_void),
        (0x1_42c1_7ad0, outside::find_byte as *const c_void),
        (0x1_42c1_83e0, outside::gamepad_exists as *const c_void),
        (0x1_42c1_83e8, outside::gamepad_state as *const c_void),
        (0x1_42c1_83f0, outside::shake as *const c_void),
        (0x1_42c1_8130, outside::keyboard_layout as *const c_void),
        (0x1_42c1_8100, outside::map_key as *const c_void),
        (0x1_42c1_7ab8, outside::no_file as *const c_void),
        (0x1_42c1_7130, outside::nothing as *const c_void),
    ];
    for (place, function) in imports {
        // SAFETY: a place in the game's table of imports. The functions have the signatures of those they stand for.
        unsafe { *game.global(place) = function };
    }
    let functions: [(usize, *const c_void); 9] = [
        (0x1_41b5_4c50, outside::open as *const c_void),
        (0x1_41b5_5170, outside::open_to_write as *const c_void),
        (0x1_41b5_5a20, outside::file_size as *const c_void),
        (0x1_41b5_4f60, outside::nothing as *const c_void),
        (0x1_41b5_4da0, outside::nothing as *const c_void),
        // The library for the gamepads of a PlayStation.
        (0x1_41b3_2bf0, outside::nothing as *const c_void),
        (0x1_41b3_2d20, outside::no_other_gamepad as *const c_void),
        (0x1_41b3_1f60, outside::shine as *const c_void),
        (0x1_41b3_1f80, outside::shine_as_usual as *const c_void),
    ];
    for (address, function) in functions {
        // SAFETY: the signatures are those of the originals, and no other test in this program needs them.
        unsafe { game.replace(address, function) };
    }
}

/// An array of the game.
#[repr(C)]
#[derive(Clone, Copy)]
struct Array<T> {
    items: *const T,
    room: u64,
    count: u32,
}

impl<T> Array<T> {
    fn items(&self) -> &[T] {
        // SAFETY: the game keeps the address and the count together.
        if self.count == 0 { &[] } else { unsafe { slice::from_raw_parts(self.items, self.count as usize) } }
    }
}

/// `ControlMap::UserEventMapping`.
#[repr(C)]
struct OriginalMapping {
    action: usize,
    button: i32,
    line: u8,
    is_remappable: bool,
    is_linked: bool,
    group: u32,
}
const _: () = assert!(size_of::<OriginalMapping>() == 0x18);

/// A mapping in a form that both sides have. Names have the spelling that each side saw first, so without case.
type Row = (String, i32, u8, bool, bool, u32);

/// The game's objects for input.
struct Original<'a> {
    game: &'a Game,
    controls: Address,
    layers: Address,
    devices: Address,
}

/// Memory for an object of the game, which is never freed, as others refer to it.
fn memory(size: usize) -> Address {
    Box::leak(vec![0u128; size.div_ceil(16)].into_boxed_slice()).as_mut_ptr().cast()
}

/// Calls a function of the game with these arguments.
macro_rules! call {
    ($game:expr, $address:literal, ($($type:ty),*) $(-> $result:ty)?, $($argument:expr),*) => {
        // SAFETY: the signature is that of the original, and what the arguments point to lives on.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}

impl<'a> Original<'a> {
    /// Lets the game make them, with the file that [`Outside`] has.
    fn new(game: &'a Game) -> Self {
        let layers = memory(0x200);
        call!(game, 0x1_41b2_0510, (Address, bool) -> Address, layers, true);
        // A new or loaded game begins with this. Before that, layers that nobody holds forbid everything.
        call!(game, 0x1_41b2_17d0, (Address), layers);
        for (source, sink) in [(0x08, sinks::ACTIONS), (0x60, sinks::FEATURES), (0xb8, sinks::FREED)] {
            let sink = Box::leak(Box::new(sink)) as *mut _ as Address;
            // SAFETY: the three sources of events of the original lie there.
            let source = unsafe { layers.byte_add(source) };
            call!(game, 0x1_41b2_5170, (Address, Address), source, sink);
        }
        let controls = memory(0x150);
        call!(game, 0x1_41b2_7830, (Address) -> Address, controls);
        call!(game, 0x1_41b2_c360, (Address) -> Address, memory(0xf00));
        let devices = memory(0x40);
        call!(game, 0x1_41b2_bd10, (Address) -> Address, devices);
        Self { game, controls, layers, devices }
    }

    /// The game's name for this text, with its address.
    fn name(&self, name: &str) -> usize {
        let name = CString::new(name).unwrap();
        let mut made = 0usize;
        call!(self.game, 0x1_41b4_1d40, (*mut usize, *const c_char) -> Address, &mut made, name.as_ptr());
        made
    }

    /// The text of a name of the game.
    fn text(&self, name: usize) -> String {
        let text = call!(self.game, 0x1_41b4_1fe0, (*const usize) -> *const u8, &name);
        // SAFETY: names end with a zero.
        f4_formats::reader::text(unsafe { CStr::from_ptr(text.cast()) }.to_bytes()).into_owned()
    }

    fn device(&self, device: Device) -> Address {
        // SAFETY: the manager has its devices in this order behind its first field.
        unsafe { *self.devices.cast::<Address>().add(1 + device as usize) }
    }

    fn rows(&self, context: Context, device: Device) -> Vec<Row> {
        // SAFETY: the control map has the addresses of its contexts behind its first field, and each of them three arrays.
        let mappings = unsafe {
            let context = *self.controls.cast::<*const [Array<OriginalMapping>; 3]>().add(1 + context as usize);
            let Some(devices) = context.as_ref() else { return Vec::new() };
            devices[device as usize].items()
        };
        mappings
            .iter()
            .map(|it| {
                let action = self.text(it.action).to_lowercase();
                (action, it.button, it.line, it.is_remappable, it.is_linked, it.group)
            })
            .collect()
    }

    fn contexts(&self) -> Vec<u32> {
        // SAFETY: the stack of contexts is there.
        unsafe { (*self.controls.byte_add(0x128).cast::<Array<u32>>()).items() }.to_vec()
    }

    fn parse(&self, map: &str) {
        // SAFETY: the count of the links between mappings, which the original only ever adds to.
        unsafe { *self.controls.byte_add(0x120).cast::<u32>() = 0 };
        let map = CString::new(map).unwrap();
        call!(self.game, 0x1_41b2_a1d0, (Address, *const c_char), self.controls, map.as_ptr());
        self.resolve();
    }

    /// Finds out again which buttons linked mappings have. Ours does that by itself.
    fn resolve(&self) {
        call!(self.game, 0x1_41b2_8b90, (Address), self.controls);
    }

    fn poll(&self, seconds: f32) -> Vec<OriginalEvent> {
        call!(self.game, 0x1_41b2_be30, (Address, f32), self.devices, seconds);
        let mut events = Vec::new();
        // SAFETY: the queue has its first and its last event there, and each event the address of the next one. The
        // original sets the time of an event to -1 when it is free.
        unsafe {
            let queue = *self.game.global::<Address>(QUEUE);
            let first = queue.byte_add(0xee0).cast::<[*mut OriginalEvent; 2]>();
            let mut next = (*first)[0];
            while let Some(event) = next.as_mut() {
                events.push(ptr::read(event));
                next = event.next;
                event.time = u32::MAX;
                event.next = ptr::null_mut();
            }
            *first = [ptr::null_mut(); 2];
        }
        events
    }
}

/// Any event of the game. What lies behind `time` depends on its kind.
#[repr(C)]
struct OriginalEvent {
    functions: usize,
    device: i32,
    device_id: i32,
    kind: u32,
    next: *mut Self,
    time: u32,
    handled: u32,
    action: usize,
    button: i32,
    is_disabled: bool,
    values: [u32; 4],
}
const _: () = assert!(std::mem::offset_of!(OriginalEvent, values) == 0x38);

/// Objects that the game tells about changes of layers.
mod sinks {
    use super::{Actions, Address, Change, Features, LayerId, OUTSIDE, Sender};

    type Told = unsafe extern "win64" fn(Address, *const [u32; 3], Address) -> u32;
    pub struct Sink(#[expect(dead_code, reason = "the game reads it")] &'static [Option<Told>; 2]);

    pub const ACTIONS: Sink = Sink(&[None, Some(actions)]);
    pub const FEATURES: Sink = Sink(&[None, Some(features)]);
    pub const FREED: Sink = Sink(&[None, Some(freed)]);

    fn note(change: Change) -> u32 {
        OUTSIDE.with(|outside| outside.changes.borrow_mut().push(change));
        0
    }

    fn sender(number: u32) -> Sender {
        [Sender::Nobody, Sender::Gameplay, Sender::Menu, Sender::Script][number as usize]
    }

    unsafe extern "win64" fn actions(_: Address, event: *const [u32; 3], _: Address) -> u32 {
        // SAFETY: the event has what is allowed now and before, and who changed it.
        let [now, before, by] = unsafe { *event };
        let [now, before] = [now, before].map(Actions::from_bits_retain);
        note(Change::Actions { before, now, sender: sender(by) })
    }

    unsafe extern "win64" fn features(_: Address, event: *const [u32; 3], _: Address) -> u32 {
        // SAFETY: as above.
        let [now, before, by] = unsafe { *event };
        let [now, before] = [now, before].map(Features::from_bits_retain);
        note(Change::Features { before, now, sender: sender(by) })
    }

    unsafe extern "win64" fn freed(_: Address, event: *const [u32; 3], _: Address) -> u32 {
        // SAFETY: the event is the number of the layer.
        note(Change::Freed(LayerId(unsafe { *event.cast() })))
    }
}

fn program() -> Vec<u8> {
    let path = std::env::var_os("F4_EXE")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/kit/game/Fallout4.exe"), Into::into);
    fs::read(path).unwrap()
}

static TABLES: LazyLock<Tables<'static>> = LazyLock::new(|| Tables::find(program().leak()).unwrap());

/// Runs `check` with the game's objects and ours, in the same state.
fn compare(layout: Option<Layout>, seed: u32, check: impl FnOnce(&Original, &mut Input)) {
    let mut game = game();
    connect(&mut game);
    OUTSIDE.with(|outside| {
        outside.gamepad.set(None);
        outside.file.borrow_mut().clear();
        outside.layout.set(match layout {
            None => 0x409,
            Some(Layout::German) => 0x407,
            Some(Layout::French) => 0x40c,
            Some(Layout::Italian) => 0x410,
            Some(Layout::Spanish) => 0x80a,
        });
    });
    let settings = Settings { gamepad: game.settings(seed), rumble: game.settings(seed), light: game.settings(seed) };
    // Made-up settings could leave the gamepad off.
    let settings = Settings { gamepad: gamepad::Settings { is_on: true, ..settings.gamepad }, ..settings };
    // SAFETY: the value of `bGamepadEnable:General`.
    unsafe { *game.global(GAMEPAD_IS_ON) = true };
    let mut ours = Input::new(&TABLES, layout, settings).unwrap();
    let original = Original::new(&game);
    OUTSIDE.with(|outside| outside.changes.borrow_mut().clear());
    check(&original, &mut ours);
}

fn our_rows(controls: &Controls, context: Context, device: Device) -> Vec<Row> {
    let row = |it: &f4_platform::input::controls::Mapping| {
        let action = it.action.to_lowercase();
        (action, it.button.0, it.line, it.is_remappable, it.is_linked, it.group.bits())
    };
    controls.mappings(context, device).iter().map(row).collect()
}

fn check_controls(original: &Original, controls: &Controls) {
    for context in Context::ALL {
        for device in Device::ALL {
            let ours = our_rows(controls, context, device);
            assert_eq!(ours, original.rows(context, device), "{context:?} {device:?}");
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_tables_are_those_that_the_game_uses() {
    const LAYOUTS: [Option<Layout>; 5] =
        [None, Some(Layout::German), Some(Layout::French), Some(Layout::Italian), Some(Layout::Spanish)];

    let program = program();
    let tables = Tables::find(&program).unwrap();
    // SAFETY: the game passes this address to the function that reads the control map.
    assert_eq!(tables.controls, unsafe { text(game().global(CONTROLS)) });
    for layout in LAYOUTS {
        compare(layout, 0, |original, ours| {
            let mut named = 0;
            for device in Device::ALL {
                for button in (0..0x1_0000).map(Button) {
                    let (mut name, mut key) = (0usize, u32::MAX);
                    let theirs = original.device(device);
                    let game = original.game;
                    let has_name =
                        call!(game, 0x1_41b2_f9b0, (Address, i32, *mut usize) -> bool, theirs, button.0, &mut name);
                    call!(game, 0x1_41b2_fae0, (Address, i32, *mut u32) -> bool, theirs, button.0, &mut key);
                    let names = ours.names(device);
                    let theirs_name = has_name.then(|| original.text(name));
                    assert_eq!(names.name(button), theirs_name.as_deref(), "{layout:?} {device:?} {button:?}");
                    assert_eq!(names.menu_key(button), has_name.then_some(key), "{layout:?} {device:?} {button:?}");
                    if layout.is_none()
                        && let Some(text) = theirs_name
                    {
                        let found = call!(game, 0x1_41b2_fa50, (Address, *const usize) -> i32, theirs, &name);
                        assert_eq!(names.button(&text), Some(Button(found)));
                        named += 1;
                    }
                }
            }
            assert!(layout.is_some() || named == 115 + 11 + 18, "{named} names");
        });
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn every_key_means_the_same_in_every_context() {
    compare(None, 0, |original, ours| {
        check_controls(original, &ours.controls);
        let all = Context::ALL.iter().flat_map(|&context| Device::ALL.map(|device| (context, device)));
        let count: usize = all.map(|(context, device)| ours.controls.mappings(context, device).len()).sum();
        assert!(count > 300, "only {count} mappings");
        assert!(Context::ALL.iter().all(|&context| !original.rows(context, Device::Gamepad).is_empty()
            || matches!(context, Context::DebugText | Context::RobotAddition)));
    });
}

/// A control map with the original's columns and made-up contents, some of them odd.
fn made_up_map() -> impl Strategy<Value = String> {
    let names = || prop::sample::select(vec!["Forward", "Look", "Jump", "Activate", "Cursor", "Melee", "jump", "Save"]);
    let key = || prop::sample::select(vec!["0xff", "0x1", "0x2", "3", "0xA", "0x1000", " 0x7", "0xfffffff0", "what"]);
    let keys = || {
        prop_oneof![
            8 => key().prop_map(String::from),
            2 => (key(), key()).prop_map(|(first, second)| format!("{first},{second}")),
            1 => names().prop_map(|name| format!("!{name}")),
            1 => (names(), names()).prop_map(|(first, second)| format!("!{first},!{second}")),
        ]
    };
    let flag = || prop::sample::select(vec!["0", "1"]);
    let group = prop::sample::select(vec!["", "\t0x1", "\t0x10", "\t0", "\t0x108", "\t0x4", "\t\t0xC", "\tffffffff"]);
    let line = (names(), [keys(), keys(), keys()], [flag(), flag(), flag()], group)
        .prop_map(|(name, [a, b, c], [d, e, f], group)| format!("{name}\t\t{a}\t{b}\t{c}\t\t{d}\t{e}\t{f}{group}\n"));
    let line =
        prop_oneof![12 => line, 2 => Just("\n".into()), 1 => Just("// more\n".into()), 1 => Just("\t x\n".into())];
    prop::collection::vec(line, 1..90).prop_map(|lines: Vec<String>| lines.concat())
}

/// A series of numbers to choose what happens next.
struct Choices(Random);

impl Choices {
    fn new(seed: u32) -> Self {
        Self(Random::new(seed))
    }

    fn below(&mut self, limit: u32) -> u32 {
        self.0.below(limit)
    }

    fn one_in(&mut self, count: u32) -> bool {
        self.below(count) == 0
    }

    fn of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len() as u32) as usize]
    }
}

fn many(cases: u32) -> ProptestConfig {
    ProptestConfig { failure_persistence: None, ..ProptestConfig::with_cases(cases) }
}

/// The names of all actions that the player can change, and some others.
fn actions(controls: &Controls) -> Vec<Name> {
    let lists = Context::ALL.iter().flat_map(|&context| Device::ALL.map(|device| controls.mappings(context, device)));
    let mut actions: Vec<_> = lists.flatten().map(|mapping| mapping.action).collect();
    actions.sort_by_key(|name| name.to_lowercase());
    actions.dedup();
    actions.push(Name::new("No such action"));
    actions
}

proptest! {
    #![proptest_config(many(300))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn made_up_maps_are_read_alike(map in made_up_map()) {
        compare(None, 0, |original, _| {
            original.parse(&map);
            check_controls(original, &Controls::parse(&map).unwrap());
        });
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn players_change_their_controls_alike(seed: u32) {
        let mut choices = Choices::new(seed);
        compare(None, 0, |original, ours| {
            let controls = &mut ours.controls;
            let actions = actions(controls);
            for _ in 0..30 {
                let (action, device) = (choices.of(&actions), choices.of(&Device::ALL));
                let taken: Vec<_> = Context::ALL.iter().flat_map(|&context| controls.mappings(context, device)).collect();
                let button = match choices.below(8) {
                    0 => Button(choices.below(300) as i32),
                    _ => taken[choices.below(taken.len() as u32) as usize].button,
                };
                let name = original.name(&action);
                let theirs = call!(original.game, 0x1_41b2_7d50, (Address, *const usize, u32, i32) -> bool,
                    original.controls, &name, device as u32, button.0);
                original.resolve();
                assert_eq!(controls.remap(action, device, button), theirs, "{action} {device:?} {button:?}");
                check_controls(original, controls);
            }

            call!(original.game, 0x1_41b2_7e60, (Address), original.controls);
            let stored = OUTSIDE.with(|outside| outside.file.borrow().clone());
            assert_eq!(controls.custom(), stored);
            check_controls(original, controls);

            call!(original.game, 0x1_41b2_82b0, (Address), original.controls);
            original.resolve();
            let mut again = controls.clone();
            again.reset();
            check_controls(original, &again);

            // The next time that the game starts, it reads the file.
            let restarted = Original::new(original.game);
            controls.reset();
            controls.apply_custom(&stored).unwrap();
            check_controls(&restarted, controls);
        });
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_contexts_count(seed: u32) {
        let mut choices = Choices::new(seed);
        compare(None, 0, |original, ours| {
            let controls = &mut ours.controls;
            let actions = actions(controls);
            for _ in 0..60 {
                let context = if choices.one_in(3) {
                    choices.of(&[Context::Gameplay, Context::Console])
                } else {
                    choices.of(&Context::ALL)
                };
                if choices.one_in(3) {
                    let theirs = call!(original.game, 0x1_41b2_8690, (Address, u32) -> bool, original.controls, context as u32);
                    assert_eq!(controls.pop(context), theirs);
                } else {
                    controls.push(context);
                    call!(original.game, 0x1_41b2_85a0, (Address, u32), original.controls, context as u32);
                }
                let contexts: Vec<_> = controls.contexts().iter().map(|&context| context as u32).collect();
                assert_eq!(contexts, original.contexts());

                let action = choices.of(&actions);
                let name = original.name(&action);
                let theirs = call!(original.game, 0x1_41b2_87d0, (Address, *const usize) -> bool, original.controls, &name);
                assert_eq!(controls.is_defined(action), theirs, "{action}");
            }
        });
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn labels_are_the_same(seed: u32) {
        let mut choices = Choices::new(seed);
        compare(None, 0, |original, ours| {
            let has_gamepad = choices.one_in(2);
            let mut hardware = MadeUp { gamepad: has_gamepad.then(gamepad::State::default), ..MadeUp::default() };
            hardware.tell(original);
            original.poll(0.1);
            ours.poll(&mut hardware, 0.1);
            let mut names: Vec<String> = actions(&ours.controls).iter().map(ToString::to_string).collect();
            names.extend(["Xenon_A", "PSN_Select", "_Dpad_None", "DPad_Up", "Up", "xenon_a"].map(String::from));
            for _ in 0..40 {
                // A remapped action can have a key without a name.
                if choices.one_in(4) {
                    let (action, button) = (Name::new("Jump"), Button(choices.below(256) as i32));
                    let name = original.name(&action);
                    ours.controls.remap(action, Device::Keyboard, button);
                    call!(original.game, 0x1_41b2_7d50, (Address, *const usize, u32, i32) -> bool,
                        original.controls, &name, 0, button.0);
                    original.resolve();
                }
                let number = choices.of(&["", "", ":0", ":16", ":24", ":99", ":x", ":"]);
                let action = format!("{}{number}", choices.of(&names.iter().collect::<Vec<_>>()));
                let size = [None, Some(30)][choices.below(2) as usize];
                let (theirs, is_bound) = original_label(original, has_gamepad, &action, size);
                let label = ours.label(&action);
                assert_eq!(label.html(size), theirs, "{action}");
                assert_eq!(!matches!(label, f4_platform::input::pictures::Label::Unbound(_)), is_bound, "{action}");
            }
        });
    }
}

/// What `UIUtils::GetButtonHTMLFromUserEvent` makes of an action, and whether it found a button.
fn original_label(original: &Original, has_gamepad: bool, action: &str, size: Option<u32>) -> (String, bool) {
    /// `BSStringT<char>`.
    #[repr(C)]
    struct Text(*const u8, u64);

    let action = CString::new(action).unwrap();
    let mut name = 0usize;
    call!(original.game, 0x1_41b4_2740, (*mut usize, *const c_char) -> Address, &mut name, action.as_ptr());
    let mut html = Text(ptr::null(), 0);
    let is_bound = {
        let mut label = || call!(original.game, 0x1_412b_ea10, (*const usize, *mut Text, u32) -> bool, &name, &mut html, size.unwrap_or(0));
        // The first time fills the table of pictures. After that the game changes it when a gamepad comes or goes.
        label();
        call!(original.game, 0x1_412c_05b0, (bool), has_gamepad);
        label()
    };
    // SAFETY: the game has made this text.
    (unsafe { text(html.0) }, is_bound)
}

/// Devices for both sides.
#[derive(Clone, Default)]
struct MadeUp {
    /// Keys by what Windows says about them.
    keys: HashMap<(u16, u16, bool), bool>,
    mouse: [bool; 5],
    typed: Vec<char>,
    wheel: Option<i16>,
    moves: Vec<[i32; 2]>,
    cursor: Option<[i16; 2]>,
    gamepad: Option<gamepad::State>,
    strength: Strength,
    color: Option<[u32; 3]>,
}

impl Hardware for MadeUp {
    fn read(&mut self, keyboard: &mut Keyboard, mouse: &mut Mouse) -> Option<gamepad::State> {
        for (&(key, scan_code, is_extended), &is_down) in &self.keys {
            if let Some(key) = key_of_windows(key, scan_code, is_extended) {
                keyboard.set(key, is_down);
            }
        }
        self.typed.iter().for_each(|&character| keyboard.type_character(character));
        for (button, &is_down) in self.mouse.iter().enumerate() {
            mouse.set(Button(button as i32), is_down);
        }
        self.moves.iter().for_each(|&distance| mouse.move_by(distance));
        self.wheel.into_iter().for_each(|distance| mouse.turn_wheel(distance));
        self.cursor.into_iter().for_each(|place| mouse.point_at(place.map(i32::from)));
        self.gamepad
    }

    fn shake(&mut self, strength: Strength) {
        self.strength = strength;
    }

    fn shine(&mut self, color: Option<[u32; 3]>) {
        self.color = color;
    }
}

/// `RAWINPUT` of Windows, for a keyboard or a mouse.
#[repr(C, align(8))]
#[derive(Default)]
struct RawInput {
    header: [u32; 6],
    /// The scan code and the flags of a key. For a mouse, the first one is its flags.
    first: [u16; 2],
    /// Nothing and the number of a key, or what the buttons of a mouse do and how far the wheel was turned.
    second: [u16; 2],
    rest: u32,
    moved: [i32; 2],
}

impl MadeUp {
    /// Sends the same to the game as Windows would.
    fn tell(&self, original: &Original) {
        OUTSIDE.with(|outside| outside.gamepad.set(self.gamepad));
        let (keyboard, mouse) = (original.device(Device::Keyboard), original.device(Device::Mouse));
        for &character in &self.typed {
            call!(original.game, 0x1_41b2_f360, (Address, u32), keyboard, u32::from(character));
        }
        for (&(key, scan_code, is_extended), &is_down) in &self.keys {
            let flags = u16::from(!is_down) | u16::from(is_extended) << 1;
            let input = RawInput { first: [scan_code, flags], second: [0, key], ..RawInput::default() };
            call!(original.game, 0x1_41b2_f180, (Address, *const RawInput), keyboard, &input);
        }
        let raw_mouse = |input: RawInput| {
            call!(original.game, 0x1_41b2_f500, (Address, *const RawInput), mouse, &input);
        };
        for (button, &is_down) in self.mouse.iter().enumerate() {
            let what = 1 << (2 * button + usize::from(!is_down));
            raw_mouse(RawInput { second: [what, 0], ..RawInput::default() });
        }
        self.moves.iter().for_each(|&moved| raw_mouse(RawInput { moved, ..RawInput::default() }));
        if let Some(distance) = self.wheel {
            raw_mouse(RawInput { second: [0x400, distance as u16], ..RawInput::default() });
        }
        if let Some([x, y]) = self.cursor {
            let place = u32::from(x as u16) | u32::from(y as u16) << 16;
            call!(original.game, 0x1_41b2_f5a0, (Address, usize, u32), mouse, 0, place);
        }
    }

    /// Changes some of it for the next frame.
    fn change(&mut self, choices: &mut Choices) {
        const KEYS: [(u16, u16); 24] = [
            (0x57, 0x11),
            (0x45, 0x12),
            (0x09, 0x0f),
            (0x10, 0x2a),
            (0x10, 0x36),
            (0x11, 0x1d),
            (0x12, 0x38),
            (0x2d, 0x52),
            (0x2e, 0x53),
            (0x24, 0x47),
            (0x23, 0x4f),
            (0x21, 0x49),
            (0x22, 0x51),
            (0x25, 0x4b),
            (0x27, 0x4d),
            (0x26, 0x48),
            (0x28, 0x50),
            (0x0c, 0x4c),
            (0x0d, 0x1c),
            (0xff, 0x2a),
            (0xc0, 0x29),
            (0x1b, 0x01),
            (0x90, 0x45),
            (0x13, 0x45),
        ];

        *self = Self { keys: HashMap::new(), ..self.clone() };
        let (key, scan_code) = choices.of(&KEYS);
        self.keys.insert((key, scan_code, choices.one_in(2)), choices.one_in(2));
        let button = choices.below(5) as usize;
        self.mouse[button] ^= choices.one_in(3);
        self.typed = (0..choices.below(3)).map(|_| choices.of(&['a', 'ß', '~', '\u{8}'])).collect();
        self.moves = (0..choices.below(3)).map(|_| [0, 0].map(|_: i32| choices.below(9) as i32 - 4)).collect();
        self.wheel = choices.one_in(4).then(|| choices.of(&[120, -120, 1, -360, i16::MAX, i16::MIN]));
        // The original takes -1 for no place at all.
        self.cursor = choices.one_in(3).then(|| [0, 0].map(|_: i16| choices.below(2000) as i16));
        if choices.one_in(15) {
            self.gamepad = if self.gamepad.is_some() { None } else { Some(gamepad::State::default()) };
        }
        if let Some(gamepad) = &mut self.gamepad {
            let bits: Vec<_> = gamepad::Buttons::all().iter().collect();
            gamepad.buttons.toggle(choices.of(&bits));
            let trigger = choices.below(2) as usize;
            gamepad.triggers[trigger] = choices.of(&[0, 1, 12, 13, 14, 128, 254, 255]);
            for stick in [&mut gamepad.left, &mut gamepad.right] {
                if choices.one_in(3) {
                    *stick = [0, 0].map(|_: i16| choices.of(&[0, 0, 5000, -9000, 20000, -20000, i16::MAX, i16::MIN]));
                }
            }
        }
    }
}

/// An event in a form that both sides have: its kind, device, button, action, whether it is forbidden, and its values.
#[derive(Debug, PartialEq)]
struct Told(u32, i32, i32, Option<String>, bool, [u32; 4]);

fn direction(direction: Option<Direction>) -> u32 {
    match direction {
        None => 0,
        Some(Direction::Up) => 1,
        Some(Direction::Right) => 2,
        Some(Direction::Down) => 3,
        Some(Direction::Left) => 4,
    }
}

fn told_by_us(event: &Event) -> Told {
    let (kind, device, button, values) = match event.signal {
        Signal::Button(press) => {
            (0, press.device as i32, press.button.0, [press.value.to_bits(), press.held.to_bits(), 0, 0])
        }
        Signal::MouseMove([x, y]) => (1, 1, 0xa00, [x as u32, y as u32, 0, 0]),
        Signal::Cursor([x, y]) => (2, 1, 0xa00, [x as u32, y as u32, 0, 0]),
        Signal::Typed(character) => (3, 0, 0, [character.into(), 0, 0, 0]),
        Signal::Stick { side, position: [x, y], before, now } => {
            let button = if side == Side::Left { 0xb } else { 0xc };
            (4, 2, button, [x.to_bits(), y.to_bits(), direction(before), direction(now)])
        }
        Signal::Connection(is_connected) => (5, 2, 0, [u32::from(is_connected), 0, 0, 0]),
    };
    let (action, is_forbidden) = match event.meaning {
        Meaning::Nothing => (None, false),
        Meaning::Action(name) => (Some(name.to_lowercase()), false),
        Meaning::Forbidden(name) => (Some(name.to_lowercase()), true),
    };
    Told(kind, device, button, action, is_forbidden, values)
}

fn told_by_the_game(original: &Original, event: &OriginalEvent) -> Told {
    /// Where the game keeps the name that an event has if it means nothing.
    const NOTHING: usize = 0x1_45b5_cd78;

    let &OriginalEvent { kind, device, mut button, mut values, is_disabled, .. } = event;
    let mut action = None;
    if matches!(kind, 3 | 5) {
        // These have a character, or whether there is a gamepad, in place of the action.
        let value = event.action as u32;
        values = [if kind == 5 { value & 0xff } else { value }, 0, 0, 0];
        button = 0;
        return Told(kind, device, button, None, false, values);
    }
    // SAFETY: a name of the game.
    if event.action != unsafe { *original.game.global::<usize>(NOTHING) } {
        action = Some(original.text(event.action).to_lowercase());
    }
    if kind != 4 {
        values[2..].fill(0);
    }
    Told(kind, device, button, action, is_disabled, values)
}

proptest! {
    #![proptest_config(many(250))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_presses_make_the_same_events(seed: u32, settings in prop_oneof![Just(0u32), any::<u32>()]) {
        /// Groups that the control map has.
        const GROUPS: [u32; 8] = [0x1, 0x2, 0x4, 0x8, 0x40, 0x80, 0x400, 0x20];

        let mut choices = Choices::new(seed);
        compare(None, settings, |original, ours| {
            if choices.one_in(2) {
                // `Forward` belongs to no group, which the original's map does not have but allows.
                let map = TABLES.controls.replacen("\t0x1\n", "\t0\n", 1);
                original.parse(&map);
                ours.controls = Controls::parse(&map).unwrap();
            }
            let mut devices = MadeUp::default();
            let layer = ours.layers.allocate("test").unwrap();
            let id = allocate(original, "test").unwrap();
            assert_eq!(layer.0, id.0);
            for context in [Context::Gameplay, Context::Cursor] {
                ours.controls.push(context);
                call!(original.game, 0x1_41b2_85a0, (Address, u32), original.controls, context as u32);
            }
            let mut text_fields = 0;
            for _ in 0..60 {
                match choices.below(12) {
                    0 | 1 => {
                        let (group, is_allowed) = (choices.of(&GROUPS), choices.one_in(2));
                        let actions = Actions::from_bits_retain(group);
                        ours.layers.set_actions(layer, actions, is_allowed, Sender::Script);
                        set_actions(original, layer, actions, is_allowed, Sender::Script);
                    }
                    2 => {
                        let is_allowed = choices.one_in(2);
                        ours.layers.set_features(layer, Features::CURSOR, is_allowed, Sender::Script);
                        set_features(original, layer, Features::CURSOR, is_allowed, Sender::Script);
                    }
                    3 => {
                        let begins = text_fields == 0;
                        text_fields = i32::from(begins);
                        if begins { ours.controls.begin_text() } else { ours.controls.end_text() }
                        call!(original.game, 0x1_41b2_8970, (Address, bool), original.controls, begins);
                    }
                    4 => {
                        let context = choices.of(&Context::ALL);
                        ours.controls.push(context);
                        call!(original.game, 0x1_41b2_85a0, (Address, u32), original.controls, context as u32);
                    }
                    5 => {
                        ours.controls.forbids_activation ^= true;
                        // SAFETY: the field of the original for it.
                        unsafe { *original.controls.byte_add(0x142).cast() = ours.controls.forbids_activation };
                    }
                    7 if choices.one_in(3) => {
                        ours.settings.gamepad.is_on ^= true;
                        // SAFETY: the value of `bGamepadEnable:General`.
                        unsafe { *original.game.global(GAMEPAD_IS_ON) = ours.settings.gamepad.is_on };
                    }
                    6 if choices.one_in(4) => {
                        ours.clear();
                        call!(original.game, 0x1_41b2_c020, (Address), original.devices);
                    }
                    _ => {}
                }
                devices.change(&mut choices);
                devices.tell(original);
                let seconds = choices.of(&[0.016, 0.033, 0.25, 0.7]);
                let theirs: Vec<_> = original.poll(seconds).iter().map(|event| told_by_the_game(original, event)).collect();
                let mut events: Vec<_> = ours.poll(&mut devices, seconds).iter().map(told_by_us).collect();
                // The original has room for 30 buttons, and forgets the first ones if there are more.
                while events.iter().filter(|event| event.0 == 0).count() > 30 {
                    let first = events.iter().position(|event| event.0 == 0).unwrap();
                    events.remove(first);
                }
                // The original does not count for how long keys without a name are held.
                let names = ours.names(Device::Keyboard);
                for Told(.., values) in events.iter_mut().filter(|it| it.0 == 0 && it.1 == 0 && names.name(Button(it.2)).is_none()) {
                    values[1] = 0;
                }
                assert_eq!(events, theirs);
                let is_connected = call!(original.game, 0x1_41b2_bf70, (Address) -> bool, original.devices);
                assert_eq!(ours.gamepad.is_connected(), is_connected);
                let is_used = call!(original.game, 0x1_41b2_bf40, (Address) -> bool, original.devices);
                assert_eq!(ours.gamepad.is_connected(), is_used);
            }
        });
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn windows_means_the_same_key() {
    const SHIFTS: [u16; 2] = [0x2a, 0x36];

    compare(None, 0, |original, _| {
        let keyboard = original.device(Device::Keyboard);
        let cases = (0..0x120u16).flat_map(|key| SHIFTS.map(|scan_code| (key, scan_code)));
        for (key, scan_code) in cases {
            for is_extended in [false, true] {
                let input = RawInput {
                    first: [scan_code, u16::from(is_extended) << 1],
                    second: [0, key],
                    ..RawInput::default()
                };
                call!(original.game, 0x1_41b2_f180, (Address, *const RawInput), keyboard, &input);
                let pressed: Vec<_> = original.poll(0.1).iter().map(|event| event.button).collect();
                let ours: Vec<_> = key_of_windows(key, scan_code, is_extended).iter().map(|key| key.0).collect();
                assert_eq!(ours, pressed, "{key:#x} {scan_code:#x} {is_extended}");
                call!(original.game, 0x1_41b2_f140, (Address), keyboard);
            }
        }
    });
}

/// A whole number that a stick can have, with the limits more often.
fn axis() -> impl Strategy<Value = i16> {
    prop_oneof![4 => any::<i16>(), 1 => prop::sample::select(vec![0, 1, -1, i16::MAX, i16::MIN, -32767])]
}

proptest! {
    #![proptest_config(many(5_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn sticks_and_triggers_give_the_same_numbers(position in [axis(), axis()], value: u8, low in -0.1f32..1.1, high in -0.1f32..1.1) {
        let game = game();
        // The function that it calls for the first step is the same for every gamepad.
        let device = memory(0x10);
        // SAFETY: the table of functions of `BSGamepadDevice`, which the object begins with.
        unsafe { *device.cast::<usize>() = 0x1_42e0_db58 };
        let mut theirs = [f32::NAN; 2];
        let [x, y] = &mut theirs;
        call!(game, 0x1_41b2_e400, (Address, i32, i32, f32, f32, *mut f32, *mut f32),
            device, position[0].into(), position[1].into(), low, high, x, y);
        prop_assert_eq!(gamepad::stick(position, low, high).map(f32::to_bits), theirs.map(f32::to_bits));

        let theirs = call!(game, 0x1_41b2_e560, (Address, i32, f32) -> f32, device, value.into(), low);
        prop_assert_eq!(gamepad::trigger(value, low).to_bits(), theirs.to_bits());
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn sticks_point_to_the_same_side(
        seed: u32,
        rates in [0.0f32..1.0, 0.0f32..1.0],
        moves in prop::collection::vec(([-1.0f32..1.0, -1.0f32..1.0], 0.0f32..0.5, 0u32..5), 1..40),
    ) {
        /// `ThumbstickDirectionHandler`.
        #[repr(C)]
        struct Handler {
            next_repeat: f32,
            first: f32,
            later: f32,
            direction: u32,
            repeats: u32,
            held: f32,
            flags: [u8; 4],
        }

        let game = game();
        let settings: gamepad::Settings = game.settings(seed);
        let [first, later] = rates;
        let mut ours = Pointing::new(Repeat { first, later });
        let mut theirs = Handler { next_repeat: first, first, later, direction: 0, repeats: 0, held: 0.0, flags: [0; 4] };
        for ([x, y], seconds, side) in moves {
            let position = match side {
                0 => [0.0, 0.0],
                1 => [x, 0.0],
                // Exactly where it begins to count.
                4 => [settings.direction_deadzone, 0.0],
                2 => [x, x],
                _ => [x, y],
            };
            let (mut before, mut now) = (9u32, 9u32);
            call!(game, 0x1_41b2_e020, (*mut Handler, f32, f32, f32, *mut u32, *mut u32),
                &mut theirs, seconds, position[0], position[1], &mut before, &mut now);
            let (our_before, our_now) = ours.follow(position, seconds, &settings);
            prop_assert_eq!((direction(our_before), direction(our_now)), (before, now));
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn menus_change_how_fast_a_stick_repeats() {
    for seed in 0..20 {
        compare(None, seed, |original, ours| {
            let (game, device) = (original.game, original.device(Device::Gamepad));
            let gamepad = memory(0xb8);
            call!(game, 0x1_41b2_e200, (Address) -> Address, gamepad);
            assert!(!device.is_null());
            for (is_left, offset) in [(true, 0x70), (false, 0x8c)] {
                // SAFETY: the handler of each stick is there, with the two times behind its first field.
                let rates = || unsafe { *gamepad.byte_add(offset + 4).cast::<[f32; 2]>() };
                call!(game, 0x1_41b2_e330, (Address, f32, f32, bool), gamepad, 0.25, 0.75, is_left);
                assert_eq!(rates(), [0.75, 0.25]);
                call!(game, 0x1_41b2_e360, (Address, bool), gamepad, is_left);
                let Repeat { first, later } = Repeat::from(&ours.settings.gamepad);
                assert_eq!(rates(), [first, later]);
            }
        });
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn flags_have_the_same_names() {
    compare(None, 0, |original, _| {
        for flag in (0..32).map(|bit| 1u32 << bit) {
            let (mut action, mut feature) = (0usize, 0usize);
            let is_action = call!(original.game, 0x1_41b2_7770, (u32, *mut usize) -> bool, flag, &mut action);
            let is_feature =
                call!(original.game, 0x1_41b2_2690, (Address, u32, *mut usize) -> bool, memory(8), flag, &mut feature);
            let lower = |name: &str| name.to_lowercase();
            let ours: Vec<_> = Actions::from_bits_retain(flag).names().map(lower).collect();
            assert_eq!(ours, Vec::from_iter(is_action.then(|| lower(&original.text(action)))));
            let ours: Vec<_> = Features::from_bits_retain(flag).names().map(lower).collect();
            assert_eq!(ours, Vec::from_iter(is_feature.then(|| lower(&original.text(feature)))));
        }
    });
}

/// A layer of the game that somebody holds.
#[derive(Clone, Copy)]
struct OriginalLayer(u32, Address);

fn allocate(original: &Original, name: &str) -> Option<OriginalLayer> {
    let name = CString::new(name).unwrap();
    let mut layer = ptr::null_mut();
    call!(
        original.game,
        0x1_41b2_0a70,
        (Address, *mut Address, *const c_char),
        original.layers,
        &mut layer,
        name.as_ptr()
    );
    // SAFETY: a layer begins with its number.
    (!layer.is_null()).then(|| OriginalLayer(unsafe { *layer.cast() }, layer))
}

fn set_actions(original: &Original, id: LayerId, actions: Actions, is_allowed: bool, sender: Sender) {
    call!(
        original.game,
        0x1_41b2_1ea0,
        (Address, u32, u32, bool, u32),
        original.layers,
        id.0,
        actions.bits(),
        is_allowed,
        sender as u32
    );
}

fn set_features(original: &Original, id: LayerId, features: Features, is_allowed: bool, sender: Sender) {
    call!(
        original.game,
        0x1_41b2_1fc0,
        (Address, u32, u32, bool, u32),
        original.layers,
        id.0,
        features.bits(),
        is_allowed,
        sender as u32
    );
}

/// A `BSStorage` that reads and writes the file of [`Outside`].
fn storage() -> Address {
    unsafe extern "win64" fn read(_: Address, size: u64, buffer: *mut u8) -> u32 {
        OUTSIDE.with(|outside| {
            let (file, start) = (outside.file.borrow(), outside.file_position.get());
            let Some(data) = file.get(start..start + size as usize) else { return 1 };
            outside.file_position.set(start + data.len());
            // SAFETY: the game has room for what it asks for.
            unsafe { buffer.copy_from(data.as_ptr(), data.len()) };
            0
        })
    }

    unsafe extern "win64" fn write(_: Address, size: u64, data: *const u8) -> u32 {
        // SAFETY: the game vouches for its arguments.
        OUTSIDE.with(|outside| outside.file.borrow_mut().extend(unsafe { slice::from_raw_parts(data, size as usize) }));
        0
    }

    let functions: &[usize; 6] =
        Box::leak(Box::new([0, 0, 0, 0, read as *const () as usize, write as *const () as usize]));
    let storage = memory(0x20);
    // SAFETY: an object begins with the table of its functions. The rest says that there is no buffer.
    unsafe { storage.cast::<&[usize; 6]>().write(functions) };
    storage
}

/// The bytes that a save has for these layers.
fn our_layers(layers: &Layers) -> Vec<u8> {
    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    PartContents::InputLayers(layers.saved()).write(&mut writer);
    writer.finish()
}

fn saved_layers(data: &[u8]) -> InputLayers {
    match PartContents::read(Part::InputLayers, Reader::new(data, &FormNumbers::default(), 68)).unwrap() {
        PartContents::InputLayers(layers) => layers,
        other => panic!("{other:?}"),
    }
}

fn save_layers(original: &Original) -> Vec<u8> {
    OUTSIDE.with(|outside| outside.file.borrow_mut().clear());
    assert!(call!(original.game, 0x1_41b2_1020, (Address, Address) -> bool, original.layers, storage()));
    OUTSIDE.with(|outside| outside.file.borrow().clone())
}

fn load_layers(original: &Original, data: &[u8]) -> bool {
    OUTSIDE.with(|outside| {
        outside.file.replace(data.to_vec());
        outside.file_position.set(0);
    });
    let is_loaded = call!(original.game, 0x1_41b2_12f0, (Address, Address) -> bool, original.layers, storage());
    is_loaded && OUTSIDE.with(|outside| outside.file_position.get()) == data.len()
}

fn check_layers(original: &Original, layers: &mut Layers) {
    let (game, theirs) = (original.game, original.layers);
    let changes = OUTSIDE.with(|outside| outside.changes.take());
    assert_eq!(layers.take_changes(), changes);
    for flags in (0..32).map(|bit| 1 << bit).chain([0, 3, 0x401, 0x108, !0]) {
        let (actions, features) = (Actions::from_bits_retain(flags), Features::from_bits_retain(flags));
        let allows = call!(game, 0x1_41b2_0ce0, (Address, u32) -> bool, theirs, flags);
        assert_eq!(layers.allow_actions(actions), allows, "{actions:?}");
        let allows = call!(game, 0x1_41b2_0d70, (Address, u32) -> bool, theirs, flags);
        assert_eq!(layers.allow_features(features), allows, "{features:?}");
    }
    for id in (0..130).map(LayerId) {
        // Layers that a save adds without a word about them have no value in the original.
        if (100..120).contains(&id.0) {
            continue;
        }
        let allowed = layers.allowed_by(id);
        for flag in [0u32, 1, 0x40, 0x401] {
            let allows = call!(game, 0x1_41b2_1e00, (Address, u32, u32) -> bool, theirs, id.0, flag);
            // The original says no to any question about a layer that cannot be, even the one about nothing.
            assert_eq!(allowed.actions.bits() & flag == flag && (flag != 0 || allows), allows, "{id:?}");
            let allows = call!(game, 0x1_41b2_1f20, (Address, u32, u32) -> bool, theirs, id.0, flag);
            assert_eq!(allowed.features.bits() & flag == flag && (flag != 0 || allows), allows, "{id:?}");
        }
        assert_eq!(layers.is_held(id), call!(game, 0x1_41b2_0ae0, (Address, u32) -> bool, theirs, id.0), "{id:?}");
    }
    for (id, layer) in layers.held() {
        let mut name = 0usize;
        call!(game, 0x1_41b2_20b0, (Address, u32, *mut usize), theirs, id.0, &mut name);
        assert_eq!(layer.name.to_lowercase(), original.text(name).to_lowercase());
    }
}

proptest! {
    #![proptest_config(many(150))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn layers_forbid_the_same(seed: u32) {
        let mut choices = Choices::new(seed);
        compare(None, 0, |original, ours| {
            let (game, theirs, layers) = (original.game, original.layers, &mut ours.layers);
            let mut held: Vec<OriginalLayer> = Vec::new();
            let mut saved = our_layers(layers);
            assert_eq!(saved, save_layers(original));
            for _ in 0..80 {
                // 120 is there only after a save with so many layers, and 125 never.
                let any = LayerId(choices.of(&[0, 1, 2, 3, 4, 120, 125]));
                let id = if choices.one_in(3) || held.is_empty() { any } else { LayerId(choices.of(&held).0) };
                let flags = choices.of(&[1, 2, 0x40, 0x401, 0x8000_0000, !0]);
                let is_allowed = choices.one_in(2);
                let sender = choices.of(&[Sender::Nobody, Sender::Gameplay, Sender::Menu, Sender::Script]);
                match choices.below(13) {
                    0..3 => {
                        let name = choices.of(&["", "MQ101", "DN084"]);
                        let layer = allocate(original, name);
                        assert_eq!(layers.allocate(name), layer.map(|layer| LayerId(layer.0)));
                        held.extend(layer);
                    }
                    3 | 4 if !held.is_empty() => {
                        let layer = held.swap_remove(choices.below(held.len() as u32) as usize);
                        layers.release(LayerId(layer.0));
                        call!(game, 0x1_41b2_2460, (Address) -> i32, layer.1);
                    }
                    5 => {
                        let mut layer = ptr::null_mut();
                        let has = call!(game, 0x1_41b2_0c40, (Address, u32, *mut Address) -> bool, theirs, id.0, &mut layer);
                        assert_eq!(layers.hold(id), has, "{id:?}");
                        held.extend(has.then_some(OriginalLayer(id.0, layer)));
                    }
                    6 | 7 => {
                        let actions = Actions::from_bits_retain(flags);
                        layers.set_actions(id, actions, is_allowed, sender);
                        set_actions(original, id, actions, is_allowed, sender);
                    }
                    8 => {
                        let features = Features::from_bits_retain(flags);
                        layers.set_features(id, features, is_allowed, sender);
                        set_features(original, id, features, is_allowed, sender);
                    }
                    9 => {
                        layers.reset(id);
                        call!(game, 0x1_41b2_2040, (Address, u32), theirs, id.0);
                    }
                    10 if choices.one_in(3) => {
                        layers.force(Allowed::ALL, false);
                        call!(game, 0x1_41b2_0f00, (Address), theirs);
                    }
                    10 => {
                        let (actions, features) = (Actions::from_bits_retain(flags), Features::from_bits_retain(flags));
                        layers.force(Allowed { actions, features: Features::empty() }, is_allowed);
                        call!(game, 0x1_41b2_0e00, (Address, u32, bool), theirs, flags, is_allowed);
                        layers.force(Allowed { actions: Actions::empty(), features }, !is_allowed);
                        call!(game, 0x1_41b2_0e80, (Address, u32, bool), theirs, flags, !is_allowed);
                    }
                    11 if choices.one_in(2) => {
                        layers.is_locked = is_allowed;
                        if is_allowed {
                            call!(game, 0x1_41b2_0f60, (Address), theirs);
                        } else {
                            call!(game, 0x1_41b2_0fc0, (Address), theirs);
                        }
                    }
                    11 => {
                        saved = our_layers(layers);
                        assert_eq!(saved, save_layers(original));
                    }
                    12 if choices.one_in(3) => {
                        layers.revert();
                        call!(game, 0x1_41b2_17d0, (Address), theirs);
                        held.retain(|layer| layer.0 < 100);
                    }
                    12 => {
                        // Sometimes with more layers than usual.
                        if choices.one_in(3) && saved[6..10] == [0; 4] {
                            saved = b"\x01\0\x78\0\0\0\x01\0\0\0\x78\0\0\0\xfe\xff\xff\xff\xff\xfe\xff\xff\x05\0MQ999".to_vec();
                        }
                        assert!(load_layers(original, &saved));
                        layers.load(&saved_layers(&saved)).unwrap();
                    }
                    _ => {}
                }
                check_layers(original, layers);
            }
        });
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn gamepads_shake_and_shine_alike(seed: u32) {
        let mut choices = Choices::new(seed);
        compare(None, seed, |original, ours| {
            let game = original.game;
            let mut hardware = MadeUp { gamepad: Some(gamepad::State::default()), ..MadeUp::default() };
            hardware.tell(original);
            original.poll(0.1);
            ours.poll(&mut hardware, 0.1);
            call!(game, 0x1_41b2_5e60, (),);
            call!(game, 0x1_41b2_5e40, (),);

            let (mut ids, mut pauses) = (Vec::new(), 0u32);
            for _ in 0..80 {
                let motor = choices.of(&[Motor::Heavy, Motor::Light]);
                let number = u32::from(motor == Motor::Light);
                let intensity = choices.of(&[0.0, 0.1, 0.3, 0.5, 0.8, 1.0, 1.7, -0.5]);
                let seconds = choices.of(&[0.0, 0.016, 0.1, 0.3, 0.5, 1.0]);
                match choices.below(9) {
                    0 => {
                        let theirs = call!(game, 0x1_41b2_5f50, (u32, f32) -> u32, number, intensity);
                        ids.push((ours.rumble.start(motor, intensity), theirs));
                    }
                    1 if !ids.is_empty() => {
                        let (id, theirs) = choices.of(&ids);
                        ours.rumble.change(id, intensity);
                        call!(game, 0x1_41b2_6390, (u32, f32), theirs, intensity);
                    }
                    2 => {
                        ours.rumble.shake(motor, intensity, seconds);
                        call!(game, 0x1_41b2_6070, (u32, f32, f32), number, intensity, seconds);
                    }
                    3 | 4 => {
                        let pattern = choices.of(&[Pattern::Steady, Pattern::Pulse, Pattern::Wave, Pattern::Saw]);
                        let period = choices.of(&[0, 1, 40, 250, 333]);
                        // Without any time, the original divides by zero.
                        let seconds = if period == 0 { seconds.max(0.05) } else { seconds };
                        ours.rumble.shake_in_pattern(motor, intensity, seconds, pattern, period);
                        call!(game, 0x1_41b2_61c0, (u32, f32, f32, u32, u32),
                            number, intensity, seconds, pattern as u32, period);
                    }
                    5 if choices.one_in(3) => {
                        ours.rumble.pause();
                        pauses += 1;
                        call!(game, 0x1_41b2_5df0, (Address) -> Address, memory(8));
                    }
                    6 if pauses > 0 => {
                        ours.rumble.resume();
                        pauses -= 1;
                        call!(game, 0x1_41b2_5e20, (),);
                    }
                    7 => {
                        let which = choices.below(3);
                        let light = match which {
                            0 => &mut ours.light.armor_lamp,
                            1 => &mut ours.light.armor,
                            _ => &mut ours.light.pipboy,
                        };
                        *light ^= true;
                        call!(game, 0x1_41b2_c080, (Address, i32, bool), original.devices, which as i32, *light);
                        let theirs = OUTSIDE.with(|outside| outside.color.get());
                        assert_eq!(Some(ours.light.color(&ours.settings.light)), theirs);
                    }
                    8 if choices.one_in(3) => {
                        ours.rumble.is_on ^= true;
                        call!(game, 0x1_41b2_6490, (bool), ours.rumble.is_on);
                    }
                    _ => {}
                }
                let seconds = choices.of(&[0.0005, 0.016, 0.0334, 0.1]);
                OUTSIDE.with(|outside| outside.strength.set(None));
                original.poll(seconds);
                ours.poll(&mut hardware, seconds);
                // Where the original sends nothing, it has sent zeros when the pause began.
                let theirs = OUTSIDE.with(|outside| outside.strength.get());
                assert_eq!(hardware.strength, theirs.unwrap_or_default());
            }
            (0..pauses).for_each(|_| call!(game, 0x1_41b2_5e20, (),));
            call!(game, 0x1_41b2_6490, (bool), true);
            call!(game, 0x1_41b2_5e60, (),);
        });
    }
}

#[test]
#[ignore = "needs saves of the game"]
fn saves_have_their_layers() {
    let folder = std::env::var_os("F4_SAVES")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/saves"), Into::into);
    let mut count = 0;
    for file in fs::read_dir(folder).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_none_or(|extension| extension != "fos") {
            continue;
        }
        let data = fs::read(&path).unwrap();
        let save = Save::read(&data).unwrap();
        let part = save.first.iter().find(|part| part.number == Part::InputLayers.number()).unwrap();
        compare(None, 0, |original, ours| {
            assert!(load_layers(original, part.contents));
            ours.layers.load(&saved_layers(part.contents)).unwrap();
            // Everybody who held a layer takes it again.
            for id in (0..200).map(LayerId) {
                let mut layer = ptr::null_mut();
                let has = call!(original.game, 0x1_41b2_0c40, (Address, u32, *mut Address) -> bool,
                    original.layers, id.0, &mut layer);
                assert_eq!(ours.layers.hold(id), has);
            }
            check_layers(original, &mut ours.layers);
            let held: Vec<_> = ours.layers.held().map(|(id, layer)| (id, layer.name.clone())).collect();
            let named = held.iter().filter(|(_, name)| !name.is_empty()).count();
            count += named;
            println!("{}: {named} layers with a name", path.display());
        });
    }
    assert!(count > 0, "no save has a layer with a name");
}
