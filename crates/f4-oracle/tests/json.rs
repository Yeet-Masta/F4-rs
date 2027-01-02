//! `f4_formats::json` against the game's own JSON, which is a part of `JsonCpp`.

use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    sync::{
        MutexGuard,
        atomic::{AtomicUsize, Ordering},
    },
};

use f4_formats::{
    json::{Value, parse, to_bool, to_f32, to_line, to_pages, to_whole},
    reader::text,
};
use f4_oracle::{
    data::check_archived,
    game::{Game, game},
    numbers::many_cases,
};
use proptest::{collection::vec, prelude::*, sample::select};

/// A method without arguments, or one that destroys.
type Method = unsafe extern "win64" fn(*mut c_void);
/// A method that gives a text, for which it gets the room.
type WriteText = unsafe extern "win64" fn(*mut c_void, *mut GameString, *const GameValue) -> *mut GameString;

/// `Json::Value`, which only the game looks into.
#[repr(C)]
struct GameValue([u64; 5]);

/// `std::string` of the game's C++ library.
#[repr(C)]
struct GameString {
    /// The text itself if it has less than 16 letters, otherwise its address first.
    start: [u8; 16],
    length: usize,
    room: usize,
}

/// The game's reader and both of its writers, which have to stay where they were constructed.
struct Json {
    game: MutexGuard<'static, Game>,
    reader: Box<[u64; 64]>,
    writers: Box<[[u64; 32]; 2]>,
}

impl Json {
    fn new() -> Self {
        const SCAN: usize = 0x1_42c1_79e0;
        const FIND_ANY: usize = 0x1_42c1_7ab0;
        const PRINT: usize = 0x1_42c1_7af0;

        let game = game();
        let (mut reader, mut writers) = (Box::new([0; 64]), Box::new([[0; 32]; 2]));
        // SAFETY: the slots are those of `sscanf`, `strpbrk` and `sprintf_s` among the functions that the executable takes
        // from others. The rest are constructors, and the objects have more room than they need.
        unsafe {
            game.global::<*const c_void>(SCAN).write(scan as *const c_void);
            game.global::<*const c_void>(FIND_ANY).write(find_any as *const c_void);
            game.global::<*const c_void>(PRINT).write(print as *const c_void);
            game.function::<Method>(0x1_4148_9630)(reader.as_mut_ptr().cast());
            game.function::<Method>(0x1_4148_8c10)(writers[0].as_mut_ptr().cast());
            game.function::<Method>(0x1_4148_99c0)(writers[1].as_mut_ptr().cast());
        }
        Self { game, reader, writers }
    }

    /// Gives `action` what the game reads in `text`, if it takes it.
    fn read<R>(&mut self, text: &[u8], action: impl FnOnce(&mut Self, &GameValue) -> R) -> Option<R> {
        type Construct = unsafe extern "win64" fn(*mut GameValue, kind: c_int);
        type Parse =
            unsafe extern "win64" fn(*mut c_void, *const u8, *const u8, *mut GameValue, keeps_comments: bool) -> bool;

        // The game looks at the byte behind the text too.
        let text = [text, b"\0"].concat();
        let mut value = GameValue([0; 5]);
        // SAFETY: the signatures of `Json::Value`'s constructor and of `Json::Reader::parse`, with the text's two ends.
        let is_read = unsafe {
            self.game.function::<Construct>(0x1_4148_9d80)(&raw mut value, 0);
            self.game.function::<Parse>(0x1_4149_9e40)(
                self.reader.as_mut_ptr().cast(),
                text.as_ptr(),
                text.as_ptr().add(text.len() - 1),
                &raw mut value,
                false,
            )
        };
        let result = is_read.then(|| action(self, &value));
        // SAFETY: the destructor of the value above, which nothing uses any more.
        unsafe { self.game.function::<Method>(0x1_4148_a8b0)((&raw mut value).cast()) };
        result
    }

