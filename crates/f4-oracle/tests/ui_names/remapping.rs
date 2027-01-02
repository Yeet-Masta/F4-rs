//! Changing keys, and the names of buttons.
//!
//! The game's own control map and handler. Of Scaleform, only what they ask it for is noted here.

use std::{
    cell::RefCell,
    ffi::{CStr, CString, c_char, c_void},
};

use f4_core::{name::Name, random::Random};
use f4_oracle::game::{Game, game};
use f4_platform::input::{
    Input,
    buttons::{Button, Device},
    controls::Context,
    event::{Event, Meaning, Press, Signal},
};
use f4_ui::{
    controls::remap,
    hints::ButtonNames,
    movie::{Calls, Input as ForMovie, Movie, Nobody, Object, Value, decode},
};

use super::{
    Address, call,
    keys::{OriginalEvent, connect_gamepad, original, our_input},
    memory, name, set, text,
};

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn note(what: String) {
    LOG.with_borrow_mut(|log| log.push(what));
}

/// A value of the game's Scaleform.
#[repr(C)]
struct OriginalValue {
    interface: usize,
    kind: u32,
    value: usize,
    extra: usize,
}

const BOOL: u32 = 2;
const INTEGER: u32 = 3;
const UNSIGNED: u32 = 4;
const TEXT: u32 = 6;
const OBJECT: u32 = 8;
const ARRAY: u32 = 9;

/// Scaleform, as far as these functions use it.
mod scaleform {
    use super::*;

    pub unsafe extern "win64" fn create_object(_: Address, value: *mut OriginalValue) {
        // SAFETY: the game has room for the value.
        unsafe { value.write(OriginalValue { interface: 0, kind: OBJECT, value: 0, extra: 0 }) };
    }
    pub unsafe extern "win64" fn create_text(_: Address, value: *mut OriginalValue, text: *const c_char) {
        // SAFETY: as above, and the text ends with a zero. The game frees it before it uses the value.
        unsafe {
            let text = CStr::from_ptr(text).to_owned().into_raw();
            value.write(OriginalValue { interface: 0, kind: TEXT, value: text as usize, extra: 0 });
        }
    }
    pub unsafe extern "win64" fn set_member(
        _: Address,
        _: Address,
        name: *const c_char,
        value: *const OriginalValue,
        _: bool,
    ) -> bool {
        // SAFETY: the game passes a name and a value, which is a text only if its kind says so.
        unsafe { note(format!("{} = {}", CStr::from_ptr(name).to_str().unwrap(), shown(&*value))) };
        true
    }
    pub unsafe extern "win64" fn push(_: Address, _: Address, _: *const OriginalValue) -> bool {
        note("push".into());
        true
    }
    pub unsafe extern "win64" fn remove(_: Address, _: Address, first: u32, count: i32) -> bool {
        assert_eq!((first, count), (0, -1));
        note("clear".into());
        true
    }
    pub unsafe extern "win64" fn invoke(
        _: Address,
        _: Address,
        _: Address,
        name: *const c_char,
        arguments: *const OriginalValue,
        count: u64,
    ) -> bool {
        assert_eq!(count, 1);
        // SAFETY: as above.
        unsafe { note(format!("{} {}", CStr::from_ptr(name).to_str().unwrap(), shown(&*arguments))) };
        true
    }
    pub unsafe extern "win64" fn nothing() -> usize {
        0
    }

    unsafe fn shown(value: &OriginalValue) -> String {
        match value.kind {
            BOOL => format!("{}", value.value & 0xff != 0),
            INTEGER => format!("{}", value.value as i32),
            UNSIGNED => format!("{}", value.value as u32),
            // SAFETY: a text of `create_text`.
            TEXT => unsafe { CStr::from_ptr(value.value as *const c_char) }.to_str().unwrap().to_lowercase(),
            kind => panic!("a value of kind {kind}"),
        }
    }

