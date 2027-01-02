//! Programs on holotapes.

use std::{
    collections::BTreeMap,
    ffi::{CString, c_char, c_void},
    ptr,
    sync::Mutex,
};

use f4_core::name::Name;
use f4_forms::FormId;
use f4_ui::{
    Menus, Value,
    cursor::Cursor,
    menu::{Action, Behavior, Reach, Surface},
    menus::holotape::{self, Button, Control, Device, Host, Saved, Stick},
    movie::{Input, screen::Fit},
    names::{GameMenu, Named},
};
use f4_world::Message;
use proptest::prelude::*;

use super::{
    border::{
        Address, Changed, WORLD, World, call, check, get, global, heard, instead::nothing, instead::something, lock,
        memory, name, name_at, object_with, rounds, say, set, text_at, told, with_border_and,
    },
    ours::{ANSWER, Ours, Told, note, surroundings},
    player::Raw,
    shown::{differences, read_all},
    theirs::{Theirs, act_on, message, pass},
};

/// All programs of the game without its add-ons, as files in `Programs`.
const PROGRAMS: [&str; 7] = [
    "AtomicCommand.swf",
    "GJ_Defrag.swf",
    "Grognak.swf",
    "PipFall.swf",
    "RedMenace.swf",
    "TurretHack.swf",
    "ZetaInvaders.swf",
];

/// What the rest of the game knows, which is the same for both sides.
#[derive(Clone, Debug, Default)]
struct Memory {
    /// By their names in small letters, as the game spells a name as it was first.
    statistics: BTreeMap<String, i32>,
    /// The form that stands for a name in a text: its number, whether its plugin is a light one, and whether it is a
    /// global.
    form: Option<(u32, bool, bool)>,
}

static MEMORY: Mutex<Memory> = Mutex::new(Memory { statistics: BTreeMap::new(), form: None });
/// How many sounds the game has loaded.
static SOUNDS: Mutex<u32> = Mutex::new(0);

/// A name for which there is no sound.
const NO_SOUND: &str = "UINothing";
/// The number of the global here.
const GLOBAL: f32 = 12.5;
/// The name of another form.
const FORM_NAME: &str = "Diamond City";

/// Loads a sound, which gets the next number.
fn load_sound(name: &str, sounds: &mut u32) -> Option<u32> {
    say(format!("loads {name}"));
    (name != NO_SOUND).then(|| {
        *sounds += 1;
        *sounds
    })
}

mod instead {
    use super::*;

    fn letters(text: &'static std::ffi::CStr) -> *const c_char {
        text.as_ptr()
    }

