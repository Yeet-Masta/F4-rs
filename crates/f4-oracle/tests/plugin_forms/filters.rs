//! Filters for objects with parts.

use std::{
    cell::RefCell,
    ffi::{CStr, CString, c_char, c_int, c_void},
    ptr,
};

use f4_core::{name::Name, random::Random};
use f4_forms::instance::extra_filter::{Code, Comparison, Filter, Filtered, Literal, Reader, Value};
use f4_oracle::game::{Game, game};
use proptest::prelude::*;

/// The game's place for code that is being written.
#[repr(C)]
struct Written {
    bytes: [u8; 2048],
    length: u32,
}

/// A `BGSMod::Filter::Value`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Item {
    kind: u32,
    bits: u64,
}

const NAMES: [&str; 4] = ["Damage", "Rank", "Ammo", "Nothing"];

/// An object with the first three of [`NAMES`].
#[derive(Clone, Copy, Debug)]
struct Object([Value; 3]);

impl Filtered for Object {
    fn property_named(&self, name: &str) -> Option<u16> {
        NAMES.iter().position(|other| *other == name).map(|place| place as u16)
    }

    fn value(&self, property: u16) -> Option<Value> {
        self.0.get(usize::from(property)).copied()
    }
}

thread_local! {
    /// What the game asks.
    static OBJECT: RefCell<Object> = const { RefCell::new(Object([Value::Whole(0); 3])) };
}

unsafe extern "win64" fn find(_: *const c_void, name: *const c_char) -> u32 {
    // SAFETY: the game gives the text of a filter.
    let name = unsafe { CStr::from_ptr(name) }.to_str().unwrap();
    OBJECT.with_borrow(|object| object.property_named(name)).map_or(u32::MAX, u32::from)
}

unsafe extern "win64" fn value(_: *const c_void, property: u32, _: *const c_void, item: *mut Item) -> bool {
    let value = OBJECT.with_borrow(|object| u16::try_from(property).ok().and_then(|property| object.value(property)));
    let Some(value) = value else { return false };
    // SAFETY: the game has a place for it.
    unsafe {
        *item = match value {
            Value::Number(number) => Item { kind: 0, bits: number.to_bits().into() },
            Value::Whole(number) => Item { kind: 1, bits: number.cast_unsigned().into() },
            Value::Text(name) => Item { kind: 2, bits: ptr::from_ref::<str>(&name).cast::<u8>().addr() as u64 },
        };
    }
    true
}

/// The functions of a `BGSMod::Property::BridgeI`.
fn bridge() -> [usize; 11] {
    let mut functions = [0; 11];
    functions[1] = find as *const () as usize;
    functions[10] = value as *const () as usize;
    functions
}

/// Lets the game read numbers as Windows does.
fn give_scan(game: &Game) {
    unsafe extern "win64" fn scan(from: *const c_char, format: *const c_char, number: *mut c_void) -> c_int {
        // SAFETY: the game has a place for the number.
        unsafe { libc::sscanf(from, format, number) }
    }
    // SAFETY: this is where the executable has the address of `sscanf_s`.
    unsafe { game.global::<usize>(0x1_42c1_7fd8).write(scan as *const () as usize) };
}

fn compiled(game: &Game, text: &str) -> Option<Vec<u8>> {
    // The original goes on reading behind the end of the text.
    let text = [text.as_bytes(), &[0; 8]].concat();
    let mut written = Written { bytes: [0; 2048], length: 0 };
    // SAFETY: the signature of `Compiler<2048>::Run`, whose result begins with its length.
    unsafe {
        let run: unsafe extern "win64" fn(*mut Written, *const c_char) -> *const u32 = game.function(0x1_4004_f6f0);
        let data = run(&raw mut written, text.as_ptr().cast());
        (!data.is_null()).then(|| std::slice::from_raw_parts(data.add(1).cast(), data.read() as usize).to_vec())
    }
}