    /// What the game's two writers make of a value: in one line, and with a line for each member.
    fn write(&mut self, value: &GameValue) -> [Vec<u8>; 2] {
        let game = &self.game;
        let mut write = |address, writer: usize| {
            let mut text = GameString { start: [0; 16], length: 0, room: 0 };
            // SAFETY: the signature of `write` of both writers, which construct the text.
            unsafe {
                let this = self.writers[writer].as_mut_ptr().cast();
                game.function::<WriteText>(address)(this, &raw mut text, value);
            }
            text.take(game)
        };
        [write(0x1_414a_2870, 0), write(0x1_414a_29b0, 1)]
    }

    /// What a method of `Json::Value` without arguments says.
    ///
    /// # Safety
    ///
    /// The method must give a `T`, and must not end the program for this kind of value.
    unsafe fn ask<T>(&self, method: usize, value: &GameValue) -> T {
        // SAFETY: the caller vouches for it.
        unsafe { self.game.function::<unsafe extern "win64" fn(*const GameValue) -> T>(method)(value) }
    }
}

impl GameString {
    /// The bytes of the text, which is freed.
    fn take(self, game: &Game) -> Vec<u8> {
        const SHORTEST_ELSEWHERE: usize = 16;

        if self.room < SHORTEST_ELSEWHERE {
            return self.start[..self.length].to_vec();
        }
        let (address, _) = self.start.split_first_chunk().unwrap();
        let address = usize::from_le_bytes(*address);
        // SAFETY: a text with this much room has its letters there, and the game's `operator delete` frees them.
        unsafe {
            let bytes = std::slice::from_raw_parts(address as *const u8, self.length).to_vec();
            game.function::<Method>(0x1_4000_3110)(address as *mut c_void);
            bytes
        }
    }
}

/// `sscanf` with `%lf`, the only format that is used here. Like Microsoft's, it takes an exponent without digits.
unsafe extern "win64" fn scan(text: *const c_char, format: *const c_char, number: *mut f64) -> c_int {
    let mut end = std::ptr::null_mut();
    // SAFETY: the game gives two texts that end with a zero, and room for the number.
    unsafe {
        assert_eq!(CStr::from_ptr(format), c"%lf");
        *number = libc::strtod(text, &raw mut end);
    }
    c_int::from(!std::ptr::eq(end, text))
}

/// `strpbrk`
unsafe extern "win64" fn find_any(text: *const c_char, letters: *const c_char) -> *const c_char {
    // SAFETY: the game gives two texts that end with a zero.
    unsafe { libc::strpbrk(text, letters) }
}

/// `sprintf_s` with `%.17g`, the only format that is used here. The game's C library writes exponents with at least
/// three digits, as Microsoft's did until 2015, and the one of Linux with two.
unsafe extern "win64" fn print(to: *mut u8, room: usize, format: *const c_char, number: f64) -> c_int {
    let mut text = [0_u8; 64];
    // SAFETY: the game gives a text that ends with a zero, and the format and the number fit together and into the room.
    unsafe {
        assert_eq!(CStr::from_ptr(format), c"%.17g");
        libc::snprintf(text.as_mut_ptr().cast(), text.len(), format, number);
    }
    let text = CStr::from_bytes_until_nul(&text).unwrap().to_str().unwrap();
    let text = match text.split_once('e') {
        Some((digits, exponent)) => format!("{digits}e{}{:0>3}", &exponent[..1], &exponent[1..]),
        None => text.to_owned(),
    };
    assert!(text.len() < room);
    // SAFETY: there is room for the text and a zero.
    unsafe {
        to.copy_from_nonoverlapping(text.as_ptr(), text.len());
        to.add(text.len()).write(0);
    }
    c_int::try_from(text.len()).unwrap()
}