    /// `Console::ExecuteCommand`
    pub extern "win64" fn command(line: *const c_char) {
        say(format!("command {}", text_at(line)));
    }
    /// `TESObjectREFR_Events::SendHolotapeChatter`. The number of the holotape comes before the text.
    pub extern "win64" fn tell_scripts(_: Address, _: Address, _: u32, _: u16, text: *const c_char, number: f32) {
        say(format!("scripts hear {} {number}", text_at(text)));
    }
    /// `BGSAudio::GetSoundDescriptor`
    pub extern "win64" fn find_sound(name: *const c_char) -> usize {
        load_sound(&text_at(name), &mut lock(&SOUNDS)).map_or(0, |number| number as usize)
    }
    /// `BSAudioManager::GetSoundHandle`
    pub extern "win64" fn make_sound(_: Address, handle: *mut u32, number: usize) -> bool {
        /// Where the part of a record is that makes sounds.
        const PART: usize = 0x20;
        // SAFETY: the game gives a place for a `BSSoundHandle`, which begins with its number.
        unsafe { handle.write((number - PART) as u32) };
        true
    }
    pub extern "win64" fn play(handle: *const u32) -> bool {
        control(handle, Control::Play)
    }
    pub extern "win64" fn pause(handle: *const u32) -> bool {
        control(handle, Control::Pause)
    }
    pub extern "win64" fn stop(handle: *const u32) -> bool {
        control(handle, Control::Stop)
    }
    pub extern "win64" fn release(handle: *const u32) -> bool {
        control(handle, Control::Release)
    }
    fn control(handle: *const u32, control: Control) -> bool {
        // SAFETY: the game gives a `BSSoundHandle`.
        say(format!("{control:?} {}", unsafe { *handle }));
        true
    }
    /// `MiscStatManager::QueryStat`
    pub extern "win64" fn statistic(name: Address, value: *mut i32) -> bool {
        let found = lock(&MEMORY).statistics.get(&name_at(name).to_ascii_lowercase()).copied();
        if let Some(found) = found {
            // SAFETY: the game gives a place for the number.
            unsafe { value.write(found) };
        }
        found.is_some()
    }
    /// `MiscStatManager::SetStat`
    pub extern "win64" fn set_statistic(kind: u32, name: Address, _: *const c_char, value: i32, _: bool) {
        assert_eq!(kind, 7, "the number for games");
        let name = name_at(name).to_ascii_lowercase();
        say(format!("statistic {name} {value}"));
        lock(&MEMORY).statistics.insert(name, value);
    }
    /// `TESAudio::ActivateCategoryDucking` and `DisableCategoryDucking`
    pub extern "win64" fn quiet(_: u32) {
        say("quiet true");
    }
    pub extern "win64" fn loud(_: u32) {
        say("quiet false");
    }
    /// `PipboyManager::AddMenuToPipboy`, and `TerminalMenuUtils::PlayHolotapeMovie` with its end.
    pub extern "win64" fn show_on_pipboy() {
        say("shows Pipboy");
    }
    pub extern "win64" fn show_on_terminal() {
        say("shows Terminal");
    }
    pub extern "win64" fn hide() {
        say("hides");
    }
    /// `PlayerControls::DoAction`
    pub extern "win64" fn press(_: Address, action: u32) -> bool {
        say(format!("presses {action:#x}"));
        true
    }
    /// `MenuCursor::RegisterCursor` and `UnregisterCursor`
    pub extern "win64" fn show_mouse() {
        say("mouse true");
    }
    pub extern "win64" fn hide_mouse() {
        say("mouse false");
    }
    /// `HolotapeMenu::GetTextReplaceForm`
    pub extern "win64" fn form(_: Address, name: *const c_char) -> Address {
        const TYPE: usize = 0x1a;
        const TYPE_OF_GLOBALS: u8 = 0xb;
        const TEXT: usize = 0x1a8;
        extern "win64" fn text() -> *const c_char {
            letters(c"Diamond City")
        }
        let Some((id, _, is_global)) = lock(&MEMORY).form.filter(|_| text_at(name) == "Place") else { return 0 };
        let form = super::super::border::object_with(&[(TEXT, text as *const c_void)]);
        set(form, 0x14, id);
        set(form, TYPE, if is_global { TYPE_OF_GLOBALS } else { 0x40 });
        set(form, 0x30, GLOBAL);
        form
    }
    /// `TESFile::GetSmallFile`
    pub extern "win64" fn is_light(_: Address) -> bool {
        lock(&MEMORY).form.is_some_and(|(_, is_light, _)| is_light)
    }
}

/// Our game, as far as programs ask it.
#[derive(Default)]
struct Engine {
    messages: Vec<Message>,
    memory: Memory,
    saved: Saved,
    sticks: Vec<Stick>,
    /// How many sounds were loaded.
    sounds: u32,
}
surroundings!(Engine);

impl Host for Engine {
    type Sound = u32;