fn accepted(game: &Game, code: &[u8]) -> bool {
    let mut data = (code.len() as u32).to_le_bytes().to_vec();
    data.extend(code);
    data.extend([0; 8]);
    let bridge = bridge();
    let bridge = [bridge.as_ptr()];
    let object = 0_u64;
    let input = [data.as_ptr().addr(), bridge.as_ptr().addr(), (&raw const object).addr(), (&raw const object).addr()];
    let tester = [0, 0, (&raw const input).addr()];
    // SAFETY: the signature of `Tester::Run`, and the objects have what it reads.
    unsafe { game.function::<unsafe extern "win64" fn(*const usize) -> bool>(0x1_4004_fc60)(tester.as_ptr()) }
}

/// A word of a filter, also such as nobody would write.
fn word(random: &mut Random) -> String {
    const WORDS: [&str; 44] = [
        "(",
        ")",
        "!",
        "&",
        "|",
        "(",
        ")",
        "!",
        "&",
        "|",
        "Damage",
        "Rank",
        "Ammo",
        "Nothing",
        "Damage",
        "Rank",
        "=",
        "<",
        ">",
        "<=",
        ">=",
        "<>",
        "><",
        "==",
        "=<",
        "<=x",
        "1,",
        "12",
        "12.5",
        "-3,",
        "-",
        "-.5",
        "true",
        "False,",
        "\"12\"",
        "\"a",
        "\"b c\"",
        "a,b",
        "1a",
        "1.2.3",
        ",",
        "70000",
        "-700.25,",
        "99999999999",
    ];
    WORDS[random.below(WORDS.len() as u32) as usize].to_owned()
}

fn filter(random: &mut Random) -> String {
    let mut text = String::new();
    let any = |random: &mut Random, words: &[&str]| words[random.below(words.len() as u32) as usize].to_owned();
    for _ in 0..1 + random.below(5) {
        if random.below(4) == 0 {
            text += &word(random);
        } else {
            let space = any(random, &[" ", "  ", "\t", " "]);
            text += &any(random, &["", "", "( ", "! ", "(", "! ( "]);
            text += &any(random, &NAMES);
            text += &space;
            let comparison = any(random, &["=", "<", ">", "<=", ">=", "<>", "><"]);
            text += &comparison;
            text += &space;
            let number = |random: &mut Random| {
                let number = random.below(7) as i32 - 2;
                if random.below(2) == 0 { format!("{number}") } else { format!("{number}.5") }
            };
            text += &number(random);
            if comparison == "><" {
                text += &any(random, &[", ", ",  ", ","]);
                text += &number(random);
            }
            text += &any(random, &["", "", ")", " )", " ) )"]);
            text += &any(random, &[" &", " |", "", " & ("]);
        }
        text += " ";
    }
    if random.below(2) == 0 { text.trim_end().to_owned() } else { text }
}

fn object(random: &mut Random) -> Object {
    Object(std::array::from_fn(|_| {
        let number = random.below(7) as i32 - 2;
        match random.below(5) {
            0 | 1 => Value::Whole(number),
            2 | 3 => Value::Number(number as f32 + [0.0, 0.5][random.below(2) as usize]),
            _ => Value::Text(Name::new("Damage")),
        }
    }))
}

#[test]
#[ignore = "needs the game's executable"]
fn filters_mean_the_same() {
    let game = game();
    give_scan(&game);
    let mut random = Random::new(7);
    let (mut yes, mut no, mut empty) = (0, 0, 0);
    for _ in 0..60_000 {
        let text = filter(&mut random);
        let theirs = compiled(&game, &text);
        let ours = Filter::compile(&text);
        assert_eq!(ours.as_ref().map(|filter| &filter.code), theirs.as_ref(), "{text}");
        let Some(filter) = ours else {
            empty += 1;
            continue;
        };
        if compares_numbers(&filter.code) {
            continue;
        }
        for _ in 0..4 {
            let object = object(&mut random);
            OBJECT.set(object);
            let ours = filter.accepts(&object);
            assert_eq!(ours, accepted(&game, &filter.code), "{text} {object:?}");
            *if ours { &mut yes } else { &mut no } += 1;
        }
    }
    println!("{yes} yes, {no} no, {empty} empty");
    assert!(yes > 10_000 && no > 10_000 && empty > 100);
}