/// Whether the game can write a value here. Numbers that are infinite for it and halves of letters are different in ours,
/// and for control characters it needs a part of its C++ library that there is no stand-in for.
fn can_be_written(value: &Value) -> bool {
    let is_plain = |text: &str| {
        text.chars().all(|letter| {
            letter != char::REPLACEMENT_CHARACTER
                && (letter >= ' ' || matches!(letter, '\u{8}' | '\u{c}' | '\n' | '\r' | '\t'))
        })
    };
    match value {
        Value::Null | Value::Bool(_) => true,
        Value::Number(number) => number.as_f64().is_some_and(|number| number.abs() < f64::MAX),
        Value::String(text) => is_plain(text),
        Value::Array(values) => values.iter().all(can_be_written),
        Value::Object(members) => members.iter().all(|(name, value)| is_plain(name) && can_be_written(value)),
    }
}

/// Reads `text` with both, and compares what they write.
fn compare(json: &mut Json, text: &str) -> Result<bool, String> {
    let ours = parse(text).ok();
    let can_be_written = ours.as_ref().is_none_or(can_be_written);
    let theirs = json.read(text.as_bytes(), |json, value| can_be_written.then(|| json.write(value)));
    match (ours, theirs) {
        (None, None) => Ok(false),
        (Some(_), Some(None)) => Ok(true),
        (Some(ours), Some(Some(theirs))) => {
            let ours = [to_line(&ours), to_pages(&ours)];
            let theirs = theirs.map(|text| String::from_utf8(text).unwrap());
            let differs = ours.iter().zip(&theirs).find_map(|(ours, theirs)| {
                let at = ours.bytes().zip(theirs.bytes()).position(|(ours, theirs)| ours != theirs)?;
                let [ours, theirs] = [ours, theirs].map(|text| {
                    text[text.floor_char_boundary(at.saturating_sub(40))..].chars().take(80).collect::<String>()
                });
                Some(format!("{ours:?} here, {theirs:?} there"))
            });
            if ours == theirs { Ok(true) } else { Err(format!("{text:?}: {differs:?}")) }
        }
        (ours, theirs) => {
            Err(format!("{text:?}: {ours:?} here, {} there", if theirs.is_some() { "read" } else { "refused" }))
        }
    }
}

/// Spaces and comments, or what is almost one.
fn gap() -> impl Strategy<Value = String> {
    prop_oneof![
        6 => Just(String::new()),
        3 => "[ \t\r\n]{1,3}",
        1 => "//[a\"*/]{0,3}[\r\n]",
        1 => r"/\*[a/\n]{0,3}\*{1,2}/",
    ]
}

/// A text in quotation marks, as it stands in a file.
fn quoted() -> impl Strategy<Value = String> {
    let part = prop_oneof![
        8 => "[a-c /é€😀\n\t]{1,3}",
        2 => r#"\\["\\/bfnrt]"#,
        1 => r"\\u00[4-7][0-9A-Fa-f]",
        1 => r"\\u[1-9a-c][0-9a-f]{3}",
        1 => r"\\ud[89ab][0-9a-f]{2}\\u[0-9a-f]{4}",
    ];
    vec(part, 0..4).prop_map(|parts| format!("\"{}\"", parts.concat()))
}

fn number() -> impl Strategy<Value = String> {
    prop_oneof!["-?[0-9]{1,3}", "-?[0-9]{1,22}", "-?[0-9]{0,20}(\\.[0-9]{0,20})?([eE][+-]?[0-9]{0,3})?"]
}