    fn send(&mut self, message: Message) {
        note(&message);
    }
    fn play(&mut self, sound: &str) {
        say(format!("sound {sound}"));
    }
    fn load_sound(&mut self, name: &str) -> Option<u32> {
        load_sound(name, &mut self.sounds)
    }
    fn control(&mut self, sound: &u32, control: Control) {
        say(format!("{control:?} {sound}"));
    }
    fn set_quiet(&mut self, is_quiet: bool) {
        say(format!("quiet {is_quiet}"));
    }
    fn show_program(&mut self, device: Device) {
        say(format!("shows {device:?}"));
    }
    fn hide_program(&mut self) {
        say("hides");
    }
    fn run_command(&mut self, line: &str) {
        say(format!("command {line}"));
    }
    fn tell_scripts(&mut self, text: &str, number: f32) {
        say(format!("scripts hear {text} {number}"));
    }
    fn named_form(&self, name: &str) -> Option<FormId> {
        self.memory.form.filter(|_| name == "Place").map(|(id, is_light, _)| {
            // Only light plugins have numbers of this kind.
            FormId(if is_light { 0xfe00_0000 | id & 0xff_ffff } else { id })
        })
    }
    fn named_value(&self, name: &str) -> Value {
        match self.memory.form.filter(|_| name == "Place") {
            Some((_, _, true)) => Value::Number(GLOBAL.into()),
            Some(_) => FORM_NAME.into(),
            None => Value::Undefined,
        }
    }
    fn statistic(&self, name: &str) -> i32 {
        self.memory.statistics.get(&name.to_ascii_lowercase()).copied().unwrap_or_default()
    }
    fn set_statistic(&mut self, name: &str, value: i32) {
        let name = name.to_ascii_lowercase();
        say(format!("statistic {name} {value}"));
        self.memory.statistics.insert(name, value);
    }
    fn saved(&mut self) -> &mut Saved {
        &mut self.saved
    }
    fn press(&mut self, button: Button) {
        // The numbers that the game has for these actions.
        say(match button {
            Button::Right => "presses 0x82",
            Button::Left => "presses 0x83",
            Button::Select => "presses 0x84",
        });
    }
    fn take_sticks(&mut self) -> Vec<Stick> {
        std::mem::take(&mut self.sticks)
    }
}

/// What remembers what programs saved.
const SAVED: usize = 0x1_45a6_7e60;

fn with_programs<const N: usize>(others: [(usize, *const c_void); N], action: impl FnOnce()) {
    /// What does things for the player, and the mouse of menus.
    const CONTROLS: usize = 0x1_459d_a218;
    const MOUSE: usize = 0x1_45a6_7210;
    let nothing = nothing as *const c_void;
    with_border_and(
        others,
        [
            (0x1_4125_b4a0, instead::command as *const c_void),
            (0x1_4043_62d0, instead::tell_scripts as *const c_void),
            (0x1_4082_f700, instead::find_sound as *const c_void),
            (0x1_41ac_a5d0, instead::make_sound as *const c_void),
            (0x1_41ac_8040, instead::play as *const c_void),
            (0x1_41ac_80d0, instead::pause as *const c_void),
            (0x1_41ac_8110, instead::stop as *const c_void),
            (0x1_41ac_88c0, instead::release as *const c_void),
            (0x1_401e_1440, instead::statistic as *const c_void),
            (0x1_401e_14d0, instead::set_statistic as *const c_void),
            (0x1_40c8_de10, instead::quiet as *const c_void),
            (0x1_40c8_de50, instead::loud as *const c_void),
            (0x1_40c1_f7b0, instead::show_on_pipboy as *const c_void),
            (0x1_40bc_ba60, instead::show_on_terminal as *const c_void),
            (0x1_40bc_bac0, instead::hide as *const c_void),
            (0x1_40f4_2fe0, instead::press as *const c_void),
            (0x1_4211_3fc0, instead::show_mouse as *const c_void),
            (0x1_4211_4030, instead::hide_mouse as *const c_void),
            (0x1_40b8_3550, instead::form as *const c_void),
            (0x1_4013_1f80, instead::is_light as *const c_void),
            // `TESForm::GetFile`, which there is for every form here.
            (0x1_4015_3690, something as *const c_void),
            // The manager of sounds and where they are heard, who listens to statistics, and to menus that open.
            (0x1_41ac_9a70, nothing),
            (0x1_4082_ff20, nothing),
            (0x1_41ac_8360, nothing),
            (0x1_401e_13e0, nothing),
            (0x1_405d_12a0, nothing),
            (0x1_405d_3ad0, nothing),
        ],
        || {
            // Who counts the users of the player never gets to 0 here.
            let player = memory(0x1000);
            set(player, 0x28, 0x100_u32);
            let _globals = [
                Changed::new(global::PLAYER, player),
                Changed::new(global::PIPBOY, memory(0x1000)),
                Changed::new(global::MENUS, memory(0x1000)),
                Changed::new(CONTROLS, memory(0x100)),
                Changed::new(MOUSE, memory(0x100)),
            ];
            action();
        },
    );
}