#[test]
#[ignore = "needs the game's executable"]
fn long_filters_end_at_the_same_place() {
    let game = game();
    give_scan(&game);
    for count in 60..90 {
        for name in ["Damage", "Ranks"] {
            let text = vec![format!("{name} = 12"); count].join(" ");
            let same = Filter::compile(&text).map(|filter| filter.code) == compiled(&game, &text);
            assert!(same, "{count} {name}");
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn code_does_the_same() {
    // Code as no text gives it: properties by number, unknown operations, an end, and nothing where something is needed.
    let game = game();
    let mut random = Random::new(3);
    let (mut yes, mut no) = (0, 0);
    for _ in 0..40_000 {
        let mut code = Vec::new();
        let mut operands = 0_usize;
        for _ in 0..1 + random.below(12) {
            let mut push = |words: &[u16]| code.extend(words.iter().flat_map(|word| word.to_le_bytes()));
            // The original has room for four.
            match random.below(if operands < 3 { 10 } else { 4 }) {
                0..=2 => {
                    let comparison = random.below(7) as u16;
                    push(&[128 + comparison]);
                    operands = operands.saturating_sub(if comparison == 6 { 3 } else { 2 });
                }
                3 => push(&[[64, 65, 66, 66, 255, 7][random.below(6) as usize]]),
                4 | 5 => {
                    push(&[random.below(2) as u16, [random.below(5) as u16, 0xffff, 150][random.below(3) as usize]]);
                    operands += 1;
                }
                6 | 7 => {
                    push(&[5, 2, random.below(5) as u16]);
                    operands += 1;
                }
                8 => {
                    push(&[2, 6]);
                    code.extend(b"Rank\0\0");
                    operands += 1;
                }
                _ => {
                    push(&[4, 6]);
                    code.extend(b"Rank\0\0");
                    code.extend([2, 0, random.below(4) as u8, 0]);
                    operands += 2;
                }
            }
        }
        // What is compared has to be the number or the name of a property, or the original reads anywhere.
        let filter = Filter { code };
        let object = object(&mut random);
        OBJECT.set(object);
        if compares_numbers(&filter.code) {
            continue;
        }
        let ours = filter.accepts(&object);
        assert_eq!(ours, accepted(&game, &filter.code), "{:?} {object:?}", filter.code);
        *if ours { &mut yes } else { &mut no } += 1;
    }
    println!("{yes} yes, {no} no");
    assert!(yes > 500 && no > 5000);
}

/// Whether code takes something that is neither the number nor the name of a property for one, or a text for the end of a
/// range. The original then uses a place in memory as a number, or the other way round.
fn compares_numbers(code: &[u8]) -> bool {
    let word = |place: usize| u16::from_le_bytes([code[place], code[place + 1]]);
    let (mut place, mut operands) = (0, Vec::new());
    while place < code.len() {
        let operation = word(place);
        place += match operation {
            0 | 1 => {
                operands.push(operation);
                4
            }
            2 | 5 => {
                operands.push(operation);
                4 + usize::from(word(place + 2))
            }
            4 => {
                operands.extend([5, 5]);
                14
            }
            64..=66 => 2,
            128..=134 => {
                if operation == 134 && operands.pop() == Some(2) {
                    return true;
                }
                operands.pop();
                if operands.pop().is_none_or(|property| property < 2) {
                    return true;
                }
                2
            }
            _ => return false,
        };
    }
    false
}

#[test]
#[ignore = "needs the game's executable"]
fn parts_of_code_are_written_the_same() {
    const OPERATION: usize = 0x1_4004_f400;
    const WHOLE: usize = 0x1_4004_f420;
    const NUMBER: usize = 0x1_4004_f480;
    const TEXT: usize = 0x1_4004_f4e0;
    const LITERAL: usize = 0x1_4004_f590;
    let game = game();
    give_scan(&game);
    let mut random = Random::new(5);
    for round in 0..3000 {
        let mut theirs = Written { bytes: [0; 2048], length: 0 };
        let mut ours = Code::default();
        // Some begin near the end.
        for _ in 0..[0, 1015, 1020, 1023][round % 4] {
            ours.push_operation(9);
        }
        theirs.bytes[..ours.bytes().len()].copy_from_slice(ours.bytes());
        theirs.length = ours.bytes().len() as u32;
        let written = &raw mut theirs;
        for _ in 0..8 {
            let whole = [
                random.number().cast_signed(),
                random.below(140_000) as i32 - 70_000,
                65_535,
                65_536,
                -65_535,
                -65_536,
            ][random.below(6) as usize];
            let number = [whole as f32 / 100.0, f32::from_bits(random.number()), 655.35, 655.36, -655.36]
                [random.below(5) as usize];
            let text = "abcdefgh"[..random.below(8) as usize].to_owned();
            let c_text = CString::new(text.clone()).unwrap();
            let literal = [
                Literal::Whole(whole.to_string().into()),
                Literal::Whole(b"-".to_vec()),
                Literal::Number(format!("{}.{}", random.below(900), random.below(99)).into()),
                Literal::Number(b"-.".to_vec()),
                Literal::Text(text.clone().into()),
            ][random.below(5) as usize]
                .clone();
            // SAFETY: the signatures of the originals.
            let [ours, theirs] = unsafe {
                match random.below(5) {
                    0 => {
                        ours.push_operation(whole as u16);
                        game.function::<unsafe extern "win64" fn(*mut Written, u16)>(OPERATION)(written, whole as u16);
                        [true; 2]
                    }
                    1 => [
                        ours.push_whole(whole),
                        game.function::<unsafe extern "win64" fn(*mut Written, i32) -> bool>(WHOLE)(written, whole),
                    ],
                    2 => [
                        ours.push_number(number),
                        game.function::<unsafe extern "win64" fn(*mut Written, f32) -> bool>(NUMBER)(written, number),
                    ],
                    3 => [
                        ours.push_text(text.as_bytes()),
                        game.function::<unsafe extern "win64" fn(*mut Written, *const c_char) -> bool>(TEXT)(
                            written,
                            c_text.as_ptr(),
                        ),
                    ],
                    _ => {
                        let (kind, text) = match &literal {
                            Literal::Number(text) => (0, text),
                            Literal::Whole(text) => (1, text),
                            Literal::Text(text) => (2, text),
                        };
                        let text = CString::new(text.clone()).unwrap();
                        let push = game
                            .function::<unsafe extern "win64" fn(*mut Written, i32, *const c_char) -> bool>(LITERAL);
                        [ours.push_literal(&literal), push(written, kind, text.as_ptr())]
                    }
                }
            };
            assert_eq!(ours, theirs, "{whole} {number} {text} {literal:?}");
        }
        assert_eq!(ours.bytes(), &theirs.bytes[..theirs.length as usize]);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn literals_are_told_apart_the_same() {
    let game = game();
    let mut random = Random::new(9);
    let mut counts = [0; 4];
    for _ in 0..40_000 {
        let mut text = String::new();
        for _ in 0..random.below(5) {
            let parts = ["1", "23", ".", ",", "-", "\"", "a", " ", "true", "FALSE", "tru", "0"];
            text += parts[random.below(parts.len() as u32) as usize];
        }
        let from = CString::new(text.clone()).unwrap();
        let (mut out, mut kind) = ([0_u8; 128], 0_i32);
        // SAFETY: the signature of `Compiler<2048>::ScanAndType`, with room for the text.
        let next = unsafe {
            let scan: unsafe extern "win64" fn(*const c_void, *const c_char, *mut u8, *mut i32) -> *const c_char =
                game.function(0x1_4005_01b0);
            scan(ptr::null(), from.as_ptr(), out.as_mut_ptr(), &raw mut kind)
        };
        let out = CStr::from_bytes_until_nul(&out).unwrap().to_bytes().to_vec();
        let theirs = match kind {
            0 => Some(Literal::Number(out)),
            1 => Some(Literal::Whole(out)),
            2 => Some(Literal::Text(out)),
            _ => None,
        };
        counts[if kind == 255 { 3 } else { kind as usize }] += 1;
        assert_eq!(Literal::read(text.as_bytes()), theirs.map(|theirs| (theirs, !next.is_null())), "{text:?}");
    }
    assert!(counts.iter().all(|&count| count > 500), "{counts:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn code_is_read_the_same() {
    const HAS_MORE: usize = 0x1_4004_f1e0;
    const NAMED: usize = 0x1_4004_f340;
    const PROPERTY: usize = 0x1_4004_f380;
    const TEXT: usize = 0x1_4004_f3c0;
    type Read<T> = unsafe extern "win64" fn(*mut usize) -> T;
    let game = game();
    let code = [&[6, 0][..], b"Rank\0\0", &[2, 0, 7, 1], &[4, 0], b"ab\0\0", &[8, 0], b"Nobody\0\0"].concat();
    let data = [&(code.len() as u32).to_le_bytes()[..], &code, &[0; 8]].concat();
    let functions = bridge();
    let object = [functions.as_ptr()];
    let input = [0, object.as_ptr().addr()];
    let mut reader = [data.as_ptr().addr(), 0, input.as_ptr().addr()];
    let theirs = &raw mut reader;
    let mut ours = Reader::new(&code);
    let find = |name: &[u8]| Object([Value::Whole(0); 3]).property_named(str::from_utf8(name).unwrap());
    // SAFETY: the signatures of the originals. `HasData` and the others read the code and where the reader is, and
    // `PopProperty` asks the object.
    unsafe {
        let theirs = theirs.cast::<usize>();
        let has_more = || game.function::<Read<bool>>(HAS_MORE)(theirs);
        assert_eq!((ours.named_property(find), 1), (Some(1), game.function::<Read<u32>>(NAMED)(theirs)));
        assert_eq!(ours.property().map(u32::from), Some(game.function::<Read<u32>>(PROPERTY)(theirs)));
        let text = CStr::from_ptr(game.function::<Read<*const c_char>>(TEXT)(theirs));
        assert_eq!(ours.text(), text.to_bytes());
        assert_eq!([ours.has_more(), has_more()], [true; 2]);
        assert_eq!(ours.named_property(find), None);
        assert_eq!(game.function::<Read<u32>>(NAMED)(theirs), u32::MAX);
        assert_eq!([ours.has_more(), has_more()], [false; 2]);
    }
}

const ALL: [Comparison; 7] = [
    Comparison::Equal,
    Comparison::NotEqual,
    Comparison::Less,
    Comparison::LessOrEqual,
    Comparison::Greater,
    Comparison::GreaterOrEqual,
    Comparison::Within,
];

fn number() -> impl Strategy<Value = f32> {
    prop_oneof![Just(f32::NAN), Just(0.0), Just(-0.0), Just(1.0), Just(f32::INFINITY), -2.0_f32..2.0]
}

proptest! {
    #[test]
    #[ignore = "needs the game's executable"]
    fn values_compare_the_same(numbers in [number(), number(), number()], wholes in [-2..3_i32, -2..3, -2..3], same: bool) {
        /// Where the game has its functions: seven for each kind of value.
        const FUNCTIONS: usize = 0x1_436e_1d20;
        type Compare = unsafe extern "win64" fn(*const Item, *const Item) -> bool;
        let game = game();
        let names = [1, if same { 1 } else { 2 }, 0].map(|bits| Item { kind: 2, bits });
        let numbers_of = numbers.map(|number| Item { kind: 0, bits: number.to_bits().into() });
        let wholes_of = wholes.map(|whole| Item { kind: 1, bits: whole.cast_unsigned().into() });
        for (place, comparison) in ALL.into_iter().enumerate() {
            let theirs = [numbers_of, wholes_of, names].map(|[value, filter, end]| {
                let filter = [filter, Item { kind: 0, bits: 0 }, end];
                // SAFETY: the table has functions of this type, which read the value and the three parts of the filter.
                unsafe {
                    let function = game.global::<Compare>(FUNCTIONS).add(value.kind as usize * 7 + place).read();
                    function(&raw const value, filter.as_ptr())
                }
            });
            let [value, filter, end] = numbers;
            let [whole, whole_filter, whole_end] = wholes;
            let ours = [
                comparison.holds_for_number(value, filter, end),
                comparison.holds_for_whole(whole, whole_filter, whole_end),
                comparison.holds_for_name(same),
            ];
            prop_assert_eq!(ours, theirs, "{:?} {:?} {:?}", comparison, numbers, wholes);
        }
    }
}