fn document() -> impl Strategy<Value = String> {
    let simple = prop_oneof![
        2 => number(),
        2 => quoted(),
        1 => select(vec!["true", "false", "null", "[]", "{}"]).prop_map(str::to_owned),
    ];
    let spaced = |strategy: BoxedStrategy<String>| {
        (gap(), strategy, gap()).prop_map(|(before, value, after)| before + &value + &after)
    };
    simple.prop_recursive(4, 40, 8, move |value| {
        let value = spaced(value.boxed()).boxed();
        let member = (gap(), quoted(), "[ \n]?", value.clone())
            .prop_map(|(gap, name, space, value)| format!("{gap}{name}{space}:{value}"));
        prop_oneof![
            vec(value, 0..30).prop_map(|values| format!("[{}]", values.join(","))),
            vec(member, 0..6).prop_map(|members| format!("{{{}}}", members.join(","))),
        ]
    })
}

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn documents_are_read_and_written_the_same(before in gap(), document in document(), after in "[ x}/]{0,2}") {
        let result = compare(&mut Json::new(), &(before + &document + &after));
        prop_assert!(result.is_ok(), "{}", result.unwrap_err());
    }

    /// Takes a letter away, or puts something else in its place.
    #[test]
    #[ignore = "needs the game's executable"]
    fn broken_documents_are_the_same(
        document in document(), at: prop::sample::Index, mut by in r#"[]\[{}",:/*\\0e.u -]{0,2}"#, keeps: bool,
    ) {
        let mut letters: Vec<_> = document.chars().collect();
        let at = at.index(letters.len() + 1);
        if keeps {
            by.extend(letters.get(at));
        }
        letters.splice(at..letters.len().min(at + 1), by.chars());
        let result = compare(&mut Json::new(), &letters.into_iter().collect::<String>());
        prop_assert!(result.is_ok(), "{}", result.unwrap_err());
    }

    /// Without any order, so that nearly all are refused.
    #[test]
    #[ignore = "needs the game's executable"]
    fn random_signs_are_the_same(
        before in select(vec!["", "{\"\":1/**/", "{\"a\":1", "[1"]),
        signs in vec(select(vec![
            "{", "}", "[", "]", ":", ",", "\"a\"", "\"\"", "\"", "1", "-", "//", "/*", "*/", "/", "\n", " ", "true", "null", "\\",
        ]), 0..10),
    ) {
        let result = compare(&mut Json::new(), &(before.to_owned() + &signs.concat()));
        prop_assert!(result.is_ok(), "{}", result.unwrap_err());
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn values_count_as_the_same_numbers(text in prop_oneof![4 => number(), 1 => "true|false|null"]) {
        let Ok(ours) = parse(&text) else { return Ok(()) };
        let mut json = Json::new();
        // SAFETY: the signatures of `asFloat`, `asBool`, `asInt` and `asUInt`. The last two are only asked for what fits.
        let theirs = json.read(text.as_bytes(), |json, value| unsafe {
            (
                json.ask::<f32>(0x1_4149_04a0, value).to_bits(),
                json.ask::<bool>(0x1_4149_0160, value),
                to_whole::<i32>(&ours).map(|_| json.ask::<i32>(0x1_4149_0880, value)),
                to_whole::<u32>(&ours).map(|_| json.ask::<u32>(0x1_4149_1070, value)),
            )
        });
        let ours = (to_f32(&ours).unwrap().to_bits(), to_bool(&ours).unwrap(), to_whole(&ours), to_whole(&ours));
        prop_assert_eq!(Some(ours), theirs);
    }

    /// Letters of all kinds, control characters too, which the game cannot write here.
    #[test]
    #[ignore = "needs the game's executable"]
    fn texts_have_the_same_letters(
        letters in vec(
            prop_oneof![
                "[\u{1}-\u{1f}a\u{7f}é]",
                r#"\\["\\/bfnrt]"#,
                r"\\u[01][0-9a-f]{2}[1-9a-f]",
                r"\\u[2-9a-cef][0-9A-F]{3}",
                r"\\ud[89ab][0-9a-f]{2}\\u[0-9a-f]{4}",
            ],
            0..8,
        ),
    ) {
        let text = format!("\"{}\"", letters.concat());
        let ours = parse(&text).unwrap();
        // SAFETY: the signature of `asCString`, whose result belongs to the value and ends with a zero.
        let theirs = Json::new().read(text.as_bytes(), |json, value| unsafe {
            CString::from(CStr::from_ptr(json.ask(0x1_4149_0280, value)))
        });
        prop_assert_eq!(ours.as_str().map(str::as_bytes), theirs.as_ref().map(|text| text.as_bytes()));
    }
}