    pub const REPLACED: [(usize, *const c_void); 11] = [
        // Forgets the events that came before.
        (0x1_41b2_d3a0, nothing as *const c_void),
        (0x1_420f_f480, create_object as *const c_void),
        (0x1_420f_f490, create_text as *const c_void),
        (0x1_420d_05e0, set_member as *const c_void),
        (0x1_420c_2970, push as *const c_void),
        (0x1_420c_74f0, remove as *const c_void),
        (0x1_420b_1d20, invoke as *const c_void),
        (0x1_420b_9c80, nothing as *const c_void),
        (0x1_4210_7210, nothing as *const c_void),
        (0x1_4210_ebf0, nothing as *const c_void),
        (0x1_40bc_08f0, nothing as *const c_void),
    ];
}

/// A movie that notes the same.
struct Notes;

impl Notes {
    fn shown(value: &Value) -> String {
        match value {
            Value::Bool(truth) => truth.to_string(),
            Value::Integer(number) => number.to_string(),
            Value::Unsigned(number) => number.to_string(),
            Value::Text(text) => text.to_lowercase(),
            other => panic!("{other:?}"),
        }
    }
}

impl Movie for Notes {
    fn variable(&mut self, path: &str) -> Value {
        panic!("{path}")
    }
    fn member(&mut self, _: &Object, name: &str) -> Value {
        assert_eq!(name, "length");
        Value::Unsigned(3)
    }
    fn set_member(&mut self, _: &Object, name: &str, value: Value) {
        note(format!("{name} = {}", Self::shown(&value)));
    }
    fn create_object(&mut self, class: Option<&str>) -> Value {
        assert_eq!(class, None);
        Value::Object(Object::new(7))
    }
    fn create_array(&mut self, _: &[Value]) -> Value {
        panic!("no new arrays")
    }
    fn create_function(&mut self, name: &str) -> Value {
        panic!("{name}")
    }
    fn elements(&mut self, _: &Object) -> Vec<Value> {
        panic!("nobody asks")
    }
    fn invoke(&mut self, _: &Object, function: &str, arguments: &[Value], _: &mut dyn Calls) -> Value {
        match function {
            "push" => note("push".into()),
            "splice" => note("clear".into()),
            _ => note(format!("{function} {}", Self::shown(&arguments[0]))),
        }
        Value::Undefined
    }
    fn input(&mut self, _: ForMovie, _: &mut dyn Calls) {}
    fn advance(&mut self, _: f32, _: &mut dyn Calls) {}
    fn resize(&mut self, _: [u32; 2]) {}
}

/// All buttons of a device that have a name.
fn buttons(input: &Input, device: Device) -> Vec<Button> {
    (0..0x1_0000).map(Button).filter(|button| input.names(device).name(*button).is_some()).collect()
}