/// Opens a program in the game. What it wants stays written down.
fn open_theirs(program: &str, device: Device) -> Theirs {
    const SHOW: [usize; 2] = [0x1_40b8_31d0, 0x1_40b8_3210];
    /// `PipboyHolotapeMenu::PipboyHolotapeMenu`, and what makes a `TerminalHolotapeMenu`.
    const ON_PIPBOY: usize = 0x1_40b8_42a0;
    const ON_TERMINAL: usize = 0x1_40b8_4960;

    let path = name(program);
    match device {
        Device::Pipboy => {
            call!(SHOW[0], (*const usize), &path);
            Theirs::made_by(ON_PIPBOY, "root1")
        }
        Device::Terminal => {
            call!(SHOW[1], (*const usize), &path);
            Theirs::new(call!(ON_TERMINAL, (Address) -> Address, memory(0x20)), "root1")
        }
    }
}

/// What the game wants, without what is different on purpose: ours shows the mouse by [`Cursor`].
fn without_mouse(log: Vec<String>) -> (Vec<String>, Vec<String>) {
    log.into_iter().partition(|line| !line.starts_with("mouse"))
}

/// Something that happens to both.
#[derive(Clone, Debug)]
enum Step {
    Act(&'static str, f32, f32),
    Input(Input),
    Stick(Stick),
    Pause(bool),
    Wait(u32),
}

fn any_step() -> impl Strategy<Value = Step> {
    let actions = ["Cancel", "Cancel", "Accept", "Activate", "Jump", "Left", "Right", "Up"];
    let presses = vec![(1.0, 0.0), (1.0, 0.4), (0.0, 0.4)];
    let place = (0..1280_u16, 0..720_u16).prop_map(|(x, y)| Input::MouseMoved([x.into(), y.into()]));
    let button = any::<bool>().prop_map(|is_down| Input::MouseButton { button: 0, is_down });
    let code = prop::sample::select(vec![13, 27, 32, 37, 38, 39, 40, 69]);
    let key = (code, any::<bool>()).prop_map(|(code, is_down)| Input::Key { code, is_down });
    let stick = (any::<bool>(), -1.0..=1.0_f32, -1.0..=1.0_f32).prop_map(|(is_left, x, y)| Stick { is_left, x, y });
    prop_oneof![
        4 => (prop::sample::select(actions.to_vec()), prop::sample::select(presses))
            .prop_map(|(action, (value, held))| Step::Act(action, value, held)),
        3 => prop_oneof![place, button, key].prop_map(Step::Input),
        2 => stick.prop_map(Step::Stick),
        1 => any::<bool>().prop_map(Step::Pause),
        2 => (1..10_u32).prop_map(Step::Wait),
    ]
}

impl Step {
    fn give_theirs(&self, theirs: &mut Theirs) -> bool {
        /// Where the menu hears that other menus open and close.
        const LISTENER: usize = 0xe0;
        const HEAR: usize = 8;
        match self {
            Self::Act(action, value, held) => return theirs.act(action, *value, *held),
            Self::Input(input) => {
                theirs.input(*input);
            }
            Self::Stick(stick) => {
                // `INPUT_EVENT_TYPE` for a stick, and which one it is.
                const STICK: u32 = 4;
                let event = memory(0x50);
                set(event, 0x10, STICK);
                set(event, 0x30, if stick.is_left { 0xb_u32 } else { 0xc });
                set(event, 0x38, [stick.x, stick.y]);
                theirs.hear_stick(event);
            }
            Self::Pause(is_open) => {
                let event = memory(0x10);
                set(event, 0, name("PauseMenu"));
                set(event, 8, *is_open);
                let listener = theirs.menu + LISTENER;
                call!(get::<usize>(get(listener, 0), HEAR), (Address, Address, Address) -> u32, listener, event, 0);
            }
            Self::Wait(_) => {}
        }
        false
    }

