//! `f4_gameplay::controls` against the game: from the mouse and the stick to where the player looks.
//!
//! Each frame goes through the game's own functions in its order. What lies around them is made up here: the player's
//! body, the camera and the device manager are empty objects that answer a few questions. Two things happen in movement
//! code that does not run here, and are done by hand: the part that the hand asks for times the fastest turn, and the
//! speed times the length of the frame.

use std::{cell::Cell, f32::consts::TAU, ffi::c_void};

use f4_core::random::Random;
use f4_forms::movement::Speeds;
use f4_gameplay::controls::{Facing, Hand, Looking, Settings, Situation, fastest_turn};
use f4_oracle::{
    assert_same,
    game::{Game, game},
    numbers::number,
};
use glam::Vec2;
use proptest::prelude::*;

type Address = *mut c_void;

/// What the player's body says when the game asks it.
#[derive(Clone, Copy, Default)]
struct Body {
    speeds: Speeds,
    speed: f32,
    is_sprinting: bool,
    is_on_mount: bool,
    has_gamepad: bool,
}

thread_local! {
    static BODY: Cell<Body> = Cell::default();
}

/// Answers that the game gets from here.
mod answers {
    use super::{Address, BODY, Speeds};

    pub unsafe extern "win64" fn nothing(_: Address) -> usize {
        0
    }

    pub unsafe extern "win64" fn yes(_: Address) -> bool {
        true
    }

    pub unsafe extern "win64" fn no_angle(_: Address, angle: *mut [f32; 4]) {
        // SAFETY: the game passes a place for an aligned point.
        unsafe { angle.write([0.0; 4]) };
    }

    pub unsafe extern "win64" fn speed(_: Address) -> f32 {
        BODY.get().speed
    }

    pub unsafe extern "win64" fn speeds(_: Address, speeds: *mut Speeds) -> bool {
        // SAFETY: the game passes a place for all of them.
        unsafe { speeds.write(BODY.get().speeds) };
        true
    }

    pub unsafe extern "win64" fn is_sprinting(_: Address) -> bool {
        BODY.get().is_sprinting
    }

    pub unsafe extern "win64" fn is_on_mount(_: Address) -> bool {
        BODY.get().is_on_mount
    }

    pub unsafe extern "win64" fn has_gamepad(_: Address) -> bool {
        BODY.get().has_gamepad
    }
}

/// Memory for an object of the game, which is never freed, as others refer to it.
fn memory(size: usize) -> Address {
    Box::leak(vec![0u128; size.div_ceil(16)].into_boxed_slice()).as_mut_ptr().cast()
}

/// A table of virtual functions that do nothing, but for these.
fn functions(special: &[(usize, *const c_void)]) -> Address {
    const COUNT: usize = 512;
    let table = memory(COUNT * 8).cast::<*const c_void>();
    for index in 0..COUNT {
        // SAFETY: the table has room for them.
        unsafe { *table.add(index) = answers::nothing as *const c_void };
    }
    for &(index, function) in special {
        // SAFETY: as above.
        unsafe { *table.add(index) = function };
    }
    table.cast()
}

/// Writes a value into an object of the game.
fn put<T>(object: Address, offset: usize, value: T) {
    // SAFETY: the objects are made by `memory` and larger than all offsets that are used here.
    unsafe { object.byte_add(offset).cast::<T>().write(value) };
}

/// Reads a value from an object of the game.
fn get<T: Copy>(object: Address, offset: usize) -> T {
    // SAFETY: as for `put`.
    unsafe { object.byte_add(offset).cast::<T>().read() }
}

/// Calls a function of the game with these arguments.
macro_rules! call {
    ($game:expr, $address:literal, ($($type:ty),*), $($argument:expr),*) => {
        // SAFETY: the signature is that of the original, and what the arguments point to lives on.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*)>($address)($($argument),*) }
    };
}

/// `MovementData`, with the angle that belongs to the player's controls behind it.
#[repr(C, align(16))]
#[derive(Clone, Copy, Default)]
struct Movement {
    direction: [f32; 4],
    turn: [f32; 4],
    speed: [f32; 4],
    target: [f32; 4],
}

/// The game's objects for looking around.
struct Original<'a> {
    game: &'a Game,
    controls: Address,
    handler: Address,
    player: Address,
    root: Address,
}