fn compare_names(game: &Game, controls: &Input, actions: &[Name]) {
    for action in actions {
        let their_action = name(game, action);
        let mut theirs = [0usize; 2];
        for name in &mut theirs {
            call!(game, 0x1_41b4_26a0, (*mut usize) -> Address, name);
        }
        let [computer, gamepad] = &mut theirs;
        call!(game, 0x1_412c_0af0, (*const usize, *mut usize, *mut usize), &their_action, computer, gamepad);
        let ours = ButtonNames::of(controls, *action);
        assert_eq!([ours.computer, ours.gamepad], theirs.map(|name| text(game, &name)), "{action}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn keys_are_changed_the_same() {
    /// The one object of the game that waits for a key.
    const HANDLER: usize = 0x1_4378_2490;

    let mut game = game();
    original(&mut game);
    for (address, function) in scaleform::REPLACED {
        // SAFETY: the signatures are those of the originals.
        unsafe { game.replace(address, function) };
    }
    // SAFETY: where the game keeps the address of a source of events, which is not called here.
    unsafe { *game.global(0x1_45a6_5870) = memory(0x80) };

    let mut input = our_input();
    let actions: Vec<_> = Context::ALL
        .iter()
        .flat_map(|context| Device::ALL.map(|device| input.controls.mappings(*context, device).to_vec()))
        .flatten()
        .map(|mapping| mapping.action)
        .chain([Name::new("NoSuchAction")])
        .collect();
    compare_names(&game, &input, &actions);
    let all_buttons = Device::ALL.map(|device| buttons(&input, device));
    let changeable: Vec<_> = Device::ALL
        .iter()
        .flat_map(|device| input.controls.mappings(Context::Gameplay, *device).to_vec())
        .map(|mapping| mapping.action)
        .collect();

    // The menu with its movie and what it is in there, and the list of the movie.
    let (menu, list) = (memory(0x300), memory(0x20));
    set(menu, 0x40, memory(0x100));
    set(menu, 0x28, OBJECT);
    set(list, 0x8, ARRAY);
    let mut results = [0; 2];
    for seed in 0..40 {
        let mut random = Random::new(seed);
        let swaps_sticks = random.below(3) == 0;
        // SAFETY: the value of `bInvertMovementThumbstick:Controls`.
        unsafe { *game.global(0x1_4378_27d8) = swaps_sticks };
        call!(game, 0x1_40bb_f990, (Address), memory(0x300));
        remap::reset(&mut input.controls, swaps_sticks);

        for _ in 0..30 {
            let uses_gamepad = random.below(3) == 0;
            connect_gamepad(&mut input, uses_gamepad);
            let action = changeable[random.below(changeable.len() as u32) as usize];
            let mut remapping = remap::Remapping::default();
            remapping.start(action);
            let their_action = CString::new(&*action).unwrap();
            call!(game, 0x1_40bb_f730, (Address, *const c_char, Address), menu, their_action.as_ptr(), list);
            assert_eq!(call!(game, 0x1_40bb_fa10, () -> bool,), remapping.is_waiting());

            // A few keys that go down or up. The first one that goes up counts.
            let events: Vec<_> = (0..random.below(4) + 1)
                .map(|_| {
                    let device = Device::ALL[random.below(3) as usize];
                    let buttons = &all_buttons[device as usize];
                    let button = buttons[random.below(buttons.len() as u32) as usize];
                    let value = random.below(2) as f32;
                    Event {
                        signal: Signal::Button(Press { device, button, value, held: 0.1 }),
                        meaning: Meaning::Nothing,
                    }
                })
                .collect();
            let mut theirs: Vec<_> = events.iter().map(|event| OriginalEvent::new(&game, event)).collect();
            OriginalEvent::link(&mut theirs);
            call!(game, 0x1_40bc_0bf0, (Address, *mut OriginalEvent), HANDLER as Address, theirs.as_mut_ptr());
            let their_log = LOG.take();

            let answer = remapping.follow(&events, &mut input);
            if let Some(is_changed) = answer {
                let (menu, list) = (Object::new(1), Object::new(2));
                remap::finish(is_changed, &input, &mut Notes, &menu, &list, &mut Nobody);
                results[usize::from(is_changed)] += 1;
            }
            assert_eq!(LOG.take(), their_log, "{action} with {events:?}");
            assert_eq!(call!(game, 0x1_40bb_fa10, () -> bool,), remapping.is_waiting());
        }
        compare_names(&game, &input, &changeable);
    }
    assert!(results.iter().all(|count| *count > 50), "{results:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn names_become_the_same_text() {
    let mut game = game();
    // SAFETY: the signature of `Scaleform::GFx::Movie::CreateString`.
    unsafe { game.replace(0x1_420f_f490, scaleform::create_text as *const c_void) };
    let mut random = Random::new(3);
    for _ in 0..20_000 {
        // Letters of ASCII, UTF-8 and Latin-1, whole or cut in two.
        const PIECES: [&[u8]; 7] =
            [b"a", b"Q ", "\u{e9}".as_bytes(), "\u{8a9e}".as_bytes(), b"\xe9", b"\xe9\xe8", "\u{fffd}".as_bytes()];
        let bytes: Vec<u8> =
            (0..random.below(6)).flat_map(|_| PIECES[random.below(PIECES.len() as u32) as usize]).copied().collect();
        let given = CString::new(bytes.clone()).unwrap();
        let mut value = OriginalValue { interface: 0, kind: 0, value: 0, extra: 0 };
        call!(
            game,
            0x1_412c_1230,
            (Address, *mut OriginalValue, *const c_char),
            memory(0x10),
            &mut value,
            given.as_ptr()
        );
        assert_eq!(value.kind, TEXT);
        // SAFETY: `create_text` made it with `CString::into_raw`.
        let theirs = unsafe { CString::from_raw(value.value as *mut c_char) };
        assert_eq!(decode(&bytes).as_bytes(), theirs.as_bytes(), "{bytes:x?}");
    }
}