/// What made-up documents may miss, each with whether it can be read.
#[test]
#[ignore = "needs the game's executable"]
fn special_cases_are_the_same() {
    let deep = format!("{}{}", "[".repeat(1000), "]".repeat(1000));
    let cases = [
        ("", false),
        ("{\"a\":1,}", false),
        ("{\"\":1,}", true),
        ("{\"a\":1,\"\":2,}", true),
        ("{,}", false),
        ("[1,]", false),
        ("[,]", false),
        ("[/**/]", false),
        ("[1/**/]", true),
        ("{/**/}", true),
        ("{\"a\"/**/:1}", false),
        ("{\"a\":/**/1}", true),
        ("{\"a\":1,\"b\":2,\"a\":{\"c\":3}}", true),
        ("{\"a\":{\"c\":3},\"a\":null}", true),
        ("{\"a\":1;\"b\":2}", false),
        ("{\"a\":1/**/;\"b\":2}", true),
        ("{\"a\":1/**/é\"b\":2}", false),
        ("{\"a\":1/**/\"b\":2}", false),
        ("{\"a\":1/**/\"\\x\\\"\"\"b\":2}", true),
        ("{\"a\":1/**/-1.5e\"b\":2}", true),
        ("{\"a\":1/**/true\"b\":2}", true),
        ("{\"a\":1/**/t\"b\":2}", true),
        ("{\"a\":1/**//;\"b\":2}", true),
        ("{\"\":1/**//*}", false),
        ("{\"\":1/**//}", false),
        ("[1/**/;2]", false),
        ("-", true),
        ("-x", true),
        ("-.", false),
        ("-e5", false),
        ("1e", true),
        ("1e+", true),
        ("1.e2", true),
        ("-0", true),
        ("-0.0", true),
        ("00012", true),
        ("9223372036854775807", true),
        ("9223372036854775808", true),
        ("-9223372036854775808", true),
        ("-9223372036854775809", true),
        ("18446744073709551615", true),
        ("18446744073709551616", true),
        ("1e999", true),
        ("1e-999", true),
        ("2147483648", true),
        ("truex", true),
        ("tru", false),
        ("\u{feff}{}", false),
        ("'a'", false),
        ("//", false),
        ("// a\r1", true),
        ("/*/1", false),
        ("/***/1", true),
        ("/* *", false),
        ("\"\\", false),
        ("\"\\\"", false),
        ("\"\\ud800\"", false),
        ("\"\\ud800\\n12345\"", false),
        ("\"\\ud83d\\u0041\"", true),
        ("\"\\udc00\"", true),
        ("\"\\u12\"34\"", false),
        (&deep, true),
    ];
    let mut json = Json::new();
    for (text, is_read) in cases {
        assert_eq!(compare(&mut json, text), Ok(is_read), "{text}");
    }
}

/// A list is in one line or in many, whichever its length asks for.
#[test]
#[ignore = "needs the game's executable"]
fn lists_of_all_lengths_are_written_the_same() {
    let mut json = Json::new();
    for count in 1..30 {
        for length in 1..80 {
            let list = format!("[[{}\"{}\"]]", "1,".repeat(count - 1), "a".repeat(length));
            assert_eq!(compare(&mut json, &list), Ok(true));
        }
    }
}

/// Compares files with this end that begin as JSON does, and counts those that can be read.
fn check_files(extension: &str) -> usize {
    let count = AtomicUsize::new(0);
    check_archived(extension, |_, contents| {
        let contents = text(&contents);
        if contents.trim_start().starts_with(['{', '[']) && compare(&mut Json::new(), &contents)? {
            count.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    });
    count.into_inner()
}

#[test]
#[ignore = "needs the game's files"]
fn materials_are_the_same() {
    let count = check_files(".bgem") + check_files(".bgsm");
    assert!(count >= 5, "only {count}");
}

/// The least numbers are those of `Fallout4 - Meshes.ba2`. Of the texts, 34 are for shapes of faces and bodies, and five
/// others begin with `[` but are lists of names, which neither reads.
#[test]
#[ignore = "needs the game's files"]
fn files_beside_meshes_are_the_same() {
    for (extension, least) in [(".ssf", 496), (".sclp", 54), (".txt", 34)] {
        let count = check_files(extension);
        assert!(count >= least, "only {count} {extension}");
    }
}