impl<'a> Original<'a> {
    /// Where `PlayerControls` has the data that it shares with its handlers.
    const DATA: usize = 0x44;
    /// Where an actor has the part that knows how it moves.
    const MOVEMENT: usize = 0x128;
    /// Where the player has the part that changes the output of the controls.
    const FILTER: usize = 0x4c0;
    /// How long the frame is, for everything that does not stand still when time does.
    const SECONDS: usize = 0x1_45b5_b6d4;

    fn new(game: &'a mut Game) -> Self {
        let replaced: [(usize, *const c_void); 3] = [
            // Whether an actor rides.
            (0x1_4002_4370, answers::is_on_mount as *const c_void),
            // Whether the camera lets the player turn.
            (0x1_4124_e410, answers::yes as *const c_void),
            // Remembers that a reference has to be saved.
            (0x1_403f_88e0, answers::nothing as *const c_void),
        ];
        for (address, function) in replaced {
            // SAFETY: the signatures fit, and no other test in this program needs the originals.
            unsafe { game.replace(address, function) };
        }

        let [controls, handler, player, root] = [0x400, 0x40, 0x1000, 0x200].map(memory);
        // SAFETY: the data lies within the controls.
        put(handler, 0x10, unsafe { controls.byte_add(Self::DATA) });
        put(controls, 0x1e8, handler);
        // The spring begins where the original has nothing yet.
        // SAFETY: a point of the game.
        put(controls, Self::DATA + 0x28, unsafe { *game.global::<[f32; 3]>(0x1_4384_87e0) });

        put(player, 0, functions(&[]));
        let movement = functions(&[
            (4, answers::no_angle as *const c_void),
            (5, answers::speed as *const c_void),
            (10, answers::speeds as *const c_void),
            (31, answers::is_sprinting as *const c_void),
        ]);
        put(player, Self::MOVEMENT, movement);
        put(player, 0x300, memory(0x100));
        put(player, 0x418, memory(0x400));

        let [devices, gamepad] = [0x40, 0x40].map(memory);
        put(gamepad, 0, functions(&[(3, answers::has_gamepad as *const c_void)]));
        put(devices, 0x18, gamepad);

        let objects = [
            (0x1_459d_a218, controls),
            (0x1_45a5_f668, devices),
            (0x1_45aa_4388, player),
            (0x1_459d_6fd0, player),
            (0x1_45aa_4358, root),
            (0x1_458c_eb28, memory(0x400)),
            (0x1_458c_eb30, memory(0x100)),
        ];
        for (place, object) in objects {
            // SAFETY: the game keeps the address of each there.
            unsafe { *game.global(place) = object };
        }
        Self { game, controls, handler, player, root }
    }

    /// The fastest turn around each axis, as the game works it out for the body.
    fn fastest(&self) -> [f32; 3] {
        let mut fastest = [0.0; 3];
        let speeds = BODY.get().speeds;
        // SAFETY: the player has this part.
        let movement = unsafe { self.player.byte_add(Self::MOVEMENT) };
        call!(self.game, 0x1_424c_b7b0, (Address, *const Speeds, *mut [f32; 3]), movement, &speeds, &mut fastest);
        fastest
    }

    fn set_drift(&self, drift: Vec2) {
        call!(self.game, 0x1_40f4_37d0, (Address, f32, f32), self.controls, drift.x, drift.y);
    }

