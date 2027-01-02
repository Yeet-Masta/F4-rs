//! Files that are cut off or have wrong bytes.

use f4_oracle::game::game;

use super::{
    bytes::parts,
    compiled::{Access, Class, Function, Property},
    pair::{Pair, assert_same},
};

/// The letters of a name of a class here.
const LETTERS: usize = 6;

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
fn compare(changes: impl IntoIterator<Item = (String, Box<dyn Fn(&mut Vec<u8>)>)>) -> Vec<String> {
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
        let cut: Box<dyn Fn(&mut Vec<u8>)> = Box::new(move |file| file.truncate(end));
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
            let change: Box<dyn Fn(&mut Vec<u8>)> = Box::new(move |file| file[place] = byte);
            (format!("byte {place:#x} is {byte:#x}"), change)
        })
    });
    assert_same(&compare(changes));
}
