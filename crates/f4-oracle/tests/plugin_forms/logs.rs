//! What the log says about scripts, names of files, and timers that run.

use std::{
    cell::Cell,
    ffi::{CStr, CString, c_char, c_void},
};

use f4_core::{name::Name, random::Random};
use f4_forms::FormId;
use f4_oracle::game::{Game, game};
use f4_script::{
    Handle,
    native::Severity,
    registrations::Listener,
    report::{
        Report,
        extra::{Listening, Trouble, file_name},
    },
    timers::{Moment, Timers},
};
use proptest::prelude::*;

fn log(entry: impl Into<Report>) -> String {
    entry.into().text(|_| unreachable!("names nothing"))
}

fn text(from: &str) -> CString {
    CString::new(from).unwrap()
}

proptest! {
    #[test]
    #[ignore = "needs the game's executable"]
    fn troubles_are_told_the_same(
        place in 0_usize..3, problem in "[ -~]{0,300}", target in "[ -~]{0,30}", class in "[a-z:]{0,30}", function in "[a-z]{0,20}",
    ) {
        type Format = unsafe extern "win64" fn(
            *const c_char, *const c_char, *const c_char, *const c_char, usize, *mut c_char, u32,
        );
        let severity = [Severity::Info, Severity::Warning, Severity::Error][place];
        let trouble = Trouble { severity, problem: &problem, target: &target, class: &class, function: &function };
        let [problem, target, class, function] = [&problem, &target, &class, &function].map(|part| text(part));
        let mut line = [0; 1024];
        // SAFETY: the signature is that of the original, and the texts end with zeros.
        let line = unsafe {
            let format = game().function::<Format>(0x1_4270_b000);
            let names = (target.as_ptr(), class.as_ptr(), function.as_ptr());
            format(names.0, names.1, names.2, problem.as_ptr(), place, line.as_mut_ptr(), line.len() as u32);
            CStr::from_ptr(line.as_ptr())
        };
        prop_assert_eq!(log(trouble), line.to_str().unwrap());
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn names_of_files_are_the_same(name in "[ -~\u{e0}-\u{ff}]{0,60}") {
        // In western Windows, each of these letters is one byte.
        let mut theirs: Vec<u8> = name.chars().map(|letter| u32::from(letter) as u8).chain([0]).collect();
        // SAFETY: as above. It gets the length without the zero at the end.
        unsafe {
            let change = game().function::<unsafe extern "win64" fn(*mut u8, u32)>(0x1_4134_4ab0);
            change(theirs.as_mut_ptr(), theirs.len() as u32 - 1);
        }
        let theirs = CStr::from_bytes_until_nul(&theirs).unwrap().to_str().unwrap();
        prop_assert_eq!(file_name(&name), theirs);
    }
}

thread_local! {
    static CLOCKS: Cell<Moment> = const { Cell::new(Moment { played: 0, with_menus: 0, days: 0.0 }) };
    /// What the game says of a timer.
    static TOLD: Cell<Option<(u32, f32)>> = const { Cell::new(None) };
}

const OBJECT: &CStr = c"[Door <Gate (00000801)>]";
const SOURCE: &CStr = c"Player (00000014)";

/// Stands in for `Object::CastToString`.
unsafe extern "win64" fn name_object(_: usize, to: *mut u8, size: u32, _: bool) {
    assert!(OBJECT.count_bytes() < size as usize);
    // SAFETY: there is enough room.
    unsafe { to.copy_from_nonoverlapping(OBJECT.as_ptr().cast(), OBJECT.count_bytes() + 1) };
}

/// Stands in for `ConvertHandleToString`.
unsafe extern "win64" fn name_source(functions: *const *const c_void, _: u64, to: *mut c_void) {
    // SAFETY: the test has put the game's function for changing a text behind the address of the table.
    unsafe {
        let change: unsafe extern "win64" fn(*mut c_void, *const c_char) -> usize =
            std::mem::transmute(*functions.add(1));
        change(to, SOURCE.as_ptr());
    }
}

unsafe extern "win64" fn field(object: *const usize) -> usize {
    // SAFETY: it has two fields.
    unsafe { *object.add(1) }
}

#[test]
#[ignore = "needs the game's executable"]
fn listeners_are_named_the_same() {
    let mut game = game();
    let mut handle_functions = [0; 16];
    handle_functions[0x78 / 8] = name_source as *const () as usize;
    let handles = [handle_functions.as_ptr().expose_provenance(), 0x1_41b4_1e70];
    let mut functions = [0; 64];
    functions[0x1a0 / 8] = field as *const () as usize;
    let machine = [functions.as_ptr().expose_provenance(), handles.as_ptr().expose_provenance()];
    let object = 0_usize;
    let object = &raw const object;
    for (indent, events) in [("", "combat state"), ("\t", "hit"), ("  ", "")] {
        let parts = [text(indent), text(events)];
        let captured = [
            parts[0].as_ptr().expose_provenance(),
            parts[1].as_ptr().expose_provenance(),
            0x14,
            (&raw const object).expose_provenance(),
            machine.as_ptr().expose_provenance(),
        ];
        let mut line = 0_usize;
        // SAFETY: what is captured is as in the original, and so are the signatures.
        let theirs = unsafe {
            game.with_replaced(0x1_426e_c040, name_object as *const c_void, |game| {
                type Describe = unsafe extern "win64" fn(*const usize, *mut usize);
                game.function::<Describe>(0x1_412e_e440)(captured.as_ptr(), &raw mut line);
                let text = game.function::<unsafe extern "win64" fn(*const usize) -> *const u8>(0x1_401b_2e10);
                f4_oracle::game::text(text(&raw const line))
            })
        };
        let [listener, source] = [OBJECT, SOURCE].map(|name| name.to_str().unwrap());
        assert_eq!(log(Listening { indent, listener, events, source }), theirs);
    }
}

unsafe extern "win64" fn played(_: usize) -> u32 {
    CLOCKS.get().played
}

unsafe extern "win64" fn in_world(_: usize) -> u32 {
    (CLOCKS.get().days * 1000.0) as u32
}

unsafe extern "win64" fn keep(_: usize, number: *const u32, left: *const f32) -> u32 {
    // SAFETY: the game gives the addresses of both.
    TOLD.set(Some(unsafe { (*number, *left) }));
    1
}

/// A `ScriptTimer`.
#[repr(C)]
struct Timer {
    references: u32,
    end: u32,
    number: u32,
    object: usize,
}

/// What the game says about a timer that ends at a time.
fn ask(game: &Game, timer: &Timer, object: usize, is_in_world: bool) -> Option<(u32, f32)> {
    let mut functions = [0; 4];
    functions[2] = keep as *const () as usize;
    let call = functions.as_ptr().expose_provenance();
    let mut function = [0; 8];
    function[3] = (&raw const call).expose_provenance();
    let relay = [object, function.as_ptr().expose_provenance(), usize::from(is_in_world)];
    let pointer = (&raw const *timer).expose_provenance();
    TOLD.set(None);
    // SAFETY: the objects are as in the original.
    unsafe {
        game.function::<unsafe extern "win64" fn(*const usize, *const usize) -> u32>(0x1_4146_ef50)(
            relay.as_ptr(),
            &raw const pointer,
        )
    };
    TOLD.get()
}

#[test]
#[ignore = "needs the game's executable"]
fn timers_run_as_long() {
    let mut game = game();
    // SAFETY: the signatures are those of the original.
    unsafe {
        game.replace(0x1_4137_4e60, played as *const c_void);
        game.replace(0x1_4137_4f40, in_world as *const c_void);
    }
    let listener = |form| Listener { handle: Handle::Form(FormId(form)), class: Name::new("Door") };
    let mut random = Random::new(3);
    for _ in 0..20_000 {
        let begin = Moment { played: random.below(1 << 20), with_menus: 0, days: random.unit() * 100.0 };
        let length = random.unit() * 1000.0 + 0.1;
        // A little later, when both still run.
        let now = Moment { played: begin.played + random.below(90), days: begin.days + random.unit() * 0.001, ..begin };
        let mut timers = Timers::default();
        timers.start(listener(1), 7, length, begin);
        timers.start_in_world(listener(1), 8, length, begin);
        timers.start(listener(2), 9, length, begin);
        CLOCKS.set(now);
        let ends = [
            begin.played + (length * 1000.0) as u32,
            (begin.days * 1000.0) as u32 + (length * (1.0 / 24.0) * 1000.0) as u32,
        ];
        let theirs = [(7, ends[0], false), (8, ends[1], true)].map(|(number, end, is_in_world)| {
            let timer = Timer { references: 1, end, number, object: 1 };
            assert_eq!(ask(&game, &timer, 2, is_in_world), None);
            ask(&game, &timer, 1, is_in_world)
                .filter(|_| end >= [now.played, (now.days * 1000.0) as u32][usize::from(is_in_world)])
        });
        let ours =
            [timers.running(listener(1), now).collect::<Vec<_>>(), timers.running_in_world(listener(1), now).collect()];
        for (theirs, ours) in theirs.into_iter().zip(ours) {
            let [ours] = *ours else { panic!("{ours:?}") };
            // Of one that is late, the game says that it runs for weeks.
            assert_eq!(theirs.unwrap_or((ours.number, 0.0)), (ours.number, ours.left));
        }
    }
}