    /// Lets the game handle a frame. Gives how fast the player turns to the right and up, and how strongly.
    fn turn(&self, hand: Hand, situation: &Situation) -> [Vec2; 2] {
        let data = Self::DATA;
        // SAFETY: a number of the game.
        unsafe { *self.game.global(Self::SECONDS) = situation.seconds };
        put(self.controls, data, [0.0f32; 6]);
        put(self.controls, data + 0x18, [0.0, f32::from(u8::from(situation.is_riding))]);
        let event = memory(0x50);
        match hand {
            Hand::Mouse(moved) => {
                put(event, 0x38, moved);
                call!(self.game, 0x1_40f4_9770, (Address, Address), self.handler, event);
            }
            Hand::Stick(position) => {
                put(event, 0x38, position);
                call!(self.game, 0x1_40f4_9830, (Address, Address), self.handler, event);
            }
        }
        call!(self.game, 0x1_40f4_bc80, (Address), self.handler);
        call!(self.game, 0x1_40f4_6000, (Address), self.controls.byte_add(data));
        let strength = get(self.controls, data + 0x10);

        let mut movement = Movement::default();
        call!(self.game, 0x1_40f4_58c0, (Address, Address, *mut Movement), self.controls, self.player, &mut movement);
        for (turn, fastest) in movement.turn.iter_mut().zip(self.fastest()) {
            *turn *= fastest;
        }
        // Aiming over the sights is 6 or 8 of the states of a weapon.
        put(self.player, 0x134, if situation.sights.is_some() { 6u32 << 14 } else { 0 });
        put(self.root, 0x15c, situation.sights.unwrap_or(0.0));
        let before = Movement::default();
        // SAFETY: the player has this part.
        let filter = unsafe { self.player.byte_add(Self::FILTER) };
        call!(
            self.game,
            0x1_40ec_1700,
            (Address, *const Movement, *mut Movement, f32),
            filter,
            &before,
            &mut movement,
            situation.seconds
        );
        let [up, _, right, _] = movement.turn;
        [Vec2::new(right, up), strength]
    }

    /// Turns the player as the game does when it moves somebody who lives.
    fn face(&self, by: Vec2, steepest: f32) -> Facing {
        put(get::<Address>(self.player, 0x418), 0x270, steepest);
        let facing = self.facing();
        call!(self.game, 0x1_40d7_20c0, (Address, f32), self.player, facing.heading + by.x);
        call!(self.game, 0x1_40d9_82c0, (Address, f32), self.player, -by.y + facing.pitch);
        self.facing()
    }

    fn facing(&self) -> Facing {
        Facing { heading: get(self.player, 0xc8), pitch: get(self.player, 0xc0) }
    }

    fn set_facing(&self, facing: Facing) {
        put(self.player, 0xc8, facing.heading);
        put(self.player, 0xc0, facing.pitch);
    }
}

/// Fails a test if two directions or speeds are not the same to the last bit. Only the sign of a 0 may differ: the game
/// adds the turning of a camera in a dialogue, which is 0 here, and does not store an angle that is equal already.
macro_rules! assert_alike {
    ($ours:expr, $theirs:expr) => {
        assert_same!($ours + 0.0, $theirs + 0.0);
    };
}

/// Chooses what happens in the next frame.
struct Choices(Random);

impl Choices {
    fn one_in(&mut self, count: u32) -> bool {
        self.0.below(count) == 0
    }

    fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.0.below(1 << 20) as f32 / (1 << 20) as f32
    }

    fn mouse(&mut self) -> Hand {
        let most = if self.one_in(8) { 5000.0 } else { 40.0 };
        Hand::Mouse([0; 2].map(|_| if self.one_in(6) { 0 } else { self.between(-most, most) as i32 }))
    }

    /// Often at the edge, where the stick accelerates, and close to an axis.
    fn stick(&mut self) -> Hand {
        let angle = if self.one_in(4) { TAU / 4.0 * self.0.below(4) as f32 } else { self.between(0.0, TAU) };
        let length = match self.0.below(8) {
            0 => 0.0,
            1..=3 => self.between(0.0, 1.0),
            _ => 1.0,
        };
        Hand::Stick([angle.sin() * length, angle.cos() * length])
    }

    fn body(&mut self) -> Body {
        let mut speeds = Speeds::default();
        for (axis, speeds) in speeds.iter_mut().enumerate() {
            let most = if axis < 4 { 600.0 } else { 8.0 };
            speeds.fill_with(|| if self.one_in(24) { 0.0 } else { self.between(0.0, most) });
            if !self.one_in(8) {
                speeds.sort_by(f32::total_cmp);
            }
        }
        let speed = match self.0.below(6) {
            0 => 0.0,
            1 => 5.0,
            2 => speeds[2][1],
            3 => speeds[2][2],
            _ => self.between(0.0, 700.0),
        };
        Body { speeds, speed, is_sprinting: self.one_in(5), ..Body::default() }
    }

    fn drift(&mut self) -> Vec2 {
        Vec2::new(self.between(-1.0, 1.0), self.between(-1.0, 1.0))
    }

    fn seconds(&mut self) -> f32 {
        match self.0.below(16) {
            0 => 0.0,
            1 => self.between(0.0, 1.0),
            _ => self.between(0.004, 0.05),
        }
    }
}

