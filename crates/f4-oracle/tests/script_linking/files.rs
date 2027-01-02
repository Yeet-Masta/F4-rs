//! Files that are cut off or have wrong bytes.

use f4_formats::script::Operation;
use f4_oracle::game::game;

use super::{
    bytes::parts,
    compiled::{Access, Class, Function, Property},
    pair::{Pair, assert_same},
};

/// The letters of a name of a class here.
const LETTERS: usize = 6;

/// Something that is done to the bytes of a file.
type Change = Box<dyn Fn(&mut Vec<u8>)>;

/// A class with something of everything.
fn everything() -> Class {
    let code = "AddInts a a 5\nAddFloats f f 1.5\nJumpIf a 1\nCallMethod \"F\" self a 1 \"two\" true\nIs b self Good\n\
                ArrayCreate list 3\nStructGet a pair \"x\"\nJoinTexts t t \"more\"\nReturn a";
    let function = Function::new("int F(int p, string q)", "int a, float f, bool b, int[] list, string t", code);
    let get = Function::new("int ()", "", "Return None");
    Class {
        name: "Filled",
        parent: "Good",
        start_state: "Busy",
        variables: vec![("a", "int", "7"), ("const c", "float", "1.5")],
        structs: vec![("Pair", vec![("x", "int", "1"), ("y", "string", "\"text\"")])],
        properties: vec![
            Property { name: "Auto", kind: "int", access: Access::Variable("a", true, true) },
            Property { name: "Full", kind: "int", access: Access::Functions(Some(Box::new(get)), None) },
        ],
        states: vec![("", vec![function.clone()]), ("Busy", vec![function])],
        ..Class::default()
    }
}

/// Links files that are all a changed copy of the same one, and compares what is said about each. `change` gets the
/// bytes with the name of the class in them, and that name.
fn compare(changes: impl IntoIterator<Item = (String, Change)>) -> Vec<String> {
    let plain = |name| Class { name, ..Class::default() };
    let file = everything().file();
    let mut files: Vec<_> = ["ScriptObject", "Good"].map(|name| (name.to_owned(), plain(name).file())).into();
    let mut tried = Vec::new();
    for (number, (what, change)) in changes.into_iter().enumerate() {
        let name = format!("F{number:05}");
        assert_eq!(name.len(), LETTERS);
        let start = file.windows(LETTERS).position(|bytes| bytes == b"Filled").unwrap();
        let mut file = file.clone();
        file[start..start + LETTERS].copy_from_slice(name.as_bytes());
        change(&mut file);
        files.push((name.clone(), file));
        tried.push((name, what));
    }

    let mut game = game();
    let mut pair = Pair::new(&mut game, files);
    // The original looks at the version of the last file if it cannot read one.
    pair.link("Good").unwrap();
    let mut differences = Vec::new();
    let (mut usable, mut stricter, mut reasons) = (0, 0, std::collections::BTreeSet::new());
    for (name, what) in &tried {
        match pair.link(name) {
            Ok(linked) => {
                usable += u32::from(linked.class.is_some());
                stricter += u32::from(linked.is_stricter);
                reasons.extend(linked.log.into_iter().map(|line| line.replace(&*name.to_lowercase(), "")));
            }
            Err(difference) => differences.push(format!("{what}: {difference}")),
        }
    }
    println!(
        "{} files, {usable} usable, {stricter} only by the original, {} reasons: {reasons:#?}",
        tried.len(),
        reasons.len()
    );
    differences
}

#[test]
#[ignore = "needs the game's executable"]
fn files_that_end_too_early() {
    let length = everything().file().len();
    let cuts = (0..length).map(|end| {
        let cut: Change = Box::new(move |file| file.truncate(end));
        (format!("{end} bytes of {length}"), cut)
    });
    assert_same(&compare(cuts));
}

#[test]
#[ignore = "needs the game's executable"]
fn files_with_wrong_bytes() {
    /// The number of the name of a property's variable. Without a name, the original looks for functions and crashes.
    const CRASH: std::ops::Range<usize> = 0x155..0x157;

    let file = everything().file();
    let names = 16..parts(&file).0.debug;
    let places = (0..file.len()).filter(|place| !names.contains(place) && !CRASH.contains(place));
    let changes = places.flat_map(|place| {
        [0, 1, 2, 5, 6, 0x2e, 0x2f, 0xff].into_iter().map(move |byte| {
            let change: Change = Box::new(move |file| file[place] = byte);
            (format!("byte {place:#x} is {byte:#x}"), change)
        })
    });
    assert_same(&compare(changes));
}

#[test]
#[ignore = "needs the game's executable"]
fn instructions_with_wrong_arguments() {
    /// What a name, a number or a type cannot be, in the words of `compiled`.
    const WRONG: &str = "None";
    /// As many values as a function can get, and one more.
    const MANY: [usize; 2] = [0x1ff, 0x200];

    let right = |kind: char| match kind {
        'L' | 'I' | 'u' => "1",
        'F' => "1.5",
        'Q' | 'N' => "\"F\"",
        _ => "a",
    };
    let mut codes = Vec::new();
    for operation in Operation::ALL {
        let kinds: Vec<_> = operation.arguments().chars().filter(|&kind| kind != '*').collect();
        for wrong in 0..kinds.len() {
            let arguments =
                kinds.iter().enumerate().map(|(place, &kind)| if place == wrong { WRONG } else { right(kind) });
            codes.push(format!("{operation:?} {}", arguments.collect::<Vec<_>>().join(" ")));
        }
    }
    codes.extend(MANY.map(|count| format!("CallMethod \"F\" self a{}", " 1".repeat(count))));
    codes.push("ArrayCreate a -1".into());

    let classes: Vec<_> = codes
        .iter()
        .enumerate()
        .map(|(number, code)| {
            let name: &str = format!("Coded{number}").leak();
            let class =
                Class { name, states: vec![("", vec![Function::new("None F()", "Var a", code)])], ..Class::default() };
            (name.to_owned(), class.file())
        })
        .collect();
    let names: Vec<_> = classes.iter().map(|(name, _)| name.clone()).collect();
    let base = Class { name: "ScriptObject", ..Class::default() };

    let mut game = game();
    let mut pair = Pair::new(&mut game, classes.into_iter().chain([(base.name.to_owned(), base.file())]));
    let (mut refused, mut differences) = (0, Vec::new());
    for (name, code) in names.iter().zip(&codes) {
        match pair.link(name) {
            Ok(linked) => refused += u32::from(linked.class.is_none()),
            Err(difference) => differences.push(format!("{code:.60}: {difference}")),
        }
    }
    assert_same(&differences);
    println!("{refused} of {} are refused", codes.len());
    assert!(refused > 90, "only {refused} are refused");
}