    fn give_ours(&self, ours: &mut Ours<Engine>) -> bool {
        match self {
            Self::Act(action, value, held) => return ours.act(action, *value, *held),
            Self::Input(input) => ours.input(*input),
            Self::Stick(stick) => ours.engine.sticks.push(*stick),
            Self::Pause(is_open) => ours.engine.messages.extend(holotape::pause_menu_toggled(*is_open)),
            Self::Wait(_) => {}
        }
        false
    }

    fn frames(&self) -> u32 {
        if let Self::Wait(frames) = self { *frames } else { 1 }
    }
}

const FRAME: u64 = 33;

#[test]
#[ignore = "needs the game's executable and files"]
fn programs_run_the_same() {
    with_programs([told::listener()], || {
        let device = prop::sample::select(vec![Device::Pipboy, Device::Terminal]);
        let program = prop::sample::select(PROGRAMS.to_vec());
        let cases = (program, device, any::<bool>(), prop::collection::vec(any_step(), 1..25));
        check(rounds(24), &cases, |(program, device, is_pipboy_open, steps)| {
            let open = if is_pipboy_open { vec![GameMenu::Pipboy.text().to_owned()] } else { Vec::new() };
            *lock(&WORLD) = World { open, uses_gamepad: false };
            *lock(&MEMORY) = Memory::default();
            *lock(&SOUNDS) = 0;
            let _saved = Changed::new(SAVED, call!(0x1_40b8_1da0, (Address) -> Address, memory(0x40)));

            let mut theirs = open_theirs(program, device);
            theirs.receive(message::SHOW, "", 0);
            let (their_log, mouse) = without_mouse(heard());
            let mut ours = open_ours(program, device, is_pipboy_open);
            prop_assert_eq!(heard(), their_log);
            prop_assert_eq!(ours.stack.cursor != Cursor::default(), !mouse.is_empty(), "the mouse of {}", program);

            for step in &steps {
                let seconds = FRAME as f32 / 1000.0;
                pass(FRAME);
                let is_taken_there = step.give_theirs(&mut theirs);
                (0..step.frames()).for_each(|_| theirs.advance(seconds));
                let (their_log, _) = without_mouse(heard());
                let is_taken = step.give_ours(&mut ours);
                (0..step.frames()).for_each(|_| ours.frame(seconds));
                prop_assert_eq!(heard(), their_log, "{:?} in {}", step, program);
                prop_assert_eq!(is_taken, is_taken_there, "who takes {:?}", step);
            }
            let shown = read_all(&mut ours.movie.borrow_mut());
            let different = differences(&shown, &read_all(&mut theirs.movie));
            prop_assert!(different.is_empty(), "{program} in the end: {different:?}");
            theirs.close();
            let (their_log, _) = without_mouse(heard());
            ours.close();
            prop_assert_eq!(heard(), their_log);
            Ok(())
        });
    });
}

fn open_ours(program: &str, device: Device, is_pipboy_open: bool) -> Ours<Engine> {
    let show = holotape::open(program, device, &mut Menus::<Engine>::default());
    note(&show);
    let others: &[GameMenu] = if is_pipboy_open { &[GameMenu::Pipboy] } else { &[] };
    Ours::open_beside(others, holotape::kind::<Engine>(program, device), Fit::ShowAll, show, Engine::default())
}

#[test]
#[ignore = "needs the game's executable and files"]
fn programs_are_the_same_kind_of_menu() {
    with_programs([], || {
        *lock(&WORLD) = World::default();
        for device in [Device::Pipboy, Device::Terminal] {
            let theirs = open_theirs(PROGRAMS[0], device);
            let (ours, behavior) = (holotape::kind::<Engine>(PROGRAMS[0], device), theirs.behavior());
            assert!(matches!(ours.behavior.surface, Surface::Model(_)));
            assert_eq!(Behavior { surface: behavior.surface, ..ours.behavior }, behavior);
            let menu = (ours.open)(&mut Engine::default());
            for action in ["Jump", "Cancel", "Accept"] {
                let forbidden = Action { name: Name::new(action), value: 1.0, held: 0.0, is_forbidden: true };
                assert_eq!(menu.wants(&forbidden), theirs.wants_forbidden(action));
            }
            theirs.close();
        }
    });
}

/// Something that a program calls.
fn any_call() -> impl Strategy<Value = (&'static str, Vec<Value>)> {
    let names = prop::sample::select(vec!["Score", "SCORE", "Place", "Other"]);
    let name = names.prop_map(Value::from);
    let texts = prop::sample::select(vec!["", "abc", "Level 7", "Ünïcode"]);
    let text = texts.prop_map(Value::from);
    let sound = prop::sample::select(vec!["UIBeep", "UILoop", NO_SOUND]).prop_map(Value::from);
    let place = (0..4_u32).prop_map(Value::from);
    let score = prop::sample::select(vec![0, 5, -3, 1000, i32::MAX]).prop_map(Value::from);
    let number = prop::sample::select(vec![0.5, -2.0, 1e9]).prop_map(Value::Number);
    let one = |functions: &[&'static str], argument: BoxedStrategy<Value>| {
        (prop::sample::select(functions.to_vec()), argument).prop_map(|(name, argument)| (name, vec![argument]))
    };
    let pressed = ["playActionAnim", "playLeftAnim", "playRightAnim", "closeHolotape"];
    let wrong = [
        "executeCommand",
        "notifyScripts",
        "playSound",
        "registerSound",
        "getTextReplaceID",
        "getTextReplaceValue",
        "getHighscore",
        "setHighscore",
        "getSaveData",
        "setSaveData",
        "playRegisteredSound",
    ];
    prop_oneof![
        2 => one(&["executeCommand", "notifyScripts", "playSound"], text.clone().boxed()),
        2 => one(&["registerSound"], sound.boxed()),
        3 => one(&["playRegisteredSound", "pauseRegisteredSound", "stopRegisteredSound"], place.boxed()),
        3 => one(&["getTextReplaceID", "getTextReplaceValue", "getHighscore", "getSaveData"], name.clone().boxed()),
        2 => (name.clone(), score).prop_map(|(name, score)| ("setHighscore", vec![name, score])),
        2 => (name.clone(), text.clone()).prop_map(|(name, text)| ("setSaveData", vec![name, text])),
        1 => (text, number).prop_map(|(text, number)| ("notifyScripts", vec![text, number])),
        1 => prop::sample::select(pressed.to_vec()).prop_map(|name| (name, vec![])),
        1 => prop::sample::select(wrong.to_vec()).prop_map(|name| (name, vec![])),
    ]
}

/// Notes what the game tells the movie: `ObjectInterface::Invoke`.
extern "win64" fn invoke(
    _: Address,
    _: u64,
    result: Address,
    function: *const c_char,
    arguments: *const Raw,
    count: u64,
    _: bool,
) -> bool {
    let arguments = (0..count as usize).map(|index| {
        // SAFETY: the game gives so many arguments.
        described(&unsafe { *arguments.add(index) })
    });
    say(format!("movie {}({:?})", text_at(function), arguments.collect::<Vec<_>>()));
    if let Some(answer) = *lock(&ANSWER) {
        // The number for what is true or false.
        set(result, 8, 2_u32);
        set(result, 0x10, answer);
    }
    true
}

/// A value of the game. The ones of Scaleform are not here.
fn described(raw: &Raw) -> String {
    let (kind, bits): (u32, u64) = (get(ptr::from_ref(raw) as Address, 8), get(ptr::from_ref(raw) as Address, 0x10));
    match kind {
        0 => format!("{:?}", Value::Undefined),
        3 => format!("{:?}", Value::Integer(bits as i32)),
        4 => format!("{:?}", Value::Unsigned(bits as u32)),
        5 => format!("{:?}", Value::Number(f64::from_bits(bits))),
        6 => format!("{:?}", Value::from(text_at(bits as *const c_char).as_str())),
        other => panic!("a value of the kind {other}"),
    }
}

/// The same value for the game. Its text is never freed.
fn raw(value: &Value) -> [u64; 4] {
    let (kind, bits) = match value {
        Value::Integer(number) => (3, number.cast_unsigned().into()),
        Value::Unsigned(number) => (4, (*number).into()),
        Value::Number(number) => (5, number.to_bits()),
        Value::Text(text) => (6, CString::new(&**text).unwrap().into_raw() as u64),
        other => unimplemented!("no program gives {other:?}"),
    };
    [0, kind, bits, 0]
}

#[test]
#[ignore = "needs the game's executable and files"]
fn programs_are_answered_the_same() {
    /// `HolotapeMenu::HolotapeMenu` for both devices.
    const ON_PIPBOY: usize = 0x1_40b8_42a0;
    const ON_TERMINAL: usize = 0x1_40b8_4960;
    /// Where a menu has `Call`.
    const CALL: usize = 8;
    let without_movie = [
        // `BSScaleformManager::LoadMovie`, as these menus need none.
        (0x1_4211_0ad0, nothing as *const c_void),
        (0x1_420b_1d20, invoke as *const c_void),
        // `ObjectInterface::HasMember`: the root has no function that hears of all keys.
        (0x1_420a_fcb0, nothing as *const c_void),
    ];
    with_programs(without_movie, || {
        // Only forms of light plugins have numbers from here on, and the engine of this test gives them one.
        const FIRST_LIGHT: u32 = 0xfe00_0000;
        let form = prop::option::of((0..FIRST_LIGHT, any::<bool>(), any::<bool>()));
        let device = prop::sample::select(vec![Device::Pipboy, Device::Terminal]);
        let cases = (device, form, prop::collection::vec(any_call(), 1..40));
        check(rounds(200), &cases, |(device, form, calls)| {
            *lock(&WORLD) = World::default();
            let given = Memory { form, ..Memory::default() };
            let _saved = Changed::new(SAVED, call!(0x1_40b8_1da0, (Address) -> Address, memory(0x40)));
            let message = memory(0x20);
            let theirs = match device {
                Device::Pipboy => call!(ON_PIPBOY, (Address, Address) -> Address, memory(0x400), message),
                Device::Terminal => call!(ON_TERMINAL, (Address) -> Address, message),
            };
            let kind = holotape::kind::<Engine>(PROGRAMS[0], device);
            let mut engine = Engine { memory: given.clone(), ..Engine::default() };
            let mut menu = (kind.open)(&mut engine);
            let (mut behavior, mut cursor) = (kind.behavior, Cursor::default());
            let mut reach = Reach {
                movie: &mut Told,
                engine: &mut engine,
                behavior: &mut behavior,
                cursor: &mut cursor,
                open: &[],
                functions: &[],
                added: &[],
            };
            menu.receive(&holotape::open(PROGRAMS[0], device, &mut Menus::<Engine>::default()), &mut reach);
            heard();
            *lock(&SOUNDS) = 0;
            *lock(&MEMORY) = given;

            let mut their_answers = Vec::new();
            for (function, arguments) in &calls {
                let number = kind.functions.iter().position(|name| name == function).unwrap();
                let list: Vec<_> = arguments.iter().map(raw).collect();
                let result = memory(0x20);
                // `FunctionHandler::Params`
                let parameters = memory(0x40);
                set(parameters, 0, result);
                set(parameters, 0x20, list.as_ptr());
                set(parameters, 0x28, list.len() as u32);
                set(parameters, 0x30, number);
                call!(get::<usize>(get(theirs, 0), CALL), (Address, Address), theirs, parameters);
                // SAFETY: a value that the game wrote, or nothing.
                let result = unsafe { *(result as *const Raw) };
                their_answers.push((heard(), described(&result)));
            }
            for ((function, arguments), theirs) in calls.iter().zip(their_answers) {
                let result = menu.call(function, arguments, &mut reach);
                prop_assert_eq!((heard(), format!("{result:?}")), theirs, "{}{:?}", function, arguments);
            }
            // A program can take the key for closing. The game only asks it if its root is shown in a movie.
            const KIND_OF_ROOT: usize = 0x28;
            const SHOWN: u32 = 10;
            set(theirs, KIND_OF_ROOT, SHOWN);
            // Whether it is a game is only known once it has a movie.
            const IS_GAME: usize = 0x101;
            set(theirs, IS_GAME, false);
            for answer in [None, Some(false), Some(true)] {
                *lock(&ANSWER) = answer;
                let is_taken_there = act_on(theirs, "Cancel", 0.0, 0.4);
                let their_log = heard();
                let action = Action { name: Name::new("Cancel"), value: 0.0, held: 0.4, is_forbidden: false };
                let is_taken = menu.wants(&action) && menu.act(&action, &mut reach);
                *lock(&ANSWER) = None;
                prop_assert_eq!((is_taken, heard()), (is_taken_there, their_log), "{:?}", answer);
            }
            set(theirs, KIND_OF_ROOT, 0_u32);
            call!(get::<usize>(get(theirs, 0), 0), (Address, u32) -> Address, theirs, 0);
            let (their_log, _) = without_mouse(heard());
            menu.receive(
                &Message { kind: f4_world::MessageKind::Hide, ..holotape::pause_menu_toggled(false)[0].clone() },
                &mut reach,
            );
            prop_assert_eq!(heard(), their_log);
            Ok(())
        });
    });
}

/// What a save has for [`load_number`] and [`load_text`]: how many pairs there are, and then their texts.
static SAVE: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// `BGSLoadGameBuffer::LoadDataEndian`
extern "win64" fn load_number(_: Address, number: *mut u32, size: u32) {
    assert_eq!(size, 4);
    // SAFETY: the game gives a place for a number.
    unsafe { number.write(lock(&SAVE).len() as u32 / 2) };
}

/// `BGSLoadGameBuffer::LoadStringA`
extern "win64" fn load_text(_: Address, text: *mut usize) {
    let next = lock(&SAVE).remove(0);
    // SAFETY: the game gives a `BSFixedString`, which is empty or never freed.
    unsafe { text.write(name(&next)) };
}

#[test]
#[ignore = "needs the game's executable and files"]
fn what_programs_saved_is_kept_the_same() {
    const LOAD: usize = 0x1_40b8_2070;
    const SET: usize = 0x1_40b8_1e90;
    const REVERT: usize = 0x1_40b8_2230;
    /// Where the manager has its list, and how many pairs are in it.
    const LIST: usize = 0x10;
    const NUMBER: usize = 0x20;

    extern "win64" fn version() -> u32 {
        68
    }
    let functions = [(0x1_40d0_6e20, load_number as *const c_void), (0x1_40d0_6d40, load_text as *const c_void)];
    with_border_and([], functions, || {
        let names = prop::sample::select(vec!["Score", "SCORE", "Level", "x", "Other"]);
        // The game spells a text as it was first, so that no two here differ only in that.
        let texts = prop::sample::select(vec!["", "1;2;3", "abc", "Ünïcode"]);
        let pairs = || prop::collection::vec((names.clone(), texts.clone()), 0..6);
        check(rounds(300), &(pairs(), pairs(), pairs()), |(before, save, behind)| {
            let manager = call!(0x1_40b8_1da0, (Address) -> Address, memory(0x40));
            let buffer = object_with(&[(8, version as *const c_void)]);
            let mut ours = Saved::default();
            let theirs = || {
                let list: Address = get(manager, LIST);
                let pairs = (0..get::<u32>(manager, NUMBER) as usize).map(|index| list + index * 0x10);
                pairs.map(|pair| (Name::new(&name_at(pair)), name_at(pair + 8))).collect::<Vec<_>>()
            };
            let set_both = |pairs: &[(&str, &str)], ours: &mut Saved| {
                for (key, value) in pairs {
                    call!(SET, (Address, *const usize, *const usize), manager, &name(key), &name(value));
                    ours.set(Name::new(key), (*value).into());
                }
            };
            set_both(&before, &mut ours);
            *lock(&SAVE) = save.iter().flat_map(|(key, value)| [(*key).to_owned(), (*value).to_owned()]).collect();
            call!(LOAD, (Address, Address), manager, buffer);
            save.iter().for_each(|(key, value)| ours.set(Name::new(key), (*value).into()));
            set_both(&behind, &mut ours);
            prop_assert_eq!(ours.iter().map(|(key, value)| (key, value.to_owned())).collect::<Vec<_>>(), theirs());
            for (key, _) in &save {
                prop_assert!(ours.get(Name::new(key)).is_some());
            }
            call!(REVERT, (Address), manager);
            prop_assert_eq!(theirs(), vec![]);
            Ok(())
        });
    });
}