fn many(cases: u32) -> ProptestConfig {
    ProptestConfig { failure_persistence: None, ..ProptestConfig::with_cases(cases) }
}

/// The settings as they are, and changed ones.
fn settings() -> impl Strategy<Value = u32> {
    prop_oneof![Just(0u32), any::<u32>()]
}

proptest! {
    #![proptest_config(many(1500))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn hands_turn_the_view_alike(seed: u32, settings_seed in settings()) {
        const FRAMES: usize = 100;
        let mut game = game();
        let settings: Settings = game.settings(settings_seed);
        let original = Original::new(&mut game);
        let mut choices = Choices(Random::new(seed));
        let mut looking = Looking::default();
        let mut facing = Facing { heading: choices.between(0.0, TAU), pitch: choices.between(-1.0, 1.0) };
        original.set_facing(facing);
        let (mut body, mut hand) = (choices.body(), choices.mouse());
        let (mut sights, mut steepest) = (None, 90.0);
        for _ in 0..FRAMES {
            if choices.one_in(12) {
                body = choices.body();
            }
            if choices.one_in(3) {
                // The player changes the device only now and then.
                let has_gamepad = matches!(hand, Hand::Stick(_)) != choices.one_in(8);
                hand = if has_gamepad { choices.stick() } else { choices.mouse() };
            }
            if choices.one_in(10) {
                sights = choices.one_in(2).then(|| choices.between(10.0, 120.0));
                steepest = if choices.one_in(2) { 90.0 } else { choices.between(0.0, 90.0) };
            }
            if choices.one_in(10) {
                let drift = if choices.one_in(2) { Vec2::ZERO } else { choices.drift() };
                looking.set_drift(drift);
                original.set_drift(drift);
            }
            let is_riding = choices.one_in(3);
            BODY.set(Body { is_on_mount: is_riding, has_gamepad: matches!(hand, Hand::Stick(_)), ..body });

            let fastest = fastest_turn(&body.speeds, body.speed, body.is_sprinting);
            let [up, _, right] = original.fastest();
            assert_alike!(fastest.x, right);
            assert_alike!(fastest.y, up);

            let situation = Situation { seconds: choices.seconds(), fastest, is_riding, sights };
            let ours = looking.turn(hand, &situation, &settings);
            let [speed, strength] = original.turn(hand, &situation);
            for (ours, theirs) in [(ours.speed, speed), (ours.strength, strength)] {
                assert_alike!(ours.x, theirs.x);
                assert_alike!(ours.y, theirs.y);
            }

            let by = ours.speed * situation.seconds;
            if !by.is_finite() {
                // Settings that divide by zero. Nobody can look anywhere then.
                break;
            }
            facing.turn(by, steepest, &settings);
            let theirs = original.face(by, steepest);
            assert_alike!(facing.heading, theirs.heading);
            assert_alike!(facing.pitch, theirs.pitch);
        }
    }
}

proptest! {
    #![proptest_config(many(5000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn nobody_looks_further_than_in_the_game(
        settings_seed in settings(),
        [heading, pitch, right, up, steepest] in [number(); 5],
    ) {
        let mut game = game();
        let settings: Settings = game.settings(settings_seed);
        let original = Original::new(&mut game);
        let mut facing = Facing { heading, pitch };
        original.set_facing(facing);
        facing.turn(Vec2::new(right, up), steepest, &settings);
        let theirs = original.face(Vec2::new(right, up), steepest);
        assert_alike!(facing.heading, theirs.heading);
        assert_alike!(facing.pitch, theirs.pitch);
    }
}

/// Numbers of keys, compared with the names that the game has for them.
mod keys {
    use f4_platform::input::{
        buttons::{Button, Names},
        hardware::keys::key_of,
        tables::{Layout, Tables},
    };
    use winit::keyboard::KeyCode::{self, *};

    /// Keys that write something else in other countries.
    const SIGNS: [KeyCode; 21] = [
        Backquote,
        Digit1,
        Digit2,
        Digit3,
        Digit4,
        Digit5,
        Digit6,
        Digit7,
        Digit8,
        Digit9,
        Digit0,
        Minus,
        Equal,
        BracketLeft,
        BracketRight,
        Backslash,
        Semicolon,
        Quote,
        Comma,
        Period,
        Slash,
    ];

    /// All others that the game could know.
    const OTHERS: [KeyCode; 95] = [
        KeyA,
        KeyB,
        KeyC,
        KeyD,
        KeyE,
        KeyF,
        KeyG,
        KeyH,
        KeyI,
        KeyJ,
        KeyK,
        KeyL,
        KeyM,
        KeyN,
        KeyO,
        KeyP,
        KeyQ,
        KeyR,
        KeyS,
        KeyT,
        KeyU,
        KeyV,
        KeyW,
        KeyX,
        KeyY,
        KeyZ,
        Backspace,
        Tab,
        Enter,
        Pause,
        CapsLock,
        Escape,
        Space,
        PageUp,
        PageDown,
        End,
        Home,
        ArrowLeft,
        ArrowUp,
        ArrowRight,
        ArrowDown,
        PrintScreen,
        Insert,
        Delete,
        SuperLeft,
        SuperRight,
        ContextMenu,
        Numpad0,
        Numpad1,
        Numpad2,
        Numpad3,
        Numpad4,
        Numpad5,
        Numpad6,
        Numpad7,
        Numpad8,
        Numpad9,
        NumpadMultiply,
        NumpadAdd,
        NumpadSubtract,
        NumpadDecimal,
        NumpadDivide,
        F1,
        F2,
        F3,
        F4,
        F5,
        F6,
        F7,
        F8,
        F9,
        F10,
        F11,
        F12,
        F13,
        F14,
        F15,
        NumLock,
        ScrollLock,
        ShiftLeft,
        ShiftRight,
        ControlLeft,
        ControlRight,
        AltLeft,
        AltRight,
        IntlBackslash,
        F16,
        F17,
        F18,
        F19,
        F20,
        F21,
        F22,
        F23,
        F24,
    ];

    /// The game's names for keys, on American keyboards and those of other countries.
    fn with_tables(check: impl FnOnce(&Tables)) {
        let program =
            std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../private/kit/game/Fallout4.exe")).unwrap();
        check(&Tables::find(&program).unwrap());
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn every_key_that_the_game_names_can_be_pressed() {
        with_tables(|tables| {
            let names = Names::parse(&tables.keyboard).unwrap();
            let missing: Vec<_> = (0..256)
                .map(Button)
                .filter(|&button| !SIGNS.iter().chain(&OTHERS).any(|&position| key_of(position, None) == Some(button)))
                .filter_map(|button| names.name(button))
                .collect();
            assert_eq!(missing, [""; 0]);
            // A key with one character as its name writes that.
            for &position in SIGNS.iter().chain(&OTHERS[..26]) {
                let button = key_of(position, None).unwrap();
                let name = names.name(button).unwrap();
                let character = name.chars().next().unwrap().to_ascii_lowercase();
                assert_eq!(name.chars().count(), 1, "{position:?} is {name}");
                assert_eq!(key_of(position, Some(character)), Some(button), "{position:?} writes {character}");
            }
        });
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn keys_of_other_countries_have_the_numbers_that_the_game_names() {
        with_tables(|tables| {
            for layout in [Layout::German, Layout::French, Layout::Italian, Layout::Spanish] {
                for line in tables.other_keys(layout).lines() {
                    let (name, number) = line.split_once("\t0x").unwrap();
                    let character = name.chars().next().unwrap().to_lowercase().next().unwrap();
                    let button = Button(i32::from_str_radix(number.trim(), 16).unwrap());
                    // Nobody types these without Shift or Alt, and the game has them as names all the same. The last one has
                    // a key in Mexico, but Windows gives that the number 0xDC.
                    if let (Layout::German, ']') | (Layout::French, '?' | '%' | '§') | (Layout::Spanish, '|') =
                        (layout, character)
                    {
                        continue;
                    }
                    let can_be = SIGNS.iter().any(|&position| key_of(position, Some(character)) == Some(button));
                    assert!(can_be, "no key that writes {character} is {button:?} on a {layout:?} keyboard");
                }
            }
        });
    }
}
